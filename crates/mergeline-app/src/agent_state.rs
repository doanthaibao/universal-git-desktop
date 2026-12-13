//! Driving AI agents from the interface: writing commit messages and
//! explaining changes. The protocol machinery lives in `mergeline-agent`;
//! this module moves between it and the signals. Sign-in belongs to each
//! agent's own command-line tool — nothing here ever holds a token.

use std::path::PathBuf;

use dioxus::prelude::*;

use mergeline_agent::{
    AgentCommand, AgentSetup, COMMIT_MESSAGE_INSTRUCTION, EXPLAIN_INSTRUCTION, build_prompt,
    detect_agents, prompt_once,
};

use crate::state::{AppState, blocking};

/// Diffs are capped before they go to the agent: a huge one costs time and
/// money without making the answer better.
const PATCH_CAP: usize = 50_000;

/// One piece of a prompt's answer crossing from the agent's thread.
enum PromptEvent {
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
}

impl AgentState {
    pub fn new() -> Self {
        AgentState {
            setups: Signal::new(Vec::new()),
            busy: Signal::new(None),
            explanation: Signal::new(None),
        }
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
fn cap(patch: &str) -> String {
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
