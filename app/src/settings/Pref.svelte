<script>
  // One setting: its name and its value, changed right there. `r` is [key, label, how] of pages.js.
  import Choose from "../ui/Choose.svelte";
  import Icon from "../ui/Icon.svelte";
  import Slide from "../ui/Slide.svelte";
  import Switch from "../ui/Switch.svelte";
  import Colour from "../overlays/Colour.svelte";
  import { L } from "../live/live.svelte.js";
  import { P, put } from "./prefs.svelte.js";

  let { r, lit = false } = $props();
  let key = $derived(r[0]), how = $derived(r[2] ?? {}), s = $derived(P.set[r[0]]);
  let typing = $state(false), more = $state(false), hearing = $state(false), row = $state();
  $effect(() => { if (lit && row) row.scrollIntoView({ block: "center" }); });

  const say = v => how.say?.(v) ?? (v === 0 && how.zero ? how.zero : [how.before, v.toLocaleString("en-US"), how.unit === "seconds" && v === 1 ? "second" : how.unit].filter(x => x != null && x !== "").join(" "));
  let options = $derived.by(() => {
    if (how.as === "scene") return names(L.v?.obs.scenes.length ? L.v.obs.scenes : P.obs?.names ?? []);
    if (how.as === "mic") return names(P.mics);
    if (s.kind === "choice" || Array.isArray(how.of?.[0])) return names(how.of ?? s.options);
    if (s.kind === "number") return [...new Set([...(how.of ?? []), s.value])].sort((a, b) => a - b).map(n => [n, say(n)]).concat([[NEW, "Another number"]]);
  });
  const NEW = {};
  // What is chosen now stays in the list, also when it is not there any more.
  function names(list) {
    const all = list.map(o => (Array.isArray(o) ? o : [o, o]));
    if (!all.some(o => o[0] === s.value)) all.unshift([s.value, s.value || how.none || "None"]);
    return all;
  }
  const pick = v => { if (v === NEW) typing = true; else if (v !== s.value) put(key, v); };
  async function typed(e) {
    const v = s.kind === "number" ? +e.target.value : e.target.value.trim();
    typing = false;
    if (v !== s.value && !(await put(key, v))) e.target.value = s.value;
  }
  const enter = e => { if (e.key === "Enter") e.target.blur(); else if (e.key === "Escape") { e.target.value = s.value; e.target.blur(); e.stopPropagation(); } };
  const start = el => { el.focus(); el.select?.(); };

  // Programs and patterns are kept as Windows and the engine know them, and shown as words.
  const shown = v => (how.as === "apps" ? v.replace(/\.exe$/i, "") : how.as === "words" ? v.replace(/^\(\?i\)/, "").replace(/\\(.)/g, "$1").replace(/ \?/g, " ").replaceAll("|", ", ") : v);
  const kept = v => (how.as === "apps" && !/\.exe$/i.test(v) ? v + ".exe" : how.as === "words" ? "(?i)" + v.replace(/[.*+?^${}()|[\]\\]/g, "\\$&") : v);
  function add(e) {
    const v = e.target.value.trim(); more = false;
    if (v && !s.value.includes(kept(v))) put(key, [...s.value, kept(v)]);
  }
  // A shortcut is pressed, not typed.
  function press(e) {
    if (!hearing) return;
    e.preventDefault(); e.stopPropagation();
    if (e.key === "Escape") { hearing = false; return; }
    if (["Control", "Alt", "Shift", "Meta"].includes(e.key)) return;
    const with_ = [e.ctrlKey && "Ctrl", e.altKey && "Alt", e.shiftKey && "Shift"].filter(Boolean);
    if (!with_.length && !/^F\d+$/.test(e.key)) return;
    hearing = false;
    put(key, [...with_, e.code.replace(/^(Key|Digit)/, "")].join("+"));
  }
</script>

<div class="pref" class:lit class:tall={s.kind === "list" || how.wide} data-key={key} bind:this={row} title={how.line ? null : s.help}>
  {#if how.as === "slide"}<Slide label={r[1]} value={s.value} min={s.min} max={s.max} step={s.step} {say} onchange={v => put(key, v)} />
  {:else if how.as === "colour"}<Colour label={r[1]} value={/^#[0-9a-f]{3}$/i.test(s.value) ? s.value.replace(/[0-9a-f]/gi, "$&$&") : s.value} set={v => put(key, v)} />
  {:else}
    <span class="name">{r[1]}{#if how.line}<small>{how.line}</small>{/if}</span>
    {#if s.kind === "bool"}<Switch hidden label={r[1]} on={s.value} set={v => put(key, v)} />
    {:else if s.kind === "list"}
      <div class="many">
        {#each s.value as v, i (v)}<span title={v}>{shown(v)}<button aria-label="Take {shown(v)} away" title="Take it away" onclick={() => put(key, s.value.filter((_, j) => j !== i))}><Icon name="close" size={12} /></button></span>{/each}
        {#if more}<input class="txt" use:start aria-label={how.add ?? "Another one"} placeholder={how.add} onkeydown={enter} onblur={add}>{:else}<button class="add" title={how.add ?? "Another one"} aria-label="{r[1]}: add one" onclick={() => (more = true)}><Icon name="plus" size={15} /></button>{/if}
      </div>
    {:else if how.as === "hotkey"}
      <button class="combo" class:hearing title="Click, then press the new keys" onclick={() => (hearing = !hearing)} onkeydown={press} onblur={() => (hearing = false)}>{#if hearing}Press the keys{:else}{#each s.value.split("+") as k}<kbd>{k}</kbd>{:else}None{/each}{/if}</button>
    {:else if options && !typing && (options.length > 1 || s.kind === "number")}<Choose label={r[1]} value={s.value} {options} {pick} />
    {:else if typing}<input class="value" type="number" min={s.min} max={s.max} step={s.step < 1 ? "any" : 1} value={s.value} aria-label={r[1]} use:start onkeydown={enter} onblur={typed}>
    {:else}<input class="value" value={s.value} aria-label={r[1]} placeholder={how.none ?? "None"} spellcheck="false" onkeydown={enter} onblur={typed}>{/if}
  {/if}
</div>

<style>
  .pref { min-height: 54px; display: flex; align-items: center; gap: 18px; border-top: 1px solid var(--line); }
  .pref > :global(label), .pref > :global(div:only-child) { flex: 1; } .pref:first-child { border-top-color: transparent; }
  .name { flex: 1; min-width: 0; font-weight: 500; padding: 8px 0; } small { display: block; color: var(--dim); font-size: 13.5px; font-weight: 400; margin-top: 1px; }
  .pref :global(.choose) { margin-right: -8px; min-width: 0; }
  .value { field-sizing: content; min-width: 60px; max-width: 62%; height: 34px; padding: 0 10px; margin-right: -10px; border: 0; border-radius: 10px; background: none; color: var(--text); font: 600 15px var(--ui); text-align: right; outline: 0; text-overflow: ellipsis; user-select: text; }
  .value:hover { background: var(--raised); } .value:focus { background: var(--raised); box-shadow: 0 0 0 2px var(--marigold); } .value::placeholder { color: var(--dim); opacity: 1; }
  .value::-webkit-inner-spin-button { display: none; }
  .tall { display: block; padding-bottom: 14px; } .tall .name { display: block; } .tall .value { width: 100%; max-width: none; margin: 0; text-align: left; background: var(--raised); height: 38px; }
  .many { display: flex; flex-wrap: wrap; gap: 6px; } .many > span { display: inline-flex; align-items: center; gap: 3px; height: 32px; padding: 0 4px 0 12px; border-radius: 11px; background: var(--raised); font-weight: 600; font-size: 14px; }
  .many button { min-height: 0; width: 24px; height: 24px; border-radius: 8px; display: grid; place-items: center; color: var(--dim); } .many button:hover { background: var(--hover); color: var(--text); }
  .many .add { width: 34px; height: 32px; border-radius: 11px; background: var(--raised); } .many .txt { width: 150px; height: 32px; padding: 0 10px; border-radius: 11px; }
  .combo { display: flex; gap: 4px; padding: 4px; margin-right: -4px; border-radius: 11px; font-weight: 600; } .combo:hover { background: var(--raised); } .hearing { color: var(--marigold-text); padding: 4px 10px; }
  kbd { min-width: 28px; height: 27px; padding: 0 8px; border-radius: 8px; background: var(--raised); font: 600 13px var(--ui); display: grid; place-items: center; } .combo:hover kbd { background: var(--hover); }
  .lit { animation: lit 1.8s; } @keyframes lit { 0%, 60% { box-shadow: 0 0 0 3px var(--marigold); border-radius: 12px; } }
</style>
