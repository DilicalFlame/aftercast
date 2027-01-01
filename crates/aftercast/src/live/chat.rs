//! Chat, bot, questions, latency, current quest and overlays in the controller
//! (specs/09-streambot.md, specs/05-time-sync.md "Latency measurement").

mod measure;
mod questions;

pub(super) use measure::*;

use std::collections::VecDeque;
use std::io::Write;
use std::sync::Arc;
use std::time::Duration;

use ac_bot::{Builtin, Cmd, Parsed};
use ac_core::chat::{ChatKind, ChatMessage, Support};
use ac_core::command::QuestionAction;
use ac_core::config::ReplyMode;
use ac_core::event::{
    BotReplyMode, By, EventKind, Level, QuestSource, ServiceStatus, Source, StreamStatus,
};
use ac_core::session::Status;
use ac_core::session_state::QuestionState;
use ac_core::time::{Timestamp, hms};
use ac_server::{Action, OverlayMsg};
use ac_youtube::chat::ChatUpdate;
use serde_json::{Value, json};
use tokio::time::Instant;

use super::{Controller, Msg, latency};

/// Messages kept for the TUI chat pane.
const CHAT_PANE: usize = 500;
/// Chat reaches aftercast about this long after it was typed (specs/05-time-sync.md).
const CHAT_DELIVERY_S: f64 = 0.5;
const QUESTION_MAX: usize = 300;

/// When a viewer sent `msg`: YouTube's publish time, which quiet-chat reconnect waits do not
/// delay; else arrival minus the usual delivery time. Never later than arrival (clock skew).
fn sent_at(msg: &ChatMessage) -> Timestamp {
    match msg.t_published {
        Some(p) if p <= msg.t_received => p,
        Some(_) => msg.t_received,
        None => msg.t_received.add_secs(-CHAT_DELIVERY_S),
    }
}
/// `!chapters` replies are cut to this many characters.
const CHAPTERS_REPLY: usize = 200;

impl Controller {
    pub(super) fn on_chat(&mut self, update: ChatUpdate) {
        match update {
            ChatUpdate::Connected => self.service_state("chat", ServiceStatus::Ok),
            ChatUpdate::Down { error, retry_in } => {
                if self.state.services.get("chat") != Some(&ServiceStatus::Retrying) {
                    self.emit(
                        "chat",
                        EventKind::ServiceError {
                            service: "chat".into(),
                            error: Some(error),
                            retry_in_s: retry_in.as_secs_f64(),
                        },
                    );
                    self.service_state("chat", ServiceStatus::Retrying);
                }
            }
            ChatUpdate::Stopped(error) => {
                self.notice = Some(format!("chat stopped: {error}"));
                self.emit(
                    "chat",
                    EventKind::ServiceError {
                        service: "chat".into(),
                        error: Some(error),
                        retry_in_s: 0.0,
                    },
                );
                self.service_state("chat", ServiceStatus::Down);
            }
            ChatUpdate::Offline => {
                self.service_state("chat", ServiceStatus::Down);
                if !self.state.ended {
                    self.emit(
                        "chat",
                        EventKind::StreamEnded {
                            source: Source::Chat,
                        },
                    );
                    self.set_status(Status::Ended);
                }
            }
            ChatUpdate::Message(msg) => self.chat_message(msg),
        }
    }

    fn chat_message(&mut self, msg: ChatMessage) {
        if let Some(log) = &mut self.chat_log {
            let line = serde_json::to_string(&msg).expect("chat serializes");
            if let Err(e) = writeln!(log, "{line}") {
                tracing::error!("writing chat.jsonl: {e}");
            }
        }
        let chat = Arc::make_mut(&mut self.chat);
        if chat.len() == CHAT_PANE {
            chat.pop_front();
        }
        chat.push_back(msg.clone());
        // History YouTube sends on connect is shown, never executed.
        let fresh = msg.t_published.unwrap_or(msg.t_received) >= self.started;
        // The `welcome` stream: the first message of each chatter, history included (someone who
        // spoke before aftercast connected is not new).
        let first = !matches!(msg.kind, ChatKind::Deleted | ChatKind::Other)
            && self.chatters.insert(msg.author_channel_id.clone());
        let returning = first && self.chatter_seen_before(&msg.author_channel_id);
        if first && fresh && self.begun && !self.overlays_off.contains("welcome") {
            self.overlays.send(OverlayMsg {
                overlay: "welcome".into(),
                action: Action::Update,
                data: json!({ "author": msg.author_name, "owner": msg.is_owner,
                              "moderator": msg.is_moderator, "member": msg.is_member,
                              "returning": returning,
                              "supporter": msg.support().is_some() }),
            });
        }
        if fresh && let Some(support) = msg.support() {
            return self.support_add(support, &msg);
        }
        // The bot answers (on stream, in chat) only once the session has started.
        if msg.kind != ChatKind::Text || !fresh || !self.begun {
            return;
        }
        // Cooldowns count from when each message arrived, not when it is handled.
        let at = msg.t_received;
        if let Some(parsed) = self.bot.as_mut().and_then(|bot| bot.parse(&msg, at)) {
            self.run_bot(parsed, &msg);
        }
    }

    fn run_bot(&mut self, p: Parsed, msg: &ChatMessage) {
        self.emit(
            "bot",
            EventKind::BotCmd {
                cmd: p.name.clone(),
                args: p.args.clone(),
                author: msg.author_name.clone(),
                level: p.level,
            },
        );
        let by = if p.level == Level::Owner {
            By::OwnerChat
        } else {
            By::Mod
        };
        // What a mod points at happened `latency` earlier on their screen; the owner
        // acts on the present (specs/05-time-sync.md, "Viewer-perceived time"). The
        // owner's other accounts (`bot.owner_accounts`) watch the delayed stream.
        let correction = if msg.is_owner { 0.0 } else { self.latency() };
        let moment = sent_at(msg).add_secs(-correction);
        let builtin = match p.cmd {
            Cmd::Custom { text, reply } => {
                // Overlays can play along: each run is an event, and counted (a command with
                // no text says nothing in chat and still counts).
                *self.command_counts.entry(p.name.clone()).or_default() += 1;
                if !self.overlays_off.contains("command") {
                    self.overlays.send(OverlayMsg {
                        overlay: "command".into(),
                        action: Action::Update,
                        data: json!({ "name": p.name, "author": msg.author_name,
                                      "moderator": msg.is_moderator || msg.is_owner }),
                    });
                }
                let text = self.render_reply(&p.name, &text);
                return self.reply(&p.name, text, reply);
            }
            Cmd::Builtin(b) => b,
        };
        match builtin {
            Builtin::Help => {
                let help = self.bot.as_ref().map(|b| b.help()).unwrap_or_default();
                self.reply(&p.name, help, ReplyMode::Chat);
            }
            Builtin::Q => self.question_add(&p.args, msg),
            Builtin::Quest => {
                let text = match self.state.quests.last() {
                    Some(q) => {
                        let mins = self.clock.now_ts().secs_since(q.t) / 60.0;
                        format!("Now: {} (for {mins:.0} min)", q.title)
                    }
                    None => "No quest set right now".into(),
                };
                self.reply(&p.name, text, ReplyMode::Overlay);
            }
            Builtin::Uptime => {
                let text = match self.live_since() {
                    Some(start) => {
                        format!("Live for {}", hms(self.clock.now_ts().secs_since(start)))
                    }
                    None => "Not live yet".into(),
                };
                self.reply(&p.name, text, ReplyMode::Overlay);
            }
            Builtin::Chapters => {
                let text = chapters_reply(&self.chapters);
                self.reply(&p.name, text, ReplyMode::Chat);
            }
            Builtin::Lurk => {
                let text = format!("{} is lurking", msg.author_name);
                self.reply(&p.name, text, ReplyMode::Overlay);
            }
            Builtin::Brb => self.brb(Some(true), by),
            Builtin::Back => self.brb(Some(false), by),
            Builtin::Chapter if p.args.is_empty() => {}
            Builtin::Chapter => {
                let title: String = p.args.chars().take(100).collect();
                self.emit_render(
                    "bot",
                    EventKind::Checkpoint {
                        cid: ulid::Ulid::generate().to_string(),
                        title: title.clone(),
                        pressed_at: moment,
                        by,
                        latency_corrected_s: (correction > 0.0).then_some(correction),
                    },
                );
                self.reply(&p.name, format!("chapter: {title}"), ReplyMode::Overlay);
            }
            Builtin::Mark => self.emit(
                "bot",
                EventKind::Mark {
                    label: Some(p.args).filter(|a| !a.is_empty()),
                    pressed_at: moment,
                    by,
                    replay_path: None,
                },
            ),
            Builtin::Lat => match p.args.parse() {
                Ok(counter) => {
                    self.latency_sample(counter, sent_at(msg));
                }
                Err(_) => self.notice = Some(format!("!lat needs a number, got {:?}", p.args)),
            },
            Builtin::Title if p.args.is_empty() => {}
            Builtin::Title => {
                self.notice = Some(format!("set the YouTube title to {:?}? (y/n)", p.args));
                self.pending_title = Some(p.args);
            }
        }
    }

    /// Renders a custom command's template; a broken template replies with nothing.
    fn render_reply(&mut self, name: &str, src: &str) -> String {
        let (ctx, _) = ac_template::context(&ac_template::ContextInput {
            config: &self.config,
            meta: &self.session.meta,
            state: &self.state,
            now: self.clock.now_ts(),
            series: Some(&self.series_ctx),
        });
        self.renderer
            .render_str(&format!("bot.commands.{name}"), src, &ctx)
            .unwrap_or_else(|e| {
                self.notice = Some(format!("!{name}: {e}"));
                String::new()
            })
    }

    /// Sends a bot reply where the chat cap allows; beyond it, to the toast overlay.
    fn reply(&mut self, cmd: &str, text: String, mode: ReplyMode) {
        if text.trim().is_empty() {
            return;
        }
        let now = self.clock.now_ts();
        let Some(route) = self.bot.as_mut().map(|bot| bot.route(mode, now)) else {
            return;
        };
        if route.chat {
            self.send_chat(text.clone());
        }
        if route.overlay {
            self.toast(&text);
        }
        let mode = match (route.overlay, route.chat) {
            (true, true) => BotReplyMode::Both,
            (false, true) => BotReplyMode::Chat,
            (true, false) => BotReplyMode::Overlay,
            (false, false) => BotReplyMode::None,
        };
        self.emit(
            "bot",
            EventKind::BotReply {
                cmd: cmd.into(),
                mode,
                text,
            },
        );
    }

    /// Posts to chat in the background (a network round trip must not stall the session).
    pub(super) fn send_chat(&mut self, text: String) {
        let Some(chat_id) = self.session.meta.live_chat_id.clone() else {
            self.notice = Some("no live chat for this broadcast".into());
            return;
        };
        let yt = self.yt.clone();
        tokio::spawn(async move {
            if let Err(e) = yt.send_chat(&chat_id, &text).await {
                tracing::warn!("sending chat: {e}");
            }
        });
    }

    pub(super) fn toast(&self, text: &str) {
        if !self.overlays_off.contains("toast") {
            self.overlays.send(OverlayMsg {
                overlay: "toast".into(),
                action: Action::Update,
                data: json!({ "text": text }),
            });
        }
    }

    /// `!title`, confirmed in the TUI.
    /// The title of the session; a stream's is set on YouTube first, so the two stay alike.
    pub(super) async fn set_title(&mut self, title: String) {
        let title: String = title.trim().chars().take(100).collect();
        if title.is_empty() || title == self.title {
            return;
        }
        if !self.local() && !self.rehearse {
            let id = self.session.meta.video_id.clone();
            if let Err(e) = self.yt.update_title(&id, &title).await {
                self.notice = Some(format!("title not set: {e}"));
                return;
            }
            self.emit(
                "youtube",
                EventKind::TitlePushed {
                    title: title.clone(),
                },
            );
        }
        self.session.meta.title_at_start = Some(title.clone());
        self.title = title;
        self.save_session();
        self.render();
    }

    /// Takes a message out of the chat, on YouTube and here.
    pub(super) async fn remove_message(&mut self, id: String) {
        if !self.rehearse
            && let Err(e) = self.yt.delete_chat(&id).await
        {
            self.notice = Some(format!("the message is still there: {e}"));
            return;
        }
        Arc::make_mut(&mut self.chat).retain(|m| m.id != id);
    }

    /// Keeps a viewer from chatting, and takes what they wrote away here (YouTube does there).
    pub(super) async fn block(&mut self, channel_id: String, seconds: Option<u32>) {
        let chat = self.session.meta.live_chat_id.clone().unwrap_or_default();
        if !self.rehearse
            && let Err(e) = self.yt.ban(&chat, &channel_id, seconds).await
        {
            self.notice = Some(format!("they can still chat: {e}"));
            return;
        }
        Arc::make_mut(&mut self.chat).retain(|m| m.author_channel_id != channel_id);
        self.notice = Some(match seconds {
            Some(s) => format!("quiet for {} minutes", s.div_ceil(60)),
            None => "blocked".into(),
        });
    }

    pub(super) async fn confirm_title(&mut self, ok: bool) {
        let Some(title) = self.pending_title.take() else {
            return;
        };
        if !ok {
            self.notice = Some("title change dropped".into());
            return;
        }
        let id = self.session.meta.video_id.clone();
        match self.yt.update_title(&id, &title).await {
            Ok(()) => {
                self.notice = Some(format!("title set to {title:?}"));
                self.title = title.clone();
                self.emit("youtube", EventKind::TitlePushed { title });
            }
            Err(e) => self.notice = Some(format!("title not set: {e}")),
        }
    }

    /// The external quest file changed: `{ "id", "title", ... }` (specs/09, "External context").
    pub(super) fn quest_file(&mut self) {
        let path = self.home.path(&self.config.external.current_quest_file);
        let Ok(text) = std::fs::read_to_string(&path) else {
            return;
        };
        let mut obj = match serde_json::from_str::<Value>(&text) {
            Ok(Value::Object(obj)) => obj,
            _ => {
                tracing::warn!("{}: not a JSON object", path.display());
                return;
            }
        };
        let Some(title) = obj
            .remove("title")
            .and_then(|t| t.as_str().map(str::to_owned))
        else {
            tracing::warn!("{}: no \"title\"", path.display());
            return;
        };
        let id = obj.remove("id").and_then(|t| t.as_str().map(str::to_owned));
        let current = self.state.quests.last();
        if current.is_some_and(|q| q.title == title && q.id == id) {
            return;
        }
        self.emit_render(
            "external",
            EventKind::QuestSet {
                id,
                title,
                source: QuestSource::External,
                extra: Some(obj).filter(|o| !o.is_empty()),
            },
        );
    }

    /// Sends each stateful overlay's content when it changed: now, question, brb,
    /// latency, chapters. Overlays turned off with `:overlay <name> off` are hidden.
    pub(super) fn sync_overlays(&mut self) {
        let hide = || (Action::Hide, Value::Null);
        let live = self.state.stream == Some(StreamStatus::Live) && !self.state.ended;
        let now = match self.state.quests.last() {
            Some(q) if live => (
                Action::Show,
                json!({
                    "quest": q.title,
                    "live_since_ms": self.live_since().map(Timestamp::unix_ms),
                }),
            ),
            _ => hide(),
        };
        let question = self
            .state
            .questions
            .iter()
            .filter(|q| q.state == QuestionState::Shown)
            .max_by_key(|q| q.shown_at)
            .map_or_else(hide, |q| {
                let data = json!({ "author": q.author, "text": q.text, "support": q.support });
                (Action::Show, data)
            });
        let brb = if self.state.brb {
            let since = self.state.brb_starts.last().map(|t| t.unix_ms());
            (Action::Show, json!({ "since_ms": since }))
        } else {
            hide()
        };
        let starting = match self.starting_since {
            Some(since) => (
                Action::Show,
                json!({ "since_ms": since.unix_ms(), "avatar": self.config.overlay.avatar }),
            ),
            None => hide(),
        };
        let latency = match (&self.latency_run, &self.latency_auto) {
            (Some(run), _) => (Action::Show, json!({ "start_ms": run.start.unix_ms() })),
            (None, Some(a)) => (
                Action::Show,
                json!({ "start_ms": a.start.unix_ms(), "mini": true }),
            ),
            _ => hide(),
        };
        let chapters = self
            .state
            .checkpoints
            .iter()
            .max_by_key(|c| c.pressed_at)
            .filter(|_| live)
            .map_or_else(hide, |c| (Action::Show, json!({ "title": c.title })));
        // Facts overlays show about this computer and the stream (the awake counter's sources).
        let system = (
            Action::Show,
            json!({
                "boot_ms": ac_capture::system::boot_unix_ms(),
                "live_since_ms": self.live_since().filter(|_| live).map(Timestamp::unix_ms),
            }),
        );
        let tally = (Action::Show, json!({ "counts": self.command_counts }));
        for (name, (action, data)) in [
            ("tally", tally),
            ("system", system),
            ("now", now),
            ("question", question),
            ("brb", brb),
            ("starting", starting),
            ("latency", latency),
            ("chapters", chapters),
        ] {
            let (action, data) = if self.overlays_off.contains(name) {
                hide()
            } else {
                (action, data)
            };
            let msg = OverlayMsg {
                overlay: name.into(),
                action,
                data,
            };
            if self.overlay_sent.get(name) != Some(&msg) {
                self.overlay_sent.insert(name, msg.clone());
                self.overlays.send(msg);
            }
        }
        // The status bar leaves out an overlay whose own source is switched off in the scene
        // on air: hidden is hidden, docked or not.
        let hidden: Vec<&str> = self.state.scene.as_deref().map_or_else(Vec::new, |scene| {
            self.obs_media
                .sources_in(scene)
                .filter(|i| !i.enabled)
                .filter_map(|i| i.overlay.as_deref())
                .collect()
        });
        let msg = OverlayMsg {
            overlay: "status".into(),
            action: Action::Show,
            data: json!({ "hidden": hidden }),
        };
        if self.overlay_sent.get("status") != Some(&msg) {
            self.overlay_sent.insert("status", msg.clone());
            self.overlays.send(msg);
        }
    }

    pub(super) fn chat_pane(&self) -> Arc<VecDeque<ChatMessage>> {
        self.chat.clone()
    }
}

/// Lowercase letters and digits only, for near-duplicate questions.
fn normalise(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// `ts title` per chapter, joined; latest first when it would not fit.
fn chapters_reply(chapters: &[ac_template::chapters::Chapter]) -> String {
    let line = |c: &ac_template::chapters::Chapter| format!("{} {}", c.ts, c.title);
    let all: Vec<String> = chapters.iter().map(line).collect();
    let text = all.join(" · ");
    if text.chars().count() <= CHAPTERS_REPLY {
        return if text.is_empty() {
            "No chapters yet".into()
        } else {
            text
        };
    }
    let mut out = String::new();
    for l in all.iter().rev() {
        let next = if out.is_empty() {
            l.clone()
        } else {
            format!("{out} · {l}")
        };
        if next.chars().count() > CHAPTERS_REPLY {
            break;
        }
        out = next;
    }
    out
}

#[cfg(test)]
mod tests;
