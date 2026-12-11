# Over and into real footage

Only footage the owner shot or may use.

## Over footage

Render with `--alpha` (the page leaves its ground clear) to a ProRes 4444 `.mov`, then lay it on
the video: `ffmpeg -i clip.mp4 -i over.mov -filter_complex "[0][1]overlay=0:0" -c:a copy out.mp4`.
Titles, lower thirds and callouts work this way. Match the clip's frame rate (`ffprobe`; many
clips are 24 fps whatever their name says).

## Into footage: the animation ends on the clip's first frame

1. Pull the frame it must land on: `ffmpeg -ss <s> -i clip.mp4 -frames:v 1 target.png`, and put
   it beside the page.
2. Measure the object in it (position, size, angle), keep the numbers in one place, and set
   the last pose to them. Lay the last still over the target to check, adjust.
3. Check left and right and which way round it sits against the real thing.

Two blends that work:

- **Black falls away**: the animation is on black, the object shrinks onto its target, the
  black fades to show the held frame, the drawn object melts into the real one over about
  0.5 s, the clip plays.
- **Pull back from black**: the target frame, frozen, scales from huge down to 100 %, anchored
  on a dark area so its light edges creep in; the drawn object scales at the same rate, so it
  reads as one move; melt into the real object in the last quarter second.

Mismatched looks are what stop a blend: flat footage wants a flat render. Measure the mean
frame-to-frame difference around the join (a spike is a visible pop), and keep the sound's
tail running over the join. Stills do not show whether a blend works: the owner checks it at
full speed.

## On a moving thing

`aftercast motion track clip.mp4 --point x,y` follows points from the first frame (read them
off `aftercast motion grid` of that frame). One point gives a position; two or more add a
turn and a scale; four, clockwise from top left on something flat, give corners for
`M.pin`. Pick corners of high-contrast texture: flat walls, sky and anything that changes
(a screen, a face) lose the track. Load `<clip>.track.js` in the page with a script tag, size
the page to the clip, and draw at `M.follow("<clip>", t)`; render with `--alpha` and lay it
over. Where it reports lost, cut the shot shorter or start the track later in the clip.

## Behind a person

`aftercast motion matte clip.mp4` gives the person on a clear ground (MODNet, made
for people). Stack three layers: the clip, the animation, the matte on top, so the
graphic sits between the background and the person:
`ffmpeg -i clip.mp4 -i anim.mov -i "clip matte.mov" -filter_complex "[0][1]overlay[a];[a][2]overlay" out.mp4`.
Check the edges at full speed: hair and fast hands soften.
