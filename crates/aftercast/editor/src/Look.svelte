<script>
  // Appearance: the Hindi typeface, the size and spacing of the transcript, the accent.
  import { look, LOOK, FONTS, ACCENTS, paintLook } from "./core.svelte.js";
  function set(change) { Object.assign(look, change); localStorage.setItem("look", JSON.stringify(look)); paintLook(); }
</script>

<div class="h">Hindi font</div>
<div class="fonts">
  {#each FONTS as [name]}
    <button aria-current={look.font === name} onclick={() => set({ font: name })}><span>{name === "Nirmala UI" ? "System" : name}</span><span style:font-family={JSON.stringify(name)}>स्पष्ट और सुंदर</span></button>
  {/each}
</div>
<div class="field"><label for="looksize">Text size<b>{look.size} px</b></label><input type="range" id="looksize" min="13" max="26" step="1" value={look.size} aria-label="Text size" oninput={e => set({ size: +e.target.value })}></div>
<div class="field"><label for="lookgap">Line spacing<b>{(+look.gap).toFixed(1)}</b></label><input type="range" id="lookgap" min="1.4" max="2.6" step="0.1" value={look.gap} aria-label="Line spacing" oninput={e => set({ gap: +e.target.value })}></div>
<div class="foot">
  <div class="sw">{#each ACCENTS as c}<button style:background={c} aria-pressed={look.accent === c} aria-label="Accent {c}" onclick={() => set({ accent: c })}></button>{/each}</div>
  <button class="tx" onclick={() => set(LOOK)}>Reset</button>
</div>
