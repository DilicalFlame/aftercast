// A file that is read in another way than it says, drawn in the page as `Reading::filters` of
// ac-render makes it: turned, or with pixels of another shape.

// What is cut off a turned picture, as it is cut off the one that is not turned yet.
export function unturned([x, y, w, h], turn) {
  return { 90: [y, 1 - x - w, h, w], 180: [1 - x - w, 1 - y - h, w, h], 270: [1 - y - h, x, h, w] }[turn] ?? [x, y, w, h];
}
// The box round the picture, or "" when it is read as it is. The layer it is in has a size.
export function wrapped(m, inner = "") {
  const turn = m?.read?.turn || 0, wide = m?.squeeze ?? 1;
  if (!turn && wide === 1) return "";
  const side = turn === 90 || turn === 270, [w, h] = side ? ["100cqh", "100cqw"] : ["100cqw", "100cqh"];
  return `position:absolute;left:50%;top:50%;width:calc(${w} / ${wide});height:${h};translate:-50% -50%;transform:${inner} rotate(${turn}deg) scaleX(${wide});`;
}
// A layer as high as its picture is, when nothing else says how high.
export function shape(m) {
  if (!m?.w || !m?.h) return "";
  const side = m.read?.turn === 90 || m.read?.turn === 270, w = m.w * (m.read?.pixel ?? 1);
  return `aspect-ratio:${side ? m.h : w} / ${side ? w : m.h};`;
}
