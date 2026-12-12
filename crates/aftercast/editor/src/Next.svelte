<script>
  // What there is to do next on this project: one button that takes you there.
  import { tick } from "svelte";
  import { app, ui, show, q } from "./core.svelte.js";

  let finds = $derived(app.P?.items?.filter(x => x.kind !== "mark").length ?? 0);
  let step = $derived.by(() => {
    const P = app.P;
    if (!P?.ready) return ui.view === "prepare" ? null : ["Prepare it", "Write the lines down and find what to cut", () => show("prepare")];
    if (P.lines_stale || P.audio_stale) return ui.view === "prepare" ? null : ["Prepare again", "Something changed since it was prepared", () => show("prepare")];
    if (finds && !(ui.view === "edit" && ui.tab === "review")) return [`Check ${finds} find${finds > 1 ? "s" : ""}`, "Retakes, false starts and long pauses: cut them or pass", () => { show("edit"); ui.tab = "review"; }];
    if (!finds && !P.picture && app.Q && !app.Q.seq.clips.length && app.A?.claude) return ["Add pictures", "Ask Claude for a storyboard over your voice", storyboard];
    return null;
  });
  async function storyboard() {
    show("edit"); ui.tab = "assistant"; await tick();
    const box = q("#askbox"); if (!box) return;
    box.value = "Plan a storyboard and soundboard for this, and show it to me before building it.";
    box.dispatchEvent(new Event("input", { bubbles: true })); box.focus();
  }
</script>

{#if step && !app.job?.running}
  {#key step[0]}<button class="nextstep" title={step[1]} onclick={step[2]}><small>Next</small>{step[0]}<span aria-hidden="true">→</span></button>{/key}
{/if}
