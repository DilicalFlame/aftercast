<script>
  // A recording of sound made a video, three ways.
  import { app } from "./core.svelte.js";
  import { planBoard } from "./seq.svelte.js";
  import { cover, loadCover, withCover, withPicture } from "./cover.svelte.js";
  import { tint } from "../lib/projects.js";
  import Ring from "../ui/Ring.svelte";
  import Icon from "../ui/Icon.svelte";
  loadCover();
  let busy = $state(false);
  const use = async () => { busy = true; await withCover(); busy = false; };
</script>

<div class="phead"><h2>Make it a video</h2></div>
<div class="three">
  <div class="way"><div class="art many"><i></i><i></i><i></i><i></i></div><b>Pictures for every line</b><p>Found in your library, then online</p>
    <button class="btn next bare" disabled={!!app.job?.running || !app.A?.claude} title={app.A?.claude ? "Claude plans them; you can change every one" : "Claude Code plans it, and it is not on this computer"} onclick={planBoard}>Find pictures</button></div>
  <div class="way"><div class="art own" style={tint(cover.colour)}><strong>{cover.number}</strong><span><Ring size={210} /></span></div><b>The cover</b><p>With the words as you say them</p>
    <button class="btn bare" disabled={busy} onclick={use}>Use the cover</button></div>
  <div class="way"><div class="art one"><Icon name="pic" size={46} /></div><b>One picture</b><p>It stays from beginning to end</p>
    <button class="btn bare" onclick={withPicture}>Choose a picture</button></div>
</div>

<style>
  .three { flex: 1; min-height: 0; overflow-y: auto; padding: 6px 20px 20px; display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 14px; }
  .way { border-radius: 22px; background: var(--raised); padding-bottom: 16px; display: flex; flex-direction: column; align-items: flex-start; } .way > :not(.art) { margin-left: 18px; }
  .way b { font: 700 19px var(--head); margin-top: 14px; } p { color: var(--dim); margin: 2px 0 12px; } .btn { margin-top: auto; } .btn:not(.next) { background: var(--hover); }
  .art { position: relative; overflow: hidden; width: 100%; flex: 1 1 110px; min-height: 84px; border-radius: 22px; }
  .many { display: grid; grid-template-columns: repeat(4, 1fr); gap: 3px; } .many i { background: var(--marigold); } .many i:nth-child(2) { background: var(--sky); } .many i:nth-child(3) { background: var(--moss); } .many i:nth-child(4) { background: var(--rose); }
  .own { background: var(--c); color: var(--on); padding: 14px 20px; } .own strong { font: 800 56px/1 var(--head); } .own span { position: absolute; right: -40px; top: -30px; color: var(--ring); }
  .one { background: var(--hover); color: var(--dim); display: grid; place-items: center; }
</style>
