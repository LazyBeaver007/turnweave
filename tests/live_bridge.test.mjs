import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { createInterface } from 'node:readline';
import { test } from 'node:test';

test('maps audio, interruption and tool messages over the Live bridge', { timeout: 6000 }, async (t) => {
  const bridge = new URL('../src/live_bridge.mjs', import.meta.url);
  const bootstrap = `
    import assert from 'node:assert/strict';
    class FakeSocket extends EventTarget {
      static CLOSING = 2;
      readyState = 1;
      bufferedAmount = 0;
      constructor(url) {
        super();
        assert.equal(url.hostname, 'generativelanguage.googleapis.com');
        assert.equal(url.searchParams.get('key'), 'synthetic-key');
        setImmediate(() => this.dispatchEvent(new Event('open')));
      }
      close() {
        this.readyState = 3;
      }
      deliver(payload) {
        setImmediate(() => this.dispatchEvent(new MessageEvent('message', {data: JSON.stringify(payload)})));
      }
      send(json) {
        const frame = JSON.parse(json);
        if (frame.setup) {
          assert.equal(frame.setup.generationConfig.responseModalities[0], 'AUDIO');
          assert.equal(frame.setup.tools[0].functionDeclarations[0].behavior, 'NON_BLOCKING');
          this.deliver({setupComplete: {}});
        } else if (frame.realtimeInput?.audio) {
          assert.equal(frame.realtimeInput.audio.mimeType, 'audio/pcm;rate=16000');
          assert.deepEqual([...Buffer.from(frame.realtimeInput.audio.data, 'base64')], [1, 0, 254, 255]);
          this.deliver({serverContent: {modelTurn: {parts: [{inlineData: {mimeType:'audio/pcm;rate=24000', data:'AQD+/w=='}}]}}});
        } else if (frame.realtimeInput?.audioStreamEnd) {
          this.deliver({toolCall: {functionCalls: [{id:'call',name:'reason',args:{question:'why'}}]}});
        } else if (frame.toolResponse) {
          assert.equal(frame.toolResponse.functionResponses[0].id, 'call');
          assert.equal(frame.toolResponse.functionResponses[0].scheduling, 'WHEN_IDLE');
          this.deliver({toolCallCancellation: {ids:['old']}, serverContent: {interrupted:true, turnComplete:true}});
        } else {
          assert.fail('unexpected message');
        }
      }
    }
    globalThis.WebSocket = FakeSocket;
    await import(${JSON.stringify(bridge.href)});
  `;
  const child = spawn(process.execPath, ['--input-type=module', '--eval', bootstrap], {
    env: { ...process.env, GEMINI_API_KEY: 'synthetic-key' },
    stdio: ['pipe', 'pipe', 'inherit'],
  });
  t.after(() => child.kill());
  const closed = once(child, 'close');
  const lines = createInterface({ input: child.stdout })[Symbol.asyncIterator]();
  const send = (frame) => child.stdin.write(JSON.stringify(frame) + '\n');
  const next = async () => JSON.parse((await lines.next()).value);
  send({ model: 'test-model', tools: [{ name: 'reason' }] });
  assert.deepEqual(await next(), { type: 'ready' });
  send({ type: 'audio', samples: [1, -2] });
  assert.deepEqual(await next(), { type: 'audio', samples: [1, -2] });
  send({ type: 'end_audio' });
  assert.deepEqual(await next(), { type: 'tool_call', id: 'call', name: 'reason', args: { question: 'why' } });
  send({ type: 'tool_result', id: 'call', name: 'reason', response: { answer: 42 } });
  assert.deepEqual(await next(), { type: 'cancel_tools', ids: ['old'] });
  assert.deepEqual(await next(), { type: 'interrupted' });
  assert.deepEqual(await next(), { type: 'turn_complete' });
  child.stdin.end();
  assert.deepEqual(await next(), { type: 'closing' });
  assert.deepEqual(await closed, [0, null]);
});
