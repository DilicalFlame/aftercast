---
name: aftercast-edit
description: Edit an aftercast project (a recorded diary, voice-over or podcast) into one clean file in out/ - cut redone sentences keeping the later take, false starts, spoken cue words and long pauses - with undoable aftercast edit commands. Use when asked to edit, clean up or tighten a project, or remove retakes, redos, repetitions or silences from it.
---

# aftercast-edit

The owner records in one go and redoes sentences when they stumble. Your job: turn the
recording into the final file by cutting, never by rewriting. Every change goes through
`aftercast edit` (never edit `.trash/cuts.json` or media by hand). The source file is never
touched; `out/<title>.m4a` is rendered again after each command; each command is one undo step.

Session: commands use the latest session; add `--session <folder or episode>` otherwise.
Streams and audio projects alike; with a picture the render is an `.mp4` and takes much longer, so run `cut` with `AFTERCAST_NO_RENDER=1` set and `render` once at the end.

## Work on chunks, never on words.json

`words.json` (the post transcript) is **not** fit for editing: Whisper over the whole
recording merges a phrase said again into one line, so retakes are missing from it (on the
owner's diary a third of the redos were invisible), and its word times drift. Editing
uses **chunks**: the audio split at every pause, each piece transcribed on its own
(`derived/chunks.json`, made on first use, ~5x real time on the GPU). Every attempt is
there, and chunk edges are real pauses, so cuts never land inside a word. With
`post.clean` (the default) chunks come from the voice alone (`media/vocals16k.wav`), which
splits restarts into their own chunks far more often. Breath and room noise (Whisper
writes "करते हैं", "हुआ है" for it) are recognised by being unlikely speech *and* quiet,
and hidden. Whisper also writes a sentence said twice in one breath only once, at full
confidence; such a chunk shows as one word stretched over seconds and is split there on
its own, so both takes are lines. After `aftercast post` reruns, `aftercast edit chunks --redo` rebuilds the
chunks; edits are kept (they are stored as times) and `retakes` may then find more.

## Commands

| Command | Does |
|---|---|
| `aftercast edit log` | Edits so far and the length before and after. Start here. |
| `aftercast edit fillers [--cut] [--all]` | Lists um, like, matlab and their kind where they stand alone. `--cut` takes out the ones that mean nothing for sure, `--all` the others too: read those first |
| `aftercast edit silences [--max 0.6] [--speed 4] [--off]` | Sets the longest pause kept between speech (breath and noise in it go too); with `--speed` what lies beyond it plays that many times faster, where otherwise it is removed. A setting, applied at every render: it follows later cuts and rebuilt chunks. |
| `aftercast edit retakes` | Candidates: `R<n> C<a>-C<b>, keeps C<k>:` and the chunks' text. |
| `aftercast edit text [--from C40 --to C60]` | The edit as it stands: `C12 7:18.0 text`, cut and noise chunks left out. |
| `aftercast edit split C<n>` | Splits one chunk at its short pauses, for a retake that starts inside it. Renumbers later chunks. |
| `aftercast edit cut <range>... --why <reason>` | One edit of one or more ranges: `C12`, `C12-C15`, or times `7:18.2-7:30.9`. |
| `aftercast edit undo [ID]` | Removes the last edit, or edit ID. |
| `aftercast edit render` | Renders `out/` again (after an interrupted command, or after cuts made in the editor). |
| `aftercast edit render --preset send` | Exports the video as the app does, into `out/fulls/`. `aftercast edit presets` lists them: YouTube, podcast, GIF, ProRes, WAV and others. `--guess` only says how large and how long. |
| `aftercast edit check --json` | What may be wrong before an export, each with its second, words and a way to put it right: black, still, silent, loud, flashing, missing files, titles over the edge, captions, keys on the screen. Looks through the video once; `--quick` does not. `--meant KEY` when the owner says one is meant. |
| `aftercast jobs`, `aftercast jobs add <project> --preset youtube` | The list of exports of every project, and one more on it. |
| `aftercast clip exchange --to otio` | The timeline for another editor (`fcpxml` for Resolve and Final Cut, `edl`), into `out/other-editors/`; `--from FILE` takes one in, in place of the timeline there is. |
| `aftercast edit render --from 62 --to 95` | Only that part, in seconds of the video; `--from 62 --frame` is one PNG, `--tracks` each track as a WAV. |
| `aftercast edit repair [--hum] [--clicks] [--crackle] [--ess] [--echo 0.5] [--studio] [--clean 1]` | With nothing: says what the recording seems to need. Else puts it right, each with an amount 0 to 1 (0 off). `--echo` and `--studio` take about as long as a render the first time and may need `--fetch` (ask the owner first: it downloads a model). |
| `aftercast edit find "words"` | Where they stand: lines, captions, titles, markers, names and descriptions. `--part` inside other words too. |
| `aftercast edit replace "after cast" Aftercast [--dry] [--only line,title]` | Writes the other in all of them at once. Look with `--dry` first. Words beside them keep their times. |
| `aftercast edit who` | Who speaks which line, found by their voices. `--people 2` when you know how many, `--name 2=Asha`, `--line C12=2` for a wrong line. `--remember 2` keeps the voice for the series: only when that person said yes. `--forget Asha`. |
| `aftercast edit translate hi en` | The lines in other languages, each at its own time, by Claude (`--by model`: the model here). Changed lines only are made again. `--line C3 --text "..."` writes one by hand, `--rm` takes a language out. |
| `aftercast edit sounds` | Laughter, applause, music, a door, rain where nobody speaks. `--take 1,2` or `--take all` writes them as lines such as `[laughter]`, `--leave` offers them no more. |
| `aftercast clip captions` | The captions, and how quick each is to read. `--from-words` makes them clips on a track, which `clip split`, `clip join`, `clip hold ID --for 3`, `clip to-line` and `clip rm` change; `--lang hi` is one more track of them in a language `edit translate` made, `--another` one to write by hand; `--off` has the words make them again. |
| `aftercast edit loudness [LUFS]` | Measures how loud it is; with a number (-14 YouTube, -16 podcast) or `off`, what an export is brought to. |
| `aftercast editor` | The same edit in the owner's desktop app. It shares `.trash/cuts.json` with these commands, so read `aftercast edit log` again after the owner has used it; its cuts reach `out/` at its Export or the next render. Spots the owner marked while listening are in `.trash/marks.json` (`at` in source seconds, `note`): look at those first. Its Claude tab runs this skill with `AFTERCAST_NO_RENDER` set: `cut`, `undo` and `pauses` then change the edit and leave the render to the owner's Export. |
| `aftercast words --below 0.5` | Words Whisper was unsure of in words.json: transcript errors, not edits. |

## Workflow

1. `aftercast edit log`. Do not redo what is there.
2. **Pauses**: `aftercast edit silences` once (0.6 s suits talking to camera, 0.4 brisk).
   Run it again with another `--max` to change it, `--off` to lift it; it is no edit to undo.
3. **Read everything once**: `aftercast edit text`. The whole recording is ~250 short
   lines; reading it is the job. Mark every place the speaker starts over:
   - a sentence said again (later take wins, even when the earlier one sounded fine),
   - false starts and fragments ("जब... एक ब...", "या तो दुखर में" before "और या तो दुखी..."),
   - spoken cue words: "दोबारा"/"दुबारा", "फिर से", "again", "one more time",
   - swearing or asides about the recording itself ("what the hell bro").
   Use `aftercast edit retakes` as a cross-check, not the source of truth: it finds
   sentences that start alike, and one or two words said right before the chunk that
   starts with them ("लेकिन" then "लेकिन फिर"), so it also flags two different sentences
   that share an opening ("क्योंकि...", "तो बस", "शायद हाँ" then "शायद..."). Judge each.
4. **A take that starts inside a chunk** (one long line holding the end of one sentence and
   the first try of the next, or "दुबारा दुबारा लेकिन सोचिए"): `aftercast edit split C<n>`,
   then cut the parts. Splitting renumbers what follows: cut everything after it first, or
   read the lines again before cutting.
5. **Cut** all confirmed ranges in **one** `aftercast edit cut C..-C.. C.. ... --why retake`.
   A cut `C<a>-C<b>` removes those chunks and the pause after them, so the join is the pause
   before `C<a>` then `C<b+1>`; choose `a` and `b` so both sides are whole sentences.
   When a sentence was tried three times, cut the first two.
6. **Check**: `aftercast edit retakes` again and `aftercast edit text` once more. Every join
   should read as one sentence leading into the next. Stop when nothing real is left.
7. **Report** to the owner: `aftercast edit log`, the out file, and what you were unsure
   of (chunk, time, why). When in doubt, do not cut: list it.

## Mistakes to avoid

- Editing from `words.json` or `S` references: retakes are missing there.
- Cutting the later take. The take that goes on to finish the thought stays.
- Trusting `retakes` blindly: "two sentences starting with the same word" is not a redo.
- Many cut commands: each renders the whole file (~20 s) and is its own undo step.
