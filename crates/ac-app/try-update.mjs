// Presses Update in the app that try-update.ps1 started, over WebView2's debugging port.
const wait = ms => new Promise(r => setTimeout(r, ms));
let target;
for (let i = 0; i < 60 && !target; i++) {
  await wait(1000);
  try { target = (await (await fetch("http://127.0.0.1:9223/json")).json()).find(t => t.type === "page"); } catch { /* not open yet */ }
}
if (!target) throw new Error("the window did not open");
const ws = new WebSocket(target.webSocketDebuggerUrl);
await new Promise((r, no) => { ws.onopen = r; ws.onerror = no; });
let id = 0;
const page = js => new Promise((r, no) => {
  const n = ++id, t = setTimeout(() => no(new Error("no answer")), 20000);
  ws.addEventListener("message", function got(m) {
    const d = JSON.parse(m.data);
    if (d.id !== n) return;
    ws.removeEventListener("message", got); clearTimeout(t); r(d.result?.result?.value);
  });
  ws.send(JSON.stringify({ id: n, method: "Runtime.evaluate", params: { expression: js, awaitPromise: true, returnByValue: true } }));
});
let v;
for (let i = 0; i < 90; i++) {
  v = await page("fetch('/app/update').then(r => r.json())");
  if (v?.ready || v?.failed) break;
  await wait(1000);
}
console.log(v);
if (!v?.ready) throw new Error("no newer version came");
await page("window.asked('update')");
for (let i = 0; i < 20; i++) {
  await wait(500);
  const there = await page("[...document.querySelectorAll('.settings section.ready button')].length");
  if (there) break;
}
// It ends the program, so there may be no answer.
page("document.querySelector('.settings section.ready button').click()").catch(() => {});
await wait(1500);
console.log("ok    pressed Update");
process.exit(0);
