# Templates

aftercast fills in text for you: the YouTube description of every stream, the replies of your
bot commands, the stream title, and any files you want in each new session folder. This page
explains how that works, where the files live, which variables you can use, and how to try a
template before you go live.

## The short version

1. Your stream description is a file: the session's `README.md`. It is a template, so it can
   contain `{{ placeholders }}` that aftercast fills in (episode number, chapters, links).
2. A new session gets a copy of `templates/session-readme.md` as its `README.md`. After that
   the README is yours; aftercast only reads it and never writes it.
3. While you stream, aftercast renders the README again whenever something changes
   (README saved, checkpoint, quest, question) and shows the result on Home. That rendered text
   is what is pushed to YouTube.
4. Everything you can put in `{{ }}` is listed by `aftercast template vars`.
5. Try a template safely with `aftercast template preview`. Nothing is saved or pushed.

## Writing a template

Templates use [minijinja](https://docs.rs/minijinja), which is the same syntax as Jinja2.

```text
{{ channel.series }} #{{ stream.episode_padded }}
{% if quest is defined %}Today's quest: {{ quest.title }}{% endif %}

## Chapters
{{ chapters_block }}

{% for q in questions_answered %}- {{ q.ts }} {{ q.author }}: {{ q.text }}
{% endfor %}
{% include "partials/links.md" %}
```

| You write | It does |
|---|---|
| `{{ stream.episode }}` | Prints a variable. |
| `{{ vars.tagline \| default("hi") }}` | Prints it, or `hi` when it does not exist. |
| `{% if quest is defined %}...{% endif %}` | Only when there is a current quest. |
| `{% for q in questions_answered %}...{% endfor %}` | Repeats for each item of a list. |
| `{% include "partials/links.md" %}` | Pastes another template file (which can use variables too). |
| `{# a comment #}` | Is dropped. |
| `<!-- private: ... -->` | HTML comments are dropped from the YouTube text, so use them for private notes in the README. |

Filters: `ts` (seconds to `1:05:15`), `truncate(n)`, `slug`, plus minijinja's built-ins such as
`upper`, `lower`, `join`, `default`.

A variable that does not exist is an **error**, not an empty string. That catches typos. Use
`default` (or `is defined`) when a value may be missing. To print a literal `{{`, write
`{% raw %}{{{% endraw %}`.

The README is markdown; after rendering it is turned into plain text for YouTube (links become
`text: url`, headings become plain lines, `<` and `>` are replaced because YouTube rejects
them). The result must be at most `readme.max_chars` (5000) characters.

## Where the files live

```text
<home>/templates/
  session-readme.md          the README every new session starts from
  partials/commands.md       the chat commands viewers can use (list yours here)
  partials/links.md          pieces you {% include %}
  partials/support.md
  session/                   optional: files copied into every new session folder
    notes.md.j2
  rust-deep-dives/           optional: a series folder, named by the series slug
    session-readme.md        used instead of the shared one for this series
    vars.toml                your own variables for this series
    partials/links.md        used instead of the shared partial
    session/todo.md          copied for this series only
```

`aftercast init` creates the shared files and never overwrites them.

### One folder per series

Every series can have its own folder under `templates/`, named by the series slug
(`aftercast series` lists the slugs). Lookup is always **the series folder first, then the
shared `templates/`**, file by file. So you only copy the files you want to differ; everything
else falls back to the shared version. This applies to the README seed, to `{% include %}`
and to the `session/` files. Run `aftercast template list` to see which file applies where.

A series with no folder simply uses the shared templates.

## Variables

There are two kinds: **facts** aftercast knows, and **your own** values.

Facts (see all of them with `aftercast template vars`):

| Name | What it is |
|---|---|
| `channel.series`, `channel.short` | The name and short name of this session's series. |
| `stream.title`, `stream.url`, `stream.video_id` | The broadcast. |
| `stream.episode`, `stream.episode_padded` | `5` and `005`. Numbered per series. |
| `stream.date`, `stream.started_at`, `stream.status` | Local date, local start time, session status. |
| `quest.title`, `quest.id`, `quest.source` | The current quest. **Undefined** until one is set. |
| `quests` | List of `{title, ts, vod_t}`. |
| `chapters`, `chapters_block` | The chapter list, and the ready-to-paste text (empty with fewer than 3 chapters). |
| `questions_answered` | List of `{author, text, ts}`. |
| `now.local`, `now.utc` | The moment of rendering. |
| `env.NAME` | Only environment variables listed in `readme.expose_env`. |

Your own values go in `vars`:

```toml
# aftercast.toml: the same for every series
[vars]
tagline = "I will sleep when it compiles..."
github = "https://github.com/you"
[vars.support]
kofi = "https://ko-fi.com/you"
```

```toml
# templates/rust-deep-dives/vars.toml: this series only, merged on top
tagline = "Slow, careful Rust."
[support]
kofi = "https://ko-fi.com/other"
```

Merging is by key: tables merge, anything else is replaced. In the example the series gets its
own `vars.tagline` and `vars.support.kofi` and keeps every other shared value. `aftercast
template vars` marks the values that come from `vars.toml`.

## Post steps per series

`templates/<slug>/post.toml` sets steps and models for that series, over `[post]` in
`aftercast.toml`. The keys are `use_vod`, `clean`, `correct`, `emotion`, `voice`, `frames`,
`ocr`, `transcriber`, `groq_text_model`, `language` and `whisper_model`; leave one out to follow
`aftercast.toml`. The switches, models and language chosen in `aftercast editor` are written
here, for the open project's series, and never to `aftercast.toml`. The editor also keeps what a
new edit of the series starts with: `pause_max_s`, `pause_speed`, `loudness` and `first_edit`.

```toml
# templates/idd/post.toml
clean = false   # this series' mic is quiet enough
```

## Files for every new session

Anything in `templates/session/` (and `templates/<series>/session/`, which wins on the same
name) is copied into a new session folder when it is created. A file ending in `.j2` is
rendered first and saved without the `.j2`:

```text
templates/session/notes.md.j2   ->   sessions/2026/2026-11-24_ep005/notes.md
```

The context at that moment has the episode, date, series, `vars` and `env`, but no chapters
yet. Files that already exist are never overwritten, and resuming a session does not copy
anything again. Only the README is re-rendered during the stream; these files are written once.

## The stream title

`channel.title_mode = "format"` sets the broadcast title when a **new** session is started from
Home, using `channel.title_format` (one line, at most 100 characters, same variables):

```toml
[channel]
title_mode = "format"
title_format = "{{ channel.short }} #{{ stream.episode_padded }} · {% if quest is defined %}{{ quest.title }}{% else %}Live coding{% endif %}"
```

It costs one YouTube API call. With `"keep"` (the default) the title you made in YouTube Studio
stays. A format with an error leaves the title alone and shows the error on Home.

## Trying a template (previews and checks)

None of these commands change anything or talk to YouTube.

```powershell
aftercast template preview                  # the last session's README, as YouTube will show it
aftercast template preview 5                # episode 5 (or a folder name, or a path)
aftercast template preview --markdown       # the markdown before it becomes plain text
aftercast template preview --sample         # a made-up session in the current series
aftercast template preview --sample --series rdd
aftercast template preview --file templates\session-readme.md --sample
                                            # any template file, e.g. the seed, with sample data
aftercast template vars [5] [--sample] [--json]   # every variable and its value
aftercast template check [5] [--sample]     # render everything, list every error
aftercast template list [--series rdd]      # which file applies, and from where
```

- `preview` opens the result in a full-screen pager like `less` when the output is a terminal:
  `j`/`k`/arrows scroll, Space and `b` page, `d`/`u` half a page, `g`/`G` top and bottom,
  `/` and `?` search forward and backward (lowercase ignores case, a capital is exact), `n`/`N`
  next and previous match, `h` help, `q` quits. `--no-pager`, or piping the output, prints it
  instead. The length check is in the status line and printed when you leave.
- Without the pager it prints the description and, on stderr, its length against the limit (`502 of 5000
  characters`, or how many are over; the exit code is 1 when over).
- `--sample` uses a made-up session (episode 1, a quest, three chapters, one answered
  question) so you can see a seed template filled in even when a previous session exists.
  When the current series has no previous session yet, `preview`, `vars` and `check` fall back
  to the next session of that series automatically.
- `check` renders the shared and series templates, the partials, the `session/*.j2` files, the
  session's README, every bot command and `title_format`, and prints each failure as
  `file:line:column: message`. It also reports a `vars.toml` that is not valid TOML. The exit
  code is 1 if anything failed, so it can run in a script.
- Inside the TUI, `:reload` re-reads the config, templates and `vars.toml`; the description on
  Home updates, and a template error is shown there with its line and column. `s` then Enter
  pushes it (`:sync`).

### Common errors

| Message | Meaning |
|---|---|
| `undefined value: 'x' is undefined` | A name that does not exist. Check `template vars`, or use `default`. |
| `unexpected end of input` / `unknown block` | An unclosed `{% if %}` or `{% for %}`. |
| `template not found: partials/x.md` | `{% include %}` of a file that is in neither the series folder nor `templates/`. |
| `description is N characters, M over the 5000 limit` | Shorten the README or the included partials. |

## How it fits together

```text
templates/<series>/session-readme.md  (else templates/session-readme.md)
        |  copied once when the session is created
        v
sessions/.../README.md   (yours; edit it any time)
        |  minijinja, with the context below
        v
.render/README.rendered.md  ->  plain text  ->  .render/description.txt  ->  YouTube
        ^
context = facts (episode, chapters, quest, ...) + [vars] + <series>/vars.toml + env
```

The same engine and context render bot command replies (`[bot.commands]` in `aftercast.toml`)
and the title format, so a variable that works in one works in all three.
