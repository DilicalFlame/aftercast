// The one graph all sound of the page goes through, as `sound` of ac-render mixes the export:
// each track and the voice through its chain to its place and level, and together through the
// whole's. Made at the first sound that plays: a browser lets none be made before a touch.
import { chain, evened, level, stereo, teach } from "./nodes.js";
import { DUCK } from "./even.js";

let out = null, able = false, last = [], resting = 0;
const strips = new Map(), fed = new WeakMap(), ends = [];
export const loud = { now: -Infinity, short: -Infinity, whole: -Infinity, peak: -Infinity }; // as the players will measure it

function begin() {
  out = new AudioContext({ sampleRate: 48000 }); add("whole").level.to.connect(out.destination); add("voice");
  teach(out).then(() => {
    able = true; last = [];
    const m = new AudioWorkletNode(out, "loud", { channelCount: 2, channelCountMode: "explicit", numberOfOutputs: 0 }); strips.get("whole").level.to.connect(m);
    m.port.onmessage = e => Object.assign(loud, e.data); ends.push(() => m.port.postMessage("start"));
  }, e => console.warn("sound:", e));
}
function add(id) {
  const s = { id, from: stereo(out), chain: chain(out), level: level(out), ears: [0, 1].map(() => new AnalyserNode(out, { fftSize: 4096, smoothingTimeConstant: 0.75 })) }, cut = new ChannelSplitterNode(out, { numberOfOutputs: 2 });
  s.from.connect(s.chain.from); s.chain.to.connect(s.level.from); s.level.to.connect(cut); s.ears.forEach((e, i) => cut.connect(e, i));
  if (id !== "whole") s.level.to.connect(strips.get("whole").from);
  strips.set(id, s); return s;
}
const strip = id => strips.get(id) ?? add(id);
// Where the sounds of a track go that go down when the voice speaks.
function under(s) {
  if (!able) return s.from;
  if (!s.down) { s.down = evened(out, true); s.down.set(DUCK); strips.get("voice").from.connect(s.down.from, 0, 1); s.down.to.connect(s.chain.from); }
  return s.down.from;
}

// Everything set as the timeline has it. `solo`: only these are heard.
export function settle(seq, solo) {
  if (!out || !seq || (last[0] === seq && last[1] === solo)) return;
  last = [seq, solo]; const heard = id => !solo.length || solo.includes(id);
  const put = (id, steps, pan, gain) => { const s = strip(id); s.chain.set(steps, able); s.level.set(pan ?? 0, heard(id) || id === "whole" ? Math.max(0, gain ?? 1) : 0); };
  put("whole", seq.whole?.chain, 0, seq.whole?.gain); put("voice", seq.voice_chain, seq.voice_pan, seq.voice_off ? 0 : seq.voice);
  const tracks = seq.tracks.filter(t => t.kind === "audio"); for (const t of tracks) put(t.id, t.chain, t.pan, t.off ? 0 : t.gain);
  for (const [id, s] of strips) if (id !== "whole" && id !== "voice" && !tracks.some(t => t.id === id)) { s.level.to.disconnect(); strips.delete(id); }
}
// A player's sound as a node, once: a browser gives it only one time.
function source(el) { let n = fed.get(el); if (!n) fed.set(el, (n = out.createMediaElementSource(el))); return n; }
// Who plays now: with nobody left it rests after a while.
const players = new Set();
export function wake(who) { if (!out) begin(); players.add(who); clearTimeout(resting); resting = 0; if (out.state === "suspended") out.resume(); return out; }
export function rest(who) { players.delete(who); if (!players.size && !resting && out?.state === "running") resting = setTimeout(() => { resting = 0; out.suspend(); }, 3000); }
const voiced = new WeakSet();
export function voice(el) { if (voiced.has(el)) return; voiced.add(el); source(el).connect(strips.get("voice").from); }
// A sound of its own on a track: its player, and what it goes through.
export function play(el) {
  const src = source(el), steps = chain(out), end = level(out); let way = null; src.connect(steps.from); steps.to.connect(end.from);
  return {
    src, to: steps.from,
    set(c, track, gain) {
      steps.set(c.chain, able); end.set(c.pan ?? 0, gain);
      const s = strip(track), want = c.duck ? under(s) : s.from; if (want !== way) { if (way) end.to.disconnect(); end.to.connect(want); way = want; }
    },
    get held() { return steps.held; }, end() { src.disconnect(); end.to.disconnect(); },
  };
}

/* ---- what the page shows of it ---- */
const room = new Float32Array(4096), heights = new Float32Array(2048);
// The highest sample just heard, left and right, 1 is the most there is.
export const peaks = id => (strips.get(id)?.ears ?? []).map(e => { if (out.state !== "running") return 0; e.getFloatTimeDomainData(room); let m = 0; for (const v of room) if (Math.abs(v) > m) m = Math.abs(v); return m; });
export const spectrum = id => { const s = strips.get(id); if (!s || out.state !== "running") return null; s.ears[0].getFloatFrequencyData(heights); return heights; }; // dB for each 48000 / 4096 Hz
export const held = id => strips.get(id)?.chain.held ?? 0;
export const again = () => { for (const k in loud) loud[k] = -Infinity; for (const e of ends) e(); };
