# Realtime AI Runtime

A code-first Rust framework for composing typed streaming processors. Connect stages with `.then()`, transform frames with `.map()`, and consume results as they arrive. The Gemini adapter streams text from the Gemini Developer API.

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

## Use the framework from your own Rust project

Add the framework as a dependency. This example assumes your application sits next to a checkout named `realtime-ai-runtime`. Adjust the path to match your layout.

```toml
[dependencies]
realtime-ai-runtime = { path = "../realtime-ai-runtime" }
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

Each input string starts a separate Gemini text request. See the [architecture and roadmap](docs/architecture.md) for stage lifetimes, backpressure, and planned Gemini Live audio support.

## Development

```powershell
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
```

[MIT license](LICENSE)
