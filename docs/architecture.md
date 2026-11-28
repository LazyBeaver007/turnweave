# Architecture

The public API has three parts. `Frames<T>` is a sendable stream of results, `Processor<Input>` transforms one input into a stream of typed outputs, and `Pipeline<T>` composes processors and exposes their output. A stage owns one processor instance throughout the pipeline, so it can keep state across inputs. Pipeline errors end the stream and drop upstream work.

Stages are pulled by the consumer. Each stage finishes the current input before pulling another, preserving order and applying backpressure. A processor can still emit partial results while its work is in progress. Dropping a pipeline drops its active streams.

The Gemini adapter uses `streamGenerateContent` over HTTPS via curl. The model and key come from the environment unless supplied explicitly. The key is passed to the curl subprocess as an environment variable and expanded into the request header there. The adapter reads server-sent events, yields visible text parts as chunks, and surfaces transport errors and blocked responses. Each input string is a separate Gemini request.

## Roadmap

1. Add a Gemini Live processor for bidirectional PCM audio, turn events and interruption.
2. Add microphone, speaker, and transport adapters that can be composed with a live processor.
3. Add tool-call and tool-result frames, plus a conversation context processor for multi-turn state.
4. Add explicit concurrency and fan-out primitives where independent stages need to make progress together.
