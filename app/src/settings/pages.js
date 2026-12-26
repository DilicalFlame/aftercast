// Every page of the settings: its cards, and in each the settings by their key in the settings
// file. What is not named here is under "Finer things" of the page it belongs to.
const sec = [undefined, { unit: "seconds" }];
const s = (of, more) => ({ ...sec[1], of, ...more });

export const PAGES = [
  { id: "look", name: "Look", icon: "sun", top: "Themes", cards: [[
    ["Windows and tabs", ["OpenWith", ["tui.animations", "Things move smoothly"], ["tui.name_colors", "Colour names in chat"]]],
  ], [
    ["Tell me on the desktop", [["notify.supporters", "When a Super Chat or member comes in"], ["notify.sound", "With a sound"]]],
  ]], finer: ["tui."] },

  { id: "streaming", name: "Streaming", icon: "live", line: "What happens by itself when you go live and when you stop", cards: [[
    ["When you go live", [["stream.starting_screen", "Show Starting soon first"], ["obs.auto_stream", "OBS begins streaming by itself"], ["obs.require_recording", "Remind me if OBS is not recording"], ["stream.auto_latency", "Measure the delay by itself", { line: "Puts a small counter in the corner" }]]],
    ["When you stop", [["stream.end_screen", "Show the ending first"], ["stream.end_screen_s", "For how long", s([10, 20, 30, 60, 120])], ["stream.end_on_youtube", "End it on YouTube too", { line: "Off, YouTube ends it a little later" }]]],
  ], [
    ["Your scenes", [["obs.scenes.main", "Work", { as: "scene" }], ["obs.scenes.starting", "Starting soon", { as: "scene" }], ["obs.scenes.brb", "Break", { as: "scene" }], ["obs.scenes.privacy", "Hide my screen", { as: "scene" }], ["obs.scenes.ending", "Ending", { as: "scene" }]]],
    ["Chapters made for you", [["stream.first_chapter_title", "First chapter"], ["stream.chapter_on_brb", "When you take a break"], ["stream.chapter_on_question", "When you show a question"], ["stream.chapter_on_quest_change", "When the quest changes"], ["stream.chapter_on_latency", "When you measure the delay"]]],
  ]], finer: ["stream."] },

  { id: "recording", name: "Recording", icon: "rec", line: "For Record, and for the copy kept while you stream", cards: [[
    ["While you record", [["record.countdown_s", "Count down first", s([0, 3, 5, 10], { zero: "No" })], ["record.retake_s", "Cut last takes away", s([5, 10, 15, 30], { line: "Press X when a take goes wrong" })], ["record.silent_mic_s", "Warn when the mic goes quiet", s([0, 5, 10, 20, 30], { zero: "Never", before: "After" })]]],
    ["The file", [["obs.record_into_session", "Keep it with the session"]]],
  ], [["Room on the disk", ["Disk"]], ["Where", ["Where"]]]], finer: ["record."] },

  { id: "youtube", name: "YouTube", icon: "play", top: "Tube", cards: [[
    ["The description", [["youtube.push_on_start", "Send it when the stream starts"], ["youtube.push_on_end", "Send it when it ends"], ["youtube.live_autosync", "Send it as I write"], ["readme.max_chars", "Longest it may be", { unit: "letters", of: [1000, 2500, 5000] }]]],
    ["The title", [["channel.title_mode", "On YouTube", { of: [["keep", "Leave mine"], ["format", "Make it"]] }], ["channel.title_format", "Make it like", { wide: true }]]],
  ], [
    ["Left to use today", ["Quota", ["youtube.daily_quota_reserve", "Always keep back", { of: [0, 500, 1000, 1500, 2000], zero: "Nothing" }]]],
    ["The chat", [["youtube.chat_idle_max_s", "Look for messages when quiet", s([10, 30, 60, 120], { before: "Every" })]]],
  ]], finer: ["youtube.", "readme."] },

  { id: "obs", name: "OBS", icon: "video", top: "Obs", cards: [[
    ["The connection", [["obs.url", "Address"], "Password", ["obs.launch", "Open OBS with Aftercast"], ["obs.path", "Where OBS is", { none: "Found by itself" }]]],
  ], [
    ["Coming back from a hidden screen", [["obs.privacy_cut", "Cut at once", { line: "Without the transition of OBS, which would show it for a moment" }]]],
  ]], finer: ["obs."] },

  { id: "sound", name: "Camera and sound", icon: "mic", cards: [[
    ["In OBS", ["Devices"]],
    ["If the mic stops", [["record.silent_mic_s", "Tell me when it goes quiet", s([0, 5, 10, 20, 30], { zero: "Never", before: "After" })]]],
  ], [
    ["When the pointer is under the camera", [["obs.facecam.enabled", "Hide the camera", { line: "So nothing you point at is covered" }], ["obs.facecam.source", "The camera", { as: "source" }], ["obs.facecam.margin", "Room around it", { unit: "pixels", of: [0, 20, 40, 80] }], ["obs.facecam.return_ms", "Comes back after", { of: [0, 300, 600, 1000, 2000], say: v => (v ? v / 1000 + (v === 1000 ? " second" : " seconds") : "At once") }]]],
  ]], finer: ["obs.facecam."] },

  { id: "overlays", name: "Overlays", icon: "layers", act: ["Open the overlay editor", "layers", "overlays"], cards: [[
    ["How they look", [["overlay.skin", "Style", { of: [["nvim", "Neovim"], ["clean", "Clean"], ["broadcast", "Broadcast"], ["glass", "Glass"], ["minimal", "Minimal"]] }], ["overlay.font_sans", "Letters"], ["overlay.font_mono", "Letters of code"], ["overlay.bg", "Background", { as: "colour" }], ["overlay.accent", "Accent", { as: "colour" }], ["overlay.fg", "Text", { as: "colour" }], ["overlay.muted", "Quiet text", { as: "colour" }]]],
  ], [
    ["The status bar", [["overlay.bar.animate", "Slides in and out"], ["overlay.bar.marquee", "Moves like a line of news"], ["overlay.bar.speed", "How fast", { unit: "pixels a second", of: [30, 60, 90, 120] }]]],
    ["Alerts", [["overlay.sound.enabled", "A sound for a Super Chat"], ["overlay.sound.volume", "How loud", { as: "slide", say: v => v + "%" }]]],
    ["Music on a break", [["overlay.sound.brb_fade", "Fades in over", s([0, 1, 2, 3, 5], { zero: "No fade" })], ["overlay.sound.brb_clip", "Plays of each song", s([0, 30, 60, 120], { zero: "All of it" })]]],
  ]], finer: ["overlay."] },

  { id: "bot", name: "Chat bot", icon: "bot", cards: [[["Commands", ["Commands"]]], [
    ["How it answers", [["bot.enabled", "Answer commands"], ["bot.prefix", "Commands start with"], ["bot.default_reply", "Answer", { of: [["overlay", "On the stream"], ["chat", "In chat"], ["both", "On the stream and in chat"]] }], ["bot.user_cooldown_s", "Same person again after", s([0, 10, 20, 30, 60], { zero: "At once" })], ["bot.max_chat_replies_per_hour", "Most answers in an hour", { of: [10, 20, 30, 60, 100] }]]],
    ["What it takes away", [["bot.moderation.delete_links_from_non_mods", "Links from people who are not moderators"], ["bot.moderation.banned_words", "Words you do not want", { add: "A word" }]]],
  ]], finer: ["bot."] },

  { id: "captions", name: "Captions", icon: "cc", line: "Words on the stream as you say them", cards: [[
    ["On the stream", [["captions.enabled", "Show captions"], ["stream.delay_ms", "Hold the picture back for them", { of: [0, 100, 200, 300, 500], say: v => (v ? v / 1000 + " seconds" : "No"), line: "So the words come as you say them" }]]],
  ], [
    ["Listening", [["captions.device", "Microphone", { as: "mic", none: "Choose one" }], ["captions.model", "How well it listens", { of: [["tiny.en", "Fastest, English"], ["base.en", "Fast, English"], ["small.en", "Well, English"], ["small", "Well, any language"], ["medium", "Better, slower"], ["distil-large-v3", "Very well, English"], ["large-v3-turbo", "Best"]] }]]],
  ]], finer: ["captions."] },

  { id: "keys", name: "Keys and privacy", icon: "shield", line: "What the stream may show of what you type and open", cards: [[
    ["Never shown", [["capture.keys_deny_apps", "Apps", { as: "apps", add: "An app" }], ["capture.keys_deny_title_patterns", "Windows with these words in the name", { as: "words", add: "A word" }], "Secrets"]],
  ], [
    ["Keys on the stream", [["capture.keys", "Show the keys I press"], ["capture.keys_trusted_apps", "Editors and terminals", { as: "apps", add: "An app", line: "No password boxes to look out for in these" }]]],
    ["The terminal", [["capture.shell", "Keep the commands I run"]]],
    ["Keys of other services", ["Services"]],
  ]], finer: ["capture."] },

  { id: "series", name: "Series", icon: "book", line: "Everything a series decides for its episodes", whole: "AllSeries", finer: ["channel."] },

  { id: "after", name: "After a stream", icon: "film", line: "What Aftercast does with a recording before you edit it", cards: [[
    ["The words", [["post.transcriber", "Written down by", { of: [["groq", "Groq, online and fast"], ["faster-whisper", "This computer"], ["whisperx", "This computer, WhisperX"], ["whisper-cpp", "This computer, whisper.cpp"]] }], ["post.language", "Spoken in", { of: [["auto", "Find out"], ["en", "English"], ["hi", "Hindi"]], line: "A series can say it for itself" }], ["post.vocabulary", "Words to expect", { add: "A word" }], ["post.correct", "Fix words heard wrong"]]],
    ["What to look for", [["post.emotion", "How it was said", { line: "Happy, calm, tired, loud" }], ["post.voice", "The tone of your voice"], ["post.ocr", "Text on the screen"], ["post.frames", "Pictures of the screen"], ["post.frame_interval_s", "One every", s([5, 10, 30, 60])]]],
  ], [
    ["Sound", [["post.clean", "Take out hum and echo"], ["post.silence_db", "Quieter than this is a pause", { unit: "dB", of: [-50, -45, -40, -35, -30] }], ["post.silence_min_s", "Mark pauses longer than", s([1, 2, 3, 4, 6])]]],
    ["Shorts and clips", [["render.short_max_s", "Longest short", s([30, 45, 60, 90, 180])], ["render.pad_start_ms", "Room before", { of: [0, 250, 500, 1000], say: v => v / 1000 + " seconds" }], ["render.pad_end_ms", "Room after", { of: [0, 250, 400, 1000], say: v => v / 1000 + " seconds" }], ["render.captions", "Captions", { of: [["burn", "On the picture"], ["srt", "In a file beside it"], ["none", "None"]] }]]],
    ["By itself", [["post.auto_after_finalize", "Do all of this when a stream ends"]]],
  ]], finer: ["post.", "render."] },

  { id: "shortcuts", name: "Shortcuts", icon: "keys", cards: [[
    ["Anywhere, even in another app", [["hotkeys.mark", "Mark this moment", { as: "hotkey" }], ["hotkeys.checkpoint", "New chapter", { as: "hotkey" }], ["hotkeys.privacy", "Hide my screen", { as: "hotkey" }], ["hotkeys.brb", "Take a break", { as: "hotkey" }]]],
    ["While you stream", [{ keys: "C", label: "New chapter" }, { keys: "M", label: "Mark this moment" }, { keys: "N", label: "Write a note" }, { keys: "B", label: "Take a break" }, { keys: "P", label: "Hide my screen" }]],
    ["While you record", [{ keys: "X", label: "Cut the last take" }, { keys: "Space", label: "Pause and go on" }, { keys: "C", label: "New chapter" }, { keys: "M", label: "Mark this moment" }, { keys: "N", label: "Write a note" }]],
  ], [
    ["In the editor", [{ keys: "Space", label: "Play and stop" }, { keys: ", .", label: "One frame back, one on" }, { keys: "F", label: "Fill the screen" }, { keys: "X", label: "Cut this line" }, { keys: "[ ]", label: "From here, to here" }, { keys: "Delete", label: "Cut what is chosen" }, { keys: "B", label: "Split the clip in hand" }, { keys: "J K", label: "Next and last thing to check" }, { keys: "M", label: "Mark this moment" }, { keys: "O", label: "Hear it without the cuts" }, { keys: "Ctrl Z", label: "Undo" }]],
    ["In every tab", [{ keys: "Ctrl K", label: "Search anything" }, { keys: "Ctrl T", label: "New tab" }, { keys: "Ctrl W", label: "Close this tab" }, { keys: "Ctrl Tab", label: "Next tab" }, { keys: "Ctrl ,", label: "Settings" }]],
  ]], finer: [] },

  { id: "addons", name: "Add-ons", icon: "plug", whole: "Addons", finer: [] },
  { id: "computer", name: "This computer", icon: "screen", top: "Newer", cards: [[["Tools", ["Tools"]]], [["Starting", ["Starts", ["app.updates", "Get newer versions", { line: "You say when they go in" }]]], ["Your things", ["Things"]]]], finer: [] },
];

export const rows = page => (page.cards ?? []).flat().flatMap(c => c[1]).filter(Array.isArray);
const FRAMES = /^overlay\.(now|question|toast|brb|latency|chapters|keys|captions|starting|status|alert)\./; // these are moved in the overlay editor

// The settings of the file that no card of any page has, by the page with the longest fitting start.
export function finer(page, set) {
  const shown = new Set(PAGES.flatMap(rows).map(r => r[0]));
  const best = key => PAGES.flatMap(p => p.finer.filter(f => key.startsWith(f)).map(f => [f.length, p.id])).sort((a, b) => b[0] - a[0])[0]?.[1];
  return Object.keys(set).filter(k => !shown.has(k) && !FRAMES.test(k) && best(k) === page.id).map(k => [k, set[k].label, {}]);
}
// Where "settings/obs/privacy_cut" leads: [page, key]. The setting is found on another page too.
export function find(id, setting, set) {
  const page = PAGES.find(p => p.id === id) ?? PAGES[0];
  if (!setting || !set) return [page, null];
  const is = r => r[0] === setting || r[0].endsWith("." + setting);
  for (const p of [page, ...PAGES]) {
    const r = [...rows(p), ...finer(p, set)].find(is);
    if (r) return [p, r[0]];
  }
  return [page, null];
}
