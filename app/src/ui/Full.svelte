<script module>
  // Whether the page fills the screen, and going in and out of it.
  const now = $state({ on: false });
  document.addEventListener("fullscreenchange", () => (now.on = !!document.fullscreenElement));
  document.addEventListener("keydown", e => { if (e.key === "Escape" && document.fullscreenElement && !e.defaultPrevented) document.exitFullscreen(); });
  // The project's page as a whole: its player then fills it (`:root:fullscreen`), menus and all.
  export const fillScreen = (el = document.documentElement) => (document.fullscreenElement ? document.exitFullscreen() : el.requestFullscreen().catch(() => {}));
</script>

<script>
  // The button for it. In the full screen it leads out again.
  import { hint } from "./actions.svelte.js";
  import Icon from "./Icon.svelte";
  let { size = 18, class: cls = "tool", go = () => fillScreen() } = $props();
  let label = $derived(now.on ? "Leave the full screen" : "Fill the screen");
</script>

<button class={cls} title="{label}{hint("fill-screen")}" aria-label={label} onclick={go}><Icon name={now.on ? "unfull" : "full"} {size} /></button>
