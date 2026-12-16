//! Finds how to sign in to a forge: a token the environment or the forge's
//! own command-line tool already holds, or one the user pasted, kept in the
//! system's credential store.

use std::process::{Command, Stdio};

use mergeline_core::review::ForgeKind;

use crate::Account;

/// How one account is signed in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Secret {
    /// A bearer token, as GitHub and GitLab take.
    Token(String),
    /// A user name and token together, as Bitbucket's basic auth asks.
    UserToken(String, String),
}

/// The credential store for `account`, as JSON with a `token` and, where the
/// forge needs one, a `user`. Tests (`MERGELINE_NO_KEYRING`) use files under
/// the configuration folder instead of the real store, so the paste flow can
/// be exercised without touching anyone's keychain.
fn keychain(account: &Account) -> Option<Secret> {
    let text = read_store(account)?;
    let value: serde_json::Value = serde_json::from_str(&text).ok()?;
    let token = value.get("token")?.as_str()?.to_string();
    match value.get("user").and_then(serde_json::Value::as_str) {
        Some(user) => Some(Secret::UserToken(user.to_string(), token)),
        None => Some(Secret::Token(token)),
    }
}

fn read_store(account: &Account) -> Option<String> {
    match read_quietly(account) {
        Stored::Here(text) => Some(text),
        Stored::Nothing | Stored::Locked => None,
    }
}

/// What the credential store holds for one account, found without asking.
enum Stored {
    Here(String),
    Nothing,
    /// A token is saved, but macOS wants the user's permission before
    /// handing it over — after the app was rebuilt, for instance.
    Locked,
}

/// Tokens the user unlocked this session, so one permission covers the
/// whole run rather than every refresh.
static UNLOCKED: std::sync::Mutex<Vec<(String, String)>> = std::sync::Mutex::new(Vec::new());

/// Keychain reads one at a time: the quiet ones switch macOS's prompts off
/// for the whole process while they run.
static KEYCHAIN: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn store_key(account: &Account) -> String {
    format!("{}:{}", kind_key(account.kind), account.host)
}

/// Reads the store without ever showing a password prompt. Background work
/// — the inbox, notifications, account checks — only ever comes here.
fn read_quietly(account: &Account) -> Stored {
    let key = store_key(account);
    if std::env::var_os("MERGELINE_NO_KEYRING").is_some() {
        let Some(dir) = std::env::var_os("MERGELINE_CONFIG_DIR") else {
            return Stored::Nothing;
        };
        let path = std::path::Path::new(&dir).join("secrets").join(&key);
        return std::fs::read_to_string(path).map_or(Stored::Nothing, Stored::Here);
    }
    if let Some((_, text)) = UNLOCKED
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .find(|(k, _)| *k == key)
    {
        return Stored::Here(text.clone());
    }
    let Ok(entry) = keyring::Entry::new("universal-git-desktop", &key) else {
        return Stored::Nothing;
    };
    let _one = KEYCHAIN.lock().unwrap_or_else(|e| e.into_inner());
    #[cfg(target_os = "macos")]
    let _quiet = security_framework::os::macos::keychain::SecKeychain::disable_user_interaction();
    match entry.get_password() {
        Ok(text) => Stored::Here(text),
        Err(keyring::Error::NoEntry) => Stored::Nothing,
        // Only macOS guards an item behind a question it would have asked.
        // Elsewhere a failed read means the store itself is not there — no
        // secret service running, say — and there is nothing to unlock.
        Err(_) if cfg!(target_os = "macos") => Stored::Locked,
        Err(_) => Stored::Nothing,
    }
}

/// Whether a token is saved for `account` that macOS will hand over only
/// with the user's permission. Settings offers to unlock it.
pub fn locked(account: &Account) -> bool {
    matches!(read_quietly(account), Stored::Locked)
}

/// Reads a locked token, letting macOS ask for permission — only ever from
/// the user's own click. The token is kept in memory for the rest of the
/// run, so the question is asked once.
pub fn unlock(account: &Account) -> Result<(), String> {
    let key = store_key(account);
    let entry = keyring::Entry::new("universal-git-desktop", &key)
        .map_err(|err| format!("The credential store is not available: {err}"))?;
    let text = {
        let _one = KEYCHAIN.lock().unwrap_or_else(|e| e.into_inner());
        entry
            .get_password()
            .map_err(|err| format!("The saved token could not be read: {err}"))?
    };
    let mut unlocked = UNLOCKED.lock().unwrap_or_else(|e| e.into_inner());
    unlocked.retain(|(k, _)| *k != key);
    unlocked.push((key, text));
    Ok(())
}

fn forget_unlocked(account: &Account) {
    let key = store_key(account);
    UNLOCKED
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .retain(|(k, _)| *k != key);
}

fn write_store(account: &Account, value: &str) -> Result<(), String> {
    let key = store_key(account);
    if std::env::var_os("MERGELINE_NO_KEYRING").is_some() {
        let Some(dir) = std::env::var_os("MERGELINE_CONFIG_DIR") else {
            return Err("The credential store is not available.".to_string());
        };
        let folder = std::path::Path::new(&dir).join("secrets");
        std::fs::create_dir_all(&folder).map_err(|err| err.to_string())?;
        return std::fs::write(folder.join(&key), value).map_err(|err| err.to_string());
    }
    let entry = keyring::Entry::new("universal-git-desktop", &key)
        .map_err(|err| format!("The credential store is not available: {err}"))?;
    entry
        .set_password(value)
        .map_err(|err| format!("The token could not be saved: {err}"))
}

fn clear_store(account: &Account) -> Result<(), String> {
    let key = store_key(account);
    if std::env::var_os("MERGELINE_NO_KEYRING").is_some() {
        if let Some(dir) = std::env::var_os("MERGELINE_CONFIG_DIR") {
            let path = std::path::Path::new(&dir).join("secrets").join(&key);
            if path.exists() {
                std::fs::remove_file(path).map_err(|err| err.to_string())?;
            }
        }
        return Ok(());
    }
    let entry = keyring::Entry::new("universal-git-desktop", &key)
        .map_err(|err| format!("The credential store is not available: {err}"))?;
    match entry.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(err) => Err(format!("The token could not be removed: {err}")),
    }
}

/// Saves `token` (and `user`, for forges that need one) in the system's
/// credential store.
pub fn store(account: &Account, user: Option<&str>, token: &str) -> Result<(), String> {
    forget_unlocked(account);
    let mut value = serde_json::json!({ "token": token });
    if let Some(user) = user {
        value["user"] = serde_json::json!(user);
    }
    write_store(account, &value.to_string())
}

/// Removes a token saved with [`store`]. Absence is not an error.
pub fn remove(account: &Account) -> Result<(), String> {
    forget_unlocked(account);
    clear_store(account)
}

/// Whether any sign-in for `account` can be found, without using it. The
/// review inbox only asks about forges that pass this, so a forge the user
/// has never set up stays quiet.
pub fn available(account: &Account) -> bool {
    find(account).is_some()
}

/// The keychain key fragment for each forge.
fn kind_key(kind: ForgeKind) -> &'static str {
    match kind {
        ForgeKind::GitHub => "github",
        ForgeKind::GitLab => "gitlab",
        ForgeKind::Bitbucket => "bitbucket",
    }
}

/// The token for `account`: from the environment, from the forge's tool, or
/// from the credential store, in that order.
pub(crate) fn find(account: &Account) -> Option<Secret> {
    environment(account)
        .or_else(|| cli_tool(account))
        .or_else(|| keychain(account))
}

/// Tokens handed to the process directly. Bitbucket's is `user:token` in one
/// variable, or the two parts in `BITBUCKET_USER` and `BITBUCKET_TOKEN`.
fn environment(account: &Account) -> Option<Secret> {
    let read = |name: &str| std::env::var(name).ok().filter(|value| !value.is_empty());
    match account.kind {
        ForgeKind::GitHub => read("GITHUB_TOKEN")
            .or_else(|| read("GH_TOKEN"))
            .map(Secret::Token),
        ForgeKind::GitLab => read("GITLAB_TOKEN").map(Secret::Token),
        ForgeKind::Bitbucket => {
            let token = read("BITBUCKET_TOKEN")?;
            if let Some((user, token)) = token.split_once(':') {
                return Some(Secret::UserToken(user.to_string(), token.to_string()));
            }
            read("BITBUCKET_USER").map(|user| Secret::UserToken(user, token))
        }
    }
}

/// The sign-in the forge's command-line tool already holds. Bitbucket has no
/// such tool.
fn cli_tool(account: &Account) -> Option<Secret> {
    let (tool, arguments): (&str, Vec<&str>) = match account.kind {
        ForgeKind::GitHub => ("gh", vec!["auth", "token", "--hostname", &account.host]),
        ForgeKind::GitLab => (
            "glab",
            vec!["config", "get", "token", "--host", &account.host],
        ),
        ForgeKind::Bitbucket => return None,
    };
    run(tool, &arguments)
        .map(|token| token.trim().to_string())
        .filter(|token| !token.is_empty())
        .map(Secret::Token)
}

/// Runs `tool` and returns its output, or `None` if it is missing or fails.
fn run(tool: &str, arguments: &[&str]) -> Option<String> {
    let mut command = Command::new(crate::setup::find_tool(tool)?);
    mergeline_core::programs::quiet(&mut command);
    let output = command
        .args(arguments)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}
