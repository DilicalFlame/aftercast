// Keys as the table writes them (`ctrl+shift+z`), as they are pressed and as they are read.
const NAMES = { arrowleft: "Left", arrowright: "Right", arrowup: "Up", arrowdown: "Down", escape: "Esc", delete: "Del", backspace: "Backspace", space: "Space", enter: "Enter", home: "Home", end: "End", tab: "Tab", pageup: "Page up", pagedown: "Page down" };
const one = k => NAMES[k] ?? (k.length > 1 ? k[0].toUpperCase() + k.slice(1) : k.toUpperCase());
// In words: the plus is a key too.
export const named = key => (key.endsWith("+") ? [...key.slice(0, -1).split("+").filter(Boolean), "+"] : key.split("+")).map(one).join(" ");
// A letter of another script is told by its place on the keyboard.
function plain(e) {
  const k = (e.key ?? "").toLowerCase();
  if (k === " ") return "space";
  return k.length === 1 && k > "\x7f" && /^Key[A-Z]$/.test(e.code ?? "") ? e.code.slice(3).toLowerCase() : k;
}
// What a press may be called, the exact name first. A sign that needs Shift has it in itself,
// and a letter counts without it when nothing is on the two together.
export function pressed(e) {
  const k = plain(e), letter = k.length === 1 && k.toUpperCase() !== k.toLowerCase(), with_ = (e.ctrlKey || e.metaKey ? "ctrl+" : "") + (e.altKey ? "alt+" : "");
  if (!k || ["control", "alt", "shift", "meta"].includes(k)) return [];
  if (!e.shiftKey || (k.length === 1 && !letter)) return [with_ + k];
  return letter ? [with_ + "shift+" + k, with_ + k] : [with_ + "shift+" + k];
}
// The keys of a keyboard, row by row: what it is called in the table, and how wide it is.
export const BOARD = [
  [["escape", 1.2], ["f1"], ["f2"], ["f3"], ["f4"], ["f5"], ["f6"], ["f7"], ["f8"], ["f9"], ["f10"], ["f11"], ["f12"], ["home", 1.4], ["end", 1.4]],
  [["`"], ["1"], ["2"], ["3"], ["4"], ["5"], ["6"], ["7"], ["8"], ["9"], ["0"], ["-"], ["="], ["backspace", 2]],
  [["tab", 1.5], ..."qwertyuiop[]".split("").map(k => [k]), ["\\", 1.5]],
  [[null, 1.8], ..."asdfghjkl;'".split("").map(k => [k]), ["enter", 2.2]],
  [["shift", 2.3], ..."zxcvbnm,./".split("").map(k => [k]), ["shift", 1.5], ["arrowup"]  , ["delete", 1.2]],
  [["ctrl", 1.5], [null, 1.1], ["alt", 1.3], ["space", 6.3], ["alt", 1.2], ["ctrl", 1.4], ["arrowleft", 1.07], ["arrowdown", 1.07], ["arrowright", 1.06]],
];
