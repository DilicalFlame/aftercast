<script>
  // Which scene is on, and what shows on it.
  import Icon from "../ui/Icon.svelte";
  import { go } from "../shell/shell.svelte.js";
  import { L, tell } from "./live.svelte.js";
  import { parts } from "./scene.js";
</script>

<section>
  <div class="head"><h2>On screen</h2><button class="edit" onclick={() => go("overlays")}><Icon name="layers" size={15} />Edit scenes</button></div>
  <div class="set" role="radiogroup" aria-label="Scene">
    {#each L.v.obs.scenes as s}<button role="radio" aria-checked={s === L.v.state.scene} onclick={() => tell("scene", { name: s })}>{s}</button>{:else}<p class="dim">Shows when OBS is open</p>{/each}
  </div>
  {#if L.v.obs.scenes.length}
    <div class="set shown">
      {#each parts(L.v, tell) as p (p.name)}<button aria-pressed={p.on} title={p.on ? "Shown. Press to hide it" : "Hidden. Press to show it"} onclick={p.flip}>{#if !p.on}<Icon name="eyeoff" size={14} />{/if}{p.name}</button>{/each}
    </div>
  {/if}
</section>

<style>
  .head { display: flex; align-items: center; justify-content: space-between; margin-bottom: 10px; } h2 { font-size: 19px; }
  .edit { display: flex; align-items: center; gap: 8px; font-size: 13.5px; font-weight: 500; height: 30px; padding: 0 8px; border-radius: 9px; color: var(--dim); } .edit:hover { background: var(--raised); color: var(--text); }
  .set { display: flex; flex-wrap: wrap; gap: 6px; } .shown { margin-top: 14px; }
  .set button { height: 32px; min-height: 0; padding: 0 13px; border-radius: 16px; font-size: 14px; font-weight: 500; background: var(--panel); color: var(--dim); display: inline-flex; align-items: center; gap: 7px; max-width: 100%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .set button:hover { color: var(--text); background: var(--raised); }
  .set [aria-checked="true"], .set [aria-checked="true"]:hover { background: var(--text); color: var(--page); font-weight: 600; }
  .shown [aria-pressed="true"] { background: var(--raised); color: var(--text); font-weight: 600; } .shown [aria-pressed="true"]:hover { background: var(--hover); }
  .shown [aria-pressed="false"] { background: none; box-shadow: inset 0 0 0 1px var(--line); color: var(--faint); }
</style>
