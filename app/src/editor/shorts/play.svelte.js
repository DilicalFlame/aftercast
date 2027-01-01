// How a short plays: the recording, played through the short's stretches, as it will be exported.
import { app, ui, audio, clock, seekTo } from "../core.svelte.js";
import { mixer } from "../seq.svelte.js";
import { lim } from "../layers.js";
import { span } from "./short.svelte.js";

// A stopped video takes a moment to start, and that is heard at a cut. So a second video
// behind the first is already running, muted, up to the next stretch: at the cut they
// change places.
const LEAD = 0.5; // seconds it runs before the cut

export class Play {
  vids = $state([]); front = $state(0); // the two videos, and which one shows
  vid = $derived(this.vids[this.front]);
  free = $state(false); // anywhere in the recording, not in the short
  playing = $state(false); pos = $state(0); source = $state(0); // the second of the short, and of the recording
  at = 0; cur = $state(0); // the stretch that plays, and the same for what draws from it
  round = $state(false); // at its end the video plays again
  sv = $state(); scrub = $state(false); // the small copy of the picture, and whether it shows
  // The sound is what Audio plays, sent to each stretch as Audio sends its player, with the
  // timeline's sounds beside it: the made picture's own sound is re-timed round the cuts and
  // hiccups there, and the two pictures changing places arrive only about on time.
  snd = $state();
  // The picture by when it was made: the full size one replaces the small one when it is done.
  src = $derived(ui.pic === "ok" ? "media/video?v=" + encodeURIComponent(app.P.name) + "-" + (app.P.videos ?? "") : ui.pic === "none" ? "media/audio" : undefined);
  prog = $derived.by(() => { const c = this.stretch; return c ? lim((this.source - c.start) / (c.end - c.start), 0, 1) : 0; }); // how far through the stretch
  len = $derived(this.stretch ? span(this.stretch) : 0);
  paint = () => {}; // the upright frame, drawn with each look

  #short; #sounds = mixer();
  #stopAt = null; // [stretch, time]: where the hearing of a join ends
  #loopAt = null; // [from, to, raw]: a part of the recording marked in a join, played round; raw: all of it is cut, so it is heard as it is
  #rolling = null; #lag = 0; // the start the second video runs up to; how far behind it tends to arrive
  // While it plays the sound leads and is never pulled back (words would be heard twice): a
  // picture that is behind after a jump runs faster until it is level.
  #pace = 1;
  constructor(short) { this.#short = short; }

  get #cuts() { return this.#short.cuts; }
  get stretch() { return (!this.free && this.#short.sel?.cuts[this.cur]) || null; }

  /* ---- where it is sent ---- */
  seekItem(x) { // a second of the video: where that is in the recording
    const cs = this.#cuts; if (!cs.length) return;
    let left = Math.max(0, x);
    for (let i = 0; i < cs.length; i++) {
      if (left < span(cs[i]) - 0.001 || i === cs.length - 1) return this.#enter(i, cs[i].start + Math.min(left, span(cs[i])) * cs[i].speed);
      left -= span(cs[i]);
    }
  }
  seekSource(t) { this.free = true; this.vid.currentTime = t; } // anywhere in the recording, to look for a start or an end
  #enter(i, t) { this.at = i; this.free = false; this.vid.currentTime = t; }
  toStretch(i) { this.seekItem(this.#short.before(i)); }
  toLine(t) { // a word of it: from there, or from the start of its stretch
    const i = Math.max(0, this.#cuts.findIndex(k => t.e > k.start && t.s < k.end));
    this.#enter(i, Math.max(t.s, this.#cuts[i].start));
  }
  step(d) { this.seekItem(Math.max(0, Math.min(this.#short.sel.length, this.pos + d))); }
  move(d) { this.vid.currentTime = Math.max(0, Math.min(app.V.duration, this.vid.currentTime + d)); }
  byFrame(n) { this.vid.pause(); this.move(n / 30); }
  toggle = () => {
    this.#stopAt = null;
    if (!this.vid.paused) return this.vid.pause();
    if (this.#loopAt) { this.#loopFrom(); return this.vid.play(); }
    if (this.free && this.#cuts.length) this.seekItem(this.pos);
    this.vid.play();
  };
  play() { this.vid.play().catch(() => {}); }
  hold() { const was = !this.vid.paused; this.vid.pause(); this.#stopAt = this.#loopAt = null; return was; } // while it is dragged through. Whether it played
  restart() { // another video: from its start
    this.at = 0; this.free = false; this.pos = 0; this.#loopAt = null;
    if (this.vid) { this.vid.pause(); if (this.#cuts.length) this.vid.currentTime = this.#cuts[0].start; }
  }
  loaded() {
    const cs = this.#cuts;
    if (ui.carry) { ui.carry = false; this.seekSource(audio.currentTime); this.play(); }
    else { // where Edit was, when that is in this video; else the video's start
      const t = audio.currentTime, i = cs.findIndex(c => t >= c.start && t < c.end);
      if (i >= 0) this.#enter(i, t); else this.vid.currentTime = cs.length ? cs[Math.min(this.at, cs.length - 1)].start : t;
    }
  }
  close() { // on leaving, Edit is where this was looking
    this.snd?.pause(); this.#sounds.close();
    if (this.source > 0 && app.P) seekTo(this.source);
    if (this.playing && ui.view !== "home") audio.play().catch(() => {});
  }

  /* ---- a join, heard ---- */
  hearJoin(i) {
    this.#loopAt = null;
    const cs = this.#cuts; if (!cs[i + 1]) return;
    this.#enter(i, Math.max(cs[i].start, cs[i].end - 1.2)); this.#stopAt = [i + 1, cs[i + 1].start + 1.2]; this.play();
  }
  joinSeek(t) { // a click in the join: from there, as the video plays it, or what was cut as it is
    this.#loopAt = this.#stopAt = null;
    const i = this.#cuts.findIndex(c => t >= c.start && t < c.end);
    if (i >= 0) this.#enter(i, t); else this.seekSource(t);
    this.play();
  }
  joinLoop(part) { // a part marked there: heard as the video plays it, what is cut left out; all of it cut: heard as it is
    this.#loopAt = part && [...part, !this.#cuts.some(c => c.end > part[0] + 0.005 && c.start < part[1] - 0.005)]; this.#stopAt = null;
    if (part) { this.#loopFrom(); this.play(); }
  }
  #loopFrom() { // to the start of the marked part, or to the first of it that is kept
    const [a, b, raw] = this.#loopAt, cs = this.#cuts, i = cs.findIndex(c => c.end > a + 0.005 && c.start < b - 0.005);
    if (raw || i < 0) this.seekSource(a); else this.#enter(i, Math.max(a, cs[i].start));
  }

  /* ---- the times Claude names: in the video when it is part of it, else in the recording ---- */
  #secondOf(t) { const i = this.#cuts.findIndex(c => t >= c.start && t < c.end); return i < 0 ? null : this.#short.before(i) + (t - this.#cuts[i].start) / this.#cuts[i].speed; }
  get clocks() { // past its end, or not in it, the recording's, as the player shows them
    const me = this;
    return {
      get end() { return app.V.duration; }, show: t => clock(me.#secondOf(t) ?? t, 0),
      go(t) { const at = me.#secondOf(t); if (at !== null) me.seekItem(at); else me.seekSource(Math.min(t, app.V.duration)); },
      source(at) { let left = at; for (const c of me.#cuts) { if (left < span(c)) return c.start + left * c.speed; left -= span(c); } return at; },
    };
  }

  /* ---- each look: the sound beside the picture, and from one stretch to the next ---- */
  #hear() {
    const { snd, vid, free } = this; if (!snd || !vid) return;
    const t = vid.currentTime, c = this.#cuts[this.at];
    snd.muted = !free && (c?.speed > 4 || app.P.muted.some(r => t >= r[0] && t < r[1])); // as exported
    snd.volume = Math.min(1, app.Q?.seq.voice ?? 1);
    const speed = free ? 1 : Math.min(16, c?.speed ?? 1);
    if (snd.playbackRate !== speed) snd.playbackRate = speed;
    this.#pace = 1;
    if (vid.paused) {
      if (!snd.paused) snd.pause();
      if (!snd.seeking && Math.abs(snd.currentTime - t) > 0.05) snd.currentTime = t;
    } else if (snd.paused) { snd.currentTime = t; snd.play().catch(() => {}); }
    else if (!vid.seeking && !snd.seeking) {
      const behind = snd.currentTime - t;
      if (Math.abs(behind) > 1.5) vid.currentTime = snd.currentTime;
      else if (Math.abs(behind) > 0.08) this.#pace = behind > 0 ? 1.5 : 0.7;
    }
    this.#sounds.play(snd.currentTime, !snd.paused, !free);
  }
  seeked() { // a seek by hand; the one at a cut has sent the sound there already
    const { snd, vid } = this;
    if (snd && Math.abs(snd.currentTime - vid.currentTime) > 0.15) snd.currentTime = vid.currentTime;
  }
  #waits() { return this.vids[this.front ^ 1]; }
  #jump(t) {
    const { vid, snd } = this;
    if (Math.abs(vid.currentTime - t) < 0.05) return; // one stretch follows on the other
    const next = this.#waits();
    if (next && this.#rolling === t && !next.paused && !next.seeking && Math.abs(next.currentTime - t) < 0.3) {
      this.#lag = lim(this.#lag + (t - next.currentTime) / 2, -0.2, 0.3);
      this.front ^= 1; vid.pause();
    } else vid.currentTime = t;
    if (snd) snd.currentTime = t;
    this.#rolling = null;
  }
  #ready() {
    const { vid, free } = this, cs = this.#cuts, c = cs[this.at], after = cs[this.at + 1] ?? (this.round ? cs[0] : null), next = this.#waits();
    if (!next) return;
    const rate = Math.min(16, after?.speed ?? 1), lead = c ? Math.min(LEAD, span(c)) : 0;
    const near = !free && !!after && !!c && !vid.paused && Math.abs(after.start - c.end) >= 0.05 && (c.end - vid.currentTime) / c.speed <= lead;
    if (!near || (this.#rolling != null && this.#rolling !== after.start)) { if (!next.paused) next.pause(); this.#rolling = null; }
    if (free || !after || this.#rolling != null || next.readyState < 1 || next.seeking) return;
    const park = Math.max(0, after.start - (lead - this.#lag) * rate);
    if (near) { if (Math.abs(next.currentTime - park) < 0.1) { next.muted = true; next.playbackRate = rate; next.play().catch(() => {}); this.#rolling = after.start; } }
    else if (Math.abs(next.currentTime - park) >= 0.05) next.currentTime = park;
  }
  frame() {
    this.#hear();
    const { vid, sv, snd } = this; if (!vid) return;
    if (this.cur !== this.at) this.cur = this.at;
    // While the picture is still finding a place, its small copy shows it: that one is there at once.
    const lag = !!sv && sv.readyState >= 1 && vid.seeking;
    if (lag && !sv.seeking && Math.abs(sv.currentTime - vid.currentTime) > 0.04) sv.currentTime = vid.currentTime;
    if (this.scrub !== lag) this.scrub = lag;
    this.paint(); this.#ready();
    const cs = this.#cuts, t = vid.currentTime, loop = this.#loopAt; this.source = t; this.playing = !vid.paused;
    if (this.free || !cs.length) {
      if (vid.playbackRate !== this.#pace) vid.playbackRate = this.#pace;
      if (loop && !vid.paused && !vid.seeking && t >= loop[1]) vid.currentTime = loop[0];
      return;
    }
    this.at = Math.min(this.at, cs.length - 1); let c = cs[this.at];
    if (loop && !vid.paused && !vid.seeking) { // round the marked part, as the video plays it: past its end, or past the last of it that is kept
      const next = cs[this.at + 1];
      if (t >= loop[1] || (t >= c.end && !(next && next.start >= c.end - 0.001 && next.start < loop[1]))) { this.#loopFrom(); return; }
    }
    const heard = snd && !snd.paused && !snd.seeking ? snd.currentTime : t;
    if (!vid.paused && !vid.seeking && heard + 0.02 >= c.end) {
      if (this.at + 1 < cs.length) { const end = c.end; c = cs[++this.at]; if (Math.abs(c.start - end) >= 0.05) this.#jump(c.start); } // else it follows on
      else if (this.round) { c = cs[(this.at = 0)]; this.#jump(c.start); }
      else { vid.pause(); this.at = 0; vid.currentTime = cs[0].start; this.pos = 0; return; }
    }
    const now = this.vid, stop = this.#stopAt; // the two may have changed places
    if (stop && !now.paused && this.at === stop[0] && now.currentTime >= Math.min(stop[1], c.end)) { now.pause(); this.#stopAt = null; }
    const rate = Math.min(16, c.speed * this.#pace); if (Math.abs(now.playbackRate - rate) > 0.01) now.playbackRate = rate;
    this.pos = this.#short.before(this.at) + Math.max(0, Math.min(c.end, now.currentTime) - c.start) / c.speed;
  }
}
