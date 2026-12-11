---
name: aftercast-motion
description: Make motion graphics with aftercast, built as code and rendered frame by frame up to 4K, with no AI video or image model - SaaS, app and product animations, motion ads, logo reveals, launch videos, kinetic type, animated quotes and explainers timed to a project's own voice, end cards and title sequences, 3D UI panels, illustrated characters, Blender product shots, and animations laid over or run into real footage. Always shows a numbered storyboard for approval before building. Use when asked for an animation, motion graphics, a SaaS or product video, a promo, an ad, a logo animation, animated text over a recording, or notes on one of these, even if "motion graphics" is never said.
---

# aftercast-motion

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

## Commands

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

## The page contract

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

## The workflow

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
   `references/sound.md`.
8. **Notes rounds.** Copy the page before each round, apply every note, look at stills again,
   say what changed in plain words. Keep every version. Say what was checked: stills are not
   playback, and nobody here can hear the mix.

## Kinds of work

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
  4444 `.mov` to lay over a video; for running into a clip see `references/footage.md`.
  `track` and `matte` put graphics on a moving thing or behind a person: see the same file.
- **Illustrated characters**: draw or find a flat figure, `cutout`, `grid` to place pins,
  `M.puppet`; keep moves small and on the voice's beats, posterised for a hand-made feel.

## The rules that make it look good

Full list with reasons in `references/style.md`; the ones that matter most:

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

## Keep it above board

Brands the owner owns or may use; a spec ad for another brand says "Spec ad. Not affiliated
with <brand>." at the end and is never run as paid advertising. Only assets the owner made or
may use: the library stores each one's license, and `mix` writes the credits its sounds ask
for to `out/sound credits.txt` for the description. Nothing claimed on screen or in a voice
that the owner cannot back up. Personal details out of every screenshot.

## When it looks wrong

`references/pitfalls.md`.
