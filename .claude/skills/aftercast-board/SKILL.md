---
name: aftercast-board
description: Plan a storyboard and soundboard for an aftercast project and make it into the timeline - pictures over a voice-only recording (a diary, a podcast) or cutaways and overlays over a video - found in the owner's asset library or online, joined with moving transitions, with sound effects and a ducked music bed, rendered as a low resolution preview. Use when asked for a storyboard, B-roll, visuals for an audio recording, a video made from a voice recording, or pictures, memes or sounds over a video.
---

# aftercast-board

You write one plan, `ai/storyboard.json`. aftercast does the rest without a model: it finds
every picture and sound (the project's branches of the library, then the whole library,
then free sources online), lays them on the timeline (`ai/timeline.json`) and renders.
Spend your tokens on the plan, not on searching or rendering by hand.

Every command takes `--session <project>`.

## 1. Read the recording

`aftercast edit text` prints the kept lines: `C12 0:32.0 text`. A scene starts on a line
(`"line": 12`). Read it once; do not read chunks.json or words.json.

## 2. Write ai/storyboard.json

```json
{
  "style": "warm, reflective, slow film",
  "music": "calm piano",
  "scenes": [
    { "line": 1,  "look": "morning light through a window", "find": "sunlight through window", "move": "in" },
    { "line": 11, "look": "a mask on a table", "find": "theatre mask", "move": "left", "into": "whip-left",
      "sounds": [{ "find": "whoosh", "at": -0.15 }] },
    { "line": 14, "find": "faceless crowd walking", "move": "left", "into": "push-left" }
  ]
}
```

- **Scenes**: one per thought, usually 4 to 10 seconds; start each on the line where the
  thought starts. The first scene covers from 0. A scene runs to the next one, or to the
  end of line `until` (over a video the recording shows again after it).
- **find**: what is *in* the picture, in plain English, 2 to 5 words ("old clock",
  "flock of sheep", "candle flame in darkness"). Search is by picture likeness, so name
  things that can be seen; turn ideas into metaphors (truth: door opening to light; time:
  hourglass, wilting flower; power: throne, sword; together: holding hands).
- **look**: a few words for the owner, what the scene shows.
- **move**: none, in, out, left, right, up, down. Stills always move.
- **into**: how it comes in. Transitions must feel like one camera, never a cross fade:
  - keep motion going: a scene moving `left` goes `into: "whip-left"` and the next keeps
    moving `left`; turn with a `push-*` when the thought turns;
  - `zoom` going deeper into an idea, `flash` on a reveal or a beat, `iris` opening a new
    part, `dip` closing a chapter, `match` (a hard cut) when two pictures share a shape;
  - `aftercast board transitions` lists them all; a length may follow: `"whip-left 0.25"`.
- **sounds**: few and meaningful, about one every three scenes: a whoosh under a whip
  (`"at": -0.15`), a soft hit on a reveal, a riser before a big line, a tick on a clock.
  `at` is seconds after the scene starts. `gain` 0.7 unless it should stand out.
- **music**: one bed for the whole ("calm piano", "ambient pad", "lofi beat"). It ducks
  under the voice by itself.
- **asset**: to force a picture you found with `aftercast assets find --project "words"`
  (it prints `a123 ...`; give 123).
- **make**: when nothing can show it (a title, a quote card, a number, a diagram), make an
  animation with the aftercast-motion skill in `ai/motion/<name>`, render it `--draft`, and
  set `"make": "<name>"`. Rare: it costs tokens.

Over a video (a stream, a talk), add scenes only where a cutaway helps, with `until`, so
the speaker stays on screen most of the time; memes and reactions are short (1 to 3 s).

## 3. Fill, check, render

1. `aftercast board fill` prints a line a scene: `s3 0:42 a1234 image branch 0.15 caption`.
   The number is the likeness (under 0.10 is weak). For a weak or wrong pick, change the
   scene's `find`, or give `asset`, and run `aftercast board fill --again`.
2. `aftercast board render --draft` makes the preview the owner watches. Never render
   without `--draft`: the owner exports from the page.
3. Overlays (a title, a lower third, a sticker) go straight into `ai/timeline.json` on
   track `v2`: `{"id":"t1","track":"v2","start":12.0,"end":16.0,"file":"ai/motion/title/out/title.mp4","place":[0.05,0.7,0.4,0],"fade_in":0.3,"fade_out":0.3}`
   (`place` is x, y, width, height as fractions; height 0 keeps the shape; times are
   recording seconds as `edit text` prints them). A plain title needs no file:
   `"text":"Line one\nLine two"` with `"place":[0,0.72,1,0]` (white, centred). To move or
   fade one, give `keys`: `{"x":[[0,0],[1.5,0]],"y":[[0,0.72],[1.5,0.6]],"opacity":[[0,1],[1.5,0.4]]}`
   (each point is seconds into the clip and the value, with `"smooth"` as a third to ease in).
   Music that ends with the video: `aftercast clip fit s2 --to 95` cuts it where it goes on alike (`--nth 2`: another way).
   Pictures on its beats: `aftercast clip beats c1 c2 c3 --bar`. A sound somewhere else: `aftercast clip set s4 chain=...` or a
   whole track with `aftercast clip track a2 --in hall:0.4 --echo 0.3`.
   A sound's level over time: `aftercast clip gain s4 --at 2=-3 --at 4=-18` (dB). Sound levels: a clip's `gain` (1 as it is, 0.5 about
   -6 dB) and `pan` (-1 to 1; for a track, a clip, `voice` or `whole` also
   `aftercast clip track a3 --level -12 --pan 0.2 --even 0.5 --tone "cut=80 three=3000:3"`), a track's `gain`, and the voice's own level as `voice` at the
   top of the file.

End with a short plain report: how many scenes, the weak ones you left, what you made.

## Custom shapes and the end of the video

- Draw what no asset has (badges, arrows, bubbles, frames, logos made of shapes) with
  `aftercast shape`: run `aftercast shape format` for the JSON, look at it first with
  `aftercast shape make drawing.json --out look.png`, then put it on with
  `aftercast shape add drawing.json --at <second of the video> --for 4 --x 0.5 --y 0.8`.
- `aftercast board paste <file or project> [--from 10:09] [--to 10:30] [--at end]`: copy a
  part of another video, sound file or project (picture and sound) onto this timeline, at a
  second of this recording or after its end. This is how to add an ending, a sign-off or a
  moment from another episode: one command, nothing to convert. A project's part pasted past
  the end goes on the voiceover track (`a1`): sound there is voice, and `aftercast edit chunks
  --redo` or the editor puts its words in the transcript. Never use
  `project add` for that (it joins whole files into the recording itself; `project drop`
  takes one out again).
- `aftercast board tail <seconds>` has the video go on after the recording ends (an end
  card, the music playing out); clips may be placed there.
- The owner's library of saved overlays and clips: look at it while storyboarding, before
  making something new. `aftercast favorite list` prints each with a PNG of how it looks
  (read it). A name as `folder/name` is in a folder. To build your own overlay, draw it
  with `aftercast shape`, then save the clips it made.
- Favourites are clips the owner keeps to use again: `aftercast favorite list`, then
  `aftercast favorite add <name> --at <second of the video>`. Save your own with
  `aftercast favorite save <name> <clip id>...`.
- A clip of `ai/timeline.json` may carry `crop` ([x,y,w,h] of its source), `flip_x`,
  `flip_y`, `group`, and on overlays `anim_in` / `anim_out`: fade, slide-up, slide-down,
  slide-left, slide-right, zoom, pop.
- `aftercast board swap <clip id> <asset id>` puts something else in a clip's place: its times,
  track, size and moves stay ("swap this clip with something else").
- `aftercast board reverse <clip id>` turns a video or sound clip backwards in place (again:
  forwards).
