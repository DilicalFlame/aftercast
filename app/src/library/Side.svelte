<script>
  // The chosen one, large, with where it is from; or what can be done with several.
  import { api } from "../lib/api.js";
  import { clock } from "../lib/time.js";
  import { go } from "../shell/shell.svelte.js";
  import Icon from "../ui/Icon.svelte";
  import { menu } from "../ui/Menu.svelte";
  import { bars, COLOURS, colour, name, stars, terms } from "./assets.js";
  let { picked, projects, use, called, writing = $bindable(), caption, remove, onmove, open, tag } = $props();
  let a = $derived(picked.length === 1 ? picked[0] : null), id = $derived(a?.id), used = $state.raw(null), put = $state();
  $effect(() => { used = null; const me = id; if (me) api("/api/assets/used?id=" + me).then(got => { if (me === id) used = got.projects; }, () => {}); });
  const keep = v => { if (a.start != null && (v.currentTime < a.start - 0.2 || v.currentTime >= a.end)) v.currentTime = a.start; };
  const focus = el => { el.focus(); el.select(); };
  function typed(e) { if (e.key === "Enter") { e.preventDefault(); e.target.blur(); } else if (e.key === "Escape") { e.stopPropagation(); e.target.value = a.caption ?? ""; writing = false; } }
  const SITES = { openverse: "Openverse", "nasa-images": "NASA", "nasa-videos": "NASA", nasa: "NASA", archive: "Internet Archive", wikimedia: "Wikimedia", freesound: "Freesound", pixabay: "Pixabay" };
  const site = s => SITES[s] ?? SITES[s.split("-")[0]] ?? s;
</script>

<aside aria-label="The chosen one">
  {#if a}
    {#key a.id}
      {#if a.kind === "audio"}<div class="big sound">{#each bars(a.id) as h}<i style:height="{h}%"></i>{/each}</div><audio src="/asset/file/{a.id}" controls></audio>
      {:else if a.kind === "video"}<video class="big" src="/asset/file/{a.id}" controls muted autoplay playsinline onloadedmetadata={e => keep(e.target)} ontimeupdate={e => keep(e.target)}></video>
      {:else}<button class="see" title="Open the file" onclick={() => open(a)}><img class="big" src="/asset/file/{a.id}" alt=""></button>{/if}
      {#if writing}<textarea class="txt" rows="3" aria-label="What it shows" {@attach focus} value={a.caption ?? ""} onkeydown={typed} onblur={e => writing && caption(a, e.target.value)}></textarea>
      {:else if a.kind === "audio"}<h2>{name(a)}</h2>
      {:else}<button class="says" title="Change what it says" onclick={() => (writing = true)}><h2>{name(a)}</h2></button>{/if}
      <div class="marks"><span role="group" aria-label="Stars">{#each [1, 2, 3, 4, 5] as n}<button class:on={stars(a) >= n} title="{n} of five" aria-label="{n} stars" onclick={() => tag(a, stars(a) === n ? 0 : n, colour(a))}>★</button>{/each}</span><span role="group" aria-label="Colour">{#each Object.entries(COLOURS) as [c, v]}<button class="dot" class:on={colour(a) === c} title={c} aria-label={c} aria-pressed={colour(a) === c} onclick={() => tag(a, stars(a), colour(a) === c ? "" : c)}><i style:background={v}></i></button>{/each}</span></div>
      <p title={a.license}>{terms(a.license, a.free)}</p>
      {#if projects.length}<button class="btn next" bind:this={put} onclick={e => (projects.length > 1 ? menu(e, projects.map(p => [p.title, () => use(a, p)]), { under: put }) : use(a, projects[0]))}><Icon name="plus" size={18} /><span>{projects.length > 1 ? "Use it in" : `Use in ${projects[0].title}`}</span></button>{/if}
      <dl>
        <div><dt>Kept in</dt><dd><button onclick={onmove} title={a.branch}>{called(a.branch) || "The top"}<Icon name="down" size={14} /></button></dd></div>
        {#if a.source}<div><dt>From</dt><dd>{#if a.page}<a href={a.page} target="_blank" rel="noreferrer">{site(a.source)}</a>{:else}{site(a.source)}{/if}</dd></div>{/if}
        {#if a.author}<div><dt>Made by</dt><dd title={a.author}>{a.author}</dd></div>{/if}
        {#if a.len}<div><dt>Lasts</dt><dd>{clock(a.len)}</dd></div>{/if}
        {#if a.w}<div><dt>Size</dt><dd>{a.w} by {a.h}</dd></div>{/if}
        <div><dt>Used in</dt><dd>{#if used?.length}{#each used as p}<button class="link" onclick={() => go(`editor/${encodeURIComponent(p)}`)}>{p}</button>{/each}{:else}{used ? "Nothing yet" : ""}{/if}</dd></div>
      </dl>
    {/key}
  {:else}
    <h2 class="many">{picked.length} chosen</h2>
    <div class="few">{#each picked.slice(0, 12) as x (x.id)}<span>{#if x.thumb}<img src="/asset/thumb/{x.id}" alt="" class:frames={x.kind === "video" && x.len}>{:else}<Icon name={x.kind === "audio" ? "music" : "pic"} />{/if}</span>{/each}</div>
    <button class="btn raised" onclick={onmove}><Icon name="folder" size={18} />Move to another folder</button>
    <button class="btn" onclick={() => remove(picked)}><Icon name="trash" size={18} />Delete them</button>
  {/if}
</aside>

<style>
  aside { width: 284px; flex: none; overflow: auto; scrollbar-width: none; padding: 3px 0 24px; } .big { display: block; width: 100%; max-height: 300px; min-height: 120px; object-fit: contain; border-radius: 16px; background: #000; } img.big { background: var(--panel); } .see { display: block; width: 100%; min-height: 0; padding: 0; }
  .sound { height: 170px; background: var(--panel); display: flex; align-items: center; gap: 3px; padding: 26px 22px; } .sound i { flex: 1; border-radius: 2px; background: var(--marigold); } audio { width: 100%; height: 40px; margin-top: 10px; }
  .says { display: block; text-align: left; min-height: 0; width: calc(100% + 12px); margin: 8px -6px 0; padding: 4px 6px; border-radius: 10px; } .says:hover { background: var(--panel); } h2 { font-size: 21px; line-height: 1.25; overflow-wrap: anywhere; display: -webkit-box; -webkit-line-clamp: 5; line-clamp: 5; -webkit-box-orient: vertical; overflow: hidden; } h2:not(.says h2) { margin-top: 12px; } textarea { margin-top: 10px; resize: vertical; }
  p { color: var(--dim); font-size: 14.5px; margin: 4px 0 14px; } .btn { max-width: 100%; } .btn span { overflow: hidden; text-overflow: ellipsis; }
  .marks { display: flex; justify-content: space-between; margin: 8px 0 2px; } .marks span { display: flex; align-items: center; } .marks button { min-height: 0; padding: 2px 3px; font-size: 19px; line-height: 1.2; color: var(--line); } .marks .on { color: var(--marigold); } .dot { width: 26px; height: 26px; display: grid; place-items: center; border-radius: 50%; } .dot i { width: 13px; height: 13px; border-radius: 50%; } .dot.on { box-shadow: inset 0 0 0 2px var(--text); }
  dl { margin: 14px 0 0; } dl div { display: flex; justify-content: space-between; gap: 16px; padding: 6px 0; font-size: 15px; } dt { color: var(--dim); flex: none; } dd { margin: 0; min-width: 0; text-align: right; font-weight: 600; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; } dd button { min-height: 0; font-weight: 600; display: inline-flex; align-items: center; gap: 6px; } dd button:hover, a:hover { color: var(--marigold-text); } .link { display: block; max-width: 100%; overflow: hidden; text-overflow: ellipsis; margin-left: auto; } a { color: inherit; text-decoration: none; }
  .many { margin: 6px 0 12px; } .few { display: grid; grid-template-columns: repeat(3, 1fr); gap: 6px; margin-bottom: 16px; } .few span { position: relative; aspect-ratio: 1; border-radius: 10px; overflow: hidden; background: var(--panel); display: grid; place-items: center; color: var(--dim); } .few img { position: absolute; width: 100%; height: 100%; object-fit: cover; } .few .frames { width: 300%; left: -100%; max-width: none; }
</style>
