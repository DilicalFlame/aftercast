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
