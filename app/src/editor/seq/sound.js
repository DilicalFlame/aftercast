// The sound tracks, heard live beside the edit.
import { app, lineAt, toEdit, ui } from "../core.svelte.js";
import { curve } from "./curves.js";
import { wayIn } from "./ways.js";
import { pitcher } from "./pitch.js";
import { crossings, fileAt, fileRate, heardUrl, laid, lanes, scenesTrack, sourceAt } from "./clips.svelte.js";

/* ---- the sound tracks, heard live ---- */
// `t`: the second of it that is due, and how fast it plays.
export function sync(el, t, playing, speed = 1) {
  if (el.readyState < 1) return;
  speed *= ui.rate || 1; // the speed the video is watched at
  if (Math.abs(el.playbackRate - speed) > 0.001) el.playbackRate = Math.min(16, Math.max(0.0625, speed));
  if (playing) { if (el.paused) { el.currentTime = Math.max(0, t); el.play().catch(() => {}); } else if (Math.abs(el.currentTime - t) > 0.3 * Math.max(1, speed)) el.currentTime = Math.max(0, t); }
  else { if (!el.paused) el.pause(); if (Math.abs(el.currentTime - t) > 0.04 && !el.seeking) el.currentTime = Math.max(0, t); }
}
// The sounds under the playhead, played beside the voice. Through Web Audio, so a level above 1
// and a place between the speakers are heard as exported.
export function mixer() {
  const sounds = new Map(); // what a clip plays: its player, level and place
  let out;
  function player(url) {
    out ??= new AudioContext();
    const a = new Audio(url), pan = out.createStereoPanner(), gain = out.createGain();
    a.preload = "auto"; const a_ = out.createMediaElementSource(a); a_.connect(pan).connect(gain).connect(out.destination);
    return { a, pan: pan.pan, gain: gain.gain, from: a_, to: pan };
  }
  // Half tones up or down: what shifts it goes between the player and the rest, once it is asked for.
  function pitched(p, tones) {
    if (!tones && !p.shift) return;
    if (!p.asked) { p.asked = true; pitcher(out, node => { p.from.disconnect(); p.from.connect(node).connect(p.to); p.shift = node.parameters.get("ratio"); }); }
    if (p.shift) p.shift.value = 2 ** (tones / 12);
  }
  return {
    // `t`: the second of the recording; `live` false: none of them (the render has them in it).
    // ponytail: with a short open, toEdit is that short's, so music begun before it starts over.
    play(t, playing, live = true) {
      const Q = app.Q, now = toEdit(t), on = new Set();
      if (Q && live) for (const track of Q.seq.tracks) {
        if (track.kind !== "audio" || track.off) continue;
        const over = crossings(track.id);
        for (const x of lanes(track.id)) {
          if (now < x.a || now >= x.b) continue;
          const url = heardUrl(x.c) + "#" + x.c.id; // two of one sound at once are two players
          on.add(url);
          let p = sounds.get(url);
          if (!p) sounds.set(url, (p = player(url)));
          const a = p.a;
          if (playing && out.state === "suspended") out.resume();
          // Its level, its track's, against the voice's (a voice above 1 is heard as the rest lower).
          const line = app.P.chunks[lineAt(t) - 1], speaking = line && !line.cut && t < line.e + 0.5;
          const k = now - x.a, len = x.b - x.a, ease = (f, min) => Math.max(min, Math.min(f ?? 0, len / 2));
          // Where it crosses another, in that shape. ponytail: set on every frame, as its level is; on the audio's own clock (setValueCurveAtTime) if a step is ever heard.
          const into = over.find(o => o.c === x.c && o.c.cross !== "none"), out_ = over.find(o => o.c !== x.c && o.c.cross !== "none" && Math.abs(o.b - x.b) < 1e-6);
          const up = into ? curve(into.c.cross, Math.min(1, k / (into.b - into.a))) : k / ease(x.c.fade_in, 0.01), down = out_ ? curve(out_.c.cross, Math.min(1, (len - k) / (out_.b - out_.a))) : (len - k) / ease(x.c.fade_out, 0.02);
          const fade = Math.max(0, Math.min(1, up) * Math.min(1, down));
          a.loop = !!x.c.loop; p.pan.value = Math.max(-1, Math.min(1, x.c.pan ?? 0));
          p.gain.value = Math.max(0, ((x.c.gain ?? 1) * (track.gain ?? 1) * (x.c.duck && speaking ? 0.55 : 1) * fade) / Math.max(1, Q.seq.voice ?? 1));
          a.preservesPitch = !x.c.tape; pitched(p, x.c.pitch ?? 0);
          let want = fileAt(x.c, sourceAt(x.c, now - x.a)); if (a.loop && a.duration) want %= a.duration;
          sync(a, want, playing, fileRate(x.c));
        }
      }
      // The sounds that go with the ways in (`sounded` in ac-render).
      const fx = Q && live && Q.seq.tracks.find(x => x.id === "a2" && !x.off), row = fx ? laid(scenesTrack()) : [];
      row.forEach((x, i) => {
        const o = wayIn(row, i); if (!o?.w.sound || now < o.from || now >= o.from + 4) return;
        const s = o.w.sound, c = /^a\d+$/.test(s) ? { asset: +s.slice(1) } : { file: s }, url = (c.asset != null ? `asset/file/${c.asset}` : `media/file?key=${encodeURIComponent(s)}`) + "#" + x.c.id + "~in";
        on.add(url); let p = sounds.get(url); if (!p) sounds.set(url, (p = player(url)));
        if (playing && out.state === "suspended") out.resume();
        p.gain.value = (fx.gain ?? 1) / Math.max(1, Q.seq.voice ?? 1); if (playing && now - o.from > (p.a.duration || 9) - 0.05) { p.a.pause(); return; }
        sync(p.a, now - o.from, playing);
      });
      for (const [url, p] of sounds) if (!on.has(url) && !p.a.paused) p.a.pause();
    },
    close() { for (const p of sounds.values()) p.a.pause(); sounds.clear(); out?.close(); out = null; },
  };
}
