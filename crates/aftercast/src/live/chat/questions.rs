//! Questions and support: on the list, on the screen.

use super::*;

impl Controller {
    /// `!q`: one open question per viewer, near-duplicates dropped, at most 300 chars.
    pub(super) fn question_add(&mut self, text: &str, msg: &ChatMessage) {
        let text: String = text.trim().chars().take(QUESTION_MAX).collect();
        if text.is_empty() {
            return self.toast("usage: !q <your question>");
        }
        let open =
            |state: QuestionState| matches!(state, QuestionState::Open | QuestionState::Shown);
        let key = normalise(&text);
        let questions = &self.state.questions;
        if questions
            .iter()
            .any(|q| open(q.state) && q.author_id == msg.author_channel_id)
        {
            return self.toast(&format!(
                "{}: you already have an open question",
                msg.author_name
            ));
        }
        if questions
            .iter()
            .any(|q| open(q.state) && normalise(&q.text) == key)
        {
            return self.toast("that question is already in the queue");
        }
        self.emit(
            "bot",
            EventKind::QuestionAdd {
                qid: ulid::Ulid::generate().to_string(),
                author: msg.author_name.clone(),
                author_id: msg.author_channel_id.clone(),
                text,
                support: None,
            },
        );
        self.toast(&format!("question received from {}", msg.author_name));
    }

    /// Whether this channel chatted on an earlier stream; remembers it for the next ones. Only
    /// the channel id is kept, in `<home>/state/chatters.txt` (rehearse: `<home>/rehearse`).
    pub(super) fn chatter_seen_before(&mut self, id: &str) -> bool {
        let file = self.home.join(if self.rehearse {
            "rehearse/chatters.txt"
        } else {
            "state/chatters.txt"
        });
        let known = self.known_chatters.get_or_insert_with(|| {
            std::fs::read_to_string(&file)
                .unwrap_or_default()
                .lines()
                .map(str::to_owned)
                .collect()
        });
        if !known.insert(id.to_owned()) {
            return true;
        }
        let saved = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&file)
            .and_then(|mut f| writeln!(f, "{id}"));
        if let Err(e) = saved {
            tracing::error!("writing chatters.txt: {e}");
        }
        false
    }

    /// A Super Chat, Super Sticker or membership joins the inbox, pinned above the
    /// questions, so it can be read and thanked long after chat has scrolled past it.
    pub(super) fn support_add(&mut self, support: Support, msg: &ChatMessage) {
        let text = match msg.text.trim() {
            "" if msg.kind == ChatKind::Supersticker => "(sticker)".to_owned(),
            "" => "(no message)".to_owned(),
            t => t.chars().take(QUESTION_MAX).collect(),
        };
        let (support_label, support_member) =
            (support.label.clone(), support.kind == ChatKind::Membership);
        let what = match support.kind {
            ChatKind::Membership => "membership".to_owned(),
            _ => format!("{} Super Chat", support.label),
        };
        self.emit(
            "chat",
            EventKind::QuestionAdd {
                qid: ulid::Ulid::generate().to_string(),
                author: msg.author_name.clone(),
                author_id: msg.author_channel_id.clone(),
                text,
                support: Some(support),
            },
        );
        // The alert plays at once; the inbox keeps the message for later.
        if !self.overlays_off.contains("alert") {
            self.overlays.send(OverlayMsg {
                overlay: "alert".into(),
                action: Action::Update,
                data: json!({ "author": msg.author_name, "amount": support_label,
                              "text": msg.text.trim().chars().take(80).collect::<String>(),
                              "member": support_member }),
            });
        }
        self.notify_support(msg, &what, support_member);
        self.notice = Some(format!(
            "{what} from {}: pinned in the inbox",
            msg.author_name
        ));
    }

    /// A desktop notification for a supporter: the amount (or "New member") on top, who and what
    /// they wrote under it, the aftercast mark on the left.
    pub(super) fn notify_support(&self, msg: &ChatMessage, what: &str, member: bool) {
        let cfg = &self.config.notify;
        // Not for the fixtures a mock run (and the tests) replay: those are not supporters.
        if !cfg.supporters
            || std::env::var_os("AFTERCAST_NO_TOAST").is_some()
            || matches!(self.obs, super::super::obs::ObsLink::Fake { .. })
        {
            return;
        }
        // The mark Windows shows is a file: written once into the home's state folder.
        let logo = self.home.path(std::path::Path::new("state/toast-logo.png"));
        if !logo.exists() {
            if let Some(dir) = logo.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let _ = std::fs::write(
                &logo,
                include_bytes!("../../../../../assets/logo/logo-128.png"),
            );
        }
        let text: String = msg.text.trim().chars().take(160).collect();
        let body = if text.is_empty() {
            msg.author_name.clone()
        } else {
            format!("{}: {text}", msg.author_name)
        };
        ac_capture::toast::show(
            ac_capture::toast::Toast {
                title: if member {
                    "New member".to_owned()
                } else {
                    what.to_owned()
                },
                body,
                note: "aftercast".into(),
                image: logo.exists().then_some(logo),
                sound: cfg.sound,
            },
            |e| tracing::warn!("desktop notification: {e}"),
        );
    }

    pub(crate) fn question(&mut self, qid: String, action: QuestionAction) {
        let Some(q) = self.state.questions.iter().find(|q| q.qid == qid) else {
            self.notice = Some("no such question".into());
            return;
        };
        let kind = match (action, q.state) {
            (QuestionAction::Show, QuestionState::Open) => EventKind::QuestionShow { qid },
            (QuestionAction::Show | QuestionAction::Answer, QuestionState::Shown) => {
                EventKind::QuestionAnswered { qid }
            }
            (QuestionAction::Answer, QuestionState::Open) => EventKind::QuestionAnswered { qid },
            (QuestionAction::Dismiss, QuestionState::Open | QuestionState::Shown) => {
                EventKind::QuestionDismiss { qid }
            }
            // From Done: back on stream, or back to waiting.
            (QuestionAction::Show, QuestionState::Answered | QuestionState::Dismissed) => {
                EventKind::QuestionShow { qid }
            }
            (QuestionAction::Reopen, QuestionState::Answered | QuestionState::Dismissed) => {
                EventKind::QuestionReopen { qid }
            }
            _ => return,
        };
        // Answered questions can become chapters (stream.chapter_on_question).
        self.emit_render("tui", kind);
    }
}
