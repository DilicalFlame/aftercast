//! What a key does, by what is on the screen.

use super::*;

impl App {
    pub(super) fn key(&mut self, key: KeyEvent, view: &View) {
        self.key_here(key, view);
        // The palette or settings opened from Home return there when they close.
        if self.from_home {
            match self.mode {
                Mode::Normal => {
                    self.mode = Mode::Preflight;
                    self.from_home = false;
                }
                Mode::Preflight => self.from_home = false,
                _ => {}
            }
        }
    }

    pub(super) fn key_here(&mut self, mut key: KeyEvent, view: &View) {
        // In the palette, Ctrl+J/K (and Ctrl+N/P) move through the suggestions like ↓/↑;
        // plain letters type.
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        if ctrl
            && matches!(
                self.mode,
                Mode::Input {
                    prompt: Prompt::Palette,
                    ..
                }
            )
        {
            match key.code {
                KeyCode::Char('j' | 'n') => key = KeyEvent::new(KeyCode::Down, KeyModifiers::NONE),
                KeyCode::Char('k' | 'p') => key = KeyEvent::new(KeyCode::Up, KeyModifiers::NONE),
                // Other Ctrl+letters never type into the line.
                KeyCode::Char(c) if c != 'c' => return,
                _ => {}
            }
        }
        let ctrl_c =
            key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c');
        match std::mem::replace(&mut self.mode, Mode::Normal) {
            Mode::Normal if ctrl_c => self.mode = Mode::ConfirmQuit,
            Mode::Normal => self.normal_key(key.code, view),
            Mode::Input {
                prompt,
                mut text,
                pressed_at,
            } => match key.code {
                KeyCode::Esc => {}
                // In the palette, ↑/↓ choose a suggestion, Tab takes it, and Enter takes it
                // too when it was chosen or the line is not a command yet.
                KeyCode::Up | KeyCode::Down | KeyCode::Tab | KeyCode::Enter
                    if prompt == Prompt::Palette =>
                {
                    let suggestions = self.suggestions(&text, view);
                    let n = suggestions.len();
                    let take = match key.code {
                        KeyCode::Up | KeyCode::Down => {
                            if n > 0 {
                                let step = if key.code == KeyCode::Up { n - 1 } else { 1 };
                                self.pick = (self.pick + step) % n;
                                self.picked = true;
                            }
                            false
                        }
                        KeyCode::Tab => true,
                        // Enter takes the suggestion when one was chosen, when the line is
                        // not a command yet, or when its last word is half typed (no
                        // suggestion matches it exactly and no space ends it); otherwise
                        // it runs the line as typed.
                        _ => {
                            let exact = suggestions
                                .iter()
                                .any(|s| s.line.trim().eq_ignore_ascii_case(text.trim()));
                            let half_typed = text.contains(' ') && !text.ends_with(' ') && !exact;
                            n > 0
                                && !exact
                                && (self.picked
                                    || half_typed
                                    || palette(text.trim(), self.clock.now_ts()).is_err())
                        }
                    };
                    if key.code == KeyCode::Enter && !take {
                        self.submit(prompt, text.trim().to_owned(), pressed_at, view);
                        return;
                    }
                    if take && let Some(s) = suggestions.get(self.pick.min(n.saturating_sub(1))) {
                        text = s.line.clone();
                        self.pick = 0;
                        self.picked = false;
                    }
                    self.mode = Mode::Input {
                        prompt,
                        text,
                        pressed_at,
                    };
                }
                KeyCode::Enter => self.submit(prompt, text.trim().to_owned(), pressed_at, view),
                KeyCode::Backspace => {
                    self.pick = 0;
                    self.picked = false;
                    text.pop();
                    self.mode = Mode::Input {
                        prompt,
                        text,
                        pressed_at,
                    };
                }
                KeyCode::Char(c) if !ctrl_c => {
                    self.pick = 0;
                    self.picked = false;
                    text.push(c);
                    self.mode = Mode::Input {
                        prompt,
                        text,
                        pressed_at,
                    };
                }
                _ => {
                    self.mode = Mode::Input {
                        prompt,
                        text,
                        pressed_at,
                    }
                }
            },
            Mode::Preview { scroll } => match key.code {
                KeyCode::Enter => self.send(Command::Sync),
                KeyCode::Esc | KeyCode::Char('q') => {}
                KeyCode::Char('j') | KeyCode::Down => {
                    self.mode = Mode::Preview { scroll: scroll + 1 }
                }
                KeyCode::Char('k') | KeyCode::Up => {
                    self.mode = Mode::Preview {
                        scroll: scroll.saturating_sub(1),
                    }
                }
                _ => self.mode = Mode::Preview { scroll },
            },
            Mode::Help => {}
            // Home: j/k move through everything on it, Enter acts on what is focused.
            // Any key stops a countdown.
            Mode::Preflight if self.countdown.is_some() => {
                self.mode = Mode::Preflight;
                self.countdown = None;
                self.message = Some("countdown stopped".into());
            }
            Mode::Preflight => {
                self.mode = Mode::Preflight;
                self.home_input(key, view);
            }
            Mode::ConfirmStreamStop => {
                if key.code == KeyCode::Char('y') {
                    self.send(Command::Stream { on: false });
                }
            }
            Mode::ConfirmEnd => {
                if key.code == KeyCode::Char('y') {
                    self.send(Command::End { screen_s: 0 });
                }
            }
            Mode::Settings(mut page) => {
                match page.key(key.code, &view.config, &view.config_path, &view.obs) {
                    settings::Outcome::Close => return,
                    settings::Outcome::Reload => self.send(Command::Reload),
                    settings::Outcome::Command(cmd) => self.send(cmd),
                    settings::Outcome::Stay => {}
                }
                self.mode = Mode::Settings(page);
            }
            Mode::SeriesPick(i) => {
                let all = &view.series.all;
                let n = all.len().max(1);
                let digit = match key.code {
                    KeyCode::Char(c @ '1'..='9') => Some(c as usize - '1' as usize),
                    _ => None,
                };
                match key.code {
                    KeyCode::Esc | KeyCode::Char('q' | 'c') => {}
                    KeyCode::Char('j') | KeyCode::Down | KeyCode::Tab => {
                        self.mode = Mode::SeriesPick((i + 1) % n)
                    }
                    KeyCode::Char('k') | KeyCode::Up | KeyCode::BackTab => {
                        self.mode = Mode::SeriesPick((i + n - 1) % n)
                    }
                    KeyCode::Enter => match all.get(i) {
                        Some(s) if s.slug != view.series.slug => {
                            self.send(Command::Series {
                                name: s.slug.clone(),
                            });
                            self.message = Some(format!("switching to {}...", s.name));
                        }
                        _ => {}
                    },
                    _ => match digit.filter(|d| *d < all.len()) {
                        Some(d) => self.mode = Mode::SeriesPick(d),
                        None => self.mode = Mode::SeriesPick(i),
                    },
                }
            }
            Mode::ConfirmQuit => match key.code {
                KeyCode::Char('y') => self.finish(Command::Quit),
                KeyCode::Char('f') => self.finish(Command::Finalize),
                KeyCode::Char('n') | KeyCode::Esc => {}
                _ => self.mode = Mode::ConfirmQuit,
            },
            Mode::ConfirmDelete { cid, title } => {
                if key.code == KeyCode::Char('y') {
                    self.send(Command::DeleteCheckpoint { cid });
                    self.message = Some(format!("deleted checkpoint {title:?}"));
                }
            }
            Mode::ConfirmTitle(title) => match key.code {
                KeyCode::Char('y') | KeyCode::Char('n') | KeyCode::Esc => {
                    let ok = key.code == KeyCode::Char('y');
                    self.send(Command::ConfirmTitle { ok });
                    self.title_answered = Some(title);
                }
                _ => self.mode = Mode::ConfirmTitle(title),
            },
            Mode::Ended => match key.code {
                KeyCode::Char('f') => self.finish(Command::Finalize),
                KeyCode::Char('k') | KeyCode::Esc => {}
                // The final description goes up, the session ends, the TUI closes; then the
                // pipeline runs in the plain terminal.
                KeyCode::Char('p') => {
                    self.then = Then::Post;
                    self.finish(Command::Finalize);
                }
                KeyCode::Char('e') if local(view) => {
                    self.then = Then::Editor;
                    self.finish(Command::Finalize);
                }
                _ => self.mode = Mode::Ended,
            },
        }
    }

    pub(super) fn normal_key(&mut self, code: KeyCode, view: &View) {
        self.message = None;
        // The Starting Soon banner: Enter moves on to the main scene.
        if code == KeyCode::Enter && self.banner_up(view) {
            let name = view.config.obs.scenes.main.clone();
            self.send(Command::Scene { name });
            return;
        }
        let code = usual_key(code, &view.config.keys, local(view));
        let pressed_at = self.clock.now_ts();
        let input = |prompt| Mode::Input {
            prompt,
            text: String::new(),
            pressed_at,
        };
        if local(view) && self.recording_key(code, view, pressed_at) {
            return;
        }
        match code {
            KeyCode::Char('c') => self.mode = input(Prompt::Checkpoint { by: By::Tui }),
            KeyCode::Char('m') => self.mode = input(Prompt::Mark),
            KeyCode::Char('n') => self.mode = input(Prompt::Note),
            KeyCode::Char(':') => {
                self.pick = 0;
                self.picked = false;
                self.history(view);
                self.mode = input(Prompt::Palette)
            }
            KeyCode::Char('s') => self.mode = Mode::Preview { scroll: 0 },
            KeyCode::Char('r') => self.edit_readme = Some(view.readme.clone()),
            KeyCode::Char('0') => self.mode = Mode::Preflight,
            KeyCode::Char(',') => self.mode = Mode::Settings(settings::Page::default()),
            KeyCode::Char('?') => self.mode = Mode::Help,
            KeyCode::Char('q') => self.mode = Mode::ConfirmQuit,
            KeyCode::Char('b') => self.send(Command::Brb {
                on: None,
                by: By::Tui,
            }),
            KeyCode::Char('p') => self.send(Command::Privacy {
                on: None,
                by: By::Tui,
            }),
            KeyCode::Tab => self.focus = self.focus.step(1),
            KeyCode::BackTab => self.focus = self.focus.step(-1),
            KeyCode::Char(c) if Pane::from_key(c).is_some() => {
                self.focus = Pane::from_key(c).unwrap_or(self.focus)
            }
            // Back to the newest line (chat, log, following again) or the last chapter.
            KeyCode::End | KeyCode::Char('G') => match self.focus {
                Pane::Chat => self.chat_feed = Feed::default(),
                Pane::Log => self.log_feed = Feed::default(),
                _ => self.move_selection(isize::MAX / 2, view),
            },
            KeyCode::Home | KeyCode::Char('g') => self.move_selection(-isize::MAX / 2, view),
            // In Done, Enter (like u) puts the item back to waiting.
            KeyCode::Enter if self.focus == Pane::Questions && self.filter == Filter::Done => {
                self.undo(view)
            }
            KeyCode::Enter if self.focus == Pane::Questions => {
                self.question(view, QuestionAction::Show)
            }
            // A question can be dismissed; a supporter is thanked, never dismissed.
            KeyCode::Char('x') if self.focus == Pane::Questions => {
                match self.selected_item(view).map(|q| q.support.is_some()) {
                    Some(false) => self.question(view, QuestionAction::Dismiss),
                    Some(true) => {
                        self.message = Some("supporters are thanked with t, not dismissed".into())
                    }
                    None => {}
                }
            }
            KeyCode::Char('u') if self.focus == Pane::Questions => self.undo(view),
            KeyCode::Char('x' | 't')
                if self.focus == Pane::Questions && self.filter == Filter::Done =>
            {
                self.message = Some("already handled; u puts it back in the Inbox".into())
            }
            KeyCode::Char('t') if self.focus == Pane::Questions => {
                match self.selected_item(view).map(|q| q.support.is_some()) {
                    Some(true) => self.question(view, QuestionAction::Answer),
                    Some(false) => {
                        self.message =
                            Some("questions: Enter shows then answers, x dismisses".into())
                    }
                    None => {}
                }
            }
            KeyCode::Char(c @ ('[' | ']')) if self.focus == Pane::Questions => {
                self.filter = self.filter.step(if c == ']' { 1 } else { -1 });
                self.questions.select(None);
            }
            KeyCode::Char('j') | KeyCode::Down => self.move_selection(1, view),
            KeyCode::Char('k') | KeyCode::Up => self.move_selection(-1, view),
            KeyCode::Char('e') if self.focus == Pane::Chapters => {
                if let Some(c) = self.selected_checkpoint(view) {
                    self.mode = Mode::Input {
                        prompt: Prompt::Edit { cid: c.cid.clone() },
                        text: c.title.clone(),
                        pressed_at,
                    };
                }
            }
            KeyCode::Char('d') if self.focus == Pane::Chapters => {
                if let Some(c) = self.selected_checkpoint(view) {
                    self.mode = Mode::ConfirmDelete {
                        cid: c.cid.clone(),
                        title: c.title.clone(),
                    };
                }
            }
            _ => {}
        }
    }

    /// A recording's own keys: pause, retakes, stop, the outline. True when `code` was one.
    pub(super) fn recording_key(
        &mut self,
        code: KeyCode,
        view: &View,
        pressed_at: Timestamp,
    ) -> bool {
        use ac_core::command::OutputAction as A;
        match code {
            KeyCode::Char(' ') => self.send(Command::Record {
                action: if view.state.obs_record == Some(OutputState::Paused) {
                    A::Resume
                } else {
                    A::Pause
                },
            }),
            KeyCode::Char(c @ ('x' | 'X')) => self.send(Command::Retake {
                since_mark: c == 'X',
                pressed_at,
                by: By::Tui,
            }),
            KeyCode::Char('s') => self.mode = Mode::ConfirmEnd,
            KeyCode::Char('o') => {
                let path = outline_path(view);
                if !path.exists() {
                    let seed = "# One planned chapter a line. Enter on one in the Outline pane starts it.\n\n";
                    let _ = std::fs::write(&path, seed);
                }
                self.edit_readme = Some(path);
            }
            KeyCode::Enter if self.focus == Pane::Questions => {
                let items = outline(view);
                if let Some(title) = self.outline.selected().and_then(|i| items.get(i)) {
                    self.send(Command::Checkpoint {
                        title: title.clone(),
                        pressed_at,
                        by: By::Tui,
                    });
                    // On to the next one, ready for its turn.
                    self.outline.select_next();
                }
            }
            // The Inbox's keys mean nothing in the Outline.
            KeyCode::Char('t' | 'u' | '[' | ']') if self.focus == Pane::Questions => {}
            KeyCode::Enter => {}
            _ => return false,
        }
        true
    }

    pub(super) fn move_selection(&mut self, delta: isize, view: &View) {
        if local(view) && self.focus == Pane::Questions {
            let len = outline(view).len();
            if len > 0 {
                let current = self.outline.selected().unwrap_or(0) as isize;
                self.outline
                    .select(Some((current + delta).clamp(0, len as isize - 1) as usize));
            }
            return;
        }
        match self.focus {
            Pane::Chapters => {
                let len = view.state.checkpoints.len();
                if len > 0 {
                    let current = self.chapters.selected().unwrap_or(0) as isize;
                    self.chapters
                        .select(Some((current + delta).clamp(0, len as isize - 1) as usize));
                }
            }
            Pane::Questions => {
                let len = self.inbox(&view.state).len();
                if len > 0 {
                    let current = self.questions.selected().unwrap_or(0) as isize;
                    self.questions
                        .select(Some((current + delta).clamp(0, len as isize - 1) as usize));
                }
            }
            // The log and chat show newest at the bottom; "down" moves towards newer lines.
            Pane::Log => {
                let ids: Vec<&str> = view.state.log.iter().map(|e| e.id.as_str()).collect();
                self.log_feed.step(delta, &ids)
            }
            Pane::Chat => {
                let ids: Vec<&str> = view.chat.iter().map(|m| m.id.as_str()).collect();
                self.chat_feed.step(delta, &ids)
            }
        }
    }

    /// A key on Home: Tab moves between cards, j/k inside the focused one (wrapping),
    /// Ctrl+j/k (or Ctrl+arrows, Ctrl+h/l) between scenes. Before the session starts,
    /// Esc and 0 stay (Home is the only way in).
    pub(super) fn home_input(&mut self, key: KeyEvent, view: &View) {
        use home::{Card, Item};
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let cards = home::cards(view, self.home.tab);
        if !cards.contains(&self.home.card) {
            self.home.card = cards[0];
            self.home.pick = 0;
        }
        let scene = home::scene(view, self.home.scene.as_deref());
        let items = home::items(view, self.home.card, &scene);
        let last = items.len().saturating_sub(1);
        self.home.pick = self.home.pick.min(last);
        let focused = items.get(self.home.pick).cloned();
        match key.code {
            // Scenes: the next or previous one, wrapping.
            KeyCode::Char('j' | 'k' | 'h' | 'l')
            | KeyCode::Down
            | KeyCode::Up
            | KeyCode::Left
            | KeyCode::Right
                if ctrl =>
            {
                let scenes = &view.obs.scenes;
                if !scenes.is_empty() {
                    let now = scenes.iter().position(|s| *s == scene).unwrap_or(0);
                    let back = matches!(
                        key.code,
                        KeyCode::Char('k' | 'h') | KeyCode::Up | KeyCode::Left
                    );
                    let next = (now + if back { scenes.len() - 1 } else { 1 }) % scenes.len();
                    self.home.scene = Some(scenes[next].clone());
                    if matches!(self.home.card, Card::Mixer | Card::Sources) {
                        self.home.pick = 0;
                    }
                }
            }
            // Cards: Tab forward, Shift+Tab back, wrapping; cards with nothing to act on
            // are skipped.
            KeyCode::Tab | KeyCode::BackTab => {
                let now = cards.iter().position(|c| *c == self.home.card).unwrap_or(0);
                let step = if key.code == KeyCode::Tab {
                    1
                } else {
                    cards.len() - 1
                };
                let mut next = now;
                for _ in 0..cards.len() {
                    next = (next + step) % cards.len();
                    if !home::items(view, cards[next], &scene).is_empty() {
                        break;
                    }
                }
                self.home.card = cards[next];
                self.home.pick = 0;
            }
            // Inside a card, wrapping.
            KeyCode::Char('j') | KeyCode::Down => {
                self.home.pick = if self.home.pick >= last {
                    0
                } else {
                    self.home.pick + 1
                }
            }
            KeyCode::Char('k') | KeyCode::Up => {
                self.home.pick = if self.home.pick == 0 {
                    last
                } else {
                    self.home.pick - 1
                }
            }
            KeyCode::Char('g') | KeyCode::Home => self.home.pick = 0,
            KeyCode::Char('G') | KeyCode::End => self.home.pick = last,
            KeyCode::Enter | KeyCode::Char(' ') => {
                if let Some(item) = focused {
                    self.home_act(item, view);
                }
            }
            // h/l: Start and Quit side by side, an input's volume by 1 dB, a source hidden
            // or shown.
            KeyCode::Char(c @ ('h' | 'l')) => {
                let up = c == 'l';
                match focused {
                    Some(Item::Audio(name)) => {
                        if let Some(a) = view.obs.audio(&name) {
                            let db = (a.volume_db + if up { 1.0 } else { -1.0 }).round();
                            self.send(Command::Volume { input: name, db });
                        }
                    }
                    Some(Item::Source { scene, source }) => self.send(Command::Source {
                        source,
                        scene: Some(scene),
                        visible: Some(up),
                    }),
                    _ => {}
                }
            }
            // 1-3: straight to a card (columns) or a tab (tabs).
            KeyCode::Char(c @ '1'..='3') => {
                let n = c as usize - '0' as usize;
                if view.config.tui.home_layout == ac_core::config::HomeLayout::Tabs {
                    self.home.tab = n - 1;
                    let cards = home::cards(view, self.home.tab);
                    self.home.card = cards[0];
                } else if let Some(card) = cards.get(n - 1) {
                    self.home.card = *card;
                }
                self.home.pick = 0;
            }
            // The tabs layout: [ and ] switch tabs; the tab's card takes the focus.
            KeyCode::Char(c @ ('[' | ']'))
                if view.config.tui.home_layout == ac_core::config::HomeLayout::Tabs =>
            {
                let n = home::TABS.len();
                self.home.tab = (self.home.tab + if c == ']' { 1 } else { n - 1 }) % n;
                let cards = home::cards(view, self.home.tab);
                self.home.card = cards[0];
                self.home.pick = 0;
            }
            // v: the next layout, saved like any setting.
            KeyCode::Char('v') => {
                use ac_core::config::HomeLayout;
                let all = HomeLayout::ALL;
                let now = all
                    .iter()
                    .position(|l| *l == view.config.tui.home_layout)
                    .unwrap_or(0);
                let next = all[(now + 1) % all.len()];
                self.home = home::Focus {
                    scene: self.home.scene.take(),
                    ..home::Focus::default()
                };
                let value = ac_core::config::Value::Text(next.name().into());
                match ac_core::config::set_value(&view.config_path, "tui.home_layout", Some(value))
                {
                    Ok(()) => {
                        self.message = Some(format!("Home layout: {}", next.name()));
                        self.send(Command::Reload);
                    }
                    Err(e) => self.message = Some(e.to_string()),
                }
            }
            // c: change the series (a new session only: it starts over in the other one).
            KeyCode::Char('c') if !view.begun => {
                if !view.fresh {
                    self.message = Some("the series is fixed once a session is resumed".into());
                } else if view.series.all.len() < 2 {
                    self.message = Some("there is only one series (aftercast series new)".into());
                } else {
                    let here = view
                        .series
                        .all
                        .iter()
                        .position(|s| s.slug == view.series.slug)
                        .unwrap_or(0);
                    self.from_home = true; // Home stays underneath, and is where Esc returns
                    self.mode = Mode::SeriesPick(here);
                }
            }
            KeyCode::Esc | KeyCode::Char('0') if view.begun => self.mode = Mode::Normal,
            KeyCode::Char('q') if view.begun => self.mode = Mode::ConfirmQuit,
            KeyCode::Char('q') => self.finish(Command::Quit),
            // The Start (or Resume) button's key; started, on to the dashboard.
            // A recording counts down first, so the first words are not cut off.
            KeyCode::Char('s')
                if !view.begun && local(view) && view.config.record.countdown_s > 0 =>
            {
                self.countdown = Some(Instant::now());
            }
            KeyCode::Char('s') if !view.begun => {
                self.send(if home::go_live(view) {
                    Command::GoLive
                } else {
                    Command::Begin
                });
                self.starting_at = Some(std::time::Instant::now());
                if home::go_live(view)
                    && view.config.stream.starting_screen
                    && view.obs.scenes.contains(&view.config.obs.scenes.starting)
                {
                    self.banner_hold = Some(Instant::now());
                }
                self.mode = Mode::Normal;
            }
            KeyCode::Char(c @ ('R' | 'S' | 'M' | ',' | ':')) => self.home_key(c, view),
            _ => {}
        }
    }

    /// Enter on a Home item.
    pub(super) fn home_act(&mut self, item: home::Item, view: &View) {
        if let Some(cmd) = home::command(&item, view) {
            self.send(cmd);
        }
    }

    /// Home's fix keys (R, S, M) and its way out to settings (,) and the palette (:).
    pub(super) fn home_key(&mut self, c: char, view: &View) {
        match c.to_ascii_uppercase() {
            'R' => self.send(Command::Record {
                action: ac_core::command::OutputAction::Start,
            }),
            'S' => self.send(Command::Stream { on: true }),
            'M' => {
                if let Some(mic) = home::mic(&view.obs) {
                    let input = mic.name.clone();
                    self.send(Command::Mute { input, on: None });
                }
            }
            ',' => {
                self.from_home = true;
                self.mode = Mode::Settings(settings::Page::default());
            }
            ':' => {
                self.from_home = true;
                self.pick = 0;
                self.picked = false;
                self.history(view);
                self.mode = Mode::Input {
                    prompt: Prompt::Palette,
                    text: String::new(),
                    pressed_at: self.clock.now_ts(),
                };
            }
            _ => {}
        }
    }

    /// Palette suggestions for `text`, from OBS's lists and the settings.
    pub(super) fn suggestions(&self, text: &str, view: &View) -> Vec<palette::Suggestion> {
        let world = palette::World {
            obs: &view.obs,
            scene: view.state.scene.as_deref(),
            config: &view.config,
            recent: self.history.as_deref().unwrap_or_default(),
            local: local(view),
        };
        palette::suggest(text, &world).1
    }

    /// `:set <key> [value]` and `:reset <key>`: written to aftercast.toml, then reloaded.
    pub(super) fn set_setting(&mut self, key: &str, value: Option<&str>, reset: bool, view: &View) {
        let all = settings::all();
        let Some(s) = all.iter().find(|s| s.key.eq_ignore_ascii_case(key)) else {
            self.message = Some(format!("no setting {key:?} (Tab lists them)"));
            return;
        };
        let current = (s.get)(&view.config);
        let value = match (reset, value, &current) {
            (true, ..) => None,
            (false, Some(text), _) => match palette::parse_value(s, text) {
                Ok(v) => Some(v),
                Err(e) => {
                    self.message = Some(e);
                    return;
                }
            },
            (false, None, ac_core::config::Value::Bool(b)) => {
                Some(ac_core::config::Value::Bool(!b))
            }
            (false, None, v) => {
                self.message = Some(format!("{} is {} ({})", s.key, settings::show(v), s.label));
                return;
            }
        };
        let shown = value.as_ref().map_or_else(
            || {
                format!(
                    "default ({})",
                    settings::show(&(s.get)(&Default::default()))
                )
            },
            settings::show,
        );
        match ac_core::config::set_value(&view.config_path, s.key, value) {
            Ok(()) => {
                self.message = Some(format!("{} = {shown} · {}", s.key, s.when.text()));
                self.send(Command::Reload);
            }
            Err(e) => self.message = Some(e.to_string()),
        }
    }

    /// The selected Inbox item.
    pub(super) fn selected_item<'v>(
        &self,
        view: &'v View,
    ) -> Option<&'v ac_core::session_state::Question> {
        self.inbox(&view.state)
            .get(self.questions.selected()?)
            .copied()
    }

    /// Sends `action` for the selected question.
    pub(super) fn question(&mut self, view: &View, action: QuestionAction) {
        let selected = self.questions.selected();
        if let Some(q) = selected.and_then(|i| self.inbox(&view.state).get(i).copied()) {
            let qid = q.qid.clone();
            self.send(Command::Question { qid, action });
        }
    }

    pub(super) fn selected_checkpoint<'v>(
        &self,
        view: &'v View,
    ) -> Option<&'v ac_core::session_state::Checkpoint> {
        sorted_checkpoints(&view.state)
            .get(self.chapters.selected()?)
            .copied()
    }

    pub(super) fn submit(
        &mut self,
        prompt: Prompt,
        text: String,
        pressed_at: Timestamp,
        view: &View,
    ) {
        match prompt {
            Prompt::Checkpoint { by } => {
                let title = if text.is_empty() {
                    format!("Checkpoint {}", view.state.checkpoints.len() + 1)
                } else {
                    text
                };
                self.send(Command::Checkpoint {
                    title,
                    pressed_at,
                    by,
                });
            }
            Prompt::Mark => self.send(Command::Mark {
                label: Some(text).filter(|t| !t.is_empty()),
                pressed_at,
                by: By::Tui,
            }),
            Prompt::Note if text.is_empty() => {}
            Prompt::Note => self.send(Command::Note { text, pressed_at }),
            Prompt::Edit { cid } if !text.is_empty() => {
                self.send(Command::EditCheckpoint { cid, title: text })
            }
            Prompt::Edit { .. } => {}
            // Palette commands take their time when Enter is pressed.
            // Empty keeps the seconds from the settings.
            Prompt::EndScreen => match text.trim() {
                "" => self.send(Command::End {
                    screen_s: view.config.stream.end_screen_s.min(END_SCREEN_MAX_S),
                }),
                t => match end_seconds(t) {
                    Ok(screen_s) => self.send(Command::End { screen_s }),
                    Err(e) => self.message = Some(e),
                },
            },
            Prompt::Palette => match palette(&text, self.clock.now_ts()) {
                Ok(parsed) if !text.is_empty() => {
                    self.remember(&text, view);
                    self.run_palette(Ok(parsed), view);
                }
                other => self.run_palette(other, view),
            },
        }
    }
}

/// The actions the apps and the terminal both have, whose keys the owner may have changed
/// (`ac_core::action`): the key as the match above knows it. A key given away does nothing.
pub(super) fn usual_key(code: KeyCode, keys: &ac_core::action::Keys, recording: bool) -> KeyCode {
    const BOTH: [&str; 8] = [
        "live-chapter",
        "live-mark",
        "live-note",
        "live-break",
        "live-hide",
        "take-cut",
        "take-cut-mark",
        "record-pause",
    ];
    let name = match code {
        KeyCode::Char(' ') => "space".to_owned(),
        KeyCode::Char(c) if c.is_uppercase() => format!("shift+{}", c.to_lowercase()),
        KeyCode::Char(c) => c.to_string(),
        _ => return code,
    };
    let place = if recording { "record" } else { "live" };
    let shared = |a: &&ac_core::action::Action| {
        BOTH.contains(&a.id.as_str()) && a.places.iter().any(|p| p == place)
    };
    let usual = ac_core::action::table();
    let now = ac_core::action::in_force(keys);
    if let Some(a) = now.iter().filter(shared).find(|a| a.keys.contains(&name)) {
        let first = usual.iter().find(|u| u.id == a.id);
        let first = first.and_then(|u| u.keys.first()).map(String::as_str);
        return match first {
            Some("space") => KeyCode::Char(' '),
            Some(k) => match k.strip_prefix("shift+") {
                Some(c) => KeyCode::Char(c.chars().next().unwrap_or(' ').to_ascii_uppercase()),
                None => KeyCode::Char(k.chars().next().unwrap_or(' ')),
            },
            None => code,
        };
    }
    if usual.iter().filter(shared).any(|a| a.keys.contains(&name)) {
        return KeyCode::Null;
    }
    code
}
