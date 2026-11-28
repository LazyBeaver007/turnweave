//! Gemini Live adapter running a WebSocket transport in a Node.js child process.

use std::{
    env,
    io::{self, BufRead, BufReader, Write},
    process::{Child, Command, Stdio},
    time::Duration,
};

use serde_json::{Value, json};
use tokio::sync::mpsc;

use crate::{
    PipelineError,
    session::{Receiver, Sender},
    speech::{SpeechEvent, SpeechInput},
    tools::ToolDeclaration,
};

pub const DEFAULT_LIVE_MODEL: &str = "gemini-3.8-live";

pub struct GeminiLive {
    key: String,
    model: String,
    instruction: Option<String>,
    tools: Vec<ToolDeclaration>,
}

impl GeminiLive {
    pub fn from_env() -> Result<Self, PipelineError> {
        let key = env::var("GEMINI_API_KEY")
            .map_err(|_| io::Error::other("Set GEMINI_API_KEY before starting the app"))?;
        let model = env::var("GEMINI_LIVE_MODEL").unwrap_or_else(|_| DEFAULT_LIVE_MODEL.into());
        Self::new(model, key)
    }

    pub fn new(model: impl Into<String>, key: impl Into<String>) -> Result<Self, PipelineError> {
        let model = model.into();
        let key = key.into();
        if model.is_empty()
            || !model
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"-_.".contains(&byte))
        {
            return Err(io::Error::other("Use a bare Gemini Live model ID").into());
        }
        if key.trim().is_empty() {
            return Err(io::Error::other("GEMINI_API_KEY is empty").into());
        }
        Ok(Self {
            key,
            model,
            instruction: None,
            tools: Vec::new(),
        })
    }

    pub fn with_system_instruction(mut self, instruction: impl Into<String>) -> Self {
        self.instruction = Some(instruction.into());
        self
    }

    pub fn with_tools(mut self, declarations: Vec<ToolDeclaration>) -> Self {
        self.tools = declarations;
        self
    }

    /// Serve one connected Gemini Live session until the input closes, the
    /// provider closes, or the owning supervisor cancels the actor.
    pub async fn run(
        self,
        mut input: Receiver<SpeechInput>,
        output: Sender<SpeechEvent>,
    ) -> Result<(), PipelineError> {
        let mut child = Transport(
            Command::new("node")
                .args([
                    "--input-type=module",
                    "--eval",
                    include_str!("live_bridge.mjs"),
                ])
                .env("GEMINI_API_KEY", self.key)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
                .map_err(|error| {
                    io::Error::other(format!("Could not start Node.js 22+: {error}"))
                })?,
        );

        let mut stdin = child.0.stdin.take().expect("piped stdin");
        let stdout = child.0.stdout.take().expect("piped stdout");
        let config =
            json!({ "model": self.model, "instruction": self.instruction, "tools": self.tools });
        let (commands, mut commands_rx) = mpsc::channel(8);
        let mut ingress = tokio::task::JoinSet::new();
        ingress.spawn(async move {
            while let Some(frame) = input.recv().await {
                if commands.send(frame).await.is_err() {
                    break;
                }
            }
        });
        let mut writer = tokio::task::spawn_blocking(move || -> io::Result<()> {
            writeln!(stdin, "{config}")?;
            while let Some(frame) = commands_rx.blocking_recv() {
                if let SpeechInput::Audio { samples } = &frame
                    && !(1..=4096).contains(&samples.len())
                {
                    return Err(io::Error::other("Send audio in chunks of 1–4096 samples"));
                }
                serde_json::to_writer(&mut stdin, &frame)?;
                stdin.write_all(b"\n")?;
            }
            Ok(())
        });

        let (send, mut receive) = mpsc::channel(8);
        let reader = tokio::task::spawn_blocking(move || -> io::Result<()> {
            for line in BufReader::new(stdout).lines() {
                if send.blocking_send(line?).is_err() {
                    break;
                }
            }
            Ok(())
        });

        let mut input_closed = false;
        loop {
            tokio::select! {
                result = &mut writer, if !input_closed => {
                    match result? {
                        Ok(()) => input_closed = true,
                        Err(error) if error.kind() == io::ErrorKind::BrokenPipe => input_closed = true,
                        Err(error) => return Err(error.into()),
                    }
                }
                item = receive.recv() => {
                    let Some(line) = item else { break };
                    let value: Value = serde_json::from_str(&line)?;
                    if value["type"] == "error" {
                        let message = value["message"].as_str().unwrap_or("Gemini Live connection failed");
                        return Err(io::Error::other(message.to_owned()).into());
                    }
                    if output.send(serde_json::from_value(value)?).await.is_err() {
                        return Ok(());
                    }
                }
            }
        }
        reader.await??;
        let status = loop {
            if let Some(status) = child.0.try_wait()? {
                break status;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        };
        if !status.success() {
            return Err(
                io::Error::other(format!("Gemini Live transport exited ({status})")).into(),
            );
        }
        Ok(())
    }
}

struct Transport(Child);

impl Drop for Transport {
    fn drop(&mut self) {
        if !matches!(self.0.try_wait(), Ok(Some(_))) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}
