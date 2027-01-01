// A sound higher or lower at the same speed, as it is played in the page. The export does it
// better (rubberband): this is near enough to choose by.

// Two heads read what was just heard, faster or slower than it came; each fades out before it
// has to jump, and the other one is heard then. Sent to the sound's own thread as its text, so
// it uses nothing from outside itself.
export function shifter(rate) {
  const long = Math.round(rate * 0.06), ring = new Float32Array(1 << Math.ceil(Math.log2(long + 2))), mask = ring.length - 1;
  let at = 0, turn = 0;
  const read = back => { const i = at - back, k = Math.floor(i), f = i - k; return ring[k & mask] * (1 - f) + ring[(k + 1) & mask] * f; };
  return (x, ratio) => {
    ring[at & mask] = x;
    const other = (turn + 0.5) % 1, one = Math.sin(Math.PI * turn) ** 2;
    const y = read(turn * long + 1) * one + read(other * long + 1) * (1 - one);
    turn = (((turn + (1 - ratio) / long) % 1) + 1) % 1; at++;
    return y;
  };
}

const CODE = `const shifter = ${shifter};
registerProcessor("pitch", class extends AudioWorkletProcessor {
  static get parameterDescriptors() { return [{ name: "ratio", defaultValue: 1, minValue: 0.25, maxValue: 4, automationRate: "k-rate" }]; }
  ways = [];
  process([from], [to], { ratio }) {
    for (let c = 0; c < to.length; c++) { const way = (this.ways[c] ??= shifter(sampleRate)), x = from[c] ?? from[0]; for (let i = 0; i < to[c].length; i++) to[c][i] = way(x ? x[i] : 0, ratio[0]); }
    return true;
  }
});`;
const ready = new WeakMap(); // the audio contexts that know it, or are learning it
// Gives `use` a node of this context that shifts: `node.parameters.get("ratio")`.
export function pitcher(out, use) {
  if (!ready.has(out)) { const url = URL.createObjectURL(new Blob([CODE], { type: "text/javascript" })); ready.set(out, out.audioWorklet.addModule(url)); }
  ready.get(out).then(() => { if (out.state !== "closed") use(new AudioWorkletNode(out, "pitch", { outputChannelCount: [2] })); }, e => console.warn("pitch:", e));
}
