//! A one-shot Gemini Live application with an independent reasoning tool.

use std::{
    collections::HashSet,
    fs::File,
    io::{self, Read, Write},
    num::NonZeroUsize,
    time::Duration,
};

use realtime_ai_runtime::{
    Pipeline, PipelineError,
    gemini::Gemini,
    live::GeminiLive,
    session::{Session, port},
    speech::{SpeechEvent, SpeechInput},
    tools::{ToolDeclaration, ToolRequest, Tools},
};
use serde_json::{Value, json};

const MAX_AUDIO_BYTES: u64 = 60 * 16_000 * 2;

enum Input {
    Text(String),
    Audio(Vec<i16>),
}

fn open_input() -> Result<(Input, String), PipelineError> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [mode, input, output] = args.as_slice() else {
        return Err(io::Error::other(
            "Usage: live_voice --text PROMPT output.pcm | --pcm input.pcm output.pcm",
        )
        .into());
    };
    let input = match mode.as_str() {
        "--text" => Input::Text(input.clone()),
        "--pcm" => {
            let mut bytes = Vec::new();
            File::open(input)?
                .take(MAX_AUDIO_BYTES + 1)
                .read_to_end(&mut bytes)?;
            if bytes.is_empty() || bytes.len() % 2 != 0 || bytes.len() as u64 > MAX_AUDIO_BYTES {
                return Err(io::Error::other(
                    "Provide up to 60 seconds of mono 16 kHz signed PCM16LE",
                )
                .into());
            }
            Input::Audio(
                bytes
                    .chunks_exact(2)
                    .map(|pair| i16::from_le_bytes([pair[0], pair[1]]))
                    .collect(),
            )
        }
        _ => return Err(io::Error::other("Use --text or --pcm").into()),
    };
    Ok((input, output.clone()))
}

async fn reason(args: Value) -> Result<Value, PipelineError> {
    let question = args["question"]
        .as_str()
        .filter(|value| !value.trim().is_empty() && value.len() <= 4000)
        .ok_or_else(|| io::Error::other("Expected a question of 1–4000 bytes"))?;
    let provider = Gemini::from_env()?
        .with_system_instruction("Return a concise finding for the voice assistant.");
    let mut stream = Pipeline::once(question.to_owned()).then(provider);
    let mut answer = String::new();
    while let Some(chunk) = stream.next().await {
        answer.push_str(&chunk?);
        if answer.len() > 8000 {
            return Err(io::Error::other("Reasoning response exceeded its limit").into());
        }
    }
    Ok(json!({ "answer": answer }))
}

#[tokio::main]
async fn main() -> Result<(), PipelineError> {
    let (input, path) = open_input()?;
    let depth = NonZeroUsize::new(16).unwrap();
    let (speech, speech_rx) = port(depth);
    let (events, mut events_rx) = port(depth);
    let (requests, requests_rx) = port(depth);
    let (tool_results, mut tool_results_rx) = port(depth);
    let mut tools = Tools::default();
    tools.register(ToolDeclaration {
        name: "reason".into(),
        description: "Ask an independent model a question that requires deeper analysis or a calculation.".into(),
        parameters: json!({
            "type": "OBJECT",
            "properties": { "question": { "type": "STRING" } },
            "required": ["question"]
        }),
    }, reason)?;
    let live = GeminiLive::from_env()?
        .with_system_instruction("Speak concisely. Use the reason tool for multi-step analysis and calculations, and tell the user the result once it arrives.")
        .with_tools(tools.declarations());

    let mut output = File::options().write(true).create_new(true).open(path)?;
    let mut supervisor = Session::new();
    supervisor.spawn("gemini-live", live.run(speech_rx, events));
    supervisor.spawn(
        "reasoning-tools",
        tools.run(
            requests_rx,
            tool_results,
            NonZeroUsize::new(4).unwrap(),
            Duration::from_secs(40),
        ),
    );
    let ingress = speech.clone();
    supervisor.spawn("input", async move {
        match input {
            Input::Text(text) => ingress.send(SpeechInput::Text { text }).await?,
            Input::Audio(samples) => {
                for chunk in samples.chunks(320) {
                    ingress
                        .send(SpeechInput::Audio {
                            samples: chunk.to_vec(),
                        })
                        .await?;
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
                ingress.send(SpeechInput::EndAudio).await?;
            }
        }
        Ok(())
    });

    let mut pending = HashSet::new();
    let result: Result<(), PipelineError> = tokio::select! {
        result = supervisor.wait() => result,
        result = tokio::time::timeout(Duration::from_secs(120), async {
            loop {
                tokio::select! {
                    event = events_rx.recv() => match event {
                        Some(SpeechEvent::Audio { samples }) => {
                            let bytes: Vec<_> = samples.into_iter().flat_map(i16::to_le_bytes).collect();
                            output.write_all(&bytes)?;
                        }
                        Some(SpeechEvent::OutputTranscript { text }) => eprint!("{text}"),
                        Some(SpeechEvent::ToolCall { id, name, args }) => {
                            pending.insert(id.clone());
                            requests.send(ToolRequest::Call { id, name, args }).await?;
                        }
                        Some(SpeechEvent::CancelTools { ids }) => {
                            for id in &ids { pending.remove(id); }
                            requests.send(ToolRequest::Cancel { ids }).await?;
                        }
                        Some(SpeechEvent::TurnComplete) if pending.is_empty() => return Ok(()),
                        None | Some(SpeechEvent::Closing) => return Err(io::Error::other("Speech session closed before completing the turn").into()),
                        _ => {}
                    },
                    result = tool_results_rx.recv() => {
                        if let Some(frame @ SpeechInput::ToolResult { .. }) = result {
                            let SpeechInput::ToolResult { id, .. } = &frame else { unreachable!() };
                            if pending.remove(id) {
                                speech.send(frame).await?;
                            }
                        } else {
                            return Err(io::Error::other("Tool runner closed unexpectedly").into());
                        }
                    }
                }
            }
        }) => result?,
    };
    supervisor.shutdown().await;
    eprintln!();
    result
}
