//! The settings' picture of the desk: the monitors drawn to scale where they stand, to choose by clicking which the
//! game plays on (`span.rs` has the rules: `click`, `chosen_span`, `describe`). The client's own: the original's
//! launcher has a list of display devices and nothing for a game over several monitors. Shown by the launcher's
//! settings (`launchwindow`) and by the game's (`ui::options_window`), which is why it is drawn from the style's own
//! colours.

use crate::settings::WindowMode;
use crate::span::{self, Chosen, Desk, Verdict};

/// The picture's height in points; its width is what the page has.
const HEIGHT: f32 = 118.0;

/// The room round the monitors inside the picture.
const PAD: f32 = 8.0;

/// The monitors lit in the picture: in the borderless mode the chosen ones' span, in full screen the one it takes,
/// in a window the one the window is on.
pub fn lit(mode: WindowMode, chosen: &Chosen, desk: &Desk) -> Vec<usize> {
    let count = desk.screens.len();
    if count == 0 {
        return Vec::new();
    }
    let own = desk.own.min(count - 1);
    match mode {
        WindowMode::Windowed => vec![own],
        WindowMode::Fullscreen => vec![span::one(chosen, count).unwrap_or(own)],
        WindowMode::Borderless => span::chosen_span(chosen, own, &desk.screens).members,
    }
}

/// The picture, the line under it, and what goes with the choice. `true` when the choice changed.
pub fn show(ui: &mut egui::Ui, desk: &Desk, mode: WindowMode, chosen: &mut Chosen, fill: &mut bool) -> bool {
    let screens = &desk.screens;
    if screens.is_empty() {
        ui.weak("The monitors show here once the window is open.");
        return false;
    }
    let mut changed = false;
    let live = mode != WindowMode::Windowed;
    let own = desk.own.min(screens.len() - 1);
    let lit = lit(mode, chosen, desk);
    let span = span::chosen_span(chosen, own, screens);
    let visuals = ui.visuals().clone();
    let dim = if live { 1.0 } else { 0.45 };

    let (area, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), HEIGHT), egui::Sense::hover());
    let painter = ui.painter_at(area);
    painter.rect_filled(area, 4.0, visuals.extreme_bg_color);
    let (w, h) = (area.width() - 2.0 * PAD, area.height() - 2.0 * PAD);
    let place = |r: span::Rect| span::drawn(r, screens, w, h).map(|[x, y, rw, rh]| egui::Rect::from_min_size(area.min + egui::vec2(PAD + x, PAD + y), egui::vec2(rw, rh)));
    let mut clicked = None;
    for (i, &screen) in screens.iter().enumerate() {
        let Some(rect) = place(screen).map(|r| r.shrink(1.5)) else { continue };
        let response = ui.interact(rect, ui.scope_id().with(("desk-monitor", i)), if live { egui::Sense::click() } else { egui::Sense::hover() });
        let on = lit.contains(&i);
        let colour = if on {
            visuals.selection.bg_fill
        } else if live && response.hovered() {
            visuals.widgets.hovered.bg_fill
        } else {
            visuals.widgets.inactive.bg_fill
        };
        painter.rect_filled(rect, 3.0, colour.gamma_multiply(dim));
        painter.rect_stroke(rect, 3.0, egui::Stroke::new(1.0, visuals.widgets.noninteractive.bg_stroke.color), egui::StrokeKind::Inside);
        let text = if on { visuals.selection.stroke.color } else { visuals.text_color() }.gamma_multiply(dim);
        // (the number, and under it the size where the monitor's picture has the room)
        let number = (i + 1).to_string();
        let size = painter.layout_no_wrap(format!("{}x{}", screen.2, screen.3), egui::FontId::proportional(10.0), text);
        let big = (rect.height() * 0.45).clamp(11.0, 22.0);
        if size.size().x + 4.0 <= rect.width() && big + size.size().y + 6.0 <= rect.height() {
            painter.text(rect.center() - egui::vec2(0.0, size.size().y / 2.0 + 1.0), egui::Align2::CENTER_CENTER, number, egui::FontId::proportional(big), text);
            painter.galley(egui::pos2(rect.center().x - size.size().x / 2.0, rect.bottom() - size.size().y - 3.0), size, text);
        } else {
            painter.text(rect.center(), egui::Align2::CENTER_CENTER, number, egui::FontId::proportional(big), text);
        }
        if response.clicked() {
            clicked = Some(i);
        }
        let name = desk.names.get(i).filter(|name| !name.is_empty()).map_or(String::new(), |name| format!("{name}, "));
        let stands = if i == own { "; the game's window is on it" } else { "" };
        response.on_hover_text(format!("Monitor {}: {name}{}x{}{stands}", i + 1, screen.2, screen.3));
    }
    // (the window the game takes: an outline over the monitors it covers)
    let taken = match mode {
        WindowMode::Windowed => None,
        WindowMode::Fullscreen => lit.first().map(|&i| screens[i]),
        WindowMode::Borderless => match span::verdict(&span, *fill, span::limit()) {
            Verdict::Taken => Some(span.taken(*fill)),
            Verdict::Lone => span.members.first().map(|&i| screens[i]),
            Verdict::TooLarge => None,
        },
    };
    if let Some(rect) = taken.and_then(place) {
        painter.rect_stroke(rect.shrink(0.5), 3.0, egui::Stroke::new(2.0, visuals.selection.stroke.color), egui::StrokeKind::Inside);
    }
    if let Some(i) = clicked {
        let next = span::click(&lit, i, mode == WindowMode::Fullscreen, screens);
        // (a click on the one monitor lit while none is named names it)
        if next != lit || matches!(chosen, Chosen::Own) {
            *chosen = span::chosen_of(&next, screens.len());
            changed = true;
        }
    }

    ui.label(span::describe(mode, chosen, *fill, desk, span::limit()));
    ui.add_enabled_ui(live, |ui| {
        // (the height over monitors that differ: the borderless mode's, and only where there is a difference)
        if mode == WindowMode::Borderless && span.members.len() > 1 && span.bounds != span.rect {
            ui.horizontal(|ui| {
                changed |= ui.radio_value(fill, false, "The height they share").on_hover_text("The window is as tall as the smallest of the monitors: there is a monitor behind every part of it.").changed();
                changed |= ui.radio_value(fill, true, "Fill every monitor").on_hover_text("The window is as tall as the largest: every monitor is filled, and the picture's top and bottom fall off the smaller ones.").changed();
            });
        }
        // (no monitor named: the one the window stands on. Unticked, the monitors lit are named as they are)
        let mut follows = matches!(chosen, Chosen::Own);
        if ui.checkbox(&mut follows, "Whichever monitor the window is on").on_hover_text("No monitor is named: the game takes the one its window stands on when the mode is set. Click a monitor above to name it, and another beside it to play on both.").changed() {
            *chosen = if follows { Chosen::Own } else { span::chosen_of(&lit, screens.len()) };
            changed = true;
        }
    });
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The monitors lit: the chosen ones in the borderless mode, one in full screen, the window's own in a window.
    #[test]
    fn the_monitors_lit() {
        let desk = Desk { screens: vec![(0, 0, 2560, 1600), (2560, 0, 5120, 1440), (7680, 0, 1920, 1080)], names: Vec::new(), own: 1 };
        assert_eq!(lit(WindowMode::Borderless, &Chosen::List(vec![2, 3]), &desk), vec![1, 2]);
        assert_eq!(lit(WindowMode::Borderless, &Chosen::All, &desk), vec![0, 1, 2]);
        assert_eq!(lit(WindowMode::Borderless, &Chosen::Own, &desk), vec![1]);
        assert_eq!(lit(WindowMode::Fullscreen, &Chosen::List(vec![3, 2]), &desk), vec![2]);
        assert_eq!(lit(WindowMode::Fullscreen, &Chosen::All, &desk), vec![1]);
        assert_eq!(lit(WindowMode::Windowed, &Chosen::List(vec![3]), &desk), vec![1]);
        // (a desk that lost monitors since the window told its own)
        assert_eq!(lit(WindowMode::Windowed, &Chosen::Own, &Desk { screens: vec![(0, 0, 800, 600)], names: Vec::new(), own: 4 }), vec![0]);
        assert_eq!(lit(WindowMode::Borderless, &Chosen::All, &Desk::default()), Vec::<usize>::new());
    }
}
