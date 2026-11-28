# Turnweave

A code-first Rust framework for real-time AI applications. Run a persistent Gemini Live speech session, independent reasoning, and local tools as concurrent actors connected by bounded typed ports.

## Try it locally

You need stable Rust with Cargo and the Rust 2024 edition. On Windows with the default Rust toolchain, install the Microsoft C++ Build Tools if the linker is missing.

From the repository root, run the standalone sample in offline mode:

```powershell
cargo run --locked --manifest-path samples/gemini-cli/Cargo.toml -- --offline "Explain WebRTC"
```

Expected output:

```text
Received prompt: Explain WebRTC
```

## Stream a Gemini response

Install curl 8.3 or later, and set `GEMINI_API_KEY` in the environment of the terminal running the sample. Keep the key in your secret manager and out of source control. Set `GEMINI_MODEL` to select a different model.

```powershell
cargo run --locked --manifest-path samples/gemini-cli/Cargo.toml -- "Explain WebRTC in two sentences."
```

The sample trims the prompt, sends it to Gemini, and prints each text chunk as it arrives. See [the sample README](samples/gemini-cli/README.md) for its layout and options.

## Run a live voice session

Install Node.js 22+ for the Gemini Live WebSocket adapter and curl 8.3+ for the sample's independent reasoning tool. Set `GEMINI_API_KEY` in your terminal environment. The speech model defaults to `gemini-3.8-live`. Set `GEMINI_LIVE_MODEL` to override it.

```powershell
cargo run --locked --example live_voice -- --text "Use your reasoning tool to explain why leap years skip 1900." reply.pcm
```

To start from speech, supply a mono 16 kHz signed PCM16LE file:

```powershell
cargo run --locked --example live_voice -- --pcm input.pcm reply.pcm
```

The example writes mono 24 kHz PCM16LE speech to a new output file and prints the spoken transcript. It preserves existing output files. This example ends after one response. Use `Session`, `port`, and `GeminiLive::run` directly for a longer-running conversation or a device transport. See [the architecture and wiring](docs/architecture.md).

## Use the framework from your own Rust project

Add the framework as a dependency. This example assumes your application sits next to a checkout named `turnweave`. Adjust the path to match your layout.

```toml
[dependencies]
realtime-ai-runtime = { path = "../turnweave" }
tokio = { version = "1", features = ["macros", "rt-multi-thread"] }
```

```rust
use std::io::{self, Write};

use realtime_ai_runtime::{Pipeline, PipelineError, gemini::Gemini};

#[tokio::main]
async fn main() -> Result<(), PipelineError> {
    let gemini = Gemini::from_env()?.with_system_instruction("Answer in one sentence.");
    let mut pipeline = Pipeline::once("What is voice activity detection?".to_owned())
        .map(|prompt| prompt.trim().to_owned())
        .then(gemini);

    let mut stdout = io::stdout().lock();
    while let Some(chunk) = pipeline.next().await {
        write!(stdout, "{}", chunk?)?;
        stdout.flush()?;
    }
    writeln!(stdout)?;
    Ok(())
}
```

Implement `Processor<Input>` to add a stage that yields zero or more `Frames<Output>` per input. The [local example](examples/local.rs) splits text into words and uppercases them. Use `Pipeline::from_stream` when your input is already a stream.

Each input to the text adapter starts a separate Gemini request. The Live actor holds one stateful connection for bidirectional speech. See the [architecture](docs/architecture.md) for concurrency, backpressure, and cancellation.

## Development

```powershell
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
node --test tests/live_bridge.test.mjs
```

[MIT license](LICENSE)
