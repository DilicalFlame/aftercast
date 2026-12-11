# When it looks wrong

| Symptom | Cause | Fix |
|---|---|---|
| Black or empty frames on a 3D page | no WebGL without a GPU | `--gpu` on every command |
| No text at all | a font that never loaded, or a NaN in a fade | `fonts: [...]` names it; the command prints `page:` errors, read them |
| A frame differs every render | `Math.random`, `Date.now` or a timer in the page | `M.rand(a, b)`, everything from t |
| A long line runs off the frame | no wrap | `words({ width })` (default 80 % of the frame) |
| Ghost copies of fast things | too few motion blur sub-frames | 12 sub-frames over a half-frame shutter, averaged |
| A morph's curve flips inside out | interpolating to an opposite curvature | bend to the target's curvature first, then travel |
| Moving parts overlap | different speeds | one shared angle or path; each starts when the one ahead is a third away |
| Thin grid lines flicker | 1 to 2 px lines resampled by the push | about 3.5 px, lower opacity, whole-pixel offsets |
| End logo off-centre | the file's middle is not the logo's, or the camera drifts | `M.place` by the visible middle; no drift on the end card |
| An icon pixelates on the final push | it is part of a screenshot | draw it as its own vector layer |
| A fade snaps off | an ease that ends fast | `ease.inOutSine` over about 1 s |
| Gradient type unreadable | gradient on a colour field | solid ink on fields; gradients only on dark |
| Posterised motion uneven | 25 fps does not divide by 8 or 12 | render at 24 fps |
| Shadow offset wrong at 4K | offsets ignore the scale | `M.sticker` scales them; multiply your own by `M.SCALE` |
| A kink in a smooth move | two paths joined at a handover | one continuous curve for the whole move |
| A white thing vanishes on white | no edge | a thin dark outline as it reaches the white |
| Words early or late against the voice | timed by hand | `wordTimes(line)` from `voice.js`; after the project is edited again, `new --project` in a fresh folder |
| `--alpha` render is opaque | the page paints its ground | leave the ground clear on transparent renders |
| A cue lands late | its loudest moment is not its start | `align: "peak"` (default) for hits, `start` for beds |
| The computer freezes | many 4K renders at once | one or two at a time; `--draft` first |
