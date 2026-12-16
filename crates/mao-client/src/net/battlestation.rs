//! The battlestation's messages, the laser target's list and a checklist's answer (`mao_net::notum`).
//!
//! `World::add` hands every message to `add_battlestation`; each method here takes the one it is for and leaves the rest.

use super::*;

impl World {
    pub(super) fn add_battlestation(&mut self, m: &Message) {
        self.battle_logged(m);
        self.laser_tags(m);
        self.battle_arrival(m);
        self.battle_score(m);
        self.battle_over(m);
        self.battle_invitation(m);
        self.checklist_answered(m);
    }

    /// The laser target's list, the battlestation's messages, a checklist's answer: none of them ever captured, so
    /// each goes to the log whole
    fn battle_logged(&mut self, m: &Message) {
        if matches!(m.kind, mao_net::notum::LASER_TAGS | mao_net::notum::ARRIVE | mao_net::notum::SCORE | mao_net::notum::BATTLE_OVER | mao_net::notum::INVITATION) {
            eprintln!("notum: message {:08x} for {:x}:{:x}, {} bytes: {}", m.kind, m.identity.0, m.identity.1, m.data.len(), m.data.iter().map(|b| format!("{b:02x}")).collect::<String>());
        }
    }

    /// The laser target's list.
    fn laser_tags(&mut self, m: &Message) {
        if let Some(tags) = mao_net::notum::laser_tags(m) {
            self.laser_tags = Some(tags);
        }
    }

    /// Where the battlestation's sides arrive.
    fn battle_arrival(&mut self, m: &Message) {
        if let Some(points) = mao_net::notum::arrival(m) {
            self.battle_events.push(crate::battlestation::Event::Arrived(points));
        }
    }

    /// The battlestation's score.
    fn battle_score(&mut self, m: &Message) {
        if let Some((scores, sides)) = mao_net::notum::score(m) {
            self.battle_events.push(crate::battlestation::Event::Score(scores, sides));
        }
    }

    /// The battle is over.
    fn battle_over(&mut self, m: &Message) {
        if let Some((points, how)) = mao_net::notum::battle_over(m) {
            self.battle_events.push(crate::battlestation::Event::Over(points, how));
        }
    }

    /// An invitation to the battlestation.
    fn battle_invitation(&mut self, m: &Message) {
        if let Some(identity) = mao_net::notum::invitation(m) {
            self.battle_events.push(crate::battlestation::Event::Invited(identity));
        }
    }

    /// A checklist's answer.
    fn checklist_answered(&mut self, m: &Message) {
        if m.identity.1 == self.own
            && let Some(flags) = mao_net::notum::checklist(m)
        {
            eprintln!("notum: a checklist's answer, flags {flags:08x}: {}", m.data.iter().map(|b| format!("{b:02x}")).collect::<String>());
            self.checklist = Some(flags);
        }
    }
}
