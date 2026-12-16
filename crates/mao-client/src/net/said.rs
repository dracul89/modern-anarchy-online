//! What the game says: its texts, the feedback lines and the formatted ones.
//!
//! `World::add` hands every message to `add_said`; each method here takes the one it is for and leaves the rest.

use super::*;

impl World {
    pub(super) fn add_said(&mut self, m: &Message) {
        self.text_said(m);
        self.feedback_said(m);
        self.formatted_feedback_said(m);
    }

    /// The game's own text (`5f4b442a`), as the chat's system line.
    fn text_said(&mut self, m: &Message) {
        if m.kind == 0x5f4b442a {
            if let Some(text) = mao_net::n3::chat_text(&m.data) {
                // (packed texts in it, `~&` and base-85 words naming a text.mdb text and its arguments up to a `~`, as the
                // answers to the organization's commands have: LDB.dll's `RemoteFormat::ParseString`)
                let text = match crate::feedback::texts() {
                    Some(texts) if text.contains("~&") => mao_formats::ldb::parse_string(texts, &text),
                    _ => text,
                };
                self.game_lines.push(crate::chatwindow::Line::new(crate::chatwindow::Kind::System, mao_net::chat::plain(&text)).with_markup("", &text));
            }
        }
    }

    /// `Feedback` (`50544d19`): a text.mdb line by its category and key ("You are too far away; please move closer!" when a
    /// fight is out of reach), shown in the chat as the original's feedback lines are.
    fn feedback_said(&mut self, m: &Message) {
        if m.kind == 0x50544d19 && m.identity.1 == self.own {
            if let Ok(p) = mao_net::schema::Schema::global().parse_n3(m.kind, &m.data) {
                let int = |f: &str| p.value.get(f).and_then(mao_net::schema::Value::as_int).unwrap_or(0) as i32;
                if let Some(text) = crate::feedback::texts().and_then(|t| t.get(int("CategoryId"), int("MessageId"))).filter(|t| !t.is_empty()) {
                    self.game_lines.push(crate::chatwindow::Line::new(crate::chatwindow::Kind::Combat, text.to_string()));
                }
            }
        }
    }

    /// `FormatFeedback` (`206b4b73`): a feedback line with its arguments.
    fn formatted_feedback_said(&mut self, m: &Message) {
        if m.kind == 0x206b4b73 && m.identity.1 == self.own {
            // (its `Message` is packed, `~&` and base-85 words naming a text.mdb text and its arguments: LDB.dll's
            // `RemoteFormat` unpacks it)
            let parsed = mao_net::schema::Schema::global().parse_n3(m.kind, &m.data).ok();
            let packed = parsed.as_ref().and_then(|p| match p.value.get("Message") {
                Some(mao_net::schema::Value::Str(t)) if t.starts_with("~&") => Some(t.clone()),
                _ => None,
            });
            // (`FormatFeedbackIIR_t`, Gamecode FUN_10039557 -> FUN_1005aff0, by its last word: 1 is the tradeskill window's
            // build text alone, GlobalSignals +0x1d8 into FUN_100de45e, and not the chat)
            let kind = parsed.as_ref().and_then(|p| p.value.get("Unknown2")).and_then(mao_net::schema::Value::as_int).unwrap_or(0);
            let text = match (packed, crate::feedback::texts()) {
                (Some(t), Some(texts)) => Some(mao_formats::ldb::remote(texts, &t)).filter(|t| !t.is_empty()),
                _ => mao_net::n3::feedback_text(&m.data),
            };
            if let Some(text) = text {
                if kind == 1 {
                    crate::tradeskill::push_event(crate::tradeskill::Event::Feedback(text));
                } else {
                    self.game_lines.push(crate::chatwindow::Line::new(crate::chatwindow::Kind::Combat, text));
                }
            }
        }
    }
}
