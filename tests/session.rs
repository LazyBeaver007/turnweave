use std::{future::pending, io, num::NonZeroUsize, time::Duration};

use realtime_ai_runtime::{
    session::{Lifecycle, Session, port},
    speech::{SpeechEvent, SpeechInput},
    tools::{ToolDeclaration, ToolRequest, Tools},
};
use serde_json::json;
use tokio::sync::oneshot;

const LIMIT: Duration = Duration::from_secs(3);

#[tokio::test]
async fn speech_progresses_while_reasoning_and_cancellation_suppresses_late_results() {
    let depth = NonZeroUsize::new(8).unwrap();
    let (to_speech, mut speech_input) = port::<SpeechInput>(depth);
    let (from_speech, mut speech_events) = port(depth);
    let (requests, tool_input) = port(depth);
    let (speech_tool_results, mut tool_results) = port(depth);
    let (started_tx, started_rx) = oneshot::channel();
    let started_tx = std::sync::Mutex::new(Some(started_tx));
    let mut registry = Tools::default();
    registry
        .register(
            ToolDeclaration {
                name: "reason".into(),
                description: "Synthetic reasoning".into(),
                parameters: json!({}),
            },
            move |args| {
                let started = started_tx.lock().unwrap().take();
                async move {
                    if args["hold"] == true {
                        let _ = started.unwrap().send(());
                        pending::<()>().await;
                    }
                    Ok(json!("answer"))
                }
            },
        )
        .unwrap();

    let mut session = Session::new();
    session.spawn(
        "tools",
        registry.run(tool_input, speech_tool_results, depth, LIMIT),
    );
    session.spawn("speech", async move {
        while let Some(frame) = speech_input.recv().await {
            if let SpeechInput::Text { text } = frame {
                from_speech
                    .send(SpeechEvent::OutputTranscript { text })
                    .await?;
            }
        }
        Ok(())
    });
    tokio::time::timeout(LIMIT, async {
        requests.send(ToolRequest::Call { id: "old".into(), name: "reason".into(), args: json!({"hold":true}) }).await.unwrap();
        started_rx.await.unwrap();
        to_speech.send(SpeechInput::Text { text: "second turn".into() }).await.unwrap();
        assert!(matches!(speech_events.recv().await, Some(SpeechEvent::OutputTranscript { text }) if text == "second turn"));
        requests.send(ToolRequest::Cancel { ids: vec!["old".into()] }).await.unwrap();
        requests.send(ToolRequest::Call { id: "new".into(), name: "reason".into(), args: json!({}) }).await.unwrap();
        assert!(matches!(tool_results.recv().await, Some(SpeechInput::ToolResult { id, response, .. }) if id == "new" && response["result"] == "answer"));
        drop(requests);
        drop(to_speech);
        session.wait().await.unwrap();
        assert!(tool_results.recv().await.is_none());
    }).await.unwrap();
}

#[tokio::test]
async fn failed_actor_cancels_peer_and_emits_trace() {
    let mut session = Session::new();
    let mut trace = session.subscribe();
    let (ready, started) = oneshot::channel();
    session.spawn("peer", async move {
        ready.send(()).unwrap();
        pending().await
    });
    session.spawn("failure", async move {
        started.await.unwrap();
        Err(io::Error::other("synthetic failure").into())
    });
    let error = tokio::time::timeout(LIMIT, session.wait())
        .await
        .unwrap()
        .unwrap_err();
    assert!(error.to_string().contains("failure: synthetic failure"));
    let mut events = Vec::new();
    while let Ok(event) = trace.try_recv() {
        events.push((event.actor, event.event));
    }
    assert!(events.contains(&("failure", Lifecycle::Failed)));
    assert!(events.contains(&("peer", Lifecycle::Cancelled)));
}
