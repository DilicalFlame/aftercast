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

`aftercast browse [words]` is the whole library behind one prompt, like a command palette. No
tabs: what you type decides what is listed.

```text
why rust over go                  names and words, everywhere
borrow kind:chat since:2w         only chat, in the last two weeks
@ status:posted steps:none        sessions that still need post
# rdd                             find a series
> delete                          what can be done with the selected item
```

**The list** is chosen by the first character:

| Start with | Lists |
|---|---|
| (nothing) | Everything: session names, and every word said, chatted, typed or shown |
| `@` | Sessions, newest first, with status, length and how far the steps got |
| `#` | Series, with episode counts and which one the next stream goes to |
| `>` | Actions for the item that was selected: read, post, render, embed, open the folder, delete... |

**Filters** go anywhere in the line and work in whichever list they make sense for:

| Filter | In | Values |
|---|---|---|
| `series:` | everything, sessions | a series (completes from yours) |
| `kind:` | everything | `spoken chat question typed shell screen commit chapter note quest`, comma separated |
| `since:` `until:` | everything, sessions | `today yesterday 7d 2w 1m` or a date |
| `in:` | everything | one session (completes from yours) |
| `by:` | everything | `words` (instant), `meaning`, `all` |
| `status:` | sessions | `created live ended finalized posted` |
| `steps:` | sessions | `none post clips render failed` |
| `sort:` | sessions | `date length name` |
| `rehearse:` | everything, sessions | `yes` |

**Completion shows what exists.** While you type a filter name (`ser`) or its value
(`series:r`), a box lists the matches with what each does; Tab takes the first (or the one you
picked with Up and Down), Esc closes it. An empty prompt shows the four lists, the newest
sessions, and, beside them, which filters work in the highlighted list. F1 is the whole guide
(every list, filter, value and key).

| Key | Does |
|---|---|
| Enter | Open the selected item: a hit or a session in the pager, a series becomes the one for the next stream, an action runs |
| Ctrl-O | List the actions for the selected item (the same as typing `>`) |
| Ctrl-S | Search by meaning as well. It starts a model, so it is asked for; typing alone is instant |
| Tab, Up, Down | Complete; pick |
| Ctrl-U | Clear the prompt |
| Esc | Close completions, then clear the prompt, then quit |
| F1 | The guide |

Actions that change anything warn first and say what goes: a session delete needs `y`, a
series prune needs you to type the series name. `p`-type steps (post, render, embed) run in the
terminal so you see their progress, then you come back. YouTube is never touched.

It looks like the live TUI: the play button header, rounded cards, a colored chip for every
kind of passage, status and list, your words lit in the hits, a spinner while it works. The
mouse works too: click a row, click it twice to open it, wheel to scroll.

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
