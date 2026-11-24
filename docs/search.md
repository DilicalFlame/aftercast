# Finding things

One search covers everything in your streams: session names, what you said, chat, viewer
questions, what you typed, shell commands, text on screen, commits, chapters, notes and quests.
It runs on your machine, over `<home>/sessions`; nothing is sent anywhere.

```powershell
aftercast find "why did we pick rust over go"
aftercast find borrow checker kind:chat since:2w
aftercast browse                      # the same search in a full-screen browser
```

In the TUI, `:find <words>` on Home or the dashboard shows the best matches from earlier
sessions ("did I already cover this?"). It searches by words, so it answers at once.

## What you type

Plain words, plus filters that can go anywhere in the line (the same in `find` and `browse`):

| Filter | Meaning | Example |
|---|---|---|
| `series:` | One series (slug, short or full name) | `series:rdd` |
| `kind:` | Only these kinds, comma separated | `kind:chat,question` |
| `since:` | From this day on | `since:2w`, `since:2026-11-01` |
| `until:` | Up to this day | `until:yesterday` |

Days are `2026-11-20`, `today`, `yesterday`, `7d`, `2w` or `1m` (30 days). Flags do the same:
`--series`, `--kind`, `--since`, `--until`, `--limit`, `--json`.

### Kinds

| Kind | What it is | Also accepted as |
|---|---|---|
| `spoken` | What you said (transcript) | `say`, `speech`, `voice` |
| `chat` | Chat messages | `message` |
| `question` | Questions viewers put in your queue | `q` |
| `typed` | Text you typed, in runs | `keys`, `keyboard`, `typing` |
| `shell` | Shell commands (with the folder) | `cmd`, `command`, `terminal` |
| `screen` | Text read from the screen | `ocr`, `code` |
| `commit` | Git commits during the stream | `git` |
| `chapter` | Your checkpoints | `chapters` |
| `note` | Your notes | `notes` |
| `quest` | Quest changes | |

A session is searchable once `aftercast post` has run on it: the pipeline's last stage writes
`derived/passages.jsonl` (everything but speech, with times in the recording) and the index.
Nothing inside a redacted range is kept, and secret patterns are blanked first.

## How a result is ranked

`find` searches two ways and merges them (reciprocal rank fusion):

- **By words.** Every word has to be there, in any order; when no passage has them all, any
  of them will do. Good for names, identifiers and exact phrases (`Arc<Mutex>`).
- **By meaning.** A passage about "ownership and lifetimes" is found for "memory safety
  without a garbage collector". Good for ideas, and for Hindi or English queries over either.

A passage near the top of both lists beats one at the top of only one. The last column of each
result says how it was found: `words`, `meaning` or `words+meaning`. Session names (title,
folder, series, fuzzy: `rstprs` finds "rust parser") are listed above the passages.

`--mode` narrows it: `names` (sessions only), `words`, `meaning`, or `all` (the default).
Without the model set up, `all` quietly falls back to words and says so.

## Setting up meaning search

```powershell
aftercast setup                        # once; downloads the embedding model (about 600 MB)
aftercast post                         # transcripts and passages for a session
aftercast library embed                # vectors for every session that needs them
```

[BGE-M3](https://huggingface.co/BAAI/bge-m3) (Q8) runs in llama.cpp's `llama-server` on your
GPU, the same program GLM-OCR uses. It is multilingual. Each passage becomes a vector of 1024
numbers stored in `library/index.sqlite`; a session is embedded again only when its transcript
or passages change (`library embed --force` redoes all, needed after a model change). A search
embeds your query the same way, so one with meaning takes a few seconds while the model starts;
`--mode words` and `:find` are instant.

Spoken passages are neighbouring segments joined up to about 300 characters (never across a
pause of more than 8 seconds); every other kind is one passage per item (typed text is a run of
characters in one app, split at a 3 second pause or Enter).

## The browser

`aftercast browse [words]` is the whole library on one screen, in three tabs (F1, F2, F3;
Left and Right also switch on the last two). Up, Down, PageUp and PageDown move in every
list, Esc quits.

It looks and moves like the live TUI: the play button header, tab chips, rounded cards that
breathe when focused, a colored chip for every kind of passage and every status, your search
words lit in the hits, a spinner while it works. The mouse works too: click a tab or a row,
click a row twice to open it, scroll the wheel to move.

**Search (F1).** A search box over a list of hits, and a preview of the passages around the
selected one. Type to edit (filters work inside), Enter searches, Tab changes what it searches
by (all, names, words, meaning), and Enter on an unchanged search opens the hit in the pager
(scroll, `/` to search).

**Sessions (F2).** Every session, newest first: date, series, status, length, how far the
after-stream steps got (`post clips render`, or `FAILED`) and title. The pane beside it says
everything about the selected one: folder, size, link, pipeline state, what is searchable.

| Key | Does |
|---|---|
| Enter, v | Read the description as YouTube will show it (in the pager) |
| t, i | Read the transcript, or the digest `index.md` |
| p | Run `aftercast post` on it (the screen steps aside for the progress, then returns) |
| R | Run `aftercast render` |
| e | Make its search vectors (`library embed --session`) |
| x | Open its folder |
| d | Delete it: shows what goes and its size, `y` confirms, any other key cancels |
| s | Show one series at a time (each in turn, then all) |
| r | Show or hide rehearse sessions |

**Series (F3).** The series with episode counts, total length and the next number; `*` marks the
one the next stream goes to.

| Key | Does |
|---|---|
| Enter, u | Use it for the next stream |
| n | Make a new series (asks for the name) |
| P | Delete every episode of it and start the numbering over: lists them, and you must type the series name |
| X | The same, and forget the series too |

Nothing is deleted without a warning that lists what goes; YouTube is never touched.

## For scripts and Claude

`aftercast find ... --json` prints `{ sessions, passages, notes }`; each passage has session,
kind, who, start and end (seconds in the recording), text, score and how it was found. The
older `aftercast library search "words"` (spoken words only) still works.

## Limits

- Rehearse sessions are left out unless you ask for `series:rehearse`.
- Similarity is relative: the best results are the closest passages even when none is close.
- Search compares against every stored passage, which is instant for hundreds of hours.
- Keystrokes are searched as typed text only (shortcuts and single keys are not), and a stream
  recorded with key capture off has none.
