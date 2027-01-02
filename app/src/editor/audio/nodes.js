// What a sound goes through in the page, as nodes of the browser's: two sides, tone, evenness,
// its place. The same steps in the same order as `chain.rs` of ac-render.
import { bands } from "./tone.js";
import { evener, numbers } from "./even.js";
import { meter } from "./loud.js";
import { matrix, placed } from "./sides.js";
import { SHARP, bells, hums, softer } from "./takes.js";

// The parts that no node of the browser does the way ffmpeg does it, each on the sound's thread.
const CODE = `const evener = ${evener}, meter = ${meter};
registerProcessor("even", class extends AudioWorkletProcessor {
  constructor() { super(); this.e = evener(sampleRate); this.on = false; this.least = 1; this.n = 0; this.port.onmessage = m => { this.e.set(m.data); this.makeup = 10 ** (m.data.makeup / 20); this.on = true; }; }
  process([from], [to]) {
    const l = from[0], r = from[1] ?? l;
    for (let i = 0; i < to[0].length; i++) {
      const g = this.on ? this.e.gain(l?.[i] ?? 0, r?.[i] ?? 0) : 1;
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
// What is louder held down. `held`: how many dB it takes off now.
export function evened(out) {
  const n = new AudioWorkletNode(out, "even", { outputChannelCount: [2], channelCount: 2, channelCountMode: "explicit" }), me = { from: n, to: n, held: 0, set: v => n.port.postMessage(v) };
  n.port.onmessage = m => (me.held = m.data); return me;
}
function band(out) {
  const n = new BiquadFilterNode(out); return { from: n, to: n, set: b => { if (n.type !== b.type) n.type = b.type; near(n.frequency, b.hz, out); near(n.gain, b.db, out); near(n.Q, b.type === "highpass" ? -3.0103 : b.q, out); } }; // a cut's is in dB
}
// Several in a row, as many as there are bells.
function row(out, n) {
  const all = Array.from({ length: n }, () => band(out)); for (let i = 1; i < n; i++) all[i - 1].to.connect(all[i].from);
  return { from: all[0].from, to: all.at(-1).to, set: bs => bs.forEach((b, i) => all[i].set(b)) };
}
// What is above `SHARP` held down apart from the rest.
function softened(out) {
  const from = stereo(out), to = stereo(out), held = evened(out), two = (type, end) => { let at = from; for (let i = 0; i < 2; i++) { const b = new BiquadFilterNode(out, { type, frequency: SHARP, Q: -3.0103 }); at.connect(b); at = b; } at.connect(end); };
  two("lowpass", to); two("highpass", held.from); held.to.connect(to); return { from, to, set: held.set };
}
// Boxes, each only in its own seconds of the file.
function boxed(out, n) {
  const all = row(out, n); let of = [], was = ""; return { ...all, set: v => { of = v; was = ""; }, when(t) { const bs = of.flatMap(b => { const on = t >= b[0] && t < b[1]; return bells(b).map(x => (on ? x : { ...x, db: 0 })); }), now = of.map(b => t >= b[0] && t < b[1]).join(); if (now !== was) { was = now; all.set(bs); } } };
}
const MAKE = { parts: boxed, hum: row, sides: sided, tone: band, ess: softened, even: evened };

// The steps of a chain that are on, between `from` and `to`. `able`: the parts above are learnt.
export function chain(out) {
  const from = stereo(out), to = stereo(out); let shape = "", parts = []; from.connect(to);
  return {
    from, to, get held() { return parts.find(p => "held" in p)?.held ?? 0; },
    set(steps = [], able = true) {
      const of = name => steps.find(s => s.name === name && s.on !== false), sides = of("sides"), even = able && of("even");
      const hum = hums(of("hum")?.values), ess = able && of("ess"), boxes = (of("parts")?.values?.boxes ?? []).filter(b => b[4] < 0), many = boxes.flatMap(bells).length;
      const want = [...(many ? [["parts", boxes, many]] : []), ...(hum.length ? [["hum", hum, hum.length]] : []), ...(sides ? [["sides", matrix(sides.values)]] : []), ...bands(of("tone")?.values).map(b => ["tone", b]), ...(ess ? [["ess", softer(ess.values)]] : []), ...(even ? [["even", numbers(even.values)]] : [])];
      const now = want.map(w => w[0] + (w[2] ?? "")).join();
      if (now !== shape) {
        shape = now; from.disconnect(); for (const p of parts) p.to.disconnect();
        parts = want.map(w => MAKE[w[0]](out, w[2])); let at = from; for (const p of parts) { at.connect(p.from); at = p.to; } at.connect(to);
      }
      want.forEach((w, i) => parts[i].set(w[1]));
    },
    when(t) { for (const p of parts) p.when?.(t); }, // the second of the file that plays
  };
}
// A voice that comes as several takes side by side, two channels each, as much of each as is
// wanted; or as one sound like any other.
export function taken(out) {
  const from = new GainNode(out, { channelCountMode: "max", channelInterpretation: "discrete" }), to = stereo(out), plain = stereo(out), one = new GainNode(out), cut = new ChannelSplitterNode(out, { numberOfOutputs: 8 }), both = new ChannelMergerNode(out, { numberOfInputs: 2 });
  from.connect(plain).connect(one).connect(to); from.connect(cut); both.connect(to);
  const g = Array.from({ length: 8 }, (_, i) => { const n = new GainNode(out, { gain: 0 }); cut.connect(n, i).connect(both, 0, i % 2); return n; });
  return { from, to, set(much) { near(one.gain, much ? 0 : 1, out); g.forEach((n, i) => near(n.gain, much?.[i >> 1] ?? 0, out)); } };
}
// A place between the speakers, and how loud: the last two things for every sound.
export function level(out) {
  const side = sided(out), to = stereo(out); side.to.connect(to);
  return { from: side.from, to, set(pan, gain) { side.set(placed(pan)); near(to.gain, gain, out); } };
}
