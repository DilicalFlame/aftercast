# Finding things

aftercast has three ways to search your streams. All of them work on what is already in
`<home>/sessions`; nothing is sent anywhere.

| You want | Use | Needs |
|---|---|---|
| A session by its title, folder or series, or by date | `aftercast find` | nothing |
| A word or phrase that was said | `aftercast find --text` or `aftercast library search` | a processed session (`aftercast post`) |
| What was said **about** something, in other words | `aftercast find --semantic` | `aftercast setup` once, then `aftercast library embed` |

## Sessions: by name and by time

```powershell
aftercast find parser                  # titles, folder names and series names
aftercast find rstprs                  # fuzzy: letters in order also match "rust parser"
aftercast find --since 2w              # the last two weeks
aftercast find borrow --since 2026-11-01 --until 2026-11-20 --series rdd
aftercast find --json                  # for scripts
```

Every word of the query has to match. A word that appears in the text scores higher than one
that only matches as letters in order, and a match at the start of a word scores higher still.
`--since` and `--until` take `2026-11-20`, `7d`, `2w`, `1m` (30 days), `today` or `yesterday`.
`--series` takes a slug, short name or full name. Results are newest first when there is no
query.

## Words that were said

`aftercast find "borrow checker" --text` lists matching sessions and, below them, the matching
transcript lines with their time in the recording. The same filters apply. It is a full-text
index (SQLite FTS5): every word must be present, in any order. Nothing from privacy ranges is
indexed.

## Meaning: semantic search

```powershell
aftercast setup                        # once: also downloads the embedding model (about 600 MB)
aftercast library embed                # make vectors for every processed session
aftercast find "why did we pick rust over go" --semantic
aftercast find "debugging a deadlock" --semantic --series idd --since 1m
```

Output is the best passages across your sessions, best first: similarity (1.00 is identical),
session, time in the recording, and the text. A passage about "ownership and lifetimes" is
found for the query "memory safety without a garbage collector" although they share no word.

### How it works

1. **Passages.** Each session's transcript (`derived/words.json`, without redacted ranges)
   is cut into passages: neighbouring segments joined up to about 300 characters, never across
   a pause of more than 8 seconds.
2. **Vectors.** Every passage becomes a vector of 1024 numbers by
   [BGE-M3](https://huggingface.co/BAAI/bge-m3) (Q8, about 600 MB) running in llama.cpp's
   `llama-server` on your GPU, the same program GLM-OCR uses. It is multilingual, so Hindi,
   English and a mix of both share one index. Nothing leaves your machine.
3. **Index.** Vectors are stored, normalized, in `library/index.sqlite` next to the text index.
   A session is embedded again only when its transcript changed.
4. **Search.** Your query is embedded the same way (the model starts for each search, a few
   seconds), then compared with every stored passage by cosine similarity; the filters
   (`--series`, `--since`, `--until`) apply first.

`aftercast library embed [--session S] [--force]` makes the vectors; run it after
`aftercast post`. A search tells you when some sessions have no current vectors.

### Limits

- Needs the GPU model server like OCR does; if `aftercast setup` has not been run you get a
  message saying so.
- Search compares against every stored passage, which is instant for hundreds of hours of
  streams. Nothing here needs a vector database yet.
- Similarity is relative: the top results are the closest passages even when none is close.
  Look at the score; below about 0.4 is usually noise.
- Changing the embedding model needs `library embed --force`. Vectors of another size are
  skipped, never mixed.
