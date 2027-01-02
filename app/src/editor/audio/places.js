// What is done to a sound for effect, and where it is heard: as `chain.rs` and `places.rs` of
// ac-render do it, with the same numbers. The six places are files made there.
const lim = (v, a, b) => Math.max(a, Math.min(b, v));
// Name, words, and whether the sound itself goes on beside what the place makes of it.
export const PLACES = [["hall", "Hall", true], ["church", "Church", true], ["room", "Small room", true], ["phone", "Phone", false], ["radio", "Radio", false], ["next-door", "Next door", false]];
// { name, own, there }: how loud the sound itself is, and the place.
export function placeOf(v) {
  const p = PLACES.find(p => p[0] === v?.in); if (!p) return null;
  const a = lim(v.amount ?? (p[2] ? 0.4 : 1), 0, 1); return a ? { name: p[0], own: p[2] ? 1 : 1 - a, there: a } : null;
}
// How late each echo is, in seconds, and how much quieter than the one before.
export const echoOf = v => ({ time: lim(v?.time ?? 0.3, 0.05, 2), falls: 0.8 * lim(v?.amount ?? 0.4, 0, 1) });
// The voices of a chorus: milliseconds late, how loud, how often a second it goes to and fro, by how many.
export const CHOIR = [[22, 0.5, 0.35, 2], [31, 0.42, 0.5, 2.4], [38, 0.35, 0.27, 1.8]];
// How many bits are left, and for how many samples one stands.
export const crushOf = v => { const a = lim(v?.amount ?? 0.5, 0, 1); return { bits: 14 - 10 * a, each: 1 + Math.round(11 * a) }; };
// One side of a sound so made coarse. Written to be sent to the sound's own thread as it stands.
export function crusher() {
  let steps = 1, each = 1, n = 0, last = 0;
  return { set(v) { steps = 2 ** v.bits - 1; each = v.each; }, one(x) { if (++n >= each) { last = x; n = 0; } const y = last * steps; return (Math.sign(y) * Math.round(Math.abs(y))) / steps; } };
}
// How long it goes on after the sound has ended: what plays it is not let go before.
export const rings = chain => (chain ?? []).some(s => s.on !== false && (s.name === "echo" || (s.name === "place" && placeOf(s.values))));
