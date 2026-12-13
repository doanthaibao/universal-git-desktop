//! Finding agents on the machine: their command-line tools and the adapters
//! that speak ACP for them.

use std::path::PathBuf;

use crate::AgentCommand;

/// The agents the app knows how to drive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentKind {
    Claude,
    Codex,
    Gemini,
    OpenCode,
    Cursor,
    Grok,
}

impl AgentKind {
    pub fn name(self) -> &'static str {
        match self {
            AgentKind::Claude => "Claude Code",
            AgentKind::Codex => "Codex",
            AgentKind::Gemini => "Gemini CLI",
            AgentKind::OpenCode => "opencode",
            AgentKind::Cursor => "Cursor",
            AgentKind::Grok => "Grok",
        }
    }

    /// The command-line tool the user signs into. If this is missing, the
    /// adapter is no use either.
    pub fn cli(self) -> &'static str {
        match self {
            AgentKind::Claude => "claude",
            AgentKind::Codex => "codex",
            AgentKind::Gemini => "gemini",
            AgentKind::OpenCode => "opencode",
            AgentKind::Cursor => "cursor-agent",
            AgentKind::Grok => "grok",
        }
    }

    /// The program that speaks ACP. Claude and Codex need a separate adapter;
    /// the others speak it themselves.
    pub fn adapter(self) -> (&'static str, &'static [&'static str]) {
        match self {
            AgentKind::Claude => ("claude-agent-acp", &[]),
            AgentKind::Codex => ("codex-acp", &[]),
            AgentKind::Gemini => ("gemini", &["--acp"]),
            AgentKind::OpenCode => ("opencode", &["acp"]),
            AgentKind::Cursor => ("cursor-agent", &["acp"]),
            AgentKind::Grok => ("grok", &["agent", "stdio"]),
        }
    }
}

/// What is on the machine for one agent.
#[derive(Debug, Clone)]
pub struct AgentSetup {
    pub kind: AgentKind,
    /// The CLI is installed (and so may be signed in; that is its own business).
    pub cli_present: bool,
    /// The adapter is installed and can be started right away.
    pub command: Option<AgentCommand>,
}

/// Where a program was found, so overrides can point anywhere.
fn on_path(program: &str) -> Option<PathBuf> {
    // MERGELINE_TOOL_DIRS replaces the search path in tests, as it does for
    // the forge tools.
    let path = std::env::var("MERGELINE_TOOL_DIRS")
        .ok()
        .or_else(|| std::env::var("PATH").ok())
        .unwrap_or_default();
    for dir in path.split(if cfg!(windows) { ';' } else { ':' }) {
        let candidate = PathBuf::from(dir).join(program);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

/// How one agent is started. The adapter's own program comes first; when it
/// is not installed but Node.js is, `npx` runs the adapter's package — after
/// the first run it answers from npx's cache. Adapters that need no package
/// are their own command line tool.
fn command_for(kind: AgentKind) -> Option<AgentCommand> {
    let (adapter, args) = kind.adapter();
    if let Some(program) = on_path(adapter) {
        return Some(AgentCommand {
            program,
            args: args.iter().map(|arg| arg.to_string()).collect(),
        });
    }
    let package = match kind {
        AgentKind::Claude => Some("@agentclientprotocol/claude-agent-acp"),
        AgentKind::Codex => Some("@agentclientprotocol/codex-acp"),
        AgentKind::Grok => Some("@xai-official/grok"),
        AgentKind::Gemini | AgentKind::OpenCode | AgentKind::Cursor => None,
    };
    if let Some(package) = package
        && let Some(npx) = on_path("npx")
    {
        return Some(AgentCommand {
            program: npx,
            args: vec!["-y".to_string(), package.to_string()],
        });
    }
    None
}

/// The agents worth offering, in the order they are shown.
pub fn all_kinds() -> Vec<AgentKind> {
    // New kinds go at the end: the choice in Settings is stored as an index.
    vec![
        AgentKind::Claude,
        AgentKind::Codex,
        AgentKind::Gemini,
        AgentKind::OpenCode,
        AgentKind::Cursor,
        AgentKind::Grok,
    ]
}

/// What the machine has, per agent. `MERGELINE_AGENT_COMMAND` replaces
/// everything — a full command line — so tests and development can point at
/// a stand-in agent.
pub fn detect_agents() -> Vec<AgentSetup> {
    all_kinds()
        .into_iter()
        .map(|kind| {
            let command = if let Ok(line) = std::env::var("MERGELINE_AGENT_COMMAND") {
                let mut words = line.split_whitespace();
                words.next().map(|program| AgentCommand {
                    program: PathBuf::from(program),
                    args: words.map(str::to_string).collect(),
                })
            } else {
                command_for(kind)
            };
            AgentSetup {
                kind,
                cli_present: on_path(kind.cli()).is_some(),
                command,
            }
        })
        .collect()
}
