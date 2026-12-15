//! Syncing settings between machines through the user's private GitHub
//! repository. The payload is the very files the app already keeps —
//! settings, recents, hosts — wrapped with a timestamp and the machine's
//! name. Tokens are never part of it: sign-in stays in each machine's
//! own credential store.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};

/// Sync is for macOS only until the settings that differ between systems —
/// the editor and terminal, kept by their place in a per-system list — are
/// stored in a way that travels.
pub const SUPPORTED: bool = cfg!(target_os = "macos");

/// While a sync is applying or pushing, the save hooks must not schedule
/// another one.
pub static IN_SYNC: AtomicBool = AtomicBool::new(false);

/// How long after the last change the push happens, so typing or clicking
/// through Settings is one push, not twenty.
pub const PUSH_DELAY_MS: u64 = 2000;

/// What the local file `sync.json` remembers — never synced itself, since
/// turning sync on is a choice each machine makes.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Bookkeeping {
    pub enabled: bool,
    /// The `updated` of the payload last pulled or pushed.
    #[serde(default)]
    pub synced: i64,
}

fn sync_file() -> Option<PathBuf> {
    crate::platform::config_dir().map(|dir| dir.join("sync.json"))
}

pub fn load_bookkeeping() -> Bookkeeping {
    sync_file()
        .and_then(|path| std::fs::read_to_string(path).ok())
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

pub fn save_bookkeeping(book: &Bookkeeping) {
    if let Some(path) = sync_file()
        && let Ok(text) = serde_json::to_string_pretty(book)
    {
        let _ = std::fs::write(path, text);
    }
}

/// The payload as it travels: the files' contents as values, so nothing
/// here depends on their schemas.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Payload {
    pub version: u32,
    pub updated: i64,
    pub machine: String,
    pub files: serde_json::Value,
}

/// The files that sync, as (name in the payload, name on disk).
pub const SYNCED_FILES: [&str; 3] = ["settings.json", "recent.json", "hosts.json"];

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

fn machine_name() -> String {
    std::process::Command::new("hostname")
        .output()
        .ok()
        .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_string())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "this Mac".to_string())
}

/// The payload for what is on disk right now.
pub fn build_payload() -> String {
    let mut files = serde_json::Map::new();
    if let Some(dir) = crate::platform::config_dir() {
        for name in SYNCED_FILES {
            if let Ok(text) = std::fs::read_to_string(dir.join(name))
                && let Ok(value) = serde_json::from_str::<serde_json::Value>(&text)
            {
                files.insert(name.to_string(), value);
            }
        }
    }
    let payload = Payload {
        version: 1,
        updated: now(),
        machine: machine_name(),
        files: serde_json::Value::Object(files),
    };
    serde_json::to_string_pretty(&payload).unwrap_or_default()
}

/// What a payload says: its timestamp and machine, or why it is not one.
pub fn read_payload(text: &str) -> Result<Payload, String> {
    serde_json::from_str(text)
        .map_err(|err| format!("The synced file is not a sync payload: {err}."))
}

/// Writes the payload's files back to disk. Live signals are updated by the
/// caller, which knows them; this only puts the bytes where they belong.
pub fn apply_payload(payload: &Payload) {
    IN_SYNC.store(true, Ordering::SeqCst);
    let Some(dir) = crate::platform::config_dir() else {
        IN_SYNC.store(false, Ordering::SeqCst);
        return;
    };
    if let Some(files) = payload.files.as_object() {
        for name in SYNCED_FILES {
            if let Some(value) = files.get(name)
                && let Ok(text) = serde_json::to_string_pretty(value)
            {
                let _ = std::fs::write(dir.join(name), text);
            }
        }
    }
}

/// Releases the guard once the caller has updated its signals.
pub fn finish_apply() {
    IN_SYNC.store(false, Ordering::SeqCst);
}

/// Whether a sync may be attempted: the sign-in exists.
pub fn signed_in() -> bool {
    mergeline_forge::sync::github_token().is_some()
}

/// The whole round trip, on the blocking thread it belongs to: ensure the
/// repository, read the remote, and either pull it down or push local up.
/// The answer says which way it went.
pub enum Direction {
    /// The remote was newer; its payload is applied by the caller.
    Pulled(Payload),
    /// Local was newer (or the same); pushed with this timestamp.
    Pushed(i64),
    /// Nothing needed doing.
    Even,
}

pub fn sync_once(book: &Bookkeeping) -> Result<(Direction, String), String> {
    let Some(token) = mergeline_forge::sync::github_token() else {
        return Err("Sign in to GitHub first — gh auth login — then try again.".to_string());
    };
    let owner = mergeline_forge::sync::viewer(&token)?;
    mergeline_forge::sync::ensure_repo(&token, &owner)?;
    let remote = mergeline_forge::sync::pull(&token, &owner)?;
    if let Some((text, sha)) = remote {
        let payload = read_payload(&text)?;
        if payload.updated > book.synced {
            return Ok((Direction::Pulled(payload), owner));
        }
        // The remote is not newer: push only when the files themselves
        // differ — the timestamps and machine names never do not.
        let local = read_payload(&build_payload())?;
        if local.files == payload.files {
            return Ok((Direction::Even, owner));
        }
        let pushed = build_payload();
        let stamp = read_payload(&pushed)
            .map(|p| p.updated)
            .unwrap_or_else(|_| now());
        mergeline_forge::sync::push(&token, &owner, &pushed, Some(&sha))?;
        return Ok((Direction::Pushed(stamp), owner));
    }
    let pushed = build_payload();
    let stamp = read_payload(&pushed)
        .map(|p| p.updated)
        .unwrap_or_else(|_| now());
    mergeline_forge::sync::push(&token, &owner, &pushed, None)?;
    Ok((Direction::Pushed(stamp), owner))
}
