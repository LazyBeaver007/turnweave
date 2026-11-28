# Gemini CLI sample

This standalone Cargo project depends on the framework through a local path. Run the commands from this directory.

```powershell
cargo run --locked -- --offline "Explain WebRTC"
```

Offline mode runs the same input and output pipeline with a local transform and prints `Received prompt: Explain WebRTC`.

For Gemini text streaming, install curl 8.3 or newer and set `GEMINI_API_KEY` in your terminal environment. Then run:

```powershell
cargo run --locked -- "Explain WebRTC in two sentences."
```

Set `GEMINI_MODEL` to override the adapter's default model. Run `cargo run --locked -- --help` for the supported arguments. The [source](src/main.rs) shows how to select a processor and flush each streamed chunk to the terminal.
