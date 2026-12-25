// Before anything is drawn, so a light window never starts dark; and again when it is changed,
// here, in the tab around this one or in Windows.
window.look = () => {
  let kept = {};
  try { kept = JSON.parse(localStorage.look2) ?? {}; } catch {}
  const bright = matchMedia("(prefers-color-scheme: light)").matches;
  document.documentElement.dataset.theme = kept.theme === "windows" ? (bright ? "light" : "graphite") : kept.theme || "graphite";
  document.documentElement.toggleAttribute("data-still", !!kept.still);
};
look();
addEventListener("storage", e => e.key === "look2" && look());
matchMedia("(prefers-color-scheme: light)").addEventListener("change", look);
