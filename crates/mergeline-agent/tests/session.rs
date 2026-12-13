//! Conversations over one connection: turns in order, tool calls reported,
//! permission mediation driven end to end.

use std::path::PathBuf;

use mergeline_agent::{AgentCommand, AgentEvent, ChatSession};

fn fake_agent() -> AgentCommand {
    let script = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fake_agent.py");
    AgentCommand {
        program: PathBuf::from("python3"),
        args: vec![script.to_string_lossy().to_string()],
    }
}

fn collect(
    events: &mut Vec<AgentEvent>,
    rx: &mut tokio::sync::mpsc::UnboundedReceiver<AgentEvent>,
) {
    while let Ok(event) = rx.try_recv() {
        events.push(event);
    }
}

fn wait_for(
    rx: &mut tokio::sync::mpsc::UnboundedReceiver<AgentEvent>,
    events: &mut Vec<AgentEvent>,
    what: impl Fn(&AgentEvent) -> bool,
) {
    for _ in 0..200 {
        collect(events, rx);
        if events.iter().any(&what) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
    panic!("never saw the event; so far: {events:?}");
}

#[test]
fn two_turns_stream_in_order() {
    let (session, mut rx) = ChatSession::start(&fake_agent(), &std::env::temp_dir());
    session.prompt("first".to_string());
    session.prompt("second".to_string());
    let mut events = Vec::new();
    wait_for(
        &mut rx,
        &mut events,
        |event| matches!(event, AgentEvent::Chunk(text) if text.contains("turn2")),
    );
    let turns: Vec<&AgentEvent> = events
        .iter()
        .filter(|event| matches!(event, AgentEvent::TurnEnded))
        .collect();
    assert_eq!(turns.len(), 2, "both turns ended: {events:?}");
    let text: String = events
        .iter()
        .filter_map(|event| match event {
            AgentEvent::Chunk(text) => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert!(
        text.contains("turn1"),
        "the first answer is numbered: {text}"
    );
    assert!(
        text.contains("turn2"),
        "the second answer is numbered: {text}"
    );
}

#[test]
fn permission_mediation_round_trips() {
    let (session, mut rx) = ChatSession::start(&fake_agent(), &std::env::temp_dir());
    session.prompt("please PERMISSION_TEST now".to_string());
    let mut events = Vec::new();
    wait_for(&mut rx, &mut events, |event| {
        matches!(event, AgentEvent::Permission { .. })
    });
    let (id, options) = events
        .iter()
        .find_map(|event| match event {
            AgentEvent::Permission { id, options, .. } => Some((*id, options.clone())),
            _ => None,
        })
        .expect("the request arrived");
    assert_eq!(options, vec!["Allow once", "Refuse"]);
    let tool = events.iter().any(
        |event| matches!(event, AgentEvent::Tool { title, .. } if title.contains("make-believe")),
    );
    assert!(tool, "the tool call was reported: {events:?}");

    session.answer_permission(id, Some(0));
    wait_for(
        &mut rx,
        &mut events,
        |event| matches!(event, AgentEvent::Chunk(text) if text.contains("permission was selected")),
    );
    wait_for(&mut rx, &mut events, |event| {
        matches!(event, AgentEvent::TurnEnded)
    });
}

#[test]
fn refusing_is_an_answer_too() {
    let (session, mut rx) = ChatSession::start(&fake_agent(), &std::env::temp_dir());
    session.prompt("PERMISSION_TEST".to_string());
    let mut events = Vec::new();
    wait_for(&mut rx, &mut events, |event| {
        matches!(event, AgentEvent::Permission { .. })
    });
    let id = events
        .iter()
        .find_map(|event| match event {
            AgentEvent::Permission { id, .. } => Some(*id),
            _ => None,
        })
        .unwrap();
    session.answer_permission(id, None);
    wait_for(
        &mut rx,
        &mut events,
        |event| matches!(event, AgentEvent::Chunk(text) if text.contains("permission was cancelled")),
    );
}
