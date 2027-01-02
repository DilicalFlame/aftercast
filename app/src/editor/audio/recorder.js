// The microphone of the editor: its level, what it hears as samples, and how late that is.
import { late, middle, wav } from "./wav.js";

const CODE = `registerProcessor("take", class extends AudioWorkletProcessor { process([x]) { if (x[0]) this.port.postMessage({ at: currentTime, x: x[0].slice() }); return true; } });`;
const PLAIN = { echoCancellation: false, noiseSuppression: false, autoGainControl: false, channelCount: 1 }; // what you say as it is
const key = id => "mic-late:" + id;

export const microphones = async () => (await navigator.mediaDevices.enumerateDevices()).filter(d => d.kind === "audioinput" && d.deviceId !== "communications");
// Opens one: `id` empty for the one the computer uses.
export async function listen(id) {
  const stream = await navigator.mediaDevices.getUserMedia({ audio: { ...PLAIN, ...(id ? { deviceId: { exact: id } } : {}) } }), out = new AudioContext({ sampleRate: 48000 });
  const url = URL.createObjectURL(new Blob([CODE], { type: "text/javascript" })); await out.audioWorklet.addModule(url); URL.revokeObjectURL(url);
  const from = out.createMediaStreamSource(stream), ear = new AnalyserNode(out, { fftSize: 1024 }), take = new AudioWorkletNode(out, "take", { numberOfOutputs: 0 }), heard = new Float32Array(1024), own = stream.getAudioTracks()[0].getSettings(); from.connect(ear); from.connect(take);
  let kept = null; take.port.onmessage = m => { if (kept) { kept.from ??= m.data.at; kept.parts.push(m.data.x); } };
  const name = own.deviceId ?? id;
  return {
    name, get now() { return out.currentTime; },
    get level() { ear.getFloatTimeDomainData(heard); return heard.reduce((m, v) => Math.max(m, Math.abs(v)), 0); },
    // What a sound takes out and in again: as it was measured, or as the computer says.
    get late() { const v = localStorage.getItem(key(name)); return v ? +v : (out.outputLatency || 0) + (out.baseLatency || 0) + (own.latency ?? 0.01); },
    get measured() { return localStorage.getItem(key(name)) != null; },
    begin() { kept = { parts: [] }; }, get kept() { return kept; },
    end() { const k = kept; kept = null; return k; },
    // Five clicks out of the speakers, and when they come in: kept for this microphone.
    async measure() {
      await out.resume(); this.begin(); const at = out.currentTime + 0.4, times = [0, 1, 2, 3, 4].map(i => at + i * 0.5), buffer = new AudioBuffer({ length: 480, sampleRate: 48000 });
      buffer.copyToChannel(new Float32Array(480).map((_, i) => 0.9 * Math.sin((2 * Math.PI * 2500 * i) / 48000) * Math.exp(-i / 90)), 0);
      for (const t of times) { const s = new AudioBufferSourceNode(out, { buffer }); s.connect(out.destination); s.start(t); }
      await new Promise(r => setTimeout(r, 3600)); const k = this.end(), x = new Float32Array(k.parts.reduce((n, p) => n + p.length, 0)); let n = 0; for (const p of k.parts) { x.set(p, n); n += p.length; }
      const v = late(x, 48000, times.map(t => t - k.from)); if (v != null) localStorage.setItem(key(name), v.toFixed(4)); return v;
    },
    close() { stream.getTracks().forEach(t => t.stop()); out.close(); },
  };
}
// Where what was kept belongs. `seen`: [the microphone's clock, the second of the video] as it
// played; `start`: the second it began at. The file begins there.
export function placed(kept, seen, start, late) {
  const ahead = middle(seen.map(([c, v]) => v - c)), from = Math.max(0, start - ahead + late - kept.from), long = kept.parts.reduce((n, p) => n + p.length, 0) / 48000 - from;
  return long > 0.3 ? { blob: wav(kept.parts, 48000, from), at: start, long } : null;
}
