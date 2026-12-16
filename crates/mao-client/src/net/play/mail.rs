//! The mail windows and the messages they are for.

use super::*;

impl Play {
    /// Mail, as the server sends it.
    pub(super) fn mail_message(&mut self, frame: &frame::Frame) {
        if let Some(m) = Message::parse(frame).filter(|m| m.kind == 0x333b2867) {
            if let Some(entries) = mao_net::mail::parse_list(&m.data) {
                self.pending.mail_entries = Some(entries);
            }
            if let Some(mail) = mao_net::mail::parse_mail(&m.data) {
                let item = mail.item.and_then(|(low, high, _)| {
                    let lookup = |id: u32| self.db.get(mao_formats::resource::Id { kind: mao_formats::item::TEMPLATE, instance: id }).ok().flatten().and_then(|d| mao_formats::item::Item::parse(&d));
                    let template = lookup(low).or_else(|| lookup(high))?;
                    let icon = template.icon().and_then(|id| self.gear_textures.get(mao_formats::item::ICON_TYPE, id).map(|t| std::sync::Arc::new(crate::gear::Icon { id, width: t.width as usize, height: t.height as usize, rgba: t.rgba })));
                    Some((template.name, icon))
                });
                self.pending.mail_opened = Some(crate::mailbox::Opened { mail, item });
            }
            if let Some(change) = mao_net::mail::parse_flags(&m.data) {
                self.pending.mail_flags = Some(change);
            }
            if let Some((0, n)) = n3::mail_count(&m.data) {
                self.pending.mail_count = Some(n);
            }
        }
    }

    /// The mail windows: check the inbox at the nearest known terminal, or send a mail.
    pub(super) fn mail_commands(&mut self) {
        while let Ok(command) = self.from_window.mail.try_recv() {
            match command {
                crate::mailbox::MailCommand::Inbox => {
                    if let Some(serial) = crate::mailbox::nearest_terminal(&self.db, self.current, self.position[0], self.position[2]) {
                        self.uses += 1;
                        let _ = self.connection.send(&n3::use_object(self.own, self.uses, (0xc773, serial)));
                        self.inbox_due = Some(Instant::now() + Duration::from_millis(900));
                    }
                }
                crate::mailbox::MailCommand::Open(id) => {
                    let _ = self.connection.send(&mao_net::mail::open(self.own, id));
                }
                crate::mailbox::MailCommand::Take(id) => {
                    let _ = self.connection.send(&mao_net::mail::take(self.own, id));
                }
                // (`N3Msg_ReturnMail`: the mail goes back; the list again a moment later, as after a delete)
                crate::mailbox::MailCommand::Return(id) => {
                    eprintln!("mail {id:#x} returned to its sender");
                    let _ = self.connection.send(&mao_net::mail::return_to_sender(self.own, id));
                    self.inbox_due = Some(Instant::now() + Duration::from_millis(600));
                }
                crate::mailbox::MailCommand::Delete(id) => {
                    let _ = self.connection.send(&mao_net::mail::delete(self.own, id));
                    // The list again, a moment later (the server doesn't push it).
                    self.inbox_due = Some(Instant::now() + Duration::from_millis(600));
                }
                crate::mailbox::MailCommand::Send { recipient, subject, body, item, credits, express } => {
                    let _ = self.connection.send(&n3::mail_send(self.own, &recipient, &subject, &body, item, credits, express));
                }
            }
        }
    }

    /// The inbox asked for once its time has come.
    pub(super) fn inbox_due(&mut self) {
        if self.inbox_due.is_some_and(|t| Instant::now() >= t) {
            self.inbox_due = None;
            let _ = self.connection.send(&n3::mail_request(self.own));
        }
    }

    /// The mailbox test: use the terminal once nothing is walking, then ask for the inbox.
    pub(super) fn mailbox_test(&mut self) {
        if let Some((kind, id)) = self.mailbox {
            if self.travel.goto.is_none() && self.clock.elapsed() > Duration::from_secs(8) {
                if self.mailbox_stage.0 == 0 {
                    self.mailbox_stage = (1, Instant::now());
                    eprintln!("using mail terminal ({kind:#x}, {id:#x})");
                    self.uses += 1;
                    let _ = self.connection.send(&n3::use_object(self.own, self.uses, (kind, id)));
                } else if self.mailbox_stage.0 == 1 && self.mailbox_stage.1.elapsed() > Duration::from_secs(2) {
                    self.mailbox = None;
                    eprintln!("asking for the inbox");
                    let _ = self.connection.send(&n3::mail_request(self.own));
                }
            }
        }
    }
}
