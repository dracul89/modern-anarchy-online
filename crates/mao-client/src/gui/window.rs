//! A window holding a view tree (GUI.dll's `Window` with a root view, as `InfoView_c` and the other XML windows are made):
//! the client's window frame (`chrome::window`) around the tree.

use super::view::{Id, Tree};

pub struct XmlWindow {
    /// The window's name (its place is remembered under it) and title.
    pub name: String,
    pub title: String,
    pub tree: Tree,
    pub root: Id,
    pub open: bool,
    /// The size it opens at when larger than the views' minimum.
    pub default_size: egui::Vec2,
    /// The skin configuration its views were made under ([`crate::skin::generation`]): [`XmlWindow::stale`].
    built: u64,
}

impl XmlWindow {
    /// A window, open, of a tree made from the skin set now.
    pub fn new(name: &str, title: &str, tree: Tree, root: Id, default_size: egui::Vec2) -> XmlWindow {
        XmlWindow { name: name.to_string(), title: title.to_string(), tree, root, open: true, default_size, built: crate::skin::generation() }
    }

    /// A window of a skin views file (`Views/<file>`), through the skin's folders.
    pub fn load(ctx: &egui::Context, name: &str, title: &str, file: &str) -> Option<XmlWindow> {
        let dirs: Vec<std::path::PathBuf> = crate::skin::skin(ctx).map(|s| s.dirs().into_iter().map(|d| d.to_path_buf()).collect()).unwrap_or_default();
        let (tree, root) = super::load_view(&dirs, file, "")?;
        Some(XmlWindow::new(name, title, tree, root, egui::vec2(320.0, 240.0)))
    }

    /// Made from another skin than the one set now (the theme or the skin folder was switched): its holder makes it again
    /// from the new skin's views file, and [`XmlWindow::carry_from`] the old one what the player typed and picked.
    pub fn stale(&self) -> bool {
        self.built != crate::skin::generation()
    }

    /// Takes over from `old` (the same window made from another skin) whether it was open and what the player typed and
    /// picked in it: [`carry_over`].
    pub fn carry_from(&mut self, old: &XmlWindow) {
        self.open = old.open;
        carry_over(&old.tree, old.root, &mut self.tree, self.root);
    }

    /// Shows the window; the views' signals since the last call.
    pub fn show(&mut self, ctx: &egui::Context, palette: &crate::theme::Palette) -> Vec<(Id, super::host::Signal)> {
        self.show_with(ctx, palette, |_, _, _, _, _| {})
    }

    /// [`XmlWindow::show`], with `after` called once the views are drawn: the views, where they are on the screen
    /// (their response; `host::screen_rect` from its top left) and a shape kept free under them, for what the
    /// holder draws behind a view (a marked line).
    pub fn show_with(&mut self, ctx: &egui::Context, palette: &crate::theme::Palette, after: impl FnOnce(&egui::Ui, &Tree, Id, &egui::Response, egui::layers::ShapeIdx)) -> Vec<(Id, super::host::Signal)> {
        if !self.open {
            return Vec::new();
        }
        let skin = crate::skin::skin(ctx);
        let min = super::host::preferred_pixels(&self.tree, self.root, false);
        let (tree, root) = (&mut self.tree, self.root);
        crate::chrome::window(ctx, palette, &self.name, &self.title, &mut self.open, |w| w.default_size(min.max(self.default_size)).resizable(true), |ui| {
            let under = ui.painter().add(egui::Shape::Noop);
            let response = super::host::show(ui, tree, root, skin.as_deref(), palette);
            after(ui, tree, root, &response, under);
        });
        std::mem::take(&mut self.tree.signals)
    }
}

/// The player's input in a view tree carried into the same views made again (from another skin's views file), view by
/// view by name, the first of each name as [`Tree::find`] finds it: the text of the text fields, check boxes and toggle
/// buttons on or off, the radio groups' choice, a drop-down's entry (when the new one has it) and the sliders' values.
/// A view the new tree lacks, or has as another class, is left.
pub fn carry_over(old: &Tree, old_root: Id, new: &mut Tree, new_root: Id) {
    use super::controls::{Button, CheckBox, Slider};
    for (k, node) in old.nodes.iter().enumerate() {
        if node.name.is_empty() || old.find(old_root, &node.name) != Some(k) {
            continue;
        }
        let Some(to) = new.find(new_root, &node.name) else { continue };
        let class = node.control.class();
        if new.get(to).control.class() != class {
            continue;
        }
        match class {
            "TextInputView" => {
                if let Some(text) = super::textinput::text(old, k).map(str::to_string) {
                    super::textinput::set_text(new, to, &text);
                }
            }
            "CheckBox" => CheckBox::set(new, to, CheckBox::checked(old, k)),
            "RadioButtonGroup" => {
                if let Some(value) = super::radio::value(old, k) {
                    super::radio::set_value(new, to, &value);
                }
            }
            "Button" => {
                if let (Some(b), Some(n)) = (old.control::<Button>(k), new.control_mut::<Button>(to))
                    && b.toggle
                    && n.toggle
                {
                    n.on = b.on;
                }
            }
            "DropdownMenu" => {
                let text = old.control::<super::dropdown::DropdownMenu>(k).map(|d| d.current_text().to_string()).unwrap_or_default();
                if let Some(d) = new.control_mut::<super::dropdown::DropdownMenu>(to)
                    && let Some(at) = d.items.iter().position(|i| *i == text)
                {
                    d.select(Some(at));
                }
            }
            "Slider" => {
                if let (Some(v), Some(s)) = (old.control::<Slider>(k).map(|s| s.value), new.control_mut::<Slider>(to)) {
                    s.set(v);
                }
            }
            _ => {}
        }
    }
    new.relayout = true;
}

#[cfg(test)]
mod tests {
    use super::*;

    const VIEW: &str = r#"<root><View name="root"><TextInputView name="To" value=""/><CheckBox name="Express" label="Express"/>
        <RadioButtonGroup name="DeliveryMode"><RadioButton label="Standard" value="0"/><RadioButton label="Express" value="1"/></RadioButtonGroup>
        <DropdownMenu name="Side"/><TextInputView name="Lost" value=""/></View></root>"#;

    /// A window made again from another skin's views keeps what was typed and picked in it; a view the new skin's file
    /// lacks is left, and one of another class there is not touched.
    #[test]
    fn a_rebuilt_window_keeps_the_players_input() {
        let (mut old, old_root) = super::super::load(VIEW, "").unwrap();
        let field = |t: &Tree, r: Id, n: &str| t.find(r, n).unwrap();
        let (to, express, mode) = (field(&old, old_root, "To"), field(&old, old_root, "Express"), field(&old, old_root, "DeliveryMode"));
        super::super::textinput::set_text(&mut old, to, "Somebody");
        super::super::controls::CheckBox::set(&mut old, express, true);
        super::super::radio::set_value(&mut old, mode, "1");
        let side = field(&old, old_root, "Side");
        let d = old.control_mut::<super::super::dropdown::DropdownMenu>(side).unwrap();
        d.append("Any");
        d.append("Clan");
        d.select(Some(1));
        let lost = field(&old, old_root, "Lost");
        super::super::textinput::set_text(&mut old, lost, "typed");
        // (the other skin's file: the same views in another order, no "Lost" field, "Express" a text view)
        let other = r#"<root><View name="root"><DropdownMenu name="Side"/><TextView name="Express" value=""/>
            <RadioButtonGroup name="DeliveryMode"><RadioButton label="Standard" value="0"/><RadioButton label="Express" value="1"/></RadioButtonGroup>
            <TextInputView name="To" value=""/></View></root>"#;
        let (mut new, new_root) = super::super::load(other, "").unwrap();
        let nside = field(&new, new_root, "Side");
        let d = new.control_mut::<super::super::dropdown::DropdownMenu>(nside).unwrap();
        d.append("Any");
        d.append("Clan");
        carry_over(&old, old_root, &mut new, new_root);
        assert_eq!(super::super::textinput::text(&new, field(&new, new_root, "To")), Some("Somebody"));
        assert_eq!(super::super::radio::value(&new, field(&new, new_root, "DeliveryMode")).as_deref(), Some("1"));
        assert_eq!(new.control::<super::super::dropdown::DropdownMenu>(nside).unwrap().current_text(), "Clan");
        assert!(new.find(new_root, "Lost").is_none());
        assert_eq!(new.get(field(&new, new_root, "Express")).control.class(), "TextView");
    }
}
