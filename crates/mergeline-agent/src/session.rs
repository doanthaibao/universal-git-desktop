//! A conversation with an agent: many prompts over one connection, with
//! tool calls reported as they happen and permission requests passed to the
//! user rather than answered blind.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

use agent_client_protocol::schema::ProtocolVersion;
use agent_client_protocol::v1::ConnectionTo;
use agent_client_protocol::v1::schema::{
    ContentBlock, InitializeRequest, NewSessionRequest, PermissionOptionId, PromptRequest,
    RequestPermissionOutcome, RequestPermissionRequest, RequestPermissionResponse,
    SelectedPermissionOutcome, SessionNotification, SessionUpdate, TextContent,
};
use agent_client_protocol::{Agent, Client};
use tokio::sync::{mpsc, oneshot};

use crate::AgentCommand;

/// Something the agent did, in the order it happened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AgentEvent {
    /// A piece of the answer. Append to the message being written.
    Chunk(String),
    /// A tool call started or changed: its latest title and state.
    Tool {
        id: String,
        title: String,
        status: String,
    },
    /// The agent wants to do something and waits for an answer. `id` is
    /// handed back to [`ChatSession::answer_permission`].
    Permission {
        id: u64,
        title: String,
        options: Vec<String>,
    },
    /// The answer to the prompt is complete.
    TurnEnded,
    /// The prompt failed, in the agent's own words where it gave any.
    Failed(String),
}

/// What a permission request keeps in the meantime: where the answer goes
/// and which option each position means.
struct PendingPermission {
    answer: oneshot::Sender<RequestPermissionOutcome>,
    options: Vec<PermissionOptionId>,
}

/// One conversation. Cloning shares it; dropping every clone ends the agent
/// process.
#[derive(Clone)]
pub struct ChatSession {
    prompts: mpsc::UnboundedSender<String>,
    pending: Arc<Mutex<HashMap<u64, PendingPermission>>>,
}

impl ChatSession {
    /// Starts the agent and opens a session in `cwd`. The receiver carries
    /// everything the agent says; the session lives as long as it or any
    /// clone does.
    pub fn start(
        command: &AgentCommand,
        cwd: &Path,
    ) -> (ChatSession, mpsc::UnboundedReceiver<AgentEvent>) {
        let (prompts, prompt_rx) = mpsc::unbounded_channel::<String>();
        let (events, event_rx) = mpsc::unbounded_channel::<AgentEvent>();
        let pending: Arc<Mutex<HashMap<u64, PendingPermission>>> =
            Arc::new(Mutex::new(HashMap::new()));
        let session = ChatSession {
            prompts,
            pending: pending.clone(),
        };
        let agent = command.acp_agent();
        let cwd = cwd.to_path_buf();
        std::thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("a tokio runtime builds");
            runtime.block_on(run(agent, cwd, prompt_rx, events, pending));
        });
        (session, event_rx)
    }

    /// Sends a prompt. They queue in order; the answers stream back on the
    /// receiver from [`ChatSession::start`].
    pub fn prompt(&self, text: String) {
        let _ = self.prompts.send(text);
    }

    /// Answers a permission request: `choice` is a position in its options,
    /// `None` a refusal.
    pub fn answer_permission(&self, id: u64, choice: Option<usize>) {
        let taken = self.pending.lock().expect("pending lock").remove(&id);
        if let Some(pending) = taken {
            let outcome = match choice.and_then(|index| pending.options.get(index)) {
                Some(option) => RequestPermissionOutcome::Selected(SelectedPermissionOutcome::new(
                    option.clone(),
                )),
                None => RequestPermissionOutcome::Cancelled,
            };
            let _ = pending.answer.send(outcome);
        }
    }
}

/// The agent thread: one connection, prompts answered in the order they
/// arrive, permission requests parked in the shared map until the user
/// answers.
async fn run(
    agent: agent_client_protocol::AcpAgent,
    cwd: std::path::PathBuf,
    mut prompts: mpsc::UnboundedReceiver<String>,
    events: mpsc::UnboundedSender<AgentEvent>,
    pending: Arc<Mutex<HashMap<u64, PendingPermission>>>,
) {
    let notices = events.clone();
    let permission_events = events.clone();
    let counter = Arc::new(Mutex::new(0u64));
    let request_counter = counter.clone();
    let loop_events = events.clone();
    let outcome = Client
        .v1()
        .name("universal-git-desktop")
        .on_receive_notification(
            async move |notification: SessionNotification, _cx| {
                for event in events_of(notification) {
                    let _ = notices.send(event);
                }
                Ok(())
            },
            agent_client_protocol::on_receive_notification!(),
        )
        .on_receive_request(
            async move |request: RequestPermissionRequest, responder, _connection| {
                let id = {
                    let mut next = request_counter.lock().expect("counter lock");
                    *next += 1;
                    *next
                };
                let (answer, wait) = oneshot::channel();
                let options: Vec<PermissionOptionId> = request
                    .options
                    .iter()
                    .map(|option| option.option_id.clone())
                    .collect();
                pending
                    .lock()
                    .expect("pending lock")
                    .insert(id, PendingPermission { answer, options });
                let title = request
                    .tool_call
                    .fields
                    .title
                    .clone()
                    .unwrap_or_else(|| "The agent asks permission".to_string());
                let names: Vec<String> = request
                    .options
                    .iter()
                    .map(|option| option.name.clone())
                    .collect();
                let _ = permission_events.send(AgentEvent::Permission {
                    id,
                    title,
                    options: names,
                });
                let outcome = wait.await.unwrap_or(RequestPermissionOutcome::Cancelled);
                responder.respond(RequestPermissionResponse::new(outcome))
            },
            agent_client_protocol::on_receive_request!(),
        )
        .connect_with(agent, |connection: ConnectionTo<Agent>| async move {
            let events = loop_events;
            connection
                .send_request(InitializeRequest::new(ProtocolVersion::V1))
                .block_task()
                .await?;
            let session = connection
                .send_request(NewSessionRequest::new(cwd))
                .block_task()
                .await?;
            while let Some(text) = prompts.recv().await {
                let result = connection
                    .send_request(PromptRequest::new(
                        session.session_id.clone(),
                        vec![ContentBlock::Text(TextContent::new(text))],
                    ))
                    .block_task()
                    .await;
                match result {
                    Ok(_) => {
                        let _ = events.send(AgentEvent::TurnEnded);
                    }
                    Err(err) => {
                        let _ = events.send(AgentEvent::Failed(err.to_string()));
                    }
                }
            }
            Ok(())
        })
        .await;
    if let Err(err) = outcome {
        let _ = events.send(AgentEvent::Failed(err.to_string()));
    }
}

/// What a session notification means for the conversation.
fn events_of(notification: SessionNotification) -> Vec<AgentEvent> {
    match notification.update {
        SessionUpdate::AgentMessageChunk(chunk) => match chunk.content {
            ContentBlock::Text(text) => vec![AgentEvent::Chunk(text.text)],
            _ => Vec::new(),
        },
        SessionUpdate::ToolCall(call) => vec![AgentEvent::Tool {
            id: call.tool_call_id.to_string(),
            title: call.title.clone(),
            status: format!("{:?}", call.status).to_lowercase(),
        }],
        SessionUpdate::ToolCallUpdate(update) => {
            let fields = update.fields;
            vec![AgentEvent::Tool {
                id: update.tool_call_id.to_string(),
                title: fields.title.unwrap_or_default(),
                status: fields
                    .status
                    .map(|status| format!("{status:?}").to_lowercase())
                    .unwrap_or_default(),
            }]
        }
        _ => Vec::new(),
    }
}
