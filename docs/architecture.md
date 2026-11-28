# Turnweave architecture

Turnweave is a code-first Rust framework for applications that combine a persistent speech session with independent reasoning and tools. The application owns the wiring, the input/output transport, and the lifecycle.

```mermaid
flowchart LR
    I["Application input"] -->|"16 kHz PCM, text"| S["Speech actor · Gemini Live"]
    S -->|"24 kHz PCM, transcripts, interruption"| O["Application output"]
    S -->|"tool call and cancellation IDs"| D["Bounded tool dispatcher"]
    D -->|"allowlisted call"| R["Independent reasoning or tool"]
    R --> D
    D -->|"correlated result"| S
```

## Runtime

- **Typed ports.** `session::port<T>` returns a bounded Tokio sender and receiver. Different media, commands, and events can use different types. Sending to a full port waits. Applications own overload policy at device and network boundaries.
- **Independent actors.** `Session` supervises long-lived Tokio tasks. Speech, input, tool dispatch, and application actors make progress independently. Closing a port signals end of input. An actor error fails the session and cancels its peers. Explicit shutdown aborts and joins remaining actors.
- **Tracing.** Subscribe before spawning actors to receive lifecycle events and elapsed times. The trace channel carries metadata only. A slow subscriber can miss events without slowing actors.
- **Linear transforms.** `Pipeline<T>` still composes pull-based `Processor<Input>` stages with `.then()` and `.map()`. It is useful inside a single actor for ordered text streams and model calls.

## Speech and reasoning

`GeminiLive` keeps one bidirectional WebSocket open per actor. Its input accepts mono PCM16 samples at 16 kHz, an end-of-audio marker, text and tool responses. Its output carries mono PCM16 samples at 24 kHz, transcripts, tool calls, turn completion, and interruptions. Applications should clear queued playback on `Interrupted`. Passing `EndAudio` marks an audio pause while preserving the live session.

The Live adapter uses a small Node.js 22+ WebSocket subprocess over bounded local pipes. The Gemini key comes from the process environment. The adapter sends it over TLS using Google's documented WebSocket authentication and keeps the URL out of logs. The independent text adapter uses curl 8.3+ and Gemini's streaming text endpoint. Keep both adapters server-side and inject the key through the environment. [Gemini Live WebSocket guide](https://aistudio.google.com/docs/live-api/get-started-websocket)

`Tools` advertises only application-registered functions. It bounds concurrent work, applies a deadline, and returns a correlated response with the provider's call ID. A provider cancellation aborts the matching task and suppresses its late result when cancellation arrives first. It cannot undo side effects already committed by a handler. Validate arguments and decide what side effects each handler may perform. The sample gives Gemini Live a non-blocking `reason` tool backed by a separate Gemini text request and schedules the result when speech is idle. [Gemini Live API reference](https://aistudio.google.com/api-reference/live)

## Current boundaries

The library manages an in-process session. The sample accepts a text prompt or a mono PCM16LE file and writes speech to a new PCM16LE file. It demonstrates the wiring without depending on any particular microphone, speaker, or telephony stack.

Device and call transports, session resumption and reconnection, persisted session history, and distributed workers are outside this milestone. Use additional application actors to attach other LLMs and tools.
