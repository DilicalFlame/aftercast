<script>
  // The exports of every project, in the top bar: what runs, what comes next, and whether the
  // computer is switched off after the last one.
  import { api } from "../lib/api.js";
  import Dialog from "../ui/Dialog.svelte";
  import Icon from "../ui/Icon.svelte";
  import Switch from "../ui/Switch.svelte";
  import { shell, go, fail } from "./shell.svelte.js";

  const OPEN = ["waiting", "running", "paused"];
  let L = $state.raw(null), box = $state(), me = $state(), open = $state(false), x = $state(0), held = $state(0), over = $state(0);
  let todo = $derived(L?.jobs.filter(j => OPEN.includes(j.state)) ?? []), ended = $derived(L?.jobs.filter(j => !OPEN.includes(j.state)).toReversed() ?? []);
  let far = $derived(todo.length ? todo.reduce((s, j) => s + j.fraction, 0) / todo.length : 0), runs = $derived(todo.some(j => j.state === "running"));

  const keep = got => (L = got);
  const look = () => api("/api/jobs").then(keep, () => {});
  $effect(() => { // often while something is made, else now and then: the terminal adds to it too
    let on = true, timer; const again = async () => { await look(); if (on) timer = setTimeout(again, todo.length || open || L?.off_in != null ? 1000 : 6000); };
    again(); return () => { on = false; clearTimeout(timer); };
  });
  const act = (id, what) => api("/api/jobs", { id, act: what }).then(keep, fail);
  const folder = id => api("/api/jobs", { id, open: true }).then(keep, fail);
  const before = e => { open = e.newState === "open"; if (open) { x = Math.max(8, innerWidth - me.getBoundingClientRect().right - 40); look(); } };
  const say = j => ({ running: `${Math.round(j.fraction * 100)}%`, waiting: j.again ? "Begins again" : "Waiting", paused: "Held back", done: "Done", failed: j.error?.split("\n")[0] ?? "Failed", stopped: "Stopped" })[j.state];
  const drop = j => { if (held && held !== j.id) act(held, { before: j.id }); held = over = 0; };
</script>

<svelte:window onblur={() => open && box.hidePopover()} />
<button bind:this={me} class="tool" popovertarget="exports" title={todo.length ? `Exports: ${todo.length} to go` : "Exports"} aria-label="Exports"><Icon name="up" />{#if todo.length}<i class={{ runs }} style:--far="{far * 360}deg"></i>{/if}</button>

<div id="exports" popover="auto" bind:this={box} style:right="{x}px" onbeforetoggle={before}>
  <header><h2>Exports</h2>{#if todo.length}<button onclick={() => act(0, L.paused ? "go" : "pause")}><Icon name={L.paused ? "play" : "pause"} size={15} />{L.paused ? "Go on" : "Pause"}</button>{/if}<button onclick={() => { box.hidePopover(); shell.over = { kind: "export" }; }}><Icon name="plus" size={15} />Add</button></header>
  <div class="list">
    {#each todo as j (j.id)}
      <div class={["job", { over: over === j.id }]} role="listitem" draggable="true" ondragstart={() => (held = j.id)} ondragend={() => (held = over = 0)} ondragover={e => { e.preventDefault(); over = j.id; }} ondrop={e => { e.preventDefault(); drop(j); }}>
        <button class="name" title="Open {j.title}" onclick={() => { box.hidePopover(); go(`editor/${j.project}/export`); }}><b>{j.title}</b><small>{j.preset}{j.video === "full" ? "" : ", a short or clip"}</small></button>
        <span>{say(j)}</span>
        {#if j.state === "paused"}<button class="do" title="Go on" aria-label="Go on with {j.title}" onclick={() => act(j.id, "go")}><Icon name="play" size={16} /></button>{:else}<button class="do" title={j.state === "running" ? "Hold it back. It begins again after" : "Hold it back"} aria-label="Hold {j.title} back" onclick={() => act(j.id, "pause")}><Icon name="pause" size={16} /></button>{/if}
        <button class="do" title="Stop it" aria-label="Stop {j.title}" onclick={() => act(j.id, "stop")}><Icon name="close" size={16} /></button>
        {#if j.state === "running"}<i style:width="{j.fraction * 100}%"></i>{/if}
      </div>
    {:else}<p>{ended.length ? "Nothing waits" : "What you export shows here, from every project"}</p>{/each}
    {#if ended.length}
      <div class="past"><span>Ended</span><button onclick={() => act(0, "clear")}>Clear</button></div>
      {#each ended as j (j.id)}
        <div class="job" role="listitem"><button class="name" title="Open {j.title}" onclick={() => { box.hidePopover(); go(`editor/${j.project}/export`); }}><b>{j.title}</b><small>{j.preset}</small></button>
          <span class={j.state} title={j.error}>{say(j)}</span>
          {#if j.state === "done"}<button class="do" title="Show the file" aria-label="Show the file of {j.title}" onclick={() => folder(j.id)}><Icon name="folder" size={16} /></button>{:else}<button class="do" title="Once more" aria-label="Once more: {j.title}" onclick={() => act(j.id, "go")}><Icon name="redo" size={16} /></button>{/if}
          <button class="do" title="Off the list" aria-label="Take {j.title} off the list" onclick={() => act(j.id, "clear")}><Icon name="close" size={16} /></button></div>
      {/each}
    {/if}
  </div>
  <footer><Switch label="Switch the computer off after the last one" on={!!L?.then_off} set={v => act(0, { off: v })} /></footer>
</div>

{#if L?.off_in != null}
  <Dialog label="The computer is switched off" width={480} plain close={() => act(0, { off: false })}>
    <div class="off"><h2>Everything is exported</h2><p>The computer is switched off in {L.off_in} {L.off_in === 1 ? "second" : "seconds"}.</p><button class="btn big next" onclick={() => act(0, { off: false })}>Leave it on</button></div>
  </Dialog>
{/if}

<style>
  .tool { position: relative; } .tool i { position: absolute; right: 4px; top: 4px; width: 11px; height: 11px; border-radius: 50%; background: var(--dim); border: 2px solid var(--ink); } .tool i.runs { background: conic-gradient(var(--marigold) var(--far), var(--faint) 0); }
  #exports { position: fixed; inset: 46px auto auto; margin: 0; border: 0; padding: 14px 8px 8px; width: 420px; max-height: min(560px, calc(100vh - 60px)); overflow: hidden; border-radius: 18px; background: var(--raised); color: var(--text); box-shadow: 0 14px 44px #0008; left: auto; }
  #exports:popover-open { display: flex; flex-direction: column; }
  header { display: flex; align-items: center; gap: 4px; padding: 0 6px 8px 12px; } h2 { font-size: 20px; flex: 1; } header button, .past button { display: flex; align-items: center; gap: 7px; height: 32px; padding: 0 11px; border-radius: 10px; font-weight: 600; font-size: 14px; } header button:hover, .past button:hover { background: var(--hover); }
  .list { flex: 1; min-height: 72px; overflow: auto; } .list > p { padding: 12px; color: var(--dim); }
  .job { position: relative; display: flex; align-items: center; gap: 2px; min-height: 50px; padding: 0 6px 0 12px; border-radius: 12px; overflow: hidden; } .job:hover { background: var(--hover); } .job.over { box-shadow: inset 0 2px var(--marigold); }
  .name { flex: 1; min-width: 0; display: grid; text-align: left; } .name b { font-weight: 600; } .name small { color: var(--dim); font-size: 13px; } .name b, .name small, .job > span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .job > span { max-width: 150px; color: var(--dim); font-size: 14px; font-variant-numeric: tabular-nums; margin-right: 4px; } .job > .failed { color: var(--red); }
  .do { width: 32px; height: 32px; border-radius: 10px; display: grid; place-items: center; color: var(--dim); flex: none; } .do:hover { background: var(--panel); color: var(--text); }
  .job > i { position: absolute; left: 0; bottom: 0; height: 3px; background: var(--marigold); transition: width .9s linear; }
  .past { display: flex; justify-content: space-between; align-items: center; padding: 8px 0 2px 12px; color: var(--dim); font-size: 14px; }
  footer { padding: 8px 12px 4px; border-top: 1px solid var(--line); margin-top: 6px; }
  .off { padding: 30px 32px 28px; display: grid; justify-items: start; gap: 12px; } .off h2 { flex: none; } .off p { font-size: 17px; font-variant-numeric: tabular-nums; } .off .btn { margin-top: 10px; }
</style>
