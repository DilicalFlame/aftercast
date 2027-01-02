<script>
  // The file that was made: played here where it can be, and what to do with it.
  import { api, fail } from "../core.svelte.js";
  import Icon from "../../ui/Icon.svelte";
  import { bytes } from "./ask.js";
  import Out from "./Out.svelte";
  let { id, shorts, again } = $props();
  let file = $state.raw(null), cannot = $state(false), at = Date.now();
  api("api/out", { what: id }).then(f => (file = f), fail); // svelte-ignore state_referenced_locally
  const open = how => api("api/out", { what: id, open: how }).catch(fail);
  let name = $derived(file?.path.split(/[\\/]/).pop() ?? ""), kind = $derived(name.split(".").pop()), url = $derived(`media/last/${id}?v=${at}`);
  let many = $derived(kind === "wav" && /[\\/]tracks[^\\/]*[\\/][^\\/]+$/.test(file?.path ?? ""));
  let pictures = $derived(kind === "png" && /[\\/]pictures[\\/]/.test(file?.path ?? "")), processor = $derived(/libx|svt|vpx/.test(file?.encoder ?? ""));
  let gave = $derived(file?.warnings?.find(w => w.startsWith("the graphics card")));
</script>

{#if file}
  {#if many || cannot || pictures}<p>{many ? "Each track is a file in the folder" : kind === "png" ? "Each frame is a file in the folder" : "This player does not play it. Play it in your own, or go on with it in another program"}</p>
  {:else if ["png", "gif"].includes(kind)}<img src={url} alt="">
  {:else if ["m4a", "mp3", "wav", "flac"].includes(kind)}<audio controls src={url} onerror={() => (cannot = true)}></audio>
  {:else}<!-- svelte-ignore a11y_media_has_caption --><video controls src={url} onerror={() => (cannot = true)} onloadedmetadata={e => { if (!e.target.videoWidth) cannot = true; }}></video>{/if}
  <p title={file.path}>{many || kind === "png" ? "" : kind.toUpperCase() + ", "}{bytes(file.bytes)}</p>
  {#if gave}<p>The graphics card did not manage it, so it was made another way{processor ? ": by the processor" : ""}</p>{/if}
{/if}
<Out />
<div class="after">
  <button onclick={() => open("play")}><Icon name="play" />Play it in your player</button>
  {#if shorts}<button onclick={shorts}><Icon name="phone" />Make shorts from it</button>{/if}
  <button onclick={again}><Icon name="redo" />Export again</button>
</div>

<style>
  video, img { display: block; width: 100%; max-height: 168px; object-fit: contain; border-radius: 14px; background: #000; margin-bottom: 10px; } audio { width: 100%; margin-bottom: 10px; } p { margin: 0 2px 10px; color: var(--dim); }
  .after button { display: flex; align-items: center; gap: 12px; width: 100%; height: 44px; padding: 0 12px; margin-bottom: 4px; border-radius: 13px; font-weight: 600; } .after button:hover { background: var(--raised); }
</style>
