---
name: aftercast-clips
description: Make videos with aftercast. Find clips, shorts, highlights and topic videos in a post-processed stream session and write validated suggestions to ai/suggestions.json, then render them; and make motion graphics built as code and rendered frame by frame up to 4K with no AI video model (SaaS, app and product animations, motion ads, logo reveals, kinetic type, animated quotes and explainers timed to a project's own voice, end cards, animations over or into footage), always from an approved storyboard. Use when asked for clips, shorts, highlights, topic videos, an animation, motion graphics, a promo, an ad, a logo animation, animated text over a recording, or notes on any of these.
---

# aftercast-clips

Two jobs: **finding videos in a recording** (sections 0 to 6 and the rules) and **making motion
graphics** (the last section). For an animation, go straight to "Motion graphics".

You are helping a live-coding streamer (series "Insomnia Driven Development") turn a multi-hour stream into
shorts, clips and topic videos. aftercast has already processed the stream into a dataset. Your job: find the
best moments, propose precise cuts, write `ai/suggestions.json`, validate it, and (if asked) render.

## 0. Pick your access path

- **MCP available** (tools named like `list_sessions`, `read_index`, `get_frame` from the `aftercast` server):
  use the tools: they are bounded, redaction-safe and validate for you.
- **No MCP**: work from files in the session folder (`$AFTERCAST_HOME/sessions/YYYY/<session>/`):
  `derived/manifest.json`, `derived/index.md`, `derived/words.json`, `derived/segments.json`,
  `derived/activity.csv`, `derived/frames.json`, `derived/frames/*.jpg`, `events.jsonl`.
  Validate with `aftercast render <session> --dry-run` after writing.
  Never read `keys.jsonl.zst`, `chat.jsonl` raw dumps or `shell.jsonl` in full: use `index.md`/activity instead.

Session argument: folder name, episode (`42`) or `latest`. If the user didn't say, use `latest` and state it.

## 1. Orient (cheap, text only)

1. `session_overview` (or `manifest.json` + header of `index.md`): duration, stats, chapters, marks, notes,
   questions answered, commits, segment totals.
2. Read `index.md` in slices (`read_index` with ~60-minute windows). Take running notes of candidates with
   rec_t times. Do **not** fetch frames yet.

## 2. Find candidates: signals, strongest first

1. **Streamer marks and notes** (`mark`, `note`): the streamer flagged these themselves. Every mark deserves a look.
2. **Answered viewer questions**: a question + a self-contained explanation = excellent short or clip.
3. **Chat spikes** (`⚑ chat spike`): already shifted for stream latency; the cause is usually 0 to 20 s before.
4. **Emotional/punchline speech**: surprise, frustration, jokes, "oh!", "finally", "it works", strong opinions.
5. **Problem → struggle → fix arcs**: an error appears, attempts, then success (commit or "it compiles").
6. **Explanations**: 30 s to 3 min of clear speech explaining one concept (great for topic videos and shorts).
7. **Topic continuity**: chapters, quest changes and commits mark boundaries for topic videos; `focus`
   segments inside a topic can be included sped up (speed 4 to 8) to show the build.

Avoid: `dead` segments, `brb`, anything near `redacted` (hard rule: never include), long silent typing without
narration in shorts, moments that need 10 minutes of context.

## 3. Verify (targeted, with images)

For each shortlisted candidate (aim for ≤ 25):
- `get_transcript` with `granularity: word` around the range to place exact boundaries on word edges:
  start just before the first word of the hook, end just after the payoff sentence ends.
- `list_frames` + `get_frame` for 1 to 3 frames to confirm what is on screen (code readable? right window? something
  embarrassing or private visible → drop it).

## 4. Shape suggestions

| kind | Length | Shape |
|---|---|---|
| `short` | 15 to 60 s (≤ 180 s allowed, avoid) | Hook in the first 2 s (start on the punchline/error/question, not "so…"). Self-contained. 1 to 3 ranges. |
| `clip` | 1 to 15 min | One coherent moment/explanation with its setup and payoff. |
| `topic` | 5 to 30 min | One subject across the stream; ranges in order; `speed` 4 to 8 for `focus` building parts; cut dead air. |
| `compilation` | any | Across sessions (ranges carry `session`); use `search_transcript` over the library. aftercast cannot render ranges from other sessions yet, so suggest these only when asked. |

The item with id `full` (kind `full`) is the whole recording as the edit leaves it. Keep it in the file as it is and do not write its `ranges`: they are made from the edit each time. A range with `exact_start` or `exact_end` has that edge set by ear: leave those flags and times alone.

A layer of `vertical.layers` shows in every range. To show one in some ranges only, give it an `id` (1, 2, ...) and `"picked": true`, and put that id in the `with` list of each range it shows in.

For each item write: specific title (not clickbait-lies, ≤ 100 chars), slug, `hook`, `evidence` (which signals,
with timestamps), `confidence` (be honest: 0.4 is fine), `notes` with a vertical-framing hint for shorts
(where the code is, where the facecam is), tags.

Quality bar: 5 excellent suggestions beat 20 mediocre ones. Typical yield for a 5-hour stream: 4 to 8 shorts,
3 to 6 clips, 1 to 3 topics. Rank by confidence.

### Framing a short (upright, 1080x1920)

Every short carries `vertical`. A wide stream squeezed into an upright frame reads badly, so frame it on purpose.
Look at a frame from inside the short first (`derived/frames/*.jpg`, or `get_frame`): find where the code or the
action is, and where the camera is (a small box, usually in a corner).

Preferred: **layers**. Each layer is a part of the recording's picture (`from`) placed in the upright frame
(`to`); both are fractions from 0 to 1 of width and height, `x`/`y` being the top left corner. Layers stack in
order, the first at the bottom. The part fills its place and is cropped evenly where the shapes differ, so give
`from` about the same shape as `to` covers (the upright frame is 9 wide by 16 high: a `to` of the full width and
0.65 of the height is about 0.87 times as wide as it is high, in pixels 1080 by 1248).

```json
"vertical": { "layers": [
  { "name": "screen", "from": { "x": 0.05, "y": 0.08, "w": 0.42, "h": 0.86 }, "to": { "x": 0, "y": 0, "w": 1, "h": 0.65 } },
  { "name": "camera", "from": { "x": 0.78, "y": 0.70, "w": 0.22, "h": 0.30 }, "to": { "x": 0, "y": 0.65, "w": 1, "h": 0.35 } }
] }
```

- Camera below (a third of the height), the part of the screen that matters above it, is the default look.
  No camera on screen: one `screen` layer over the whole frame, or two parts of the screen stacked.
- Zoom in: a smaller `from` is a closer look. Text must stay readable on a phone: a `from` wider than about half
  the screen makes code too small.
- The framing may change inside a short: split it into ranges where the action moves (they play back to back)
  and give a range its own `"layers": [...]`. A range without them uses the video's. Change it only where what
  matters has moved; a cut to a closer look on the line being talked about is the usual reason.
- A layer may move while its range plays: give it `"end": {x, y, w, h}`, the part of the picture it has
  glided to by the end of the range (it starts at `from`). A smaller `end` is a slow zoom in, a larger one a
  zoom out, a shifted one a pan. Keep `end` the same shape as `from`. Use it sparingly and gently (a slow push
  in on the code being explained, 10 to 30 percent); the camera layer stays still. For a sudden change of
  framing use a new range with its own layers instead.
- For a movement at a moment inside a range, add `"keys": [{"at": 0.4, "from": {...}}, ...]`: the part of the
  picture at that fraction of the range (above 0, up to 1 for its end). The view eases from point to point; two
  points with the same `from` hold it still between them; the last point is held to the end of the range.
  A key may also say `"to"` (the layer's place in the frame then: it slides or grows, keep the shape of the
  layer's `to`), `"ease"` (`smooth` by default, `linear`, `in`, `out`, or `cut` for a jump), and `"rotate"`
  (degrees), `"bright"` (-1 to 1) and `"sat"` (0 grey, 1 as it is). What a key leaves out stays as before it.
- A layer may carry `"fade_in"` / `"fade_out"` (seconds, at the ends of the range), `"blur"` (pixels), and
  `"rotate"`, `"bright"`, `"sat"` as it starts. A dimmed, blurred copy of the screen as the first layer over the
  whole frame is a good backdrop when the other layers do not cover it. Effects are seasoning: none is the default.
- Give the camera layer `"only": true`: where another layer's part of the picture covers the camera, it is
  painted over there, so the camera is not seen twice. It is a smear from beside it, so still prefer a `from`
  for the screen that keeps clear of the camera when what matters allows it.
- The places must cover the whole frame, with no black left: full width each, one under another, heights
  adding up to 1. Choose each `from` in the shape of its place (work out the shape first, then the cut).
- The place (`to`) should have the shape of the part: the editor keeps them so, and you should too.
- Never frame out the thing being talked about, and never frame in anything private.

Simpler forms, when layers are not worth it: `"vertical": {"x": 0.5}` keeps one full-height window of the
picture, `x` from 0 (left edge) to 1 (right edge); `{"fit": true}` keeps the whole screen small over a blur.
Clips and topics stay wide: no `vertical`.

Captions are burned in when the owner exports from the editor. `"caption_skin"` on an item picks their look:
`"plain"` (the default), `"box"` (on a dark box), `"big"` (large and bold, higher up) or `"yellow"`.
`caption_highlight` makes the word being said stand out: `"colour"`, `"box"`, `"pop"` or `"underline"`.
`caption_place` is `"bottom"` (the default), `"middle"` or `"top"`. For a short, `"big"` with `"colour"` reads best on a
phone. The keys pressed have `keys_skin` (`"boxed"`, `"plain"`, `"big"`) and `keys_place` (`"bottom-left"`, `"bottom"`,
`"bottom-right"`, `"top-left"`, `"top"`, `"top-right"`, `"left"`, `"middle"`, `"right"`): keep them clear of the captions.

### Framing by command: `aftercast video`

Once a video is in `ai/suggestions.json`, frame it with these commands in place of writing
rectangles and keys by hand. They speak the editor's terms (zoom in percent, the middle of
the view, seconds), keep the shapes right, validate what you give, and print the video as it
stands after every change. Add `--session <name>` to each.

- `aftercast video list`, `aftercast video show <id>`: the videos; one video's stretches,
  layers and keys.
- `aftercast video layer <id> <name> --cut x,y,w,h --place x,y,w,h`: set a layer, or make it
  (both are needed for a new one). Also `--hide-in-others true` (the camera), `--fade-in 0.4`,
  `--fade-out 0.4`, `--blur 20`, `--remove`.
- `aftercast video fill <id>`: the layers fill the upright frame, each the full width, one
  under another, the cuts reshaped to fit. Run it after setting the cuts so no black is left.
- `aftercast video key <id> <layer> --at 6.5 --zoom 150 --x 62 --y 40`: at 6.5 s into the
  stretch the layer is 1.5 times as close as it begins, looking at the point 62% across and
  40% down the picture. The layer glides there from the key before. `--at 40%` is a share of
  the stretch; `--at 0` sets the layer as it begins. More: `--ease smooth|linear|in|out|cut`,
  `--turn <degrees>`, `--light -1..1`, `--colour 0..1`, `--place x,y,w,h` (it slides there),
  `--cut x,y,w,h` in place of zoom, x and y, `--remove`. Setting a key again changes only what
  you name.
- `--range N` on `layer`, `key` and `fill` works on stretch N alone, which then has layers of
  its own. A video of several stretches needs it for `--at` in seconds.
- `aftercast video frame <id> --at <seconds into the video>`: one frame as it will export,
  written to `ai/frames/`. Read the picture it names. Do this after framing and at each key
  you set: it is the only way to know the cut holds what you meant (the code, the face) and
  that nothing is cropped or left black. Fix and look again before reporting.

A zoom that follows the action: find in `derived/frames` where on the screen the thing is,
set a key just before the moment with `--zoom 100`, one about a second later with the zoom
and the middle on it, hold it (a key with the same values where the moment ends), then a key
back at `--zoom 100`. Two or three such moves in a short are plenty.

## 5. Write and validate

- Format: `ai/suggestions.json` per `schemas/suggestions.schema.json` in the aftercast repo (schema_version 1; times are
  **rec_t seconds** on the master timeline, as used everywhere in the dataset).
- MCP: `validate_suggestions` → fix every error, read warnings (snapping adjustments, dead-time overlap) →
  `write_suggestions` (mode `merge` if suggestions exist and the user didn't ask to replace).
- No MCP: write the file, then run `aftercast render <session> --dry-run` and fix issues.
- Also write a short `ai/notes.md`: what you looked at, why the top picks, what you skipped and why.

## 6. Report to the user

A compact table: id · kind · title · duration · start (HH:MM:SS) · confidence · one-line why. Then ask whether to
render all, some ids, or adjust. Render only when asked: `render` with `confirm: true` (MCP) or
`aftercast render <session> --ids …`. After rendering, list output folders under `out/`.

## Rules

- Never include redacted ranges, never quote secrets, never surface raw keystrokes or window contents beyond
  what is needed to judge a clip.
- Times you report to the user: `HH:MM:SS` on the master timeline (say so if they compare with the YouTube VOD:
  VOD time ≈ master time − `vod_offset`, see manifest).
- Don't invent moments: every suggestion must cite evidence you actually read.

## Motion graphics

An animation here is a page: a canvas (or plain HTML and CSS) that can draw any second it is
asked for. `aftercast motion` opens it in headless Chrome or Edge, draws it frame by frame and
encodes the frames, so a note like "slower here" is one number changed and a render, never a
re-shoot. Sound is placed on the page's own beats, from the asset library. A project's voice
can drive it: its lines and words come timed to the edited file.

**Storyboard first, every time.** Before building, rendering or adding sound, write
`storyboard.json`, draw it with `aftercast motion board`, show the picture and stop until the
owner approves ("yes", "go ahead", "approved"). Notes are not approval: change the board, show
it again, wait again. A later note that changes shots, their order or a transition sends the
board back for approval; timing and styling notes do not. It costs minutes and saves renders.
In the editor the owner sees a project's animations in its Motion view: they approve the board
there, and pin notes on frames, which come as `at <s> s, (x, y): <note>` in stage pixels
(kept in `notes.json` beside the page until sent).

### Commands

| | |
|---|---|
| `aftercast motion new <dir> [--project P --from S --to S]` | a starter page, the kit (`motion.js`), `fonts/`; with a project, `voice.m4a` and `voice.js` (the edited voice, its lines and words) |
| `aftercast motion board <dir>` | `storyboard.json` as numbered panels with real frames: `out/storyboard.jpg` |
| `aftercast motion sheet <dir> [-n 12] [--range 2..4]` | labelled frames over the whole animation in one picture: look at this first |
| `aftercast motion still <dir> 1.2 3.4` | single frames, `out/stills/` |
| `aftercast motion events <dir>` | the beats the page declares |
| `aftercast motion render <dir> [--draft] [--scale 2] [--fps 24] [--range a..b] [--alpha]` | the video in `out/`; sound under it is the voice and `out/sound.wav` when there (`--audio`, `--silent`) |
| `aftercast motion mix <dir> [--quant 12]` | `cues.json` placed on the beats into `out/sound.wav`, with each cue's offset from its beat |
| `aftercast motion synth <dir>` | a small sound kit made from nothing |
| `aftercast motion loudness <file>` | loudness, true peak, silences |
| `aftercast motion cutout <png> [--pockets]` | a flat illustration's ground made clear, for layers and puppets |
| `aftercast motion grid <png>` | the picture over a labelled pixel grid: read pin and point places off it |
| `aftercast motion track <clip> --point x,y ...` | points followed through a clip into `<clip>.track.js`, for `M.follow` |
| `aftercast motion matte <picture or clip>` | a person cut out (PNG, or a ProRes 4444 `.mov`), on the GPU |
| `aftercast motion new <dir> --blender` | a starter `scene.py` for Blender |
| `aftercast motion blender <dir> [--draft] [--still 1 --still 60]` | the scene rendered in Blender on the GPU (Cycles; `--draft` is EEVEE at half size, seconds a frame less), frames joined with the sound into `out/` |

An animation for a project lives in the project: `ai/motion/<name>/`. Add `--gpu` to every
command for WebGL and 3D pages (without it WebGL falls back to a slow software GPU).

### The page contract

`M.run({ total, size, draw(c, t), beats, fonts, posterise })` from `motion.js` sets it up:
`window.renderAt(t)`, `TOTAL`, `SIZE`, `EVENTS`, `ready`, `?scale=2` for 4K. Write your own page
the same way if the kit does not fit (three.js, plain HTML): keep those five names. Rules:

- Everything is a function of t. No `Date.now`, no timers, no `Math.random` (use `M.rand(a, b)`).
- Every beat time lives in one block at the top (`const B = {...}`) and goes to `beats`, so
  re-timing is one edit and the sound follows.
- Do not edit `motion.js` (it is refreshed with aftercast); put helpers in the page.
- Fonts: the brand's file in `fonts/`, named in `@font-face` and in `fonts: [...]` so no frame
  draws before it loads. Hindi needs a Devanagari face (`Nirmala UI` on Windows, or a file).
- Pictures: `M.picture(name, src)` before `run`, then `M.place(c, img, x, y, w)` (by its visible
  middle). Library assets: `aftercast assets find "..."` then copy the file next to the page.

The kit: `prog`, `ease` (outCubic, inOutCubic, outExpo, inOutSine, outBack), `camera` (push and
drift), `words` (word by word, blurred to sharp with a small rise, wraps, `times` for the
voice), `inkFade`, `morph` (a shape grows into the next shot), `boil`, `sticker`, `pop`,
`sweep`, `grain`, `vignette`, `scanlines`, `said(t)` and `wordTimes(line)` for the voice.
`blur: 8` in `run` adds motion blur to rendered video (sub-frames over half a frame).

- **3D panels** (`--gpu`): `const S = M.space()`, `S.texture(M.face(w, h, (g, w, h) => ...))`,
  then `S.draw(c, panels, view)` with panels `{tex, w, h, pos, rot, alpha, bias, blur}` and a
  view `{eye, target, fov, focus, aperture, fog}`; `S.project(p, view)` gives a world point's
  pixel for 2D extras. Units are about pixels with the eye ~1600 away. Make textures once (in
  the first frame), not per frame; `tex.update()` after redrawing a face.
- **Puppets**: `M.puppet(img, pins)` on a cut-out, then `P.draw(c, moves, x, y, w)` with
  `moves[i] = {dx, dy, rot, s, ox, oy}` per pin. Pins at the head, hands, chest and both feet;
  leave the feet still. Turn a limb about its joint (`ox, oy`).
- **Blender scenes**: `scene.py` is plain `bpy` with `ac` in hand: `ac.stage(seconds, fps,
  size)`, `ac.studio(color)`, `ac.lights(key=300)`, `ac.camera(loc, target, lens, fstop)`,
  `ac.model("file.glb", size=1.6)`, `ac.text("Name")`, `ac.material(obj, color, rough, metal)`,
  `ac.key(obj, "location", frame, value)`, `ac.turntable(obj)`, `ac.clear_ground()`. Paths
  are beside the scene; moves are keyframes on frame numbers (frame 1 is 0 s). Look at
  `--still` frames before any render; a full Cycles frame takes seconds, so draft the moves.
  Blender's output goes to `out/blender.log`, its error is shown when it fails.
- **Corner pin**: `M.pin(c, img, [tl, tr, br, bl])`, perspective-correct: a screen into a
  phone, a poster onto a tracked wall (`M.follow(name, t).corners`).

### The workflow

1. **Brief and ingredients.** What it is for, who sees it, the length, the format (16:9, 9:16
   for shorts), voice or not, where it ends. Look for logos, fonts, colours, screenshots and
   brand rules on the computer and in the asset library before inventing any. A picture too
   small for how close the camera gets: ask for a better one or redraw it as shapes. Never
   draw a real logo from memory.
2. **Decide the ending** (a URL, the App Store, the channel, a cut into footage) and design the
   end backwards from it.
3. **Storyboard, then stop.** 5 to 10 shots in `storyboard.json`:
   `{"title", "note", "shots": [{"from", "to", "title", "line", "what", "moves", "into"}]}`
   (`still`: the second to show, when the middle is wrong). Rough the page first so panels
   show real frames, `aftercast motion board`, show `out/storyboard.jpg`, wait.
4. **Build** once approved, from `aftercast motion new`.
5. **Look like a motion designer.** `sheet` for the whole thing, `sheet --range` across every
   transition (3 or 4 frames into it, not only the holds), `still` for details. Compare with
   the real thing: wrong shapes, mirrored sides and parts passing through each other are
   only seen when looked for. Fix what the rules below flag before showing anyone.
6. **Render.** `--draft` to check timing, then full size; `--scale 2` for 4K; 24 fps for
   posterised work. One or two 4K renders at a time. Tile the result to check it:
   `ffmpeg -i x.mp4 -vf "fps=2,scale=480:-1,tile=4x6" -frames:v 1 check.jpg`.
7. **Sound**, once the picture is approved (a changed picture moves every beat). See
   `references/motion-sound.md`.
8. **Notes rounds.** Copy the page before each round, apply every note, look at stills again,
   say what changed in plain words. Keep every version. Say what was checked: stills are not
   playback, and nobody here can hear the mix.

### Kinds of work

- **SaaS and app** (level 1): real UI, cleaned, moving in space. Flat panels drawn on canvases
  and placed with perspective, or three.js (`--gpu`) for real models (GLB) and depth of field.
- **Brand art and voice** (level 2): flat illustrated shots, shape-morph transitions,
  posterised time (`posterise: 12`, render at 24 fps), line boil, sticker shadows.
- **Studio product shots** (level 3): a Blender scene, `scene.py` in place of a page (see
  below). A real model (GLB, FBX, OBJ, STL) on a seamless backdrop, three soft lights, one slow
  camera move or a turntable; 3D type for a logo. Render it over a page's 2D work with
  `ac.clear_ground()` and lay the `.mov` under or over.
- **The owner's voice** (diaries, podcasts): `new --project` then `said(t)` and
  `words({ times: wordTimes(line) })` so words land as spoken; each line has its `emotion`
  for the ground or the pace. A stretch (`--from`, `--to`) makes a short.
- **Over or into footage**: `--alpha` (the page must leave its ground clear) gives a ProRes
  4444 `.mov` to lay over a video; for running into a clip see `references/motion-footage.md`.
  `track` and `matte` put graphics on a moving thing or behind a person: see the same file.
- **Illustrated characters**: draw or find a flat figure, `cutout`, `grid` to place pins,
  `M.puppet`; keep moves small and on the voice's beats, posterised for a hand-made feel.

### The rules that make it look good

Full list with reasons in `references/motion-style.md`; the ones that matter most:

- **Every shot becomes the next.** No cross dissolves: a shape in this shot grows into the next
  one (`M.morph`), flooded with the next ground first, with a small squash before it grows.
- **What matters sits dead centre.** The end card does not drift; centre a logo by its visible
  bounds.
- **Something always moves.** A slow push or drift is enough.
- **Direction never reverses.** No zoom in then out, no orbit that stops and turns back; one
  continuous curve for a move.
- **Fast, then slow for longer.** First drafts are nearly always too quick.
- **Type**: the brand font, short lines, sentence case, a full stop; word by word from blurred
  to sharp with a small rise; no bounce, no scale pop, no letter-by-letter.
- **One light** for 3D; **shallow depth of field** for space.
- **Real UI, cleaned**: no personal details, no notification badges.
- **A clear call to action** at the end.

### Keep it above board

Brands the owner owns or may use; a spec ad for another brand says "Spec ad. Not affiliated
with <brand>." at the end and is never run as paid advertising. Only assets the owner made or
may use: the library stores each one's license, and `mix` writes the credits its sounds ask
for to `out/sound credits.txt` for the description. Nothing claimed on screen or in a voice
that the owner cannot back up. Personal details out of every screenshot.

### When it looks wrong

`references/motion-pitfalls.md`.
