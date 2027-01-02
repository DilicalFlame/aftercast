// What the page does to a sound is what ffmpeg does to it. The filters are those ac-render
// writes for the same chain (`cases.json`, checked there too). Without ffmpeg there is nothing
// to compare with.
import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { spawnSync } from "node:child_process";
import { BANDS, bands, coefs, response, RATE, STARTS } from "./tone.js";
import { evener, numbers } from "./even.js";
import { meter } from "./loud.js";
import { matrix } from "./sides.js";
import { CHOIR, crushOf, crusher, echoOf } from "./places.js";
import { SHARP, hums, shares, softer } from "./takes.js";

const cases = JSON.parse(readFileSync(new URL("./cases.json", import.meta.url)));
const no = spawnSync("ffmpeg", ["-version"]).status !== 0 && "no ffmpeg here";
// A sound of ffmpeg's as two sides, one sample after the other.
function heard(src, filter, extra = []) {
  const got = spawnSync("ffmpeg", ["-v", "error", "-f", "lavfi", "-i", src, ...extra, ...(extra.length ? ["-filter_complex", filter] : ["-af", "aformat=channel_layouts=stereo" + filter]), "-f", "f32le", "-ar", "48000", "-ac", "2", "-"], { maxBuffer: 1 << 28 });
  assert.equal(got.status, 0, String(got.stderr)); return new Float32Array(got.stdout.buffer.slice(got.stdout.byteOffset, got.stdout.byteOffset + got.stdout.length));
}
const NOISE = "anoisesrc=r=48000:d=3:a=0.5:seed=3:c=pink,volume='0.05+0.95*gt(mod(t,1),0.5)':eval=frame", power = (a, from = 0) => { let s = 0; for (let i = from; i < a.length; i++) s += a[i] * a[i]; return 10 * Math.log10(s / (a.length - from)); };
function filter(out, b) { const [b0, b1, b2, a1, a2] = coefs(b); for (const c of [0, 1]) { let x1 = 0, x2 = 0, y1 = 0, y2 = 0; for (let i = c; i < out.length; i += 2) { const v = out[i], y = b0 * v + b1 * x1 + b2 * x2 - a1 * y1 - a2 * y2; x2 = x1; x1 = v; y2 = y1; y1 = y; out[i] = y; } } }
function held(out, n) { const e = evener(RATE); e.set(n); for (let i = 0; i < out.length; i += 2) { const g = e.gain(out[i], out[i + 1]); out[i] *= g; out[i + 1] *= g; } }
function through(chain, x) { // as the page's nodes do it
  const out = Float32Array.from(x), by = name => chain.find(s => s.name === name && s.on !== false)?.values;
  for (const b of hums(by("hum"))) filter(out, b);
  const sides = by("sides"); if (sides) { const [a, b, c, d] = matrix(sides); for (let i = 0; i < out.length; i += 2) { const l = out[i], r = out[i + 1]; out[i] = a * l + b * r; out[i + 1] = c * l + d * r; } }
  for (const b of bands(by("tone"))) filter(out, b);
  const ess = by("ess"); if (ess) { const high = Float32Array.from(out); for (const [x, type] of [[out, "lowpass"], [high, "highpass"]]) for (let i = 0; i < 2; i++) filter(x, { type, hz: SHARP }); held(high, softer(ess)); high.forEach((v, i) => (out[i] += v)); }
  const even = by("even"); if (even) held(out, numbers(even));
  const crush = by("crush"); if (crush) for (const k of [0, 1]) { const c = crusher(); c.set(crushOf(crush)); for (let i = k; i < out.length; i += 2) out[i] = c.one(out[i]); }
  const echo = by("echo"); if (echo) { const { time, falls } = echoOf(echo), late = 2 * Math.round(time * RATE), loop = new Float32Array(out.length); for (let i = late; i < out.length; i++) { loop[i] = falls * (out[i - late] + loop[i - late]); } loop.forEach((v, i) => (out[i] += v)); }
  return out;
}
test("each step is ffmpeg's", { skip: no }, () => {
  const plain = heard(NOISE, "");
  for (const { chain, filter } of cases) {
    const is = heard(NOISE, filter).slice(0, plain.length), ours = through(chain, plain), off = is.map((v, i) => v - ours[i]);
    assert.ok(power(off) < power(is) - 40, `${filter}: ${power(off)} beside ${power(is)}`);
  }
});
test("each take goes over what the ones before it left", () => {
  const all = ["recorded", "clean", "dry", "studio"]; assert.deepEqual(shares({}, all, true), [0, 1, 0, 0]); assert.deepEqual(shares({}, all, false), [1, 0, 0, 0]);
  const s = shares({ clean: 0.5, studio: 0.5 }, all, true); assert.deepEqual(s, [0.25, 0.25, 0, 0.5]); assert.deepEqual(shares({ clean: 0, dry: 1 }, ["recorded", "dry"], true), [0, 1]);
});
test("the curve that is drawn is the one a tone goes by", () => {
  const values = cases[0].chain[0].values;
  for (const hz of [40, 80, 200, 300, 1000, 3500, 8000, 15000]) {
    const x = new Float32Array(RATE * 2).map((_, i) => Math.sin((2 * Math.PI * hz * (i >> 1)) / RATE)), y = through(cases[0].chain, x);
    assert.ok(Math.abs(power(y, RATE) - power(x, RATE) - response(values, hz)) < 0.1, String(hz));
  }
  for (const [, v] of STARTS) assert.ok(bands(v).length > 1 && Object.keys(v).every(b => b in BANDS));
});
test("a voice that is quiet and loud is half as far apart", () => {
  const tone = db => new Float32Array(RATE * 2).map((_, i) => 10 ** (db / 20) * Math.sin((2 * Math.PI * 200 * (i >> 1)) / RATE)), chain = [{ name: "even", values: { amount: 0.5 } }];
  const [loud, quiet] = [-14, -34].map(db => power(through(chain, tone(db)), RATE)); assert.ok(loud - quiet < 10 && loud - quiet > 3, String(loud - quiet));
});
test("the loudness is what ebur128 measures", { skip: no }, () => {
  for (const src of ["sine=f=1000:r=48000:d=8,volume=-10dB", "anoisesrc=r=48000:d=12:a=0.3:seed=9:c=pink,volume='0.02+gt(mod(t,4),2)':eval=frame", "aevalsrc='0.9*sin(2*PI*11025*t+PI/4)':s=48000:d=5"]) {
    const m = meter(RATE), x = heard(src, ""); for (let i = 0; i < x.length; i += 2) m.push(x[i], x[i + 1]);
    const said = String(spawnSync("ffmpeg", ["-hide_banner", "-f", "lavfi", "-i", src, "-af", "aformat=channel_layouts=stereo,ebur128=peak=true:framelog=quiet", "-f", "null", "-"]).stderr).split("Summary:")[1], of = k => parseFloat(said.split(k)[1]);
    const got = m.read(); assert.ok(Math.abs(got.whole - of("I:")) < 0.3, `${src}: ${got.whole}, ${of("I:")}`); assert.ok(Math.abs(got.peak - of("Peak:")) < 0.5, `${src}: ${got.peak}, ${of("Peak:")}`);
  }
});
