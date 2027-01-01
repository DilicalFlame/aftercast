// Which actions fit the words typed into Ctrl K, the best first.
export function rank(actions, q) {
  const words = q.toLowerCase().split(/\s+/).filter(Boolean), all = words.join(" ");
  if (!words.length) return [];
  const score = a => {
    const name = a.words.toLowerCase(), find = (a.find ?? "").toLowerCase(), text = `${name} ${find} ${a.group.toLowerCase()}`;
    if (!words.every(w => text.includes(w))) return 0;
    if (name === all) return 6;
    if (name.startsWith(all)) return 5;
    if (find.split(" ").includes(all)) return 4; // another name for it
    if (name.includes(all)) return 3;
    return words.every(w => name.includes(w)) ? 2 : 1;
  };
  return actions.map(a => [score(a), a]).filter(x => x[0]).sort((a, b) => b[0] - a[0]).map(x => x[1]);
}
