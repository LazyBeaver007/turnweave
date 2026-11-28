//! Provider-neutral speech frames. Audio is mono signed PCM16.

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum SpeechInput {
    Audio {
        samples: Vec<i16>,
    },
    EndAudio,
    Text {
        text: String,
    },
    ToolResult {
        id: String,
        name: String,
        response: Value,
    },
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum SpeechEvent {
    Ready,
    Audio {
        samples: Vec<i16>,
    },
    InputTranscript {
        text: String,
    },
    OutputTranscript {
        text: String,
    },
    Interrupted,
    TurnComplete,
    ToolCall {
        id: String,
        name: String,
        args: Value,
    },
    CancelTools {
        ids: Vec<String>,
    },
    Closing,
}

/// Input samples for a speech adapter use 16 kHz. Output uses 24 kHz.
pub const INPUT_SAMPLE_RATE: u32 = 16_000;
pub const OUTPUT_SAMPLE_RATE: u32 = 24_000;
