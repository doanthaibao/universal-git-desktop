//! Against the real adapter, when it is installed: ignored in CI, run by
//! hand with `cargo test -p mergeline-agent --test real_probe -- --ignored`.

use std::path::PathBuf;

use mergeline_agent::{AgentCommand, prompt_once};

#[test]
#[ignore]
fn real_claude_answers() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let command = AgentCommand {
            program: PathBuf::from("npx"),
            args: vec![
                "-y".to_string(),
                "@agentclientprotocol/claude-agent-acp".to_string(),
            ],
        };
        let answer = prompt_once(
            &command,
            &std::env::temp_dir(),
            "Reply with exactly: hello. ECHO: real",
            |chunk| eprintln!("chunk: {chunk}"),
        )
        .await
        .expect("the real agent answers");
        eprintln!("answer: {answer}");
        assert!(!answer.trim().is_empty());
    });
}

#[test]
#[ignore]
fn real_cursor_answers() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let command = AgentCommand {
            program: PathBuf::from("cursor-agent"),
            args: vec!["acp".to_string()],
        };
        let answer = prompt_once(
            &command,
            &std::env::temp_dir(),
            "Reply with exactly: hello.",
            |chunk| eprintln!("chunk: {chunk}"),
        )
        .await
        .expect("the real cursor agent answers");
        eprintln!("answer: {answer}");
        assert!(!answer.trim().is_empty());
    });
}

#[test]
#[ignore]
fn real_grok_answers() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let command = AgentCommand {
            program: PathBuf::from("grok"),
            args: vec!["agent".to_string(), "stdio".to_string()],
        };
        let answer = prompt_once(
            &command,
            &std::env::temp_dir(),
            "Reply with exactly: hello.",
            |chunk| eprintln!("chunk: {chunk}"),
        )
        .await
        .expect("the real grok agent answers");
        eprintln!("answer: {answer}");
        assert!(!answer.trim().is_empty());
    });
}
