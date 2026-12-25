<script>
  import { api } from "../lib/api.js";
  import { go, fail } from "../shell/shell.svelte.js";
  import Icon from "../ui/Icon.svelte";
  let { done } = $props();
  let busy = $state(false);
  async function sign() { busy = true; try { await api("/api/start/youtube", {}); done(); } catch (e) { fail(e); } busy = false; }
</script>

<div class="page"><section><h1>YouTube asks you to sign in</h1><p>It does this every few months, or after a new password. Without it Aftercast cannot go live or read the chat.</p>
  <p class="safe"><Icon name="shield" size={18} />Opens in your browser. Aftercast never sees your password.</p>
  <div><button class="btn" onclick={() => go("record")}><Icon name="rec" size={18} />Record instead</button><button class="btn big next" disabled={busy} onclick={sign}><Icon name="live" size={18} />{busy ? "Waiting for your browser" : "Sign in with Google"}</button></div></section></div>

<style>
  .page { min-height: 100%; display: grid; place-items: center; } section { width: 680px; background: var(--panel); border-radius: 28px; padding: 34px; } h1 { font-size: 34px; margin-bottom: 18px; } p { font-size: 17px; color: var(--dim); }
  .safe { display: flex; gap: 12px; align-items: center; color: var(--text); font-size: 15px; font-weight: 500; margin: 34px 0 44px; } .safe :global(svg) { color: var(--moss-text); } div > div, section > div { display: flex; justify-content: space-between; align-items: center; }
</style>
