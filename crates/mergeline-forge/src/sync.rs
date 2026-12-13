//! Settings sync through a private repository on the user's own GitHub:
//! one JSON file, read and written through the Contents API. The token is
//! the same one the forge work uses — the app never keeps it.

use std::time::Duration;

use base64::Engine as _;
use serde_json::Value;

use crate::Account;
use crate::token;

/// The repository, private, that holds the synced file.
pub const SYNC_REPO: &str = "universal-git-desktop-settings";
/// The one file inside it.
pub const SYNC_FILE: &str = "settings.json";

/// The github.com sign-in, if there is one. Sync is a GitHub feature;
/// company servers are not involved.
pub fn github_token() -> Option<String> {
    let account = Account {
        kind: mergeline_core::review::ForgeKind::GitHub,
        host: "github.com".to_string(),
    };
    match token::find(&account) {
        Some(token::Secret::Token(token)) => Some(token),
        _ => None,
    }
}

fn base() -> String {
    std::env::var("MERGELINE_GITHUB_API")
        .unwrap_or_else(|_| "https://api.github.com".to_string())
        .trim_end_matches('/')
        .to_string()
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(30)))
        .http_status_as_error(false)
        .user_agent("mergeline")
        .build()
        .into()
}

/// One request, answered as its JSON body and status. Errors name what was
/// being done, never the address or the token.
fn ask(method: &str, url: &str, token: &str, body: Option<&Value>) -> Result<(u16, Value), String> {
    let agent = agent();
    let auth: &[(&str, &str)] = &[
        ("Authorization", &format!("Bearer {token}")),
        ("Accept", "application/vnd.github+json"),
    ];
    // ureq types body-bearing and bodyless builders apart, so the methods
    // cannot share one builder — but they share everything after it.
    let outcome = match (method, body) {
        ("GET", None) => agent
            .get(url)
            .header(auth[0].0, auth[0].1)
            .header(auth[1].0, auth[1].1)
            .call(),
        ("POST", Some(body)) => agent
            .post(url)
            .header(auth[0].0, auth[0].1)
            .header(auth[1].0, auth[1].1)
            .send_json(body),
        ("PUT", Some(body)) => agent
            .put(url)
            .header(auth[0].0, auth[0].1)
            .header(auth[1].0, auth[1].1)
            .send_json(body),
        _ => unreachable!(),
    };
    let mut response = outcome.map_err(|err| format!("GitHub could not be reached: {err}."))?;
    let status = response.status().as_u16();
    let text = response
        .body_mut()
        .read_to_string()
        .map_err(|err| format!("GitHub's answer could not be read: {err}."))?;
    let json = serde_json::from_str(&text).unwrap_or(Value::Null);
    Ok((status, json))
}

/// The signed-in user's login name.
pub fn viewer(token: &str) -> Result<String, String> {
    let (status, body) = ask("GET", &format!("{}/user", base()), token, None)?;
    match status {
        200 => body
            .get("login")
            .and_then(Value::as_str)
            .map(str::to_string)
            .ok_or_else(|| "GitHub did not say who you are.".to_string()),
        401 => Err("GitHub refused the sign-in. Run gh auth login again.".to_string()),
        other => Err(format!("GitHub answered with status {other}.")),
    }
}

/// The sync repository exists afterward: created private when missing.
pub fn ensure_repo(token: &str, owner: &str) -> Result<(), String> {
    let url = format!("{}/repos/{owner}/{SYNC_REPO}", base());
    let (status, _) = ask("GET", &url, token, None)?;
    match status {
        200 => return Ok(()),
        404 => {}
        other => return Err(format!("GitHub answered with status {other}.")),
    }
    let created = serde_json::json!({
        "name": SYNC_REPO,
        "private": true,
        "description": "Settings for Universal Git Desktop, written by the app.",
    });
    let (status, _) = ask(
        "POST",
        &format!("{}/user/repos", base()),
        token,
        Some(&created),
    )?;
    match status {
        201 => Ok(()),
        422 => Ok(()), // exists already, in the race that matters little
        403 => Err(
            "The token cannot create repositories. gh auth refresh -h github.com -s repo"
                .to_string(),
        ),
        other => Err(format!(
            "The repository could not be created: status {other}."
        )),
    }
}

/// What is in the sync repository, as the file's text and its sha for
/// writing back. `None` when the file is not there yet.
pub fn pull(token: &str, owner: &str) -> Result<Option<(String, String)>, String> {
    let url = format!("{}/repos/{owner}/{SYNC_REPO}/contents/{SYNC_FILE}", base());
    let (status, body) = ask("GET", &url, token, None)?;
    match status {
        200 => {}
        404 => return Ok(None),
        other => return Err(format!("The sync file could not be read: status {other}.")),
    }
    let encoded = body
        .get("content")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .replace('\n', "");
    let sha = body
        .get("sha")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(encoded)
        .map_err(|_| "The sync file was not readable base64.".to_string())?;
    let text = String::from_utf8(bytes).map_err(|_| "The sync file is not text.".to_string())?;
    Ok(Some((text, sha)))
}

/// Writes the file, replacing what is there when `sha` names it.
pub fn push(token: &str, owner: &str, content: &str, sha: Option<&str>) -> Result<(), String> {
    let url = format!("{}/repos/{owner}/{SYNC_REPO}/contents/{SYNC_FILE}", base());
    let mut body = serde_json::json!({
        "message": "Sync settings",
        "content": base64::engine::general_purpose::STANDARD.encode(content),
    });
    if let Some(sha) = sha {
        body["sha"] = serde_json::json!(sha);
    }
    let (status, _) = ask("PUT", &url, token, Some(&body))?;
    match status {
        200 | 201 => Ok(()),
        409 | 422 => Err("The sync file changed elsewhere meanwhile; sync again.".to_string()),
        other => Err(format!(
            "The sync file could not be written: status {other}."
        )),
    }
}
