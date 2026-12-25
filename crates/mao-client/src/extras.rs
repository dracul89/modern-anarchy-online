//! This client's own tool windows, which the original client does not have: kept together so that the interface has one
//! place to open, close and draw them by name (`Ui::set_window`, `/open <name>`, each tool's own chat command).
//!
//! | name | command | window |
//! |---|---|---|
//! | `damage` | `/damage`, `/dps` | the damage meter (`damage.rs`) |
//! | `find` | `/find <part of a name>` | where a thing is, on any of the player's characters (`itemindex.rs`) |
//! | `crafting` | `/crafting [text]`, `/craft` | the tradeskill guide read from the game's items (`craftguide.rs`) |
//! | `search` | `/search [text]`, the `search_bar` key | the search bar (`search.rs`): no window, a line over the game |
//! | `implants` | `/implants`, `/twink` | the implant designer and its twinking guide (`implants.rs`) |
//! | `bagrules` | `/bagrules`, the inventory window's menu | which bags new items go into (`bagrules.rs`) |
//! | `bankrules` | `/bankrules`, the bank window's menu | the same window's bank page: what goes into the open bank (`bankrules.rs`) |
//! | `healer` | `/healer` | the team's and raid's health, a click heals (`healer.rs`) |
//! | `allbags` | `/allbags`, the inventory window's menu | everything carried in one view (`allbags.rs`) |
//! | `buffs` | `/buffs`, the Team menu | the watched nano programs' time left, and who in the team lacks one (`buffwatch.rs`) |
//!
//! The mission tracker (`/tracker`) is one too, kept with the journal whose missions it shows (`missionlog.rs`).

use crate::theme::Palette;

#[derive(Default)]
pub struct Extras {
    pub damage: crate::damage::DamageWindow,
    pub finder: crate::itemindex::FindWindow,
    pub crafting: crate::craftguide::CraftWindow,
    /// The search bar: drawn by the interface itself, which hands it what there is to find and does what it chose.
    pub search: crate::search::SearchBar,
    /// The implant designer: drawn by the interface itself, which hands it the character's stats and what it wears.
    pub implants: crate::implants::ImplantWindow,
    /// The bag and bank rules: which bags new items go into, and what goes into the open bank.
    pub bag_rules: crate::bagrules::RulesWindow,
    /// The healer window: drawn by the interface itself, which hands it the nano programs and casts what it asks.
    pub healer: crate::healer::HealerWindow,
    /// Everything carried in one view; what it asks of the interface waits in its `asked`.
    pub allbags: crate::allbags::AllBagsWindow,
    /// The buff watch: run by the interface itself every frame (its warnings come with the window shut too), which
    /// hands it the nano programs and what runs, and casts what it asks.
    pub buffs: crate::buffwatch::BuffWindow,
}

impl Extras {
    /// The open flag of the window a name means; none for a name that is no tool's.
    pub fn window(&mut self, name: &str) -> Option<&mut bool> {
        // (`/find <text>`: the window with the text to look for)
        if let Some(query) = name.strip_prefix("find ") {
            self.finder.query = query.trim().to_string();
            return Some(&mut self.finder.open);
        }
        // (`/crafting <text>`: the guide with the text to look for)
        if let Some(query) = name.strip_prefix("crafting ") {
            self.crafting.look_for(query);
            return Some(&mut self.crafting.open);
        }
        // (`/search <text>`: the bar with the text typed)
        if let Some(text) = name.strip_prefix("search ") {
            self.search.text = text.trim().to_string();
            return Some(&mut self.search.open);
        }
        match name {
            "crafting" | "craft" | "craftguide" | "tradeskill guide" | "tradeskills" | "recipes" => Some(&mut self.crafting.open),
            "find" | "finder" | "find items" | "finditems" => Some(&mut self.finder.open),
            "damage" | "dps" | "damagemeter" | "damage meter" => Some(&mut self.damage.open),
            "search" | "searchbar" | "search bar" => Some(&mut self.search.open),
            "implants" | "implant designer" | "implantdesigner" | "twink" | "twinking" => Some(&mut self.implants.open),
            "healer" | "heal" | "heals" | "healing" => Some(&mut self.healer.open),
            "allbags" | "all bags" | "carried" => Some(&mut self.allbags.open),
            "buffs" | "buffwatch" | "buff watch" => Some(&mut self.buffs.open),
            "bagrules" | "bag rules" | "bags" => {
                self.bag_rules.set_page(crate::bagrules::Page::Bags);
                Some(&mut self.bag_rules.open)
            }
            "bankrules" | "bank rules" => {
                self.bag_rules.set_page(crate::bagrules::Page::Bank);
                Some(&mut self.bag_rules.open)
            }
            _ => None,
        }
    }

    /// Whether a name's window is open.
    pub fn is_open(&self, name: &str) -> Option<bool> {
        match name {
            "crafting" | "craft" | "craftguide" | "tradeskill guide" | "tradeskills" | "recipes" => Some(self.crafting.open),
            "find" | "finder" | "find items" | "finditems" => Some(self.finder.open),
            "damage" | "dps" | "damagemeter" | "damage meter" => Some(self.damage.open),
            "search" | "searchbar" | "search bar" => Some(self.search.open),
            "implants" | "implant designer" | "implantdesigner" | "twink" | "twinking" => Some(self.implants.open),
            "healer" | "heal" | "heals" | "healing" => Some(self.healer.open),
            "allbags" | "all bags" | "carried" => Some(self.allbags.open),
            "buffs" | "buffwatch" | "buff watch" => Some(self.buffs.open),
            "bagrules" | "bag rules" | "bags" => Some(self.bag_rules.open && self.bag_rules.page == crate::bagrules::Page::Bags),
            "bankrules" | "bank rules" => Some(self.bag_rules.open && self.bag_rules.page == crate::bagrules::Page::Bank),
            _ => None,
        }
    }

    /// Closes them all (`/close` with no name).
    pub fn close_all(&mut self) {
        self.damage.open = false;
        self.finder.open = false;
        self.crafting.open = false;
        self.search.open = false;
        self.implants.open = false;
        self.bag_rules.open = false;
        self.healer.open = false;
        self.allbags.open = false;
        self.buffs.open = false;
    }

    /// Draws the open ones; gives back the info pages they ask for (`itemref://` addresses, for the info view).
    pub fn show(&mut self, ctx: &egui::Context, palette: &Palette) -> Vec<String> {
        self.damage.show(ctx, palette);
        self.bag_rules.show(ctx, palette);
        let mut infos = self.finder.show(ctx, palette);
        infos.extend(self.crafting.show(ctx, palette));
        // (the view over all bags: an item's page goes with the others; a place's window is the interface's to show)
        if crate::allbags::take_open() {
            self.allbags.open = true;
        }
        for deed in self.allbags.show(ctx, palette) {
            match deed {
                crate::allbags::Deed::Info(url) => infos.push(url),
                other => self.allbags.asked.push(other),
            }
        }
        infos
    }
}
