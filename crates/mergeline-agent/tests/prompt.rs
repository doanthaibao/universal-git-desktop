//! Driving the client against the pretend agent: protocol, streaming and
//! prompt content all proven over a real child process.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use mergeline_agent::{AgentCommand, prompt_once};

fn fake_agent() -> AgentCommand {
    let script = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fake_agent.py");
    AgentCommand {
        program: PathBuf::from("python3"),
        args: vec![script.to_string_lossy().to_string()],
    }
}

#[test]
fn streams_the_whole_answer() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let chunks: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&chunks);
        let answer = prompt_once(
            &fake_agent(),
            &std::env::temp_dir(),
            "Say something. ECHO: hello-test",
            move |chunk| seen.lock().unwrap().push(chunk.to_string()),
        )
        .await
        .expect("the agent answers");
        assert_eq!(answer, "Fake answer part two part three hello-test turn1");
        assert_eq!(
            chunks.lock().unwrap().len(),
            5,
            "the answer, the echo and the turn number stream as separate chunks"
        );
    });
}

#[test]
fn a_missing_program_is_a_spawn_error() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let command = AgentCommand {
            program: PathBuf::from("definitely-not-a-real-program-xyz"),
            args: vec![],
        };
        let err = prompt_once(&command, &std::env::temp_dir(), "hi", |_| {})
            .await
            .expect_err("the program does not exist");
        assert!(
            matches!(err, mergeline_agent::AgentError::Spawn(_)),
            "spawn failure is reported as such, not as a protocol error: {err}"
        );
    });
}
