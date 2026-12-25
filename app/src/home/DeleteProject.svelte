<script>
  import { api, project } from "../lib/api.js";
  import { size, tint } from "../lib/projects.js";
  import { close as closeTab, fail, changed } from "../shell/shell.svelte.js";
  import Dialog from "../ui/Dialog.svelte";
  import Icon from "../ui/Icon.svelte";
  import Ring from "../ui/Ring.svelte";

  let { p, name, colour, close } = $props(); // the project, what it is called, its colour
  let bytes = $state(null), busy = $state(false);
  // svelte-ignore state_referenced_locally
  api("/api/projects/size?name=" + encodeURIComponent(p.name)).then(s => (bytes = s.bytes), fail);
  let goes = $derived([p.clips && (p.stream ? "What was kept of the stream" : "The recording"), (p.lines || p.cuts) && "the edit", p.shorts && `${p.shorts} ${p.shorts === 1 ? "short" : "shorts"}`].filter(Boolean));
  let words = $derived(goes.length ? (goes.length > 1 ? goes.slice(0, -1).join(", ") + " and " + goes.at(-1) : goes[0]) + (goes.length > 1 || p.shorts > 1 ? " go." : " goes.") : "Nothing is in it yet.");
  async function away() {
    busy = true;
    try {
      await api("/api/projects/delete", { name: p.name });
      closeTab("editor/" + p.name); closeTab("session/" + p.name); changed(); close();
    } catch (e) { fail(e); busy = false; }
  }
</script>

<Dialog label="Delete {name}" width={620} {close}>
  <div class="all">
    <h2>Delete {name}?</h2>
    <div class="what">
      <div class="pic" style={tint(colour)}>{#if p.cover}<img src="{project(p.name)}/media/cover?v={p.touched}" alt="">{:else}<Ring size={130} />{/if}</div>
      <div><p>{words[0].toUpperCase() + words.slice(1)}{bytes > 2 ** 20 ? ` ${size(bytes)} comes back.` : ""}</p>
        <small>{p.stream ? "What you sent to YouTube stays there, and so does OBS's own recording. " : "A recording kept somewhere else stays there. "}Deleting cannot be taken back.</small></div>
    </div>
    <div class="foot">
      <!-- svelte-ignore a11y_autofocus -->
      <button class="btn raised bare" autofocus onclick={close}>Keep it</button>
      <button class="btn stop" disabled={busy} onclick={away}><Icon name="trash" />Delete</button>
    </div>
  </div>
</Dialog>

<style>
  .all { padding: 27px 32px 26px; }
  h2 { font-size: 28px; padding-right: 50px; margin-bottom: 38px; }
  .what { display: grid; grid-template-columns: 150px 1fr; gap: 22px; min-height: 130px; }
  .pic { height: 96px; border-radius: 14px; overflow: hidden; background: var(--c); color: var(--ring); display: grid; place-items: center; } img { width: 100%; height: 100%; object-fit: cover; }
  p { font-size: 17px; font-weight: 500; line-height: 24px; margin: 3px 0 8px; } small { font-size: 14px; color: var(--dim); }
  .foot { display: flex; justify-content: flex-end; gap: 8px; margin-top: 26px; }
</style>
