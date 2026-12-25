// The page's requests: to the engine (/api, /media, /p/<project>/...) and to the app (/app).
export async function api(path, body) {
  const r = await fetch(path, body === undefined ? {} : {
    method: "POST", headers: { "content-type": "application/json", "x-aftercast": "1" }, body: JSON.stringify(body),
  });
  if (!r.ok) throw new Error((await r.text()) || r.statusText);
  return r.json();
}
export const win = what => api("/app/window", { do: what });
export const project = name => "/p/" + encodeURIComponent(name);

// Where files of a drop or a file input are on the disk. Only the desktop app can say.
const waiting = new Map();
let asked = 0;
window.files = (n, paths) => { waiting.get(n)?.(paths); waiting.delete(n); };
export function pathsOf(files) {
  files = [...files];
  if (!files.length) return Promise.resolve([]);
  return new Promise((done, no) => {
    const n = ++asked;
    waiting.set(n, done);
    setTimeout(() => waiting.delete(n) && no(new Error("The files could not be found on this computer")), 5000);
    chrome.webview.postMessageWithAdditionalObjects("files:" + n, files);
  });
}
