<script>
  // What is done to the picture and to what is chosen in it.
  import { L } from "../live/live.svelte.js";
  import { go } from "../shell/shell.svelte.js";
  import { hint } from "../ui/actions.svelte.js";
  import Icon from "../ui/Icon.svelte";
  import { menu } from "../ui/Menu.svelte";
  import { align, cover, flip, spread } from "./geometry.js";
  import { O, arrange, behind, box, change, copy, docked, edit, front, picked, redo, see, stack, u, undo } from "./store.svelte.js";
  let { all, onremove } = $props();
  let list = $derived(picked()), some = $derived(list.some(l => !l.locked && !docked(l))), sources = $derived(list.filter(l => !l.overlay)), v = $derived(O.view);
  const BACKS = { "#15171c": "Dark", "#f4f1ea": "Light", "#1f9d55": "Green", "#7a3ff2": "Purple" };
  const lines = e => menu(e, [["No grid", () => see({ grid: 0 }), { on: !v.grid }], ...[60, 120, 240].map(n => [`Every ${n} pixels`, () => see({ grid: n }), { on: v.grid === n }])]);
  const backs = e => menu(e, ["Behind the overlays", ...Object.entries(BACKS).map(([c, n]) => [n, () => see({ back: c }), { on: v.back === c }])]);
  const aligns = e => menu(e, [list.length > 1 ? "With each other" : "In the picture", ...[["left", "Left"], ["center", "Centre"], ["right", "Right"]].map(([k, n]) => [n, () => arrange(list, b => align(b, k))]), null, ...[["top", "Top"], ["middle", "Middle"], ["bottom", "Bottom"]].map(([k, n]) => [n, () => arrange(list, b => align(b, k))]),
    ...(list.length > 2 ? [null, ["Same space across", () => arrange(list, b => spread(b, true))], ["Same space down", () => arrange(list, b => spread(b, false))]] : [])]);
  const fits = e => menu(e, [["Fit in the picture", () => arrange(list, b => b.map(x => cover(x, "fit")), true)], ["Fill the picture", () => arrange(list, b => b.map(x => cover(x, "fill")), true)], ["Stretch over it", () => arrange(list, b => b.map(x => cover(x, "stretch")))], null,
    ["Turn right", () => arrange(list, b => b.map(x => ({ ...x, r: x.r + 90 })))], ["Turn left", () => arrange(list, b => b.map(x => ({ ...x, r: x.r - 90 })))],
    ...(sources.length ? [["Mirror", () => change(sources, l => { const e = flip(l.item, true, u()); if (e) edit(l, e); })], ["Upside down", () => change(sources, l => { const e = flip(l.item, false, u()); if (e) edit(l, e); })]] : []),
    ...(list.length > 1 ? [null, ["As big as the last chosen", () => { const b = box(list.at(-1)); arrange(list.slice(0, -1), all => all.map(x => ({ ...x, w: b.w, h: b.h }))); }]] : [])]);
  const orders = e => { const l = list.at(-1), at = all.findIndex(x => x.key === l.key); menu(e, [["To the front", () => front(list)], ["One forward", () => stack(l, at - 1)], ["One back", () => stack(l, at + 1)], ["To the back", () => behind(list)]]); };
</script>

{#snippet tool(icon, name, run, { on, off, press } = {})}<button class="tool" class:on aria-pressed={press ? !!on : undefined} title={name} aria-label={name} disabled={off} onclick={run}><Icon name={icon} size={17} /></button>{/snippet}

<div class="bar">
  <div class="tools">
    {@render tool(v.pictures ? "pic" : "eyeoff", "Show what your cameras and screens show", () => see({ pictures: !v.pictures }), { on: v.pictures, press: true })}
    {@render tool(v.sound ? "vol" : "mute", "Hear the chosen overlay", () => see({ sound: !v.sound }), { on: v.sound, press: true })}<i></i>
    {@render tool("ruler", "Rulers: pull lines out of them", () => see({ ruler: !v.ruler }), { on: v.ruler, press: true })}
    {@render tool("grid", "Grid", lines, { on: !!v.grid })}
    {@render tool("magnet", "Snap to edges, middles and lines (Alt: not now)", () => see({ snap: !v.snap }), { on: v.snap, press: true })}
    {@render tool("drop", "What is behind the overlays", backs)}<i></i>
    {@render tool("align", "Line up", aligns, { off: !some })}
    {@render tool("fit", "Fit, turn, mirror", fits, { off: !some })}
    {@render tool("layers", "Front and back", orders, { off: !list.length })}
    {@render tool("link", "Keep the shape of a source when its size changes", () => see({ keep: !v.keep }), { on: v.keep, press: true })}
    {@render tool("copy", "Make a copy" + hint("duplicate"), () => copy(list), { off: !sources.length })}
    {@render tool("trash", "Take it out of the scene" + hint("layer-remove"), onremove, { off: !list.some(l => l.item) })}<i></i>
    {@render tool("undo", "Undo" + hint("undo"), undo, { off: !O.past.length })}
    {@render tool("redo", "Do it again" + hint("redo"), redo, { off: !O.next.length })}
  </div>
  <button class="btn watch" title={L.v?.kind === "live" && L.v.begun ? "Open the player" : "Try the whole stream, only for you"} onclick={() => go(L.v?.begun && L.v.kind !== "overlays" ? "player" : "rehearse")}><Icon name="play" size={16} /><span>Watch as a viewer</span></button>
</div>

<style>
  .bar { min-height: 44px; container-type: inline-size; display: flex; justify-content: safe center; gap: 8px; flex: none; min-width: 0; } .tools { display: flex; align-items: center; background: var(--panel); border-radius: 16px; padding: 5px; min-width: 0; flex-wrap: wrap; } .tools i { width: 1px; height: 20px; background: var(--line); margin: 0 5px; flex: none; }
  .tool { flex: none; width: 34px; height: 34px; border-radius: 11px; } .tool.on { background: var(--hover); color: var(--text); } .tool:disabled { opacity: .35; }
  .watch { height: 44px; border-radius: 16px; flex: none; background: var(--sky); color: var(--on-sky); } .watch:hover { background: var(--sky-ring); color: var(--on-sky); } @container (max-width: 710px) { .watch { padding: 0 14px; } .watch span { display: none; } }
</style>
