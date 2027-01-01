<script>
  // Ctrl K: what can be done, where to go, and what was said, as words are typed.
  import { api } from "../lib/api.js";
  import { kind, parts } from "../lib/look.js";
  import { seriesOf, title } from "../lib/projects.js";
  import { clock } from "../lib/time.js";
  import Dialog from "../ui/Dialog.svelte";
  import Icon from "../ui/Icon.svelte";
  import { act, keyOf, possible } from "../ui/actions.svelte.js";
  import { read } from "./places.js";
  import { rank } from "./rank.js";
  import { shell, go, theme, fail } from "./shell.svelte.js";

  let { q: first = "", close } = $props();
  // svelte-ignore state_referenced_locally
  let q = $state(first), at = $state(0), H = $state.raw(null), said = $state.raw([]);
  api("/api/projects").then(g => (H = g), fail);
  const series = $derived(seriesOf(H));

  const DO = [
    ["Go live", "live", () => go("live"), "start stream"], ["Record", "rec", () => go("record"), "start recording"], ["Rehearse", "live", () => go("rehearse"), "practice pretend"],
    ["New project", "plus", () => go("new"), "make edit video"], ["New series", "plus", () => (shell.over = { kind: "series" }), "make playlist"],
    ["Light look", "sun", () => theme("light"), "theme colours bright"], ["Dark look", "sun", () => theme("graphite"), "theme colours graphite"], ["Black look", "sun", () => theme("black"), "theme colours dark"],
  ];
  const GO = [["Past sessions", "folder", "sessions"], ["Overlays", "layers", "overlays"], ["Library", "pic", "library"], ["Settings", "gear", "settings"], ["Add-ons", "plug", "addons"]];
  // What can be done here now: the page's own actions, those of the open project among them.
  const editor = window.editors?.get(read(shell.tabs.find(t => t.id === shell.at)?.place ?? "home").rest?.[0]);
  const can = [...(editor?.acts() ?? []).map(a => ({ ...a, run: () => editor.act(a.id) })), ...possible().filter(a => a.id !== "search").map(a => ({ ...a, run: () => act(a.id) }))];
  const last = kept("used"), ICONS = { Playing: "play", Cutting: "cut", Clips: "film", Adding: "plus", Marking: "flag", Words: "text", Looking: "eye", Checking: "check", Edit: "undo", Library: "pic", Overlays: "layers" };
  function kept(name) { try { return JSON.parse(localStorage[name]); } catch { return []; } }
  const entry = a => ({ label: a.words, icon: ICONS[a.group] ?? "right", hint: a.group, key: a.key, run() { localStorage.used = JSON.stringify([a.id, ...last.filter(id => id !== a.id)].slice(0, 5)); a.run(); } });
  let words = $derived(q.toLowerCase().split(/\s+/).filter(Boolean));
  const fits = text => words.every(w => text.toLowerCase().includes(w));
  let groups = $derived([
    words.length ? ["Do here", rank(can, q).slice(0, 6).map(entry)] : ["Used last", last.map(id => can.find(a => a.id === id)).filter(Boolean).map(entry)],
    ["Do now", DO.filter(d => fits(d[0] + " " + d[3])).slice(0, words.length ? 4 : 5).map(([label, icon, run]) => ({ label, icon, run }))],
    ["Go to", [
      ...GO.filter(g => fits(g[0])).map(([label, icon, place]) => ({ label, icon, run: () => go(place) })),
      ...(words.length ? [...series.values()].filter(s => fits(s.name)).map(s => ({ label: s.name, icon: "folder", hint: "Series", run: () => go("series/" + s.slug) })) : []),
      ...(H?.projects ?? []).filter(p => !p.rehearsal && fits(`${title(p, series)} ${series.get(p.series)?.name} ${p.episode}`)).slice(0, 6).map(p => ({ label: title(p, series), icon: "film", hint: `${series.get(p.series)?.name} #${p.episode}`, run: () => go("editor/" + p.name) })),
    ].slice(0, 7)],
    ["In your sessions", said.map(h => ({ label: parts(h.text, q, 70).map(p => p[0]).join(""), icon: kind(h.kind)[1], hint: `${H?.projects.find(p => p.name === h.name)?.title ?? h.name}, ${clock(h.at)}`, run: () => go(`editor/${h.name}?t=${h.at.toFixed(2)}`) }))],
    ...(q.trim().length > 1 ? [["", [{ label: `Look for “${q.trim()}” in every session`, icon: "search", run: () => go("sessions?q=" + encodeURIComponent(q.trim())) }, { label: `Look for “${q.trim()}” in your library`, icon: "pic", run: () => go("library?q=" + encodeURIComponent(q.trim())) }]]] : []),
  ].filter(g => g[1].length));
  let all = $derived(groups.flatMap(g => g[1]));
  let n = 0, timer;
  $effect(() => {
    const ask = q.trim(), me = ++n; at = 0;
    clearTimeout(timer);
    if (ask.length < 3) { said = []; return; }
    timer = setTimeout(() => api("/api/find?" + new URLSearchParams({ q: ask })).then(g => { if (me === n) said = g.hits.slice(0, 4); }, () => {}), 250);
  });
  // When the box is gone: what is done may take the focus.
  function run(item) { close(); setTimeout(item.run); }
  function keys(e) {
    if (e.key === "ArrowDown") at = (at + 1) % all.length;
    else if (e.key === "ArrowUp") at = (at - 1 + all.length) % all.length;
    else if (e.key === "Enter" && all[at]) run(all[at]);
    else return;
    e.preventDefault();
    queueMicrotask(() => document.querySelector(".anything .on")?.scrollIntoView({ block: "nearest" }));
  }
</script>

<Dialog label="Search anything" plain {close}>
  <div class="anything">
    <!-- svelte-ignore a11y_autofocus -->
    <label><Icon name="search" size={24} /><input autofocus bind:value={q} onkeydown={keys} placeholder="Search anything" aria-label="Search anything" spellcheck="false" autocomplete="off"><kbd>{keyOf("search")}</kbd></label>
    <div class="list">
      {#each groups as [name, items]}
        {#if name}<p>{name}</p>{/if}
        {#each items as item}
          {@const i = all.indexOf(item)}
          <button tabindex="-1" class:on={i === at} onpointermove={() => (at = i)} onclick={() => run(item)}><Icon name={item.icon} /><b>{item.label}</b>{#if item.hint}<small>{item.hint}</small>{/if}{#if item.key}<kbd>{item.key}</kbd>{/if}</button>
        {/each}
      {/each}
    </div>
  </div>
</Dialog>

<style>
  .anything { padding: 14px 16px 16px; height: min(560px, 80vh); display: flex; flex-direction: column; }
  label { display: flex; align-items: center; gap: 14px; height: 62px; padding: 0 14px 8px; border-bottom: 1px solid var(--line); color: var(--dim); }
  input { flex: 1; min-width: 0; border: 0; background: none; outline: none; font: 700 25px var(--head); color: var(--text); user-select: text; } input::placeholder { color: var(--faint); }
  kbd { font: 500 14px var(--ui); } button kbd { padding: 3px 9px; border-radius: 8px; background: var(--hover); font-weight: 600; font-size: 13px; }
  .list { overflow: auto; flex: 1; padding-bottom: 6px; } p { font-size: 14px; font-weight: 500; color: var(--dim); padding: 15px 14px 8px; }
  button { width: 100%; height: 50px; border-radius: 14px; display: flex; align-items: center; gap: 15px; padding: 0 20px 0 17px; margin-bottom: 2px; text-align: left; } .on { background: var(--raised); }
  button :global(svg) { color: var(--dim); } b { flex: 1; font-weight: 600; font-size: 17px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; } small { color: var(--dim); font-size: 14px; }
</style>
