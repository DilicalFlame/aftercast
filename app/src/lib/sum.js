// Numbers as people type them: `1920/2`, `+10` on what is there, `50%` of it, `1:04.5` as seconds.
// `null` for what is no sum. `percent`: the number is a percentage itself, so the sign says nothing.
export function sum(text, was = 0, { percent = false } = {}) {
  const parts = text.replace(/,(?=\d)/g, ".").match(/\d+(?::\d{1,2}){1,2}(?:\.\d+)?|\d*\.\d+|\d+\.?|[-+*/()%]|[^\s]/g);
  if (!parts) return null;
  let i = 0;
  const take = s => parts[i] === s && !!++i;
  function one() {
    if (take("-")) return -one();
    if (take("(")) { const v = plus(); return take(")") ? v : NaN; }
    const t = parts[i++];
    if (!/^[\d.]/.test(t ?? "")) return NaN;
    let v = t.split(":").reduce((a, b) => a * 60 + +b, 0);
    if (take("%") && !percent) v = (v / 100) * was;
    return v;
  }
  function times() { let v = one(); for (;;) { if (take("*")) v *= one(); else if (take("/")) v /= one(); else return v; } }
  function plus(v = times()) { for (;;) { if (take("+")) v += times(); else if (take("-")) v -= times(); else return v; } }
  // A plus, a times or a divide in front goes on from what is there. A minus is a number below nothing.
  let v;
  if (take("+")) v = plus(was + times()); else if (take("*")) v = plus(was * one()); else if (take("/")) v = plus(was / one()); else v = plus();
  return i === parts.length && Number.isFinite(v) ? v : null;
}
