// The one graph all sound of the page goes through, as `sound` of ac-render mixes the export:
// each track and the voice through its chain to its place and level, and together through the
// whole's. Made at the first sound that plays: a browser lets none be made before a touch.
import { chain, level, stereo, taken, teach } from "./nodes.js";
import { rings } from "./places.js";

let takes = null; // the voice before its chain
let under = 1; // how much of it all is heard while you speak to it
export const dim = v => { under = v; };
let out = null, able = false, last = null, raw = false, resting = 0;
const strips = new Map(), fed = new WeakMap(), ends = [];
export const loud = { now: -Infinity, short: -Infinity, whole: -Infinity, peak: -Infinity }; // as the players will measure it

function begin() {
  out = new AudioContext({ sampleRate: 48000 }); add("whole").level.to.connect(out.destination); add("voice"); takes = taken(out); takes.to.connect(strips.get("voice").from);
  teach(out).then(() => {
    able = true; last = null;
    const m = new AudioWorkletNode(out, "loud", { channelCount: 2, channelCountMode: "explicit", numberOfOutputs: 0 }); strips.get("whole").level.to.connect(m);
    m.port.onmessage = e => Object.assign(loud, e.data); ends.push(() => m.port.postMessage("start"));
  }, e => console.warn("sound:", e));
}
function add(id) {
  const s = { id, from: stereo(out), chain: chain(out), level: level(out), ears: [0, 1].map(() => new AnalyserNode(out, { fftSize: 4096, smoothingTimeConstant: 0.75 })) }, cut = new ChannelSplitterNode(out, { numberOfOutputs: 2 });
  s.from.connect(s.chain.from); s.chain.to.connect(s.level.from); s.level.to.connect(cut); s.ears.forEach((e, i) => cut.connect(e, i));
  if (id !== "whole") s.level.to.connect((s.into = strips.get("whole")).from);
  strips.set(id, s); return s;
}
const strip = id => strips.get(id) ?? add(id);
// Everything set as the timeline has it. `solo`: only these are heard. `now`: a strip's `gain` or
// `pan` at this moment, where it moves. `voice`: the second of the recording, how much of each
// take there is, and whether it is heard as it was recorded.
export function settle(seq, solo, now, voice = {}) {
  if (!out || !seq) return;
  const fresh = last !== seq || raw !== !!voice.raw; last = seq; raw = !!voice.raw;
  // One alone is heard through its group, and a group with all that goes through it.
  const ways = new Map(seq.tracks.map(t => [t.id, routes(seq, t)])), heard = id => id === "whole" || !solo.length || solo.some(x => x === id || ways.get(id)?.includes(x) || ways.get(x)?.includes(id));
  const put = (id, steps, pan, gain, off) => { const s = strip(id); if (fresh) s.chain.set(steps, able); s.level.set(now(id, "pan") ?? pan ?? 0, off || !heard(id) ? 0 : Math.max(0, now(id, "gain") ?? gain ?? 1)); };
  put("whole", seq.whole?.chain, 0, seq.whole?.gain); if (under !== 1) strip("whole").level.set(0, (now("whole", "gain") ?? seq.whole?.gain ?? 1) * under); put("voice", raw ? [] : seq.voice_chain, seq.voice_pan, seq.voice, seq.voice_off);
  takes.set(voice.much); strips.get("voice").chain.when(voice.at ?? 0);
  const tracks = seq.tracks.filter(t => t.kind !== "video"); for (const t of tracks) put(t.id, t.chain, t.pan, t.gain, t.off);
  if (fresh) for (const t of tracks) { const s = strip(t.id), to = strip(ways.get(t.id)[0] ?? "whole"); if (s.into !== to) { s.level.to.disconnect(s.into.from); s.level.to.connect(to.from); s.into = to; } }
  if (fresh) for (const [id, s] of strips) if (id !== "whole" && id !== "voice" && !tracks.some(t => t.id === id)) { s.level.to.disconnect(); strips.delete(id); for (const o of strips.values()) if (o.into === s) { o.into = strips.get("whole"); o.level.to.connect(o.into.from); } }
}
// The groups a track goes through, the first first; one that leads back to itself leads nowhere.
function routes(seq, t) { const out = []; let at = t; while ((at = seq.tracks.find(b => b.kind === "bus" && b.id === at.to)) && !out.includes(at.id)) { if (at.id === t.id) return []; out.push(at.id); } return out; }
// The room's sound where the voice has none: made once, heard as `on` says.
let room = null;
export function fill(url, on) {
  if (url && room?.url !== url) {
    const gate = new GainNode(out, { gain: 0 }); room?.gate.disconnect(); room = { url, gate }; gate.connect(strips.get("voice").from);
    fetch(url).then(r => (r.ok ? r.arrayBuffer() : Promise.reject(r.status))).then(b => out.decodeAudioData(b)).then(buffer => { const s = new AudioBufferSourceNode(out, { buffer, loop: true }); s.connect(gate); s.start(); }, e => console.warn("room:", e));
  }
  room?.gate.gain.setTargetAtTime(on ? 1 : 0, out.currentTime, 0.008);
}
// A player's sound as a node, once: a browser gives it only one time.
function source(el) { let n = fed.get(el); if (!n) fed.set(el, (n = out.createMediaElementSource(el))); return n; }
// Who plays now: with nobody left it rests after a while.
const players = new Set();
export function wake(who) { if (!out) begin(); players.add(who); clearTimeout(resting); resting = 0; if (out.state === "suspended") out.resume(); return out; }
export function rest(who) { players.delete(who); if (!players.size && !resting && out?.state === "running") resting = setTimeout(() => { resting = 0; out.suspend(); }, 3000); }
const voiced = new WeakSet();
export function voice(el) { if (voiced.has(el)) return; voiced.add(el); source(el).connect(takes.from); }
// A sound of its own on a track: its player, and what it goes through.
export function play(el) {
  const src = source(el), fade = stereo(out), steps = chain(out), end = level(out); let way = null; src.connect(fade).connect(steps.from); steps.to.connect(end.from);
  return {
    src, to: fade,
    // `into`: how far it has faded in or out, before its chain: an echo goes on after that.
    set(c, track, gain, pan, at = 0, into = 1) {
      steps.set(c.chain, able); steps.when(at); end.set(pan, rings(c.chain) ? gain : gain * into); fade.gain.setTargetAtTime(rings(c.chain) ? into : 1, out.currentTime, 0.008);
      const s = strip(track); if (s !== way) { if (way) end.to.disconnect(); end.to.connect(s.from); way = s; }
    },
    get held() { return steps.held; }, end() { src.disconnect(); end.to.disconnect(); },
  };
}

/* ---- what the page shows of it ---- */
const heardNow = new Float32Array(4096), heights = new Float32Array(2048);
// The highest sample just heard, left and right, 1 is the most there is.
export const peaks = id => (strips.get(id)?.ears ?? []).map(e => { if (out.state !== "running") return 0; e.getFloatTimeDomainData(heardNow); let m = 0; for (const v of heardNow) if (Math.abs(v) > m) m = Math.abs(v); return m; });
export const spectrum = id => { const s = strips.get(id); if (!s || out.state !== "running") return null; s.ears[0].getFloatFrequencyData(heights); return heights; }; // dB for each 48000 / 4096 Hz
export const held = id => strips.get(id)?.chain.held ?? 0;
export const again = () => { for (const k in loud) loud[k] = -Infinity; for (const e of ends) e(); };
