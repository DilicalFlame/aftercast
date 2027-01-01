// What a sound goes through in the page, as nodes of the browser's: two sides, tone, evenness,
// its place. The same steps in the same order as `chain.rs` of ac-render.
import { bands } from "./tone.js";
import { evener, numbers } from "./even.js";
import { meter } from "./loud.js";
import { matrix, placed } from "./sides.js";

// The parts that no node of the browser does the way ffmpeg does it, each on the sound's thread.
const CODE = `const evener = ${evener}, meter = ${meter};
registerProcessor("even", class extends AudioWorkletProcessor {
  constructor(o) { super(); this.keyed = o.processorOptions?.keyed; this.e = evener(sampleRate); this.on = false; this.least = 1; this.n = 0; this.port.onmessage = m => { this.e.set(m.data); this.makeup = 10 ** (m.data.makeup / 20); this.on = true; }; }
  process([from, by], [to]) {
    const key = this.keyed ? by : from, l = from[0], r = from[1] ?? l;
    for (let i = 0; i < to[0].length; i++) {
      const g = this.on ? this.e.gain(key[0]?.[i] ?? 0, (key[1] ?? key[0])?.[i] ?? 0) : 1;
      if (g < this.least) this.least = g; to[0][i] = (l?.[i] ?? 0) * g; if (to[1]) to[1][i] = (r?.[i] ?? 0) * g;
    }
    if (++this.n === 12) { this.port.postMessage(20 * Math.log10(this.least / (this.on ? this.makeup : 1))); this.n = 0; this.least = this.on ? this.makeup : 1; }
    return true;
  }
});
registerProcessor("loud", class extends AudioWorkletProcessor {
  constructor() { super(); this.m = meter(sampleRate); this.n = 0; this.port.onmessage = () => this.m.start(); }
  process([from]) {
    if (from[0]) { const l = from[0], r = from[1] ?? l; for (let i = 0; i < l.length; i++) this.m.push(l[i], r[i]); }
    if (from[0] && ++this.n === 37) { this.n = 0; this.port.postMessage(this.m.read()); }
    return true;
  }
});`;
// Teaches a context those parts.
export const teach = out => { const url = URL.createObjectURL(new Blob([CODE], { type: "text/javascript" })); return out.audioWorklet.addModule(url).finally(() => URL.revokeObjectURL(url)); };

// A join of two sides whatever comes: a sound of one side is in both, as loud as it was.
export const stereo = out => new GainNode(out, { channelCount: 2, channelCountMode: "explicit" });
const near = (p, v, out) => { if (Math.abs(p.value - v) > 1e-5) p.setTargetAtTime(v, out.currentTime, 0.008); };

// How much of each side goes to each.
export function sided(out) {
  const from = stereo(out), cut = new ChannelSplitterNode(out, { numberOfOutputs: 2 }), to = new ChannelMergerNode(out, { numberOfInputs: 2 }), g = [0, 1, 2, 3].map(i => { const n = new GainNode(out, { gain: i % 3 ? 0 : 1 }); cut.connect(n, i % 2).connect(to, 0, i >> 1); return n; });
  from.connect(cut); return { from, to, set: m => m.forEach((v, i) => near(g[i].gain, v, out)) };
}
// What one sound holds down by another, or by itself. `held`: how many dB it takes off now.
export function evened(out, keyed = false) {
  const n = new AudioWorkletNode(out, "even", { numberOfInputs: 2, outputChannelCount: [2], channelCount: 2, channelCountMode: "explicit", processorOptions: { keyed } }), me = { from: n, to: n, held: 0, set: v => n.port.postMessage(v) };
  n.port.onmessage = m => (me.held = m.data); return me;
}
function band(out) {
  const n = new BiquadFilterNode(out); return { from: n, to: n, set: b => { if (n.type !== b.type) n.type = b.type; near(n.frequency, b.hz, out); near(n.gain, b.db, out); near(n.Q, b.type === "highpass" ? -3.0103 : b.q, out); } }; // a cut's is in dB
}
const MAKE = { sides: sided, tone: band, even: evened };

// The steps of a chain that are on, between `from` and `to`. `able`: the parts above are learnt.
export function chain(out) {
  const from = stereo(out), to = stereo(out); let shape = "", parts = []; from.connect(to);
  return {
    from, to, get held() { return parts.find(p => "held" in p)?.held ?? 0; },
    set(steps = [], able = true) {
      const of = name => steps.find(s => s.name === name && s.on !== false), sides = of("sides"), even = able && of("even");
      const want = [...(sides ? [["sides", matrix(sides.values)]] : []), ...bands(of("tone")?.values).map(b => ["tone", b]), ...(even ? [["even", numbers(even.values)]] : [])];
      const now = want.map(w => w[0]).join();
      if (now !== shape) {
        shape = now; from.disconnect(); for (const p of parts) p.to.disconnect();
        parts = want.map(w => MAKE[w[0]](out)); let at = from; for (const p of parts) { at.connect(p.from); at = p.to; } at.connect(to);
      }
      want.forEach((w, i) => parts[i].set(w[1]));
    },
  };
}
// A place between the speakers, and how loud: the last two things for every sound.
export function level(out) {
  const side = sided(out), to = stereo(out); side.to.connect(to);
  return { from: side.from, to, set(pan, gain) { side.set(placed(pan)); near(to.gain, gain, out); } };
}
