import { createInterface } from 'node:readline';

const limit = 1024 * 1024;
const input = createInterface({ input: process.stdin, crlfDelay: Infinity });
const lines = input[Symbol.asyncIterator]();
const configLine = await lines.next();
if (configLine.done) process.exit(0);
const config = JSON.parse(configLine.value);
const endpoint = new URL('wss://generativelanguage.googleapis.com/ws/google.ai.generativelanguage.v1beta.GenerativeService.BidiGenerateContent');
endpoint.searchParams.set('key', process.env.GEMINI_API_KEY);
const socket = new WebSocket(endpoint);
socket.binaryType = 'arraybuffer';
let stopping = false;

function emit(event) {
  if (process.stdout.writableLength > limit) {
    stop('Live output queue exceeded its buffer limit');
    return;
  }
  process.stdout.write(JSON.stringify(event) + '\n');
}

function stop(message) {
  if (stopping) return;
  stopping = true;
  clearTimeout(setupTimeout);
  if (socket.readyState < WebSocket.CLOSING) socket.close();
  const last = message ? { type: 'error', message } : { type: 'closing' };
  process.stdout.write(JSON.stringify(last) + '\n', () => process.exit(message ? 1 : 0));
}

function send(message) {
  if (socket.bufferedAmount > limit) throw new Error('outbound queue full');
  socket.send(JSON.stringify(message));
}

function command(frame) {
  switch (frame.type) {
    case 'text':
      return { realtimeInput: { text: frame.text } };
    case 'audio': {
      const pcm = Buffer.alloc(frame.samples.length * 2);
      frame.samples.forEach((sample, i) => pcm.writeInt16LE(sample, i * 2));
      return { realtimeInput: { audio: { mimeType: 'audio/pcm;rate=16000', data: pcm.toString('base64') } } };
    }
    case 'end_audio':
      return { realtimeInput: { audioStreamEnd: true } };
    case 'tool_result':
      return { toolResponse: { functionResponses: [{
        id: frame.id, name: frame.name, response: frame.response, scheduling: 'WHEN_IDLE',
      }] } };
    default:
      throw new Error('unknown local command');
  }
}

async function forwardInput() {
  try {
    for await (const line of lines) {
      if (stopping) return;
      send(command(JSON.parse(line)));
    }
    stop();
  } catch {
    stop('Invalid Live input or outbound queue exceeded its buffer limit');
  }
}

function forwardContent(content) {
  if (!content) return;
  if (content.interrupted) emit({ type: 'interrupted' });
  if (content.inputTranscription?.text) emit({ type: 'input_transcript', text: content.inputTranscription.text });
  if (content.outputTranscription?.text) emit({ type: 'output_transcript', text: content.outputTranscription.text });
  if (!content.interrupted) {
    for (const { inlineData } of content.modelTurn?.parts ?? []) {
      if (!inlineData?.mimeType?.startsWith('audio/pcm')) continue;
      const rate = /(?:^|;)\s*rate=(\d+)/i.exec(inlineData.mimeType)?.[1];
      if (rate && rate !== '24000') throw new Error('invalid audio rate');
      const pcm = Buffer.from(inlineData.data, 'base64');
      if (pcm.length % 2) throw new Error('invalid PCM frame');
      const samples = Array.from({ length: pcm.length / 2 }, (_, i) => pcm.readInt16LE(i * 2));
      emit({ type: 'audio', samples });
    }
  }
  if (content.turnComplete) emit({ type: 'turn_complete' });
}

let ready = false;
const setupTimeout = setTimeout(() => stop('Gemini Live did not finish setup in 20 seconds'), 20_000);
socket.addEventListener('open', () => {
  const setup = {
    model: 'models/' + config.model,
    generationConfig: { responseModalities: ['AUDIO'] },
    inputAudioTranscription: {},
    outputAudioTranscription: {},
  };
  if (config.instruction) setup.systemInstruction = { parts: [{ text: config.instruction }] };
  if (config.tools.length) {
    setup.tools = [{ functionDeclarations: config.tools.map(tool => ({ ...tool, behavior: 'NON_BLOCKING' })) }];
  }
  send({ setup });
});
socket.addEventListener('message', ({ data }) => {
  if (stopping) return;
  try {
    const message = JSON.parse(typeof data === 'string' ? data : Buffer.from(data).toString());
    if (message.error) {
      stop('Gemini Live returned a provider error');
      return;
    }
    if (message.setupComplete && !ready) {
      ready = true;
      clearTimeout(setupTimeout);
      emit({ type: 'ready' });
      void forwardInput();
    }
    if (message.toolCallCancellation?.ids) emit({ type: 'cancel_tools', ids: message.toolCallCancellation.ids });
    for (const call of message.toolCall?.functionCalls ?? []) {
      emit({ type: 'tool_call', id: call.id, name: call.name, args: call.args ?? {} });
    }
    forwardContent(message.serverContent);
    if (message.goAway) stop();
  } catch {
    stop('Invalid message received from Gemini Live');
  }
});
socket.addEventListener('error', () => stop('Gemini Live WebSocket could not connect or disconnected'));
socket.addEventListener('close', ({ code }) => stop(code === 1000 && ready ? undefined : 'Gemini Live closed with code ' + code));
