<script>
  import { onMount, untrack } from "svelte";
  import { api, win } from "../lib/api.js";
  import { can, hint, keyOf, loadActions, onKey, placed } from "../ui/actions.svelte.js";
  import Icon from "../ui/Icon.svelte";
  import Ring from "../ui/Ring.svelte";
  import Menu, { menu } from "../ui/Menu.svelte";
  import DeleteProject from "../home/DeleteProject.svelte";
  import Home from "../home/Home.svelte";
  import Welcome from "../home/Welcome.svelte";
  import NewProject from "../home/NewProject.svelte";
  import NewSeries from "../home/NewSeries.svelte";
  import Series from "../sessions/Series.svelte";
  import Session from "../sessions/Session.svelte";
  import Sessions from "../sessions/Sessions.svelte";
  import Air from "../live/Air.svelte";
  import { follow } from "../live/live.svelte.js";
  import { followObs, obs, showObs } from "../live/obs.svelte.js";
  import Player from "../live/Player.svelte";
  import Overlays from "../overlays/Overlays.svelte";
  import Library from "../library/Library.svelte";
  import Editor from "./Editor.svelte";
  import Opener from "./Opener.svelte";
  import Jobs from "./Jobs.svelte";
  import ExportMany from "../home/ExportMany.svelte";
  import Search from "./Search.svelte";
  import Settings from "../settings/Settings.svelte";
  import { shell, go, close, closeOthers, seen, step, say, fail } from "./shell.svelte.js";
  import { read } from "./places.js";
  import { U, follow as newer } from "./update.svelte.js";

  const PAGES = { home: Home, welcome: Welcome, sessions: Sessions, session: Session, series: Series, editor: Editor, live: Air, record: Air, rehearse: Air, player: Player, overlays: Overlays, library: Library, settings: Settings, addons: Settings, update: Settings };
  const OVER = { new: NewProject, series: NewSeries, delete: DeleteProject, search: Search, export: ExportMany };

  async function asked(place) { // a link was followed: from the command line, the browser, another app
    place ??= (await api("/app/asked")).place;
    if (/^(editor|session)\/latest\b/.test(place)) { // the newest project, whatever it is called
      const p = (await api("/api/projects")).projects.find(p => !p.rehearsal);
      place = p ? place.replace("latest", encodeURIComponent(p.name)) : "home";
    }
    if (!place) return;
    const { q } = read(place);
    if (q.unknown) say("That link leads nowhere in this version", true);
    go(q.unknown ? "home" : place);
  }
  $effect(() => { localStorage.tabs = JSON.stringify(shell.tabs.map(({ id, place, title, icon }) => ({ id, place, title, icon }))); });
  $effect(() => { const id = shell.at; untrack(() => seen(id)); });
  onMount(() => { window.asked = asked; asked(); follow(); newer(); followObs(); });

  const tabMenu = (e, t, i) => menu(e, [
    t.id !== "home" && ["Close", () => close(t.id), { icon: "close", key: keyOf("tab-close") }],
    shell.tabs.length > (t.id === "home" ? 1 : 2) && [t.id === "home" ? "Close all tabs" : "Close the others", () => closeOthers(t.id), { icon: "layers" }],
    t.id !== "home" && i < shell.tabs.length - 1 && ["Close those after it", () => closeOthers(t.id, true), { icon: "right" }],
    ["Open a tab", () => document.getElementById("opener").togglePopover(), { icon: "plus", key: keyOf("tab-new") }]].filter(Boolean));
  const obsMenu = e => menu(e, [[obs.window.shown ? "Hide its window" : obs.window.open ? "Show its window" : "Open OBS", () => showObs(), { icon: "window" }], ["Scenes and overlays", () => go("overlays"), { icon: "layers" }], ["OBS settings", () => go("settings/obs"), { icon: "gear" }]]);

  // Whether the window fills the screen. Also changed by a double click, a drag to the edge or Win and an arrow.
  let full = $state(false), sized;
  const size = () => { clearTimeout(sized); sized = setTimeout(async () => { try { full = (await win("look")).maximized; } catch { /* the next time */ } }, 50); };
  onMount(size);

  loadActions().catch(fail);
  const PLACE = { rehearse: "live", addons: "settings", update: "settings" };
  placed(() => { const k = read(shell.tabs.find(t => t.id === shell.at)?.place ?? "home").kind; return [PLACE[k] ?? k, "app"]; });
  can("app", { search: () => go("search"), "tab-new": () => document.getElementById("opener").togglePopover(), "tab-close": () => close(shell.at), "tab-next": () => step(1), "tab-back": () => step(-1), settings: () => go("settings") });
  function keys(e) {
    if (e.ctrlKey && !e.altKey && e.key >= "1" && e.key <= "9") { const t = shell.tabs[e.key === "9" ? shell.tabs.length - 1 : e.key - 1]; if (t) shell.at = t.id; }
    else if (!onKey(e, ["app"])) return;
    e.preventDefault();
  }
</script>

<svelte:window onresize={size} onkeydown={keys} ondragover={e => e.preventDefault()} ondrop={e => e.preventDefault()} oncontextmenu={e => { if (!e.target.closest("input, textarea, [contenteditable]")) e.preventDefault(); }} />

<header data-tauri-drag-region>
  <div class="tabs" role="tablist" data-tauri-drag-region>
    {#each shell.tabs as t, i (t.id)}
      <div class="tab" role="presentation" oncontextmenu={e => tabMenu(e, t, i)} class:on={t.id === shell.at} class:pin={t.id === "home"} class:long={t.title.length > 11}>
        <button role="tab" aria-selected={t.id === shell.at} title={t.title} onclick={() => (shell.at = t.id)} onauxclick={e => e.button === 1 && close(t.id)}>
          {#if t.id === "home"}<Ring centre={t.id === shell.at ? "var(--marigold)" : "currentColor"} /><span class="sr">Home</span>
          {:else}{#if t.dot}<i class="dot" style:background={t.dot}></i>{:else}<Icon name={t.icon} size={17} />{/if}<span class="name">{t.title}</span>{/if}
        </button>
        {#if t.id !== "home"}<button class="x" title="Close" aria-label="Close {t.title}" onclick={() => close(t.id)}><Icon name="close" size={13} /></button>{/if}
        {#if t.busy != null}<i class="going" role="progressbar" aria-label="Working" aria-valuenow={Math.round(t.busy * 100)} style:width="{Math.max(4, t.busy * 100)}%"></i>{/if}
      </div>
    {/each}
    <button class="tool plus" title="Open a tab{hint("tab-new")}" aria-label="Open a tab" popovertarget="opener"><Icon name="plus" size={16} /></button>
  </div>
  {#if U.v?.ready && shell.at !== "settings"}<button class="new" title="Aftercast {U.v.next} is ready" onclick={() => go("update")}><Icon name="down2" size={15} />Update</button>{/if}
  {#if obs.window.installed}<button class="obs" class:on={obs.window.shown} class:there={obs.window.open} aria-pressed={!!obs.window.shown} disabled={obs.opening} title={obs.window.shown ? "Hide the window of OBS. It goes on running" : obs.window.open ? "OBS runs unseen. Show its window" : obs.opening ? "OBS is opening" : "OBS is closed. Open it"} onclick={() => showObs()} oncontextmenu={obsMenu}><i></i>OBS</button>{/if}
  <Jobs />
  <button class="tool" title="Search anything{hint("search")}" aria-label="Search anything" onclick={() => go("search")}><Icon name="search" /></button>
  <button class="tool" title="Settings{hint("settings")}" aria-label="Settings" onclick={() => go("settings")}><Icon name="gear" /></button>
  <span class="gap" data-tauri-drag-region></span>
  <button class="tool" title="Minimise" aria-label="Minimise" onclick={() => win("minimize")}><Icon name="minus" size={15} /></button>
  <button class="tool" title={full ? "Restore" : "Maximise"} aria-label={full ? "Restore" : "Maximise"} onclick={() => win("maximize")}><Icon name={full ? "restore" : "max"} size={13} /></button>
  <button class="tool bye" title="Close" aria-label="Close the window" onclick={() => win("close")}><Icon name="close" size={15} /></button>
</header>

{#each shell.tabs as t (t.id)}
  <main hidden={t.id !== shell.at}>
    {#key PAGES[read(t.place).kind]}
      {@const Page = PAGES[read(t.place).kind]}
      {#if Page}<Page id={t.id} place={t.place} on={t.id === shell.at} />{/if}
    {/key}
  </main>
{/each}

{#if shell.over}
  {@const Over = OVER[shell.over.kind]}
  {#key shell.over}<Over {...shell.over} close={() => (shell.over = null)} />{/key}
{/if}
<Menu />
<Opener />

{#if shell.said}<div class="said" class:bad={shell.said.bad} role="status">{shell.said.text}</div>{/if}

<style>
  header { height: 44px; background: var(--ink); display: flex; align-items: center; padding-right: 6px; }
  .tabs { flex: 1; min-width: 0; display: flex; align-items: flex-end; gap: 2px; height: 100%; padding-left: 8px; }
  .going { position: absolute; left: 0; bottom: 0; height: 3px; border-radius: 2px; background: var(--marigold); transition: width .4s; }
  .tab { position: relative; overflow: hidden; height: 38px; display: flex; align-items: center; border-radius: 12px 12px 0 0; color: var(--dim); min-width: 0; flex: 0 1 auto; max-width: 240px; }
  .long { min-width: 104px; flex-shrink: 1000; } /* long names give way first */
  .tab:hover { background: color-mix(in srgb, var(--page) 55%, transparent); }
  .tab.on { background: var(--page); color: var(--text); }
  .tab > button:first-child { display: flex; align-items: center; gap: 9px; height: 100%; padding: 0 8px 0 14px; min-width: 0; font-size: 14px; font-weight: 500; }
  .tab.pin { flex: none; }
  .tab.pin > button { padding: 0 16px; }
  .tab.pin.on { color: var(--marigold); }
  .dot { width: 9px; height: 9px; border-radius: 50%; flex: none; }
  .name { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .x { width: 21px; height: 21px; margin-right: 6px; border-radius: 7px; display: grid; place-items: center; color: var(--faint); }
  .x:hover { background: var(--raised); color: var(--text); }
  .tool:hover { background: var(--raised); }
  .new { display: flex; align-items: center; gap: 6px; height: 28px; min-height: 0; padding: 0 12px; margin-right: 6px; border-radius: 10px; background: var(--marigold); color: var(--on-marigold); font-size: 14px; font-weight: 600; }
  .obs { flex: none; display: flex; align-items: center; gap: 8px; height: 30px; min-height: 0; padding: 0 12px 0 10px; margin-right: 4px; border-radius: 10px; color: var(--dim); font-size: 13.5px; font-weight: 600; } .obs:hover { background: var(--raised); color: var(--text); } .obs.on { background: var(--hover); color: var(--text); }
  .obs i { width: 8px; height: 8px; border-radius: 50%; box-shadow: inset 0 0 0 2px var(--faint); } .obs.there i { background: var(--moss); box-shadow: none; } .obs:disabled i { animation: wait 1s ease-in-out infinite alternate; } @keyframes wait { to { opacity: .2; } }
  .plus { width: 34px; height: 34px; border-radius: 10px; margin: 0 0 4px 2px; }
  header:has(~ :global(#opener:popover-open)) .plus { background: var(--raised); }
  .bye:hover { background: var(--red); color: var(--on-red); }
  .gap { width: 10px; }
  main { height: calc(100% - 44px); overflow: auto; }
  main[hidden] { display: none; }
  .said { position: fixed; left: 50%; bottom: 32px; transform: translateX(-50%); max-width: 640px; padding: 14px 20px; border-radius: 16px; background: var(--text); color: var(--page); font-weight: 600; box-shadow: 0 12px 40px #0006; z-index: 50; user-select: text; }
  .said.bad { background: var(--rose); color: var(--on-rose); }
</style>
