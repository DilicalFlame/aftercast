<script>
  // The parts of a card that are not one setting of the file. `what` is its name in pages.js.
  import { onMount } from "svelte";
  import { api, pathsOf } from "../lib/api.js";
  import { size } from "../lib/projects.js";
  import { L } from "../live/live.svelte.js";
  import { shell, fail, go, say, tune } from "../shell/shell.svelte.js";
  import Choose from "../ui/Choose.svelte";
  import Icon from "../ui/Icon.svelte";
  import Switch from "../ui/Switch.svelte";
  import Models from "./Models.svelte";
  import { P, command, lookObs } from "./prefs.svelte.js";
  let { what, setting } = $props();

  let got = $state.raw(null), typing = $state(null), text = $state(""), naming = $state(null);
  const ask = path => api(path).then(g => (got = g), fail);
  const open = it => api("/api/prefs/open", { what: it }).catch(fail);
  const ASK = { Disk: "/api/prefs/disk", Quota: "/api/prefs/youtube", Services: "/api/prefs/keys", Tools: "/api/prefs/check", Starts: "/app/starts" };
  // svelte-ignore state_referenced_locally
  onMount(() => { if (ASK[what]) ask(ASK[what]); if (what === "Services" && setting) typing = setting; });
  const number = n => n.toLocaleString("en-US");
  const focus = el => el.focus();

  const SITES = [["groq", "Groq", "Writes down what you say, and Claude's helper", "https://console.groq.com/keys"], ["freesound", "Freesound", "Sounds for the library", "https://freesound.org/apiv2/apply"], ["pixabay", "Pixabay", "Pictures, videos and music", "https://pixabay.com/api/docs/"], ["pexels", "Pexels", "Pictures and videos", "https://www.pexels.com/api/"], ["giphy", "Giphy", "Moving pictures", "https://developers.giphy.com/dashboard/"]];
  async function keep(site, add) {
    try { got = await api("/api/prefs/keys", { site, add }); typing = null; text = ""; if (add) say("Kept on this computer"); } catch (e) { fail(e); }
  }
  async function password() {
    try { P.obs = await api("/api/start/obs/password", { password: text }); typing = null; text = ""; } catch (e) { fail(e); }
  }
  const TOOLS = { ffmpeg: ["FFmpeg", "Makes the videos"], ffprobe: ["FFprobe", "Reads what a video is"], "yt-dlp": ["yt-dlp", "Fetches your stream from YouTube"], tesseract: ["Tesseract", "Reads the screen"], ocr: ["GLM-OCR", "Reads the screen"], whisper: ["Whisper", "Listens on this computer"], transcriber: ["Whisper", "Listens on this computer"], "faster-whisper": ["Whisper", "Listens on this computer"], whisperx: ["WhisperX", "Listens on this computer"], "whisper-cpp": ["whisper.cpp", "Listens on this computer"], python: ["Python", "Runs the listening tools"], cuda: ["The graphics card", "Makes listening fast"], corrector: ["Word fixer", "Mends words heard wrong"], cleaner: ["Voice cleaner", "Takes out hum and echo"], claude: ["Claude", "Edits when you ask"], blender: ["Blender", "Draws 3D motion"], obs: ["OBS", "Films your screen and you"], clock: ["The clock", "Puts chapters where they belong"], keyring: ["Safe for keys", "Windows keeps your keys and passwords"], config: ["Settings file", "Everything on these pages"], secrets: ["Passwords", "Kept out of the settings file"] };
  const WITH = ["ocr", "python", "faster-whisper", "cuda", "corrector", "cleaner"]; // what the listening tools bring
  let setup = $state.raw(null);
  async function get() { try { setup = await api("/api/start/tools", {}); } catch (e) { fail(e); } }
  $effect(() => { if (what === "Tools") api("/api/start/tools").then(s => (setup = s), () => {}); });
  $effect(() => { if (!setup?.running) return; const t = setInterval(() => api("/api/start/tools").then(s => { setup = s; if (!s.running) ask(ASK.Tools); }, () => {}), 2000); return () => clearInterval(t); });

  async function saveCommand() { if (await command({ was: naming.was, name: naming.name.trim().replace(new RegExp("^" + (P.set["bot.prefix"].value || "!").replace(/\W/g, "\\$&")), ""), text: naming.text })) naming = null; }
</script>

{#snippet line(name, under)}<span class="name">{name}{#if under}<small>{under}</small>{/if}</span>{/snippet}

{#if what === "OpenWith"}
  <div class="pref">{@render line("Open with")}<Choose label="Open with" value={!!shell.look.back} options={[[false, "Home"], [true, "The tabs I had"]]} pick={back => tune({ back })} /></div>
{:else if what === "Disk"}
  {#if got}
    {@const all = got.all ?? got.sessions + got.library}
    <b class="big">{got.free != null ? size(got.free) + " left" : size(got.sessions)}</b>
    <div class="bar"><i style:width="{Math.max(1, got.sessions / all * 100)}%" style:background="var(--marigold)"></i><i style:width="{Math.max(1, got.library / all * 100)}%" style:background="var(--sky)"></i></div>
    <p class="keys"><span><i style:background="var(--marigold)"></i>Sessions, {size(got.sessions)}</span><span><i style:background="var(--sky)"></i>Library, {size(got.library)}</span></p>
    <button class="btn raised" onclick={() => go("sessions")}><Icon name="trash" size={17} />Choose old ones to delete</button>
  {:else}<p class="wait">Adding it up</p>{/if}
{:else if what === "Where"}
  <div class="pref">{@render line("Everything is in", P.places.sessions)}<button class="btn raised" onclick={() => open("sessions")}><Icon name="folder" size={17} />Open</button></div>
{:else if what === "Quota"}
  {#if got}<b class="big">{number(Math.max(0, got.left))}</b><p class="wait">of 10,000. YouTube starts it again at midnight in California.</p><div class="bar"><i style:width="{Math.max(0, got.left / 100)}%" style:background="var(--moss)"></i></div>{/if}
{:else if what === "Password"}
  <div class="pref">{@render line("Password")}
    {#if typing}<form onsubmit={e => { e.preventDefault(); password(); }}><input class="txt" type="password" autocomplete="off" aria-label="OBS's password" placeholder="From WebSocket Server Settings" bind:value={text} use:focus onkeydown={e => e.key === "Escape" && (typing = null)}><button class="btn next" disabled={!text}>Keep</button></form>
    {:else}<button class="choose" title="Kept by Windows, never in a file" onclick={() => (typing = "obs")}>{P.obs?.password ? "OBS did not take it" : "Kept on this computer"}<Icon name="note" size={15} /></button>{/if}</div>
{:else if what === "Devices"}
  {#each [["Microphone", "mic"], ["Camera", "camera"]] as [name, k]}<div class="pref">{@render line(name)}<b>{P.obs?.[k] ?? (P.obs?.ok ? "None in OBS" : P.obs ? "OBS is closed" : "")}</b></div>{/each}
  <div class="pref"><button class="btn raised" onclick={() => go("overlays")}><Icon name="layers" size={17} />Change them on the picture</button></div>
{:else if what === "Secrets"}
  <p class="note">What looks like a key or a password is taken out of everything Aftercast keeps.</p>
{:else if what === "Services"}
  {#each SITES as [id, name, why, url] (id)}
    <div class="pref">{@render line(name, why)}
      {#if typing === id}<form onsubmit={e => { e.preventDefault(); keep(id, text); }}><input class="txt" type="password" autocomplete="off" aria-label="Key of {name}" placeholder="Paste the key" bind:value={text} use:focus onkeydown={e => { if (e.key === "Escape") { typing = null; text = ""; } }}><button class="btn next" disabled={!text.trim()}>Keep</button></form>
      {:else}{#if got?.[id]}<b>{got[id] > 1 ? got[id] + " keys kept" : "Kept"}</b><button class="tool" title="Forget {got[id] > 1 ? "them" : "it"}" aria-label="Forget the key of {name}" onclick={() => keep(id)}><Icon name="trash" size={16} /></button>{/if}
        {#if !got?.[id]}<a class="btn" href={url} target="_blank" rel="noreferrer">Get one</a>{/if}{#if !got?.[id] || id === "groq"}<button class="btn raised" onclick={() => { typing = id; text = ""; }}>{got?.[id] ? "Add another" : "Add"}</button>{/if}{/if}</div>
  {/each}
{:else if what === "Tools"}
  {#if setup && !setup.ok}<div class="pref">{@render line("The listening tools", setup.running ? setup.step || "Starting" : setup.error || "Several GB, once. Not needed with Groq.")}<button class="btn next" disabled={setup.running} onclick={get}>{setup.running ? "Downloading" : "Download"}</button></div>{/if}
  {#if got}
    {#each got.filter(c => c.how === "ok" || setup?.ok !== false || !WITH.includes(c.name)) as c}{@const [name, why] = TOOLS[c.name] ?? [c.name, ""]}<div class="pref" title={c.detail}>{@render line(name, why || c.detail)}<b class={{ ok: "done", warn: "next", bad: "red" }[c.how]}>{{ ok: "Works", warn: { obs: "Closed", clock: "Not sure" }[c.name] ?? "Not there", bad: "Does not work" }[c.how]}</b></div>{/each}
    <div class="pref"><button class="btn raised" onclick={() => { got = null; ask(ASK.Tools); }}><Icon name="redo" size={17} />Look again</button></div>
  {:else}<p class="wait">Looking at each of them</p>{/if}
{:else if what === "Models"}<Models />
{:else if what === "Starts"}
  <div class="pref">{@render line("Open when Windows starts")}<Switch hidden label="Open when Windows starts" on={!!got?.on} disabled={!got} set={on => api("/app/starts", { on }).then(g => (got = g), fail)} /></div>
{:else if what === "Things"}
  <div class="pref">{@render line("Everything is in", P.places.home)}<button class="btn raised" onclick={() => open("home")}><Icon name="folder" size={17} />Open</button></div>
  <div class="pref">{@render line("Settings file", "All of these pages, as text")}<button class="btn raised" onclick={() => open("file")}><Icon name="out" size={17} />Open</button></div>
  <div class="pref">{@render line("What went wrong", "The notes Aftercast keeps about itself")}<button class="btn raised" onclick={() => open("logs")}><Icon name="note" size={17} />Open</button></div>
  <div class="pref">{@render line("The first steps", "OBS, YouTube, microphone and tools")}<button class="btn raised" onclick={() => go("welcome")}>Go through them</button></div>
{:else if what === "Commands"}
  {#each P.commands as c (c.name)}
    {#if naming?.was === c.name}{@render edit()}
    {:else}<div class="pref cmd">{@render line((P.set["bot.prefix"].value || "!") + c.name, c.text || "Counted by an add-on")}<button class="tool" title="Change it" aria-label="Change {c.name}" onclick={() => (naming = { was: c.name, name: c.name, text: c.text })}><Icon name="note" size={16} /></button><button class="tool" title="Delete" aria-label="Delete {c.name}" onclick={() => command({ was: c.name }).then(ok => ok && say(`${c.name} is gone`))}><Icon name="trash" size={16} /></button></div>{/if}
  {:else}{#if !naming}<p class="wait">Viewers type one, the bot answers.</p>{/if}{/each}
  {#if naming && !naming.was}{@render edit()}{:else if !naming}<div class="pref"><button class="btn raised" onclick={() => (naming = { name: "", text: "" })}><Icon name="plus" size={17} />Add one</button></div>{/if}
  <p class="note">These answer by themselves: help, q, quest, uptime, chapters, lurk.</p>
{/if}

{#snippet edit()}
  <form class="command" onsubmit={e => { e.preventDefault(); saveCommand(); }}>
    <input class="txt" aria-label="The command" placeholder="discord" spellcheck="false" bind:value={naming.name} use:focus>
    <textarea class="txt" rows="2" aria-label="What it answers" placeholder="What it answers" bind:value={naming.text}></textarea>
    <div><button type="button" class="btn" onclick={() => (naming = null)}>Leave it</button><button class="btn next" disabled={!naming.name.trim() || !naming.text.trim()}>Save</button></div>
  </form>
{/snippet}

<style>
  .pref { min-height: 54px; display: flex; align-items: center; gap: 10px; border-top: 1px solid var(--line); padding: 4px 0; } .pref:first-child { border-top-color: transparent; }
  .name { flex: 1; min-width: 0; font-weight: 500; overflow-wrap: anywhere; } small { display: block; color: var(--dim); font-size: 13.5px; font-weight: 400; margin-top: 1px; }
  .cmd small { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; } .cmd .name { font-weight: 600; } .cmd .tool { margin-right: -8px; }
  .pref :global(.choose) { margin-right: -8px; } .choose { display: inline-flex; align-items: center; gap: 8px; height: 36px; padding: 0 8px; border-radius: 11px; font-weight: 600; } .choose:hover { background: var(--raised); }
  .btn { height: 38px; border-radius: 12px; padding: 0 15px; } a { text-decoration: none; } b { font-weight: 600; }
  .big { display: block; font: 800 38px var(--head); margin: 4px 0 14px; } .bar { display: flex; gap: 3px; height: 9px; border-radius: 5px; overflow: hidden; background: var(--hover); margin-bottom: 14px; }
  .keys { display: flex; gap: 18px; font-size: 14px; color: var(--dim); margin-bottom: 16px; } .keys span { display: flex; align-items: center; gap: 7px; } .keys i { width: 9px; height: 9px; border-radius: 50%; }
  .wait, .note { color: var(--dim); font-size: 14.5px; margin: 4px 0 14px; } .note { margin: 12px 0 0; }
  form { display: flex; gap: 6px; } form .txt { width: 210px; height: 38px; }
  .command { display: grid; gap: 8px; padding: 10px 0; border-top: 1px solid var(--line); } .command .txt { width: 100%; } .command textarea { height: auto; resize: vertical; } .command div { display: flex; justify-content: flex-end; gap: 6px; }
</style>
