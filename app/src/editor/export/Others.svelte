<script>
  // The timeline for another editor: a folder with its file, its media and what does not go along;
  // and a timeline of theirs taken in.
  import { api, app, fail, load, tab, toast } from "../core.svelte.js";
  import Icon from "../../ui/Icon.svelte";
  const TO = [["otio", "Premiere Pro", "An OpenTimelineIO file, which Premiere reads from version 25.6"], ["fcpxml", "DaVinci Resolve", "With levels, places and fades"], ["fcpxml", "Final Cut Pro", "With levels, places and fades"], ["edl", "Another one", "An edit list for each track: cuts and dissolves"]];
  let busy = $state(""), made = $state.raw(null), picker;
  async function write(to, name) {
    busy = name; made = null;
    try { made = { ...(await api("api/exchange", { to })), to, name }; } catch (e) { fail(e); }
    busy = "";
  }
  async function take(files) {
    if (!files.length) return;
    try {
      const { lost } = await api("api/exchange/read", { file: (await tab.paths(files))[0] });
      await load(); app.Q = await api("api/seq");
      toast(lost.length ? `The timeline is here. ${lost.length} ${lost.length > 1 ? "things" : "thing"} could not be read: ${lost[0]}` : "The timeline is here. Undo brings back the one before.");
    } catch (e) { fail(e); }
    picker.value = "";
  }
</script>

<div class="chips">{#each TO as [to, name, about] (name)}<button title={about} aria-pressed={made?.name === name || busy === name} disabled={!!busy} onclick={() => write(to, name)}>{name}</button>{/each}</div>
{#if made}
  <p>{made.lost.length ? "All of it is there but this:" : "All of it is there"}</p>
  {#if made.lost.length}<ul>{#each made.lost as l}<li title={l}>{l}</li>{/each}</ul>{/if}
  <button class="quiet strong" onclick={() => api("api/exchange", { to: made.to, open: true }).catch(fail)}><Icon name="folder" size={18} />Show the folder</button>
{:else}<p>{busy ? "Putting the files together" : "A folder with the timeline, its files, and a list of what does not go along"}</p>{/if}
<button class="quiet strong" title="An .otio file takes the place of this timeline" onclick={() => picker.click()}><Icon name="down" size={18} />Take one in</button>
<input type="file" accept=".otio" hidden bind:this={picker} onchange={() => take(picker.files)}>

<style>
  .chips { margin: 0 -4px 8px; gap: 4px; flex-wrap: wrap; } .chips button { height: 34px; padding: 0 13px; } p { margin: 0 2px 8px; color: var(--dim); font-size: 14.5px; }
  ul { list-style: none; margin: 0 0 8px; padding: 8px 14px; border-radius: 14px; background: var(--raised); max-height: 132px; overflow-y: auto; font-size: 14.5px; } li { padding: 3px 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; } .quiet { margin-left: -8px; }
</style>
