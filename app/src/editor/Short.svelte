<script>
  // What only a short has, with nothing in hand in Video: how its picture is framed, its
  // colours, and how far it is. Layers are placed in Shorts.
  import { ui, keepVideo, show } from "./core.svelte.js";
  import Choose from "../ui/Choose.svelte";
  import Icon from "../ui/Icon.svelte";
  import Slide from "../ui/Slide.svelte";
  import Switch from "../ui/Switch.svelte";
  import { STAGES } from "./shorts/looks.js";
  let { it, recorded } = $props(); // recorded: there is a filmed picture to frame and colour
  const save = patch => keepVideo({ ...it, ...patch });
  let v = $derived(it.vertical), way = $derived(!v || v.off ? "wide" : v.layers?.length && !v.plain ? "layers" : v.fit ? "all" : "part");
  const frame = w => {
    if (w === "layers" && !v?.layers?.length) return place();
    const on = { ...(v ?? { x: 0.5 }), off: w === "wide" || undefined, fit: w === "all" || undefined, plain: (v?.layers?.length && w !== "layers") || undefined };
    save({ vertical: on });
  };
  const place = () => { ui.video = it.id; ui.board = false; show("videos"); };
  const grade = (k, n) => { const g = { ...it.grade, [k]: n / 100 }; save({ grade: Object.values(g).some(x => x !== 1) ? g : undefined }); };
  const COLOURS = [["brightness", "Brightness"], ["contrast", "Contrast"], ["saturation", "Colour"]];
</script>

<div class="set"><span>It is</span><Choose label="It is" value={it.stage ?? ""} options={STAGES} pick={s => save({ stage: s || undefined })} /></div>
<h3>Frame</h3>
<div class="chips">{#each [["part", "A part"], ["all", "All of it"], ["layers", "Layers"], ["wide", "Wide"]] as [w, name]}<button aria-pressed={way === w} onclick={() => frame(w)}>{name}</button>{/each}</div>
{#if way === "part"}<Slide label="Which part" value={Math.round((v.x ?? 0.5) * 100)} min={0} max={100} step={1} say={n => (n < 50 ? `${50 - n} left` : n > 50 ? `${n - 50} right` : "Middle")} onchange={n => save({ vertical: { ...v, x: n / 100 } })} />{/if}
{#if way === "layers"}<button class="quiet strong" onclick={place}><Icon name="layers" size={16} />Place them in Shorts</button>{/if}
{#if way !== "wide"}<Switch label="What phones cover" on={ui.safe} title="Words and faces inside the dashed line stay clear of the buttons of YouTube, Instagram and TikTok" set={on => { ui.safe = on; localStorage.setItem("safe", on ? "on" : "off"); }} />{/if}
{#if recorded}
  <h3>Colours</h3>
  {#each COLOURS as [k, name]}<Slide label={name} value={Math.round((it.grade?.[k] ?? 1) * 100)} min={0} max={200} step={1} say={n => n + "%"} onchange={n => grade(k, n)} />{/each}
{/if}

<style>
  h3 { font: 600 15.5px var(--ui); margin: 14px 0 2px; } .chips { margin: 4px -4px; } .chips button { padding: 0 11px; } .quiet { margin-left: -8px; }
</style>
