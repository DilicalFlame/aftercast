// What is said about a file of the library.
export const under = (branch, folder) => branch === folder || branch.startsWith(folder + "/");
const kept = new WeakMap();
export const words = a => { let w = kept.get(a); if (!w) kept.set(a, (w = [a.title, a.caption, a.branch, a.tags, a.kind, a.source].join(" ").toLowerCase())); return w; };
export const name = a => a.caption || a.title?.replace(/\.\w{2,4}$/, "").replace(/_/g, " ") || "Untitled";
export const terms = (license, free) => (!license ? "Your own, or not known" : free ? "Free to use" : /\bnc\b/i.test(license) ? "Free with credit, not for money" : /\bnd\b/i.test(license) ? "Free with credit, unchanged" : "Free to use with credit");
export const free = license => /cc0|pdm|public ?domain|pexels|pixabay/i.test(license ?? "");
// How wide it stands on the wall, for its height; what is too long or too thin is cut.
export const shape = a => (a.kind === "audio" ? 1.5 : Math.min(2.2, Math.max(0.75, a.w && a.h ? a.w / a.h : 1.5)));
// A sound's picture: always the same bars for the same sound.
export const bars = seed => { let h = 7; for (const c of String(seed)) h = (h * 31 + c.charCodeAt(0)) >>> 0; return Array.from({ length: 30 }, (_, i) => { h = (h * 1103515245 + 12345) >>> 0; return 14 + Math.abs(Math.sin(i / 2.7)) * 40 + (h >>> 16) % 38; }); };
