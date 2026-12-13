//! Driving AI agents from the interface: writing commit messages and
//! explaining changes. The protocol machinery lives in `mergeline-agent`;
//! this module moves between it and the signals. Sign-in belongs to each
//! agent's own command-line tool — nothing here ever holds a token.

use std::path::PathBuf;

use dioxus::prelude::*;

use mergeline_agent::{
    AgentCommand, AgentEvent, AgentSetup, COMMIT_MESSAGE_INSTRUCTION, ChatSession,
    EXPLAIN_INSTRUCTION, build_prompt, detect_agents, prompt_once,
};

use crate::state::{AppState, blocking};

/// Diffs are capped before they go to the agent: a huge one costs time and
/// money without making the answer better.
const PATCH_CAP: usize = 50_000;

/// One piece of a prompt's answer crossing from the agent's thread.
pub enum PromptEvent {
    Chunk(String),
    Done(Result<(), String>),
}

/// The AI agents the machine offers, and the answers streaming back from
/// them. The signals are created in the app's root.
#[derive(Clone, Copy)]
pub struct AgentState {
    /// What is installed, found when Settings opens or the app starts.
    pub setups: Signal<Vec<AgentSetup>>,
    /// What a prompt is busy with, in words for the button: None when idle.
    pub busy: Signal<Option<&'static str>>,
    /// The explanation showing in its dialog: title and text so far.
    pub explanation: Signal<Option<(String, String)>>,
    /// The conversation in the chat panel, in the order it happened.
    pub items: Signal<Vec<ChatItem>>,
    /// The live session behind the chat; created on the first prompt.
    pub session: Signal<Option<ChatSession>>,
    /// A prompt's answer is still streaming in.
    pub streaming: Signal<bool>,
    /// The repository the conversation works in, chosen in the panel.
    /// `None` follows the open repository.
    pub chat_repo: Signal<Option<std::path::PathBuf>>,
}

/// One entry in the chat panel.
#[derive(Clone, PartialEq)]
pub enum ChatItem {
    /// What the user asked.
    User(String),
    /// The agent's answer, growing as it streams.
    Agent(String),
    /// A tool the agent used, in its latest state.
    Tool {
        id: String,
        title: String,
        status: String,
    },
    /// The agent is waiting for permission — or was answered.
    Permission {
        id: u64,
        title: String,
        options: Vec<String>,
        answered: Option<String>,
    },
    /// The agent or the connection failed.
    Error(String),
}

impl AgentState {
    pub fn new() -> Self {
        AgentState {
            setups: Signal::new(Vec::new()),
            busy: Signal::new(None),
            explanation: Signal::new(None),
            items: Signal::new(Vec::new()),
            session: Signal::new(None),
            streaming: Signal::new(false),
            chat_repo: Signal::new(None),
        }
    }

    /// Where the conversation works: the chosen repository, the open one,
    /// or the home folder when there is neither.
    pub fn chat_dir(self, state: AppState) -> Option<std::path::PathBuf> {
        if let Some(chosen) = self.chat_repo.peek().clone() {
            return Some(chosen);
        }
        state
            .repo
            .peek()
            .as_ref()
            .map(|repo| repo.root().to_path_buf())
            .or_else(dirs::home_dir)
    }

    /// The session, creating it on first use: the agent starts with the
    /// open repository as its working directory, or the home folder when
    /// no repository is open.
    fn ensure_session(mut self, state: AppState) -> Option<ChatSession> {
        if let Some(session) = self.session.peek().as_ref() {
            return Some(session.clone());
        }
        let command = self.command(state, state.prefs.peek().agent)?;
        let cwd = self.chat_dir(state)?;
        let (session, events) = ChatSession::start(&command, &cwd);
        self.session.set(Some(session.clone()));
        self.listen(events);
        Some(session)
    }

    /// Feeds everything the agent says into the conversation.
    fn listen(mut self, mut events: tokio::sync::mpsc::UnboundedReceiver<AgentEvent>) {
        spawn(async move {
            while let Some(event) = events.recv().await {
                match event {
                    AgentEvent::Chunk(chunk) => {
                        let mut items = self.items.write();
                        match items.last_mut() {
                            Some(ChatItem::Agent(text)) => text.push_str(&chunk),
                            _ => items.push(ChatItem::Agent(chunk)),
                        }
                    }
                    AgentEvent::Tool { id, title, status } => {
                        let mut items = self.items.write();
                        let found = items.iter_mut().rev().find_map(|item| match item {
                            ChatItem::Tool { id: mine, .. } if *mine == id => Some(item),
                            _ => None,
                        });
                        if let Some(ChatItem::Tool {
                            title: mine,
                            status: mine_status,
                            ..
                        }) = found
                        {
                            if !title.is_empty() {
                                *mine = title;
                            }
                            if !status.is_empty() {
                                *mine_status = status;
                            }
                        } else {
                            items.push(ChatItem::Tool { id, title, status });
                        }
                    }
                    AgentEvent::Permission { id, title, options } => {
                        self.items.write().push(ChatItem::Permission {
                            id,
                            title,
                            options,
                            answered: None,
                        });
                    }
                    AgentEvent::TurnEnded => {
                        self.streaming.set(false);
                        if matches!(self.items.peek().last(), Some(ChatItem::Agent(text)) if text.is_empty())
                        {
                            self.items.write().pop();
                        }
                    }
                    AgentEvent::Failed(err) => {
                        self.streaming.set(false);
                        if matches!(self.items.peek().last(), Some(ChatItem::Agent(text)) if text.is_empty())
                        {
                            self.items.write().pop();
                        }
                        self.items.write().push(ChatItem::Error(err));
                    }
                }
            }
        });
    }

    /// Sends a prompt to the conversation. Answers stream into the items.
    pub fn ask(self, state: AppState, text: String) {
        let shown = text.trim().to_string();
        self.ask_shown(state, shown.clone(), shown);
    }

    /// Sends `prompt` while the conversation shows `shown` as what was asked —
    /// a review's prompt carries the whole diff, which no one wants to scroll.
    pub fn ask_shown(mut self, mut state: AppState, shown: String, prompt: String) {
        if prompt.trim().is_empty() {
            return;
        }
        let Some(session) = self.ensure_session(state) else {
            state.fail("No AI agent is set up. See Settings, under AI agents.");
            return;
        };
        self.items.write().push(ChatItem::User(shown));
        self.streaming.set(true);
        session.prompt(prompt);
    }

    /// Answers a permission request showing in the conversation.
    pub fn answer_permission(mut self, id: u64, choice: Option<(usize, String)>) {
        if let Some(session) = self.session.peek().as_ref() {
            session.answer_permission(id, choice.as_ref().map(|(index, _)| *index));
        }
        for item in self.items.write().iter_mut() {
            if let ChatItem::Permission {
                id: mine, answered, ..
            } = item
                && *mine == id
            {
                *answered = Some(match &choice {
                    Some((_, name)) => name.clone(),
                    None => "Refused".to_string(),
                });
            }
        }
    }

    /// Starts over: the agent process ends and the conversation clears.
    pub fn new_conversation(mut self) {
        self.session.set(None);
        self.items.set(Vec::new());
        self.streaming.set(false);
    }

    /// Moves the conversation to another repository. The session cannot
    /// follow — its memory is of the old place — so this starts over.
    pub fn move_to_repo(mut self, path: std::path::PathBuf) {
        self.chat_repo.set(Some(path));
        self.new_conversation();
    }

    /// Finds the agents on the machine again.
    pub fn refresh(mut self) {
        self.setups.set(detect_agents());
    }

    /// The command to run: the kind chosen in Settings when it is ready,
    /// otherwise the first one that is. `None` means nothing can run.
    pub fn command(self, state: AppState, chosen: u8) -> Option<AgentCommand> {
        let _ = state;
        let setups = self.setups.peek();
        let pick = |index: usize| setups.get(index).and_then(|setup| setup.command.clone());
        pick(chosen as usize).or_else(|| (0..setups.len()).find_map(pick))
    }

    /// True when some agent can be started right now.
    pub fn any_ready(self) -> bool {
        self.setups
            .peek()
            .iter()
            .any(|setup| setup.command.is_some())
    }

    /// Writes a commit message for the staged changes into the commit box,
    /// replacing what is there as the answer streams in.
    pub async fn write_commit_message(mut self, mut state: AppState) {
        let Some(repo) = state.repo.peek().clone() else {
            return;
        };
        let Some(command) = self.command(state, state.prefs.peek().agent) else {
            state.fail("No AI agent is set up. See Settings, under AI agents.");
            return;
        };
        let patch = blocking(move || repo.staged_patch()).await;
        let patch = match patch {
            Ok(patch) if patch.trim().is_empty() => {
                state.fail("Nothing is staged. Stage a change first.");
                return;
            }
            Ok(patch) => patch,
            Err(err) => {
                state.fail(err);
                return;
            }
        };
        let prompt = build_prompt(COMMIT_MESSAGE_INSTRUCTION, &cap(&patch));
        let cwd = state
            .repo
            .peek()
            .as_ref()
            .map(|repo| repo.root().to_path_buf());
        let Some(cwd) = cwd else { return };
        self.busy.set(Some("Writing"));
        state.message.set(String::new());
        let (mut events, _) = run_prompt(command, cwd, prompt);
        let mut message = state.message;
        let mut busy = self.busy;
        spawn(async move {
            while let Some(event) = events.recv().await {
                match event {
                    PromptEvent::Chunk(chunk) => message.write().push_str(&chunk),
                    PromptEvent::Done(result) => {
                        busy.set(None);
                        if let Err(err) = result {
                            state.fail(err);
                        }
                    }
                }
            }
        });
    }

    /// Explains `patch` — a commit or a file's changes — in the explanation
    /// dialog, streaming the answer in as it arrives.
    pub fn explain(mut self, mut state: AppState, title: String, patch: String) {
        let Some(command) = self.command(state, state.prefs.peek().agent) else {
            state.fail("No AI agent is set up. See Settings, under AI agents.");
            return;
        };
        let Some(cwd) = state
            .repo
            .peek()
            .as_ref()
            .map(|repo| repo.root().to_path_buf())
        else {
            return;
        };
        let prompt = build_prompt(EXPLAIN_INSTRUCTION, &cap(&patch));
        self.busy.set(Some("Explaining"));
        self.explanation.set(Some((title, String::new())));
        let (mut events, _) = run_prompt(command, cwd, prompt);
        let mut explanation = self.explanation;
        let mut busy = self.busy;
        spawn(async move {
            while let Some(event) = events.recv().await {
                match event {
                    PromptEvent::Chunk(chunk) => {
                        if let Some((_, text)) = &mut *explanation.write() {
                            text.push_str(&chunk);
                        }
                    }
                    PromptEvent::Done(result) => {
                        busy.set(None);
                        if let Err(err) = result {
                            explanation.set(None);
                            state.fail(err);
                        }
                    }
                }
            }
        });
    }

    /// Closes the explanation dialog.
    pub fn close_explanation(mut self) {
        self.explanation.set(None);
    }

    /// Starts a one-shot prompt whose answer streams back on the returned
    /// channel — the review screen's drafts land in a text box, not the chat.
    /// `None` when no agent can run; the caller is told through the notice bar.
    pub fn stream_prompt(
        self,
        state: AppState,
        cwd: PathBuf,
        prompt: String,
    ) -> Option<tokio::sync::mpsc::UnboundedReceiver<PromptEvent>> {
        let command = self.command(state, state.prefs.peek().agent)?;
        Some(run_prompt(command, cwd, prompt).0)
    }
}

/// Runs the prompt on its own thread with its own runtime — proven ground,
/// independent of how the interface's runtime is wired — and hands back the
/// channel its answer crosses on.
fn run_prompt(
    command: AgentCommand,
    cwd: PathBuf,
    prompt: String,
) -> (
    tokio::sync::mpsc::UnboundedReceiver<PromptEvent>,
    std::thread::JoinHandle<()>,
) {
    let (send, receive) = tokio::sync::mpsc::unbounded_channel::<PromptEvent>();
    let handle = std::thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("a tokio runtime builds");
        runtime.block_on(async move {
            let chunks = send.clone();
            let result = prompt_once(&command, &cwd, &prompt, move |chunk| {
                let _ = chunks.send(PromptEvent::Chunk(chunk.to_string()));
            })
            .await;
            let _ = send.send(PromptEvent::Done(
                result.map(|_| ()).map_err(|err| err.to_string()),
            ));
        });
    });
    (receive, handle)
}

/// The patch, shortened when it is too big to be worth sending.
pub(crate) fn cap(patch: &str) -> String {
    if patch.len() <= PATCH_CAP {
        return patch.to_string();
    }
    let mut end = PATCH_CAP;
    while !patch.is_char_boundary(end) {
        end -= 1;
    }
    format!(
        "{}\n\n[The diff is longer; this is its first part.]",
        &patch[..end]
    )
}
