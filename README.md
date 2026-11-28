# Turnweave

```text
##### #   # ####  #   # #   # #####  ###  #   # #####
  #   #   # #   # ##  # #   # #     #   # #   # #
  #   #   # ####  # # # # # # ####  ##### #   # ####
  #   #   # #  #  #  ## ## ## #     #   #  # #  #
  #    ###  #   # #   # #   # ##### #   #   #   #####
```

**A Rust runtime for real-time voice, background reasoning, and tools.**

Keep a Gemini Live speech session open while separate reasoning and tool tasks run. Connect them in Rust with bounded, typed channels and supervise them as one session.

[Documentation](https://lazybeaver007.github.io/turnweave/) · [Architecture](docs/architecture.md) · [Gemini CLI sample](samples/gemini-cli/) · [Live voice example](examples/live_voice.rs)

## Start here

- [Watch a voice session delegate or handle an interruption](https://lazybeaver007.github.io/turnweave/#playground). The browser replay uses scripted events and needs no credentials.
- [Run the offline CLI](#quickstart) to verify your Rust setup.
- [Wire a live session](https://lazybeaver007.github.io/turnweave/#session-lifecycle) or [connect a background reasoning tool](https://lazybeaver007.github.io/turnweave/#tool-dispatch).

## Quickstart

With stable Rust installed, try the standalone CLI without an API key:

```sh
git clone https://github.com/LazyBeaver007/turnweave.git
cd turnweave
cargo run --locked --manifest-path samples/gemini-cli/Cargo.toml -- --offline "Explain WebRTC"
```

Expected output: `Received prompt: Explain WebRTC`.

## Stream with Gemini

Set `GEMINI_API_KEY` in your terminal environment. Gemini text streaming uses curl 8.3+. The live voice example also uses Node.js 22+.

```sh
# Stream a text response
cargo run --locked --manifest-path samples/gemini-cli/Cargo.toml -- "Explain WebRTC"

# Produce speech and let Gemini Live delegate to a separate reasoning model
cargo run --locked --example live_voice -- --text "Use your reasoning tool to explain leap years." reply.pcm
```

The voice example writes mono 24 kHz signed PCM16LE to a **new** file. The [voice guide](https://lazybeaver007.github.io/turnweave/#live-voice) covers audio input, playback format, and model overrides.

## Pick the API that fits

```text
input ----> [speech] ----> output
               | ^
          call | | result
        cancel | |
               v |
            [tools] <--> [reasoning]
```

| API | Use it for |
| --- | --- |
| `Pipeline<T>` and `Processor<I>` | Ordered, typed stages such as text transforms and streamed model output |
| `Session` and `port<T>` | Long-lived tasks, bounded channels, cancellation, and lifecycle events |
| `GeminiLive` and `Tools` | Bidirectional speech and independently scheduled tool calls |

The crate is currently named `realtime-ai-runtime`. See the [embedding guide](https://lazybeaver007.github.io/turnweave/#embed) for a dependency snippet and runnable Rust example.

## Development

```sh
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
node --test tests/live_bridge.test.mjs
```

The tests cover the runtime and a mocked Gemini Live connection. The included voice example uses PCM files. Device and telephony adapters, session reconnection, and distributed workers are outside the current implementation.

[MIT license](LICENSE)
