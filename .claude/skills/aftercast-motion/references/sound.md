# Sound design, voice and music

Sound comes after the picture is approved: a changed animation moves every beat.

## Cues on beats: `aftercast motion mix <dir>`

The page's `beats` are its sound's clock (`aftercast motion events <dir>` lists them, with
derived ones: a list in `beats` gives `name.0`, `name.1`, ...). Write `cues.json` beside the page:

```json
[
  {"sound": "air", "type": "bed", "at": 0, "to_event": "end", "db": -28, "fade_in": 1, "fade_out": 1.5,
   "env": [["mark", 4]]},
  {"sound": "a412", "event": "card", "db": -14},
  {"sound": "soft whoosh", "event": "into2", "align": "start", "db": -28},
  {"sound": "sounds/riser.wav", "event": "mark", "align": "end", "db": -18},
  {"sound": "click", "event": "flip.3", "pitch": 1.18, "db": -20, "pan": -0.3}
]
```

- `sound`: an asset id (`a412`), a file beside the page, or words: the library's best sound for
  them (`aftercast assets find "..." --kind audio` to choose by hand first).
- `event` (or `at` in seconds) plus `offset`; `align`: `peak` for hits, pops and whooshes (the
  loudest moment lands on the beat), `start` for beds and long whooshes, `end` for risers that
  finish on a reveal.
- `pitch` (a repeated sound rising 0.9 to 1.3), `lp` and `hp` (Hz) to soften, `dur` to trim a
  tail, `pan` -1 to 1, `db`.
- Beds (`"type": "bed"`): `to_event` or `to`, `from` (seconds into the file), fades, `env` of
  `[beat or seconds, dB]` for a lift into the reveal. A short bed loops.
- `--quant 12` for a posterised page: beats snap to the pose where the change shows.

The mix prints each cue's offset from its beat (0 ms; anything over a frame is a bug) and the
peak, writes `out/sound.wav`, and `out/sound credits.txt` when a sound asks for credit.

Layering that works: 2 to 4 quiet beds (a tonal pad in one key, filtered air, a faint texture);
whooshes at -26 to -33 dB under every movement; hits and pops on top; a riser and a low hit
under the final reveal. Check with `aftercast motion loudness out/sound.wav`: about -20 LUFS for
a sound stem with music to come, peaks under -2 dBFS, no dead gaps.

## Taste

- Subtle and clean: soft pops, tonal clicks, marimba, airy whooshes, mechanical clicks.
- Whooshes only for movement (a camera move, a slide). A cut or shape-morph gets a pop, a tick
  or a soft hit.
- No dings, bells, typing or hums. A repeated sound varies in pitch and level.
- Map sound to meaning: pieces landing are tonal clicks; a card opening a slide; something
  shrinking into an icon a suction; the reveal a riser into a swell and a low hit.
- Under the owner's voice: beds 10 dB under it, few hits, nothing on top of a word.

## No library sound fits

`aftercast motion synth <dir>/sounds` makes whooshes, a pop, a tick, a soft hit, a shutter, a
riser and an air bed. `aftercast assets fetch freesound "..."` adds real ones to the library.

## Voice

The owner's own voice: `aftercast motion new --project`. A new voice-over script: about 2.2
words a second (10 s is 18 to 22 words, with the last 2 s for the end card), one line a shot,
true claims only, with delivery notes. Re-time `B` to the real take once it exists.

## Music

Write a prompt with the exact length, a BPM that matches the picture's rhythm (pulses every
0.62 s is 97 BPM), and a lift that lands on the reveal; 2 or 3 options. Music sits 8 to 10 dB
under the sound design. Paid generators use the owner's credits: only when asked, and check the
plan allows commercial use.
