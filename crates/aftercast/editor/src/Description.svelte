<script>
  // Description: the project's README, which is what YouTube shows under the video, as it
  // is written and as it reads once its chapters and links are filled in.
  import { onMount } from "svelte";
  import { app, loadPublish, publish, toast } from "./core.svelte.js";

  onMount(loadPublish);
  let B = $derived(app.Pub);
  let mode = $state("write"), busy = $state(false);
  const save = e => { if (e.target.value !== B.readme) publish("readme", { text: e.target.value }); };
  async function send() { busy = true; if (await publish("push", {})) toast("The description is on YouTube."); busy = false; }
</script>

{#if !B}
  <div class="empty">…</div>
{:else}
  <div class="row" style="margin-bottom:10px">
    <div class="seg"><button aria-pressed={mode === "write"} onclick={() => (mode = "write")}>Write</button><button aria-pressed={mode === "read"} onclick={() => (mode = "read")}>As it reads</button></div>
    {#if B.video_id}<button class="btn small" class:primary={!B.pushed && !B.error} disabled={busy || B.pushed || !!B.error} title="Put this description under the video on YouTube" onclick={send}>{B.pushed ? "On YouTube" : busy ? "Sending" : "Send to YouTube"}</button>{/if}
  </div>
  {#if B.error}<p class="note bad">{B.error}</p>{/if}
  {#if mode === "write"}
    <textarea class="readme mono" spellcheck="false" aria-label="README" value={B.readme} onchange={save} onblur={save}></textarea>
    <p class="note">Kept when you leave the box. <code>{"{{ chapters_block }}"}</code> and the like are filled in when it is read.</p>
  {:else}
    <pre class="lines">{B.description ?? ""}</pre>
    {#if B.chars != null}<p class="note">{B.chars} of 5000 characters</p>{/if}
  {/if}
{/if}
