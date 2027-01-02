---
name: aftercast-clips
description: Analyse a post-processed aftercast stream session (transcript, events, activity, frames) and write validated clip, short and topic-video suggestions to ai/suggestions.json, then optionally render them. Use when asked to find clips, shorts, highlights or topic videos in an IDD/aftercast stream.
---

# aftercast-clips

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
`caption_highlight` makes the word being said stand out: `"colour"`, `"box"`, `"pop"`, `"underline"`,
`"bounce"`, `"sweep"` (fills as it is said) or `"slide"` (a box that goes along). `caption_strong` lists words that are larger
wherever they are said, e.g. `["rust"]`: one or two that carry the short.
`caption_words` is the most words shown at once (1 to 4 suits a short).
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
- `--range N` on `layer`, `key` and `fill` works on stretch N alone. A video of several
  stretches needs it for `--at` in seconds. Without it, `layer` changes the layers of that
  name in every stretch, and `--remove` takes them all out.
- A short framed as one window of the picture needs no layer first: `video key` on any name
  (say `screen`) turns the window into that layer and moves it.
- `aftercast video frame <id>`: one picture, a row a stretch (its start, middle and end), as it
  will export. `--at <seconds into the video>` for one frame. Read the picture it names, after
  framing and at each key you set: it is the only way to know the cut holds what you meant and
  that nothing is cropped or left black. Fix and look again before reporting. For a recording
  of sound alone the frames come from the timeline's picture: `board render --draft` first if
  it says there is none. Never work framing out from the scene images one by one.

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
- Leave `stage` out: it is how far the owner is. A video with a file in `ai/timelines/` is being edited by the owner:
  keep its item as it is, and change it only when asked, with `aftercast clip --timeline <id> ...`.
- Don't invent moments: every suggestion must cite evidence you actually read.
