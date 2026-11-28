//! Streaming text generation using the Gemini Developer API.

use std::{
    env,
    io::{self, BufRead, BufReader, Write},
    process::{Child, Command, Stdio},
};

use async_stream::try_stream;
use serde_json::{Value, json};
use tokio::sync::mpsc;

use crate::{Frames, PipelineError, Processor};

pub const DEFAULT_MODEL: &str = "gemini-3.8-flash";

pub struct Gemini {
    model: String,
    api_key: String,
    system_instruction: Option<String>,
}

impl Gemini {
    pub fn from_env() -> Result<Self, PipelineError> {
        let api_key = env::var("GEMINI_API_KEY")
            .map_err(|_| io::Error::other("Set GEMINI_API_KEY before starting the app"))?;
        let model = env::var("GEMINI_MODEL").unwrap_or_else(|_| DEFAULT_MODEL.into());
        Self::new(model, api_key)
    }

    pub fn new(
        model: impl Into<String>,
        api_key: impl Into<String>,
    ) -> Result<Self, PipelineError> {
        let model = model.into();
        let api_key = api_key.into();
        if model.is_empty()
            || !model
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"-_.".contains(&byte))
        {
            return Err(io::Error::other("Use a Gemini model ID such as gemini-3.8-flash").into());
        }
        if api_key.is_empty()
            || !api_key
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"-_".contains(&byte))
        {
            return Err(io::Error::other("GEMINI_API_KEY is empty or malformed").into());
        }
        Ok(Self {
            model,
            api_key,
            system_instruction: None,
        })
    }

    pub fn with_system_instruction(mut self, instruction: impl Into<String>) -> Self {
        self.system_instruction = Some(instruction.into());
        self
    }
}

impl Processor<String> for Gemini {
    type Output = String;

    fn process(&mut self, prompt: String) -> Frames<String> {
        let endpoint = format!(
            "https://generativelanguage.googleapis.com/v1beta/models/{}:streamGenerateContent?alt=sse",
            self.model
        );
        let api_key = self.api_key.clone();
        let mut body = json!({ "contents": [{ "role": "user", "parts": [{ "text": prompt }] }] });
        if let Some(instruction) = &self.system_instruction {
            body["systemInstruction"] = json!({ "parts": [{ "text": instruction }] });
        }
        Box::pin(try_stream! {
            // curl expands the variable inside the child, keeping the key out of argv.
            let mut child = Curl(Command::new(if cfg!(windows) { "curl.exe" } else { "curl" })
                .args([
                    "--disable", "--silent", "--fail", "--no-buffer", "--proto", "=https",
                    "--connect-timeout", "10", "--max-time", "120",
                    "--variable", "%GEMINI_API_KEY",
                    "--expand-header", "x-goog-api-key: {{GEMINI_API_KEY}}",
                    "--header", "Content-Type: application/json", "--header", "Accept: text/event-stream",
                    "--data-binary", "@-", &endpoint,
                ])
                .env("GEMINI_API_KEY", api_key)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
                .map_err(|error| io::Error::other(format!("Could not start curl (8.3+ required): {error}")))?);
            let mut stdin = child.0.stdin.take().expect("piped curl stdin");
            let stdout = child.0.stdout.take().expect("piped curl stdout");
            let (send, mut receive) = mpsc::channel(8);
            let read = tokio::task::spawn_blocking(move || -> Result<(), PipelineError> {
                stdin.write_all(&serde_json::to_vec(&body)?)?;
                drop(stdin);
                read_events(BufReader::new(stdout), |event| send.blocking_send(event).is_ok())?;
                Ok(())
            });

            let mut finished = false;
            let mut received_text = false;
            while let Some(event) = receive.recv().await {
                let (parts, final_event) = parse_event(&event)?;
                finished |= final_event;
                for part in parts {
                    received_text = true;
                    yield part;
                }
            }
            let result = read.await?;
            let status = loop {
                if let Some(status) = child.0.try_wait()? {
                    break status;
                }
                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            };
            if !status.success() {
                Err(io::Error::other(format!(
                    "Gemini request failed (curl {status}); check the model, API key, network, and quota"
                )))?;
            }
            result?;
            if !finished || !received_text {
                Err(io::Error::other("Gemini stream ended without a completed text response"))?;
            }
        })
    }
}

struct Curl(Child);

impl Drop for Curl {
    fn drop(&mut self) {
        if !matches!(self.0.try_wait(), Ok(Some(_))) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}

fn read_events(input: impl BufRead, mut send: impl FnMut(String) -> bool) -> io::Result<()> {
    let mut data = String::new();
    for line in input.lines() {
        let line = line?;
        if let Some(value) = line.strip_prefix("data:") {
            if !data.is_empty() {
                data.push('\n');
            }
            data.push_str(value.strip_prefix(' ').unwrap_or(value));
        } else if line.is_empty() && !data.is_empty() && !send(std::mem::take(&mut data)) {
            break;
        }
    }
    Ok(())
}

fn parse_event(data: &str) -> Result<(Vec<String>, bool), PipelineError> {
    let event: Value = serde_json::from_str(data)?;
    if let Some(reason) = event
        .pointer("/promptFeedback/blockReason")
        .and_then(Value::as_str)
    {
        return Err(io::Error::other(format!("Gemini blocked the prompt ({reason})")).into());
    }
    if let Some(error) = event.pointer("/error/status").and_then(Value::as_str) {
        return Err(io::Error::other(format!("Gemini returned {error}")).into());
    }
    let candidate = &event["candidates"][0];
    let finished = match candidate["finishReason"].as_str() {
        None | Some("FINISH_REASON_UNSPECIFIED") => false,
        Some("STOP" | "MAX_TOKENS") => true,
        Some(reason) => return Err(io::Error::other(format!("Gemini stopped ({reason})")).into()),
    };
    let parts = candidate["content"]["parts"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|part| part["thought"].as_bool() != Some(true))
        .filter_map(|part| part["text"].as_str())
        .filter(|part| !part.is_empty())
        .map(str::to_owned)
        .collect();
    Ok((parts, finished))
}

#[cfg(test)]
mod tests {
    use super::parse_event;

    #[test]
    fn reads_crlf_comments_and_multiline_events() {
        let input = b": keepalive\r\ndata: first\r\ndata: second\r\n\r\ndata: incomplete";
        let mut events = Vec::new();
        super::read_events(&input[..], |event| {
            events.push(event);
            true
        })
        .unwrap();
        assert_eq!(events, ["first\nsecond"]);
    }

    #[test]
    fn forwards_text_parts_and_ignores_thoughts_and_metadata() {
        let (parts, finished) = parse_event(r#"{"candidates":[{"content":{"parts":[{"thought":true,"text":"internal"},{"text":"hello"},{"text":" world"}]}}]}"#).unwrap();
        assert_eq!(parts, ["hello", " world"]);
        assert!(!finished);
        assert!(
            parse_event(r#"{"candidates":[{"finishReason":"STOP"}]}"#)
                .unwrap()
                .1
        );
        assert!(parse_event(r#"{"usageMetadata":{}}"#).unwrap().0.is_empty());
    }

    #[test]
    fn reports_filtered_prompts_and_model_errors() {
        assert!(parse_event(r#"{"promptFeedback":{"blockReason":"SAFETY"}}"#).is_err());
        assert!(parse_event(r#"{"error":{"status":"RESOURCE_EXHAUSTED"}}"#).is_err());
    }
}
