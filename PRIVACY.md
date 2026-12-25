# Privacy policy

Last updated: 2026-12-26

aftercast is a desktop app and a command line tool that run on your own computer. It has no server, no
account system and no analytics. This policy explains what it does with your data when
you sign in with your Google account, and what leaves your computer when a recording is
transcribed.

## What aftercast accesses

aftercast asks for one Google OAuth scope:
`https://www.googleapis.com/auth/youtube.force-ssl` (YouTube Data API v3).

With it, aftercast:

- reads your channel and the live broadcast you point it at (title, status, start and end
  times, live chat id);
- updates that video's description (chapters and links rendered from your own session
  README), keeping its title, category and tags unchanged;
- reads your stream's live chat, posts chat messages you or your bot commands send, and
  changes the video title when you confirm a `!title` request;
- in later versions: sets thumbnails you generate.

It does not read your Google profile, email address, contacts or any other Google data.

## Where your data goes

- **OAuth tokens** are stored in your operating system's credential store (Windows
  Credential Manager) under the service name `aftercast`. They never leave your computer
  except in requests to Google's own APIs.
- **Session data** (events, chat messages, rendered descriptions, logs, recordings
  metadata) is written to the folder you choose as the aftercast home, on your own disk.
- **Returning viewers**: the YouTube channel id of everyone who chats is added to
  `state/chatters.txt` in your home (nothing else about them), so the `welcome` overlay can tell
  a returning viewer from a new one. Delete the file to forget them.
- **Key presses and shell commands** you type during a session are recorded into the
  session folder (`keys.jsonl.zst`, `shell.jsonl`) and never leave your computer; typed
  text is also shown live on the `keys` overlay if you add it to OBS. Nothing is kept in
  privacy mode, in password managers, in windows whose title looks like a password or
  sign-in page, or while a password box has focus; text that looks like an access token or
  key is dropped or redacted before it is written, and window titles are never stored.
  Turn either off with `capture.keys` / `capture.shell`.
- **Newer versions.** The desktop app asks GitHub once a day for the newest version and downloads
  it. GitHub sees your IP address, as for any download; nothing about you or your work is sent.
  Turn it off with `updates = false` under `[app]`, or in Settings, This computer.
- The overlay and local API server listens only on `127.0.0.1`; other computers cannot
  reach it.
- **Transcription and reading by Groq.** By default the audio of a recording is sent to
  [Groq](https://groq.com/privacy-policy/) to be transcribed, and the transcript's text
  (with the session's title, series and word list) to one of its models for fixing terms,
  emotion and spelling, with the Groq API keys you add, which are kept in the credential
  store. What was said in privacy mode is silenced first and its words are left out. To
  keep all of it on your computer, choose this computer in the editor's Prepare view, or
  set `transcriber = "faster-whisper"` and `groq_text_model = ""` in `aftercast.toml`.
- **The editor's Claude tab** runs the `claude` program installed on your computer, under
  your own account with Anthropic, and gives it the lines of the project you ask about.
- Apart from these, aftercast sends data only to Google (YouTube Data API and OAuth
  endpoints) and to programs on your own machine (OBS via `127.0.0.1`). It does not send
  data to the developer. No Google user data is sent to Groq or Anthropic.
- aftercast does not sell, share or transfer Google user data, and does not use it for
  advertising or to train AI models.

aftercast's use of information received from Google APIs adheres to the
[Google API Services User Data Policy](https://developers.google.com/terms/api-services-user-data-policy),
including the Limited Use requirements.

## Removing access and data

- Sign out: `aftercast auth logout` deletes the stored token.
- Revoke access at any time at <https://myaccount.google.com/permissions>.
- Delete your aftercast home folder to remove all local session data.

## Contact

Questions or concerns: open an issue at <https://github.com/DilicalFlame/aftercast/issues>.
