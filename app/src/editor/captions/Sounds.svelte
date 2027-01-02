<script>
  // In Check: what is heard that is not speech, to be written down for those who cannot hear it.
  import Choose from "../../ui/Choose.svelte";
  import Icon from "../../ui/Icon.svelte";
  import { api, app, change, clock, fail, load, playSpan, start, toEdit } from "../core.svelte.js";
  let all = $derived(app.P.sounds), busy = $derived(app.job?.running && app.job.kind === "sounds");
  const take = (list, leave = false) => change("api/sounds/take", { at: list.map(s => s.start), leave });
  const language = v => api("api/settings", { sound_words: v }).then(load, fail);
</script>

<div class="ghead">Sounds<small>{all?.length ?? ""}</small>
  {#if all}<span class="in" title="The language they are written in, in this series"><Choose label="Written in" value={app.P.sound_words === "hi" ? "hi" : "en"} options={[["en", "In English"], ["hi", "In Hindi"]]} pick={language} /></span>{/if}
  {#if all?.length > 1}<button class="quiet" onclick={() => take(all)}>Write all</button>{/if}</div>
{#if !all}<button class="quiet strong look" disabled={app.job?.running} title="Laughter, applause, music, a door, rain. On this computer" onclick={() => start("api/sounds")}><Icon name="vol" size={16} />{busy ? "Listening" : "Look for sounds"}</button>{/if}
{#each all ?? [] as s (s.start + s.kind)}
  <div class="prow"><time>{clock(toEdit(s.start), 0)}</time><span class="grow say">{s.text}</span>
    <button class="go" aria-label="Play it" title="Play it" onclick={() => playSpan(Math.max(0, s.start - 0.5), Math.min(s.end, s.start + 6))}><Icon name="play" size={16} /></button>
    <button class="quiet" title="Not written down, and not offered again" onclick={() => take([s], true)}>Leave</button><button class="quiet strong" title="It becomes a line, and a caption" onclick={() => take([s])}>Write</button></div>
{/each}

<style>
  .in { font-size: 14px; } .in :global(.choose) { height: 30px; font-weight: 500; } .look { margin-left: 2px; }
  .prow span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: 16px; } .go { width: 32px; height: 32px; border-radius: 10px; display: grid; place-items: center; color: var(--dim); } .go:hover { background: var(--hover); color: var(--text); }
</style>
