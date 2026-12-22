//! Talking to AI coding agents over the Agent Client Protocol (ACP).
//!
//! The app is an ACP client: it starts the agent's adapter as a child
//! process, opens one session in the repository and sends a prompt. The
//! agent streams its answer back in chunks. Sign-in belongs to the agent's
//! own command-line tool; nothing here ever sees a token.

use std::fmt;
use std::path::{Path, PathBuf};

use agent_client_protocol::schema::ProtocolVersion;

use agent_client_protocol::v1::ConnectionTo;
use agent_client_protocol::v1::schema::{
    ContentBlock, InitializeRequest, NewSessionRequest, PromptRequest, RequestPermissionOutcome,
    RequestPermissionRequest, RequestPermissionResponse, SessionNotification, SessionUpdate,
    TextContent,
};
use agent_client_protocol::{AcpAgent, AcpAgentConfig, Agent, Client, ErrorCode};

mod detect;
mod prompt_text;
mod session;

pub use detect::{AgentKind, AgentSetup, detect_agents};
pub use prompt_text::{
    COMMIT_MESSAGE_INSTRUCTION, EXPLAIN_INSTRUCTION, REVIEW_DRAFT_INSTRUCTION,
    REVIEW_SUMMARY_INSTRUCTION, build_prompt,
};
pub use session::{AgentEvent, ChatSession};

/// Why the agent could not answer.
#[derive(Debug)]
pub enum AgentError {
    /// The adapter program would not start at all.
    Spawn(String),
    /// The agent answered with a failure, often its own words about sign-in.
    Agent(String),
    /// Something underneath the agent broke.
    Protocol(String),
}

impl fmt::Display for AgentError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AgentError::Spawn(message) => write!(f, "The agent could not be started: {message}"),
            AgentError::Agent(message) => f.write_str(message),
            AgentError::Protocol(message) => write!(f, "Talking to the agent failed: {message}"),
        }
    }
}

impl std::error::Error for AgentError {}

pub type AgentResult<T> = Result<T, AgentError>;

impl From<agent_client_protocol::Error> for AgentError {
    fn from(err: agent_client_protocol::Error) -> Self {
        AgentError::Protocol(err.to_string())
    }
}

/// How one agent is started: a program and its arguments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentCommand {
    pub program: PathBuf,
    pub args: Vec<String>,
}

impl AgentCommand {
    pub(crate) fn acp_agent(&self) -> AcpAgent {
        let config = AcpAgentConfig::new(&self.program).args(self.args.iter().cloned());
        match detect::child_path() {
            Some(path) => AcpAgent::new(config.env("PATH", path)),
            None => AcpAgent::new(config),
        }
    }
}

/// One answer to one prompt, streamed chunk by chunk into `on_chunk` as it
/// arrives. Returns the whole answer. Permission requests are all declined:
/// the prompts the app sends carry everything the agent needs, so it has no
/// reason to touch files or the terminal.
pub async fn prompt_once(
    command: &AgentCommand,
    cwd: &Path,
    prompt: &str,
    mut on_chunk: impl FnMut(&str) + Send + 'static,
) -> AgentResult<String> {
    let (send, mut receive) = tokio::sync::mpsc::unbounded_channel::<String>();
    // The chunks are collected and passed on as they arrive; when the
    // connection drops at the end, the sender goes with it, the channel
    // closes and this task finishes with the whole answer.
    let collector = tokio::spawn(async move {
        let mut answer = String::new();
        while let Some(chunk) = receive.recv().await {
            on_chunk(&chunk);
            answer.push_str(&chunk);
        }
        answer
    });
    let agent = command.acp_agent();
    let outcome = Client
        .v1()
        .name("universal-git-desktop")
        .on_receive_notification(
            async move |notification: SessionNotification, _cx| {
                if let SessionUpdate::AgentMessageChunk(chunk) = notification.update
                    && let ContentBlock::Text(text) = chunk.content
                {
                    let _ = send.send(text.text);
                }
                Ok(())
            },
            agent_client_protocol::on_receive_notification!(),
        )
        .on_receive_request(
            async move |_request: RequestPermissionRequest, responder, _connection| {
                responder.respond(RequestPermissionResponse::new(
                    RequestPermissionOutcome::Cancelled,
                ))
            },
            agent_client_protocol::on_receive_request!(),
        )
        .connect_with(agent, |connection: ConnectionTo<Agent>| async move {
            connection
                .send_request(InitializeRequest::new(ProtocolVersion::V1))
                .block_task()
                .await?;
            let session = connection
                .send_request(NewSessionRequest::new(cwd.to_path_buf()))
                .block_task()
                .await?;
            connection
                .send_request(PromptRequest::new(
                    session.session_id,
                    vec![ContentBlock::Text(TextContent::new(prompt.to_string()))],
                ))
                .block_task()
                .await?;
            Ok(())
        })
        .await;
    let answer = collector.await.unwrap_or_default();
    match outcome {
        Ok(()) => Ok(answer),
        Err(err) => Err({
            let message = err.to_string();
            if message.contains("No such file") || message.contains("not found") {
                AgentError::Spawn(message)
            } else if err.code == ErrorCode::AUTH_REQUIRED
                || message.contains("auth")
                || message.contains("login")
            {
                AgentError::Agent(message)
            } else {
                AgentError::Protocol(message)
            }
        }),
    }
}
