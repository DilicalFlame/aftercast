<script>
  // The settings file cannot be read: what is wrong in it, and the way to it.
  import { api } from "../lib/api.js";
  import { fail } from "../shell/shell.svelte.js";
  import Icon from "../ui/Icon.svelte";
  import { P, load } from "./prefs.svelte.js";
  let { fixed } = $props();
  const again = async () => { await load(); if (!P.broken) fixed?.(); };
</script>

<svelte:window onfocus={again} />
<div class="broken"><section>
  <h1>There is a mistake in the settings file</h1>
  <p>Nothing is lost. Put it right in the file and come back here.</p>
  <pre>{P.broken}</pre>
  <div><button class="btn big next" onclick={() => api("/api/prefs/open", { what: "file" }).catch(fail)}><Icon name="out" size={18} />Open the file</button><button class="btn big raised" onclick={again}>Look again</button></div>
</section></div>

<style>
  .broken { min-height: 100%; display: grid; place-items: center; padding: 40px; } section { max-width: 760px; } h1 { font-size: 44px; font-weight: 800; line-height: 1.1; } p { font-size: 18px; color: var(--dim); margin: 14px 0 22px; }
  pre { white-space: pre-wrap; overflow-wrap: anywhere; background: var(--panel); border-radius: 20px; padding: 18px 22px; font: 500 14.5px/1.6 var(--mono); user-select: text; } section div { display: flex; gap: 8px; margin-top: 24px; }
</style>
