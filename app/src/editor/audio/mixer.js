// The sounds of the timeline under the playhead, played beside the voice.
import { app, audio, toEdit } from "../core.svelte.js";
import { curve } from "../seq/curves.js";
import { wayIn } from "../seq/ways.js";
import { pitcher } from "../seq/pitch.js";
import { crossings, fileAt, fileRate, heardUrl, laid, lanes, scenesTrack, sourceAt, tlx } from "../seq/clips.svelte.js";
import { sync } from "../seq/sound.js";
import * as graph from "./graph.js";
import * as record from "./record.js";
import { voiceNow } from "./takes.svelte.js";
import { keepMoves, levelAt } from "./strips.js";
import { duckAt, valueAt } from "./lines.js";

const going = new Map(); // what each clip plays through now, for what shows it
// What is played of a clip: with its clicks and crackle taken out, the file made of it.
const amount = (c, name) => { const s = c.chain?.find(s => s.name === name && s.on !== false); return s ? s.values?.amount ?? 0.5 : 0; };
const mendedUrl = c => { const [a, b] = ["clicks", "crackle"].map(n => amount(c, n)); return a || b ? `media/mended?id=${encodeURIComponent(c.id)}&clicks=${a}&crackle=${b}` : heardUrl(c); };
export const heldOf = clip => going.get(clip)?.way.held ?? 0;
export function mixer() {
  const sounds = new Map(), me = {}; let before = 0; // what a clip plays: its player and its way to the track
  const player = url => { const a = new Audio(url); a.preload = "auto"; return { a, way: graph.play(a) }; };
  // Half tones up or down: what shifts it goes between the player and the rest, once it is asked for.
  function pitched(p, tones, out) {
    if (!tones && !p.shift) return;
    if (!p.asked) { p.asked = true; pitcher(out, node => { p.way.src.disconnect(); p.way.src.connect(node).connect(p.way.to); p.shift = node.parameters.get("ratio"); }); }
    if (p.shift) p.shift.value = 2 ** (tones / 12);
  }
  return {
    // `t`: the second of the recording; `el`: the player of the voice; `beside`: with the sounds.
    // ponytail: with a short open, toEdit is that short's, so music begun before it starts over.
    play(t, playing, el, beside = true) {
      const Q = app.Q, now = toEdit(t), on = new Set(); let out = null;
      if (playing) { out = graph.wake(me); graph.voice(el); if (now < before - 0.3) graph.again(); before = now; } else graph.rest(me);
      if (playing && tlx.moves && !record.taking()) record.begin(tlx.moves, t); else if (record.taking()) { record.step(t); if (!playing || !tlx.moves) keepMoves(record.end()); }
      graph.settle(Q?.seq, tlx.solo, (id, name) => levelAt(id, name, t), voiceNow(t)); if (out) graph.fill(Q?.seq.room ? "media/room?v=" + encodeURIComponent(app.P.name) : null, Q?.seq.room && (audio.waiting || audio.muted));
      const have = url => { let p = sounds.get(url); if (!p && playing) sounds.set(url, (p = player(url))); on.add(url); return p; };
      if (Q && beside) for (const track of Q.seq.tracks) {
        if (track.kind !== "audio" || track.off) continue;
        const over = crossings(track.id);
        for (const x of lanes(track.id)) {
          if (now < x.a || now >= x.b) continue;
          const p = have(mendedUrl(x.c) + "#" + x.c.id); if (!p) continue; // two of one sound at once are two players
          const a = p.a, k = now - x.a, len = x.b - x.a, ease = (f, min) => Math.max(min, Math.min(f ?? 0, len / 2)); going.set(x.c.id, p);
          // Where it crosses another, in that shape. ponytail: set on every frame, as its level is; on the audio's own clock (setValueCurveAtTime) if a step is ever heard.
          const into = over.find(o => o.c === x.c && o.c.cross !== "none"), out_ = over.find(o => o.c !== x.c && o.c.cross !== "none" && Math.abs(o.b - x.b) < 1e-6);
          const up = into ? curve(into.c.cross, Math.min(1, k / (into.b - into.a))) : k / ease(x.c.fade_in, 0.01), down = out_ ? curve(out_.c.cross, Math.min(1, (len - k) / (out_.b - out_.a))) : (len - k) / ease(x.c.fade_out, 0.02);
          let want = fileAt(x.c, sourceAt(x.c, now - x.a)); if (a.loop && a.duration) want %= a.duration;
          a.loop = !!x.c.loop; p.way.set(x.c, track.id, valueAt(x.c, "gain", k) * duckAt(x.c, now) * Math.max(0, Math.min(1, up) * Math.min(1, down)), valueAt(x.c, "pan", k), want);
          a.preservesPitch = !x.c.tape; if (out) pitched(p, x.c.pitch ?? 0, out);
          sync(a, want, playing, fileRate(x.c));
        }
      }
      // The sounds that go with the ways in (`sounded` in ac-render).
      const fx = Q && beside && Q.seq.tracks.find(x => x.id === "a2" && !x.off), row = fx ? laid(scenesTrack()) : [];
      row.forEach((x, i) => {
        const o = wayIn(row, i); if (!o?.w.sound || now < o.from || now >= o.from + 4) return;
        const s = o.w.sound, url = /^a\d+$/.test(s) ? `asset/file/${s.slice(1)}` : `media/file?key=${encodeURIComponent(s)}`, p = have(url + "#" + x.c.id + "~in"); if (!p) return;
        p.way.set({}, fx.id, 1, 0); if (playing && now - o.from > (p.a.duration || 9) - 0.05) { p.a.pause(); return; }
        sync(p.a, now - o.from, playing);
      });
      for (const [url, p] of sounds) if (!on.has(url) && !p.a.paused) p.a.pause();
    },
    close() { graph.rest(me); for (const p of sounds.values()) { p.a.pause(); p.way.end(); } sounds.clear(); going.clear(); },
  };
}
