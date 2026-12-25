//! The shop window: GUI.dll's `TradeView_c` (FUN_100e121e) in its shop mode, the skin's `Views/TradeGUI.xml` view
//! `ShopTrade` (FUN_100e1074 picks `PlayerTrade`, `ShopTrade` or `ShopBuy` by the mode). Its three docks hold item lists
//! (`ItemContainerView_c`, FUN_100ce55d: columns Icon, Name, Count, Price and Quality): `ShopInventoryDock` the shop's stock
//! (FUN_100e07b9), `PartnerInventoryDock` "Bought items" (FUN_100e0942) and `OurInventoryDock` "Sold items" (FUN_100e0b00);
//! `PartnerCashView` and `OurCashView` show what each side's items cost (`N3Msg_TradeGetInventoryCost`), `AcceptButton`
//! and `DeclineButton` end the trade (FUN_100e0c89).
//!
//! The messages are the captures' (`capture-221539.log`, `capture-225436.log`): using a booth (`GenericCmd` Use on
//! `(0xc75b, serial)`) brings the stock (`ShopUpdate`: `(low id, high id, quality)` each) and a `Trade` open; an item is
//! put in with `Trade` action 5 (`AddItem`: the stock item `(booth, 0x6f, index)` or one of your own `(yourself, 0x68,
//! slot)`) and taken out with action 6 (`RemoveItem`), and the server echoes both, which is when the item shows in the
//! list; action 1 accepts, the server answers action 4 (complete), and the booth is used again for the next trade.
//! Decline is action 2.
//!
//! **A trade with a player** (the view `PlayerTrade`; the live trades of 2026-12-25, `docs/CLIENT_UI.md`, "The trade
//! with a player"): an item in a trade is known by its slot in its side's trade inventory ([`TradeSlots`], the page
//! 0x6c), and every row of such a trade is kept under it; the partner's items come by another message
//! ([`partner_note`]); the last question ([`ShopWindow::final_check`]) lists both sides.
//!
//! The prices are the client's own (no message carries them), Gamecode's `VendingMachine_t`: a stock item costs its value
//! (stat 74 at its quality, [`value_at`]) times the shop's stat 427 / 100, less a Computer Literacy discount ([`buy_price`],
//! FUN_10099e9b); your items fetch their value times the shop's stat 426 / 100, plus a Computer Literacy bonus
//! ([`sell_price`], FUN_1009a12d). The shop's stats are its template's (`StaticInstance`).
//!
//! **The buy-only shops** (2026-11-16). The trade's kind is decided as it starts (Gamecode FUN_1006692a, which
//! raises `InventoryGUIModule_c::SlotStartTrade`): 0 with a player, 1 with a shop whose type (stat 156, 61 when it
//! has none: FUN_10099ae4) is 61, 2 with any other shop. **The type is the stat the shop is paid in**: 61 is the
//! character's credits, and what a character can afford is its stat of the shop's type against the cost (Gamecode
//! FUN_1009a69a). The game's data has four other types, all of them points (`shopkinds` lists them, 2026-11-16):
//! 68 (the veterans' vendor), 669 (the twenty Ofab vendors), 672 (the three Phasefront vendors) and 695 (the ICC
//! reward terminal). Nothing is sold to a shop for points, which is why such a trade has no list of one's own;
//! Computer Literacy moves the prices at a shop of credits only. Kind 2 is the view `ShopBuy`,
//! which has the stock and the bought items and no "Sold items" list, and the view's own flag at +0x1a8 is put
//! out: nothing of one's own goes in ([`Rates::buy_only`]). Not seen at such a shop: the view was checked against
//! the game's file only.
//!
//! **A trade with a player and its credits** (2026-11-23, Gamecode's `TradeIIR_t`, FUN_1007abff, and its switch
//! FUN_100679f1). Each character has a trade of its own (FUN_10058d0e, the character's +0x1c8) holding its partner,
//! the stat traded in (61) and the cash it puts in (+0x14), and a `Trade` message works on the trade of the character
//! it is addressed as. Open (0, FUN_1006692a, taken for the client's character only) starts both trades at no cash.
//! Action 7 (FUN_1006780d) sets the cash of the character addressed: the server sends the client's own back under its
//! own identity, which shows nowhere, and the partner's under the partner's, which goes to `PartnerCashView`
//! (`TradeView_c` FUN_100e074d, `FormatNumeric`). Complete (4, FUN_10066e17) comes once for each side, and **the
//! client moves the credits itself**: the character addressed loses its cash and its partner gains it, neither going
//! below nothing. The server says nothing of stat 61 after a trade with a player (the 2026-10-31 15:05 capture: the
//! two `Complete`s and no `Stat` of 61; after a shop's trade it does send one), so a client that does not do this
//! keeps showing the credits it had. [`PlayerCash`] is that. The credits typed in `OurCashView` are sent a second
//! after the last change ([`CASH_DELAY`]), or at once by Accept (FUN_100e0622).

use std::sync::Arc;

use crate::gear::{GearItem, GearWindow, Icon};
use crate::gui::multilist;
use crate::theme::Palette;

/// An item's stat read as none (the original's 1234567890).
const NO_VALUE: u32 = 1_234_567_890;
/// The shop type (stat 156) of a shop paid in credits (the type is the stat paid from, and 61 is the character's
/// credits): the default when the shop has none. Only here do the prices follow Computer Literacy.
const CREDITS_SHOP: i64 = 0x3d;

/// One item for sale, with what it costs this character.
pub struct Slot {
    pub low: u32,
    pub high: u32,
    pub quality: u32,
    pub name: String,
    pub description: String,
    pub icon: Option<Arc<Icon>>,
    pub price: i64,
    /// The item's rarity (stat 688): its row's colour in a list.
    pub rarity: u8,
}

/// A row of the bought or sold list: the item as the trade names it (the `AddItem` parameters), with what shows.
#[derive(Clone)]
pub struct Row {
    pub item: [u32; 4],
    pub name: String,
    pub icon: Option<Arc<Icon>>,
    pub count: u32,
    pub quality: u32,
    pub price: i64,
    /// The item's rarity (stat 688): its row's colour in a list.
    pub rarity: u8,
    /// The item's low and high templates (nothing where the row was made without them): its page's.
    pub low: u32,
    pub high: u32,
    /// A backpack: what is in it goes with it, and a partner's does not show what that is.
    pub bag: bool,
}

/// What changed in the trade (the server's echoes).
#[derive(Clone)]
pub enum Change {
    /// A stock item put in (`PartnerInventoryDock`, "Bought items").
    Bought(Row),
    /// One of your own items put in (`OurInventoryDock`, "Sold items").
    Sold(Row),
    /// An item taken out.
    Removed([u32; 4]),
    /// The trade went through.
    Complete,
    /// A trade with another player opened (`Trade` action 0 naming them): `TradeView_c` in its player mode.
    PlayerOpen { partner: u32, name: String },
    /// The partner's credits (action 7 addressed as them).
    PartnerCredits(i64),
    /// The partner has accepted (action 1 naming you when they are first; 1 or 3 naming them after the final
    /// question); `ours` is the window's own, set as its Accept goes out, which the server does not answer.
    Confirmed { ours: bool },
    /// Both sides have accepted (action 3 naming you, sent to both): the final question comes up.
    BothAccepted,
    /// The trade was declined (action 2), or the shop was left: the window goes, whoever the trade was with.
    Declined,
}

/// What a click on a row of one of the trade's three lists does.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum RowClick {
    /// The row's own action: a stock item is put in (one of it), a bought or sold one is taken out.
    Act,
    /// The item's page.
    Page,
    Nothing,
}

/// The right button held this long on a row is no click (the lists' `MouseButtonHoldDelay`: the list raises its
/// menu signal then, which a trade's lists give nobody, and the release after it does nothing).
pub const HOLD: f32 = 0.3;

/// A click on a row by its button, Shift, and how long the button was down. The trade's lists are plain
/// `ItemContainerView_c`s whose flags have bit 2 (GUI.dll FUN_100e07b9, FUN_100e0942, FUN_100e0b00: 6, 6 and 0xe),
/// so their mouse-up (FUN_1004141b) raises the click signal for a left click without Shift and for any right
/// click, and the Shift-click signal for a left click with it. `TradeView_c` hangs the row's action on the first
/// (FUN_100dffe8 `N3Msg_TradeAddItem`, FUN_100dffa3 and FUN_100dff6d `N3Msg_TradeRemoveItem`) and the item's page on
/// the second (FUN_100e0096, FUN_100e002d). There is no double click: two clicks are two actions.
pub fn row_click(right: bool, shift: bool, held: f32) -> RowClick {
    match (right, shift) {
        (true, _) if held >= HOLD => RowClick::Nothing,
        (false, true) => RowClick::Page,
        _ => RowClick::Act,
    }
}

/// Whether a trade's window is up, for the inventory's Ctrl + right click (GUI.dll's FUN_100cae1b asks the
/// inventory module for its trade view, FUN_1002fcb7).
static TRADING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn trading() -> bool {
    TRADING.load(std::sync::atomic::Ordering::Relaxed)
}

/// A test script's `traderemove@`: the last of one's own items in the trade is taken out by the next frame.
pub static SCRIPT_REMOVE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Told each frame by the window's owner.
pub fn set_trading(open: bool) {
    TRADING.store(open, std::sync::atomic::Ordering::Relaxed);
}

/// What the window asks the network thread to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShopCommand {
    /// Put the stock item at this index in (`N3Msg_TradeAddItem`).
    Buy(usize),
    /// Put the inventory item in this slot in.
    Sell(u32),
    /// Take an item out (`N3Msg_TradeRemoveItem`).
    Remove([u32; 4]),
    /// `N3Msg_TradeAccept`.
    Accept,
    /// Close the shop (`N3Msg_TradeAbort`: a trade decline).
    Close,
    /// `N3Msg_TradeSetCash`: the credits you put in (a player trade).
    Credits(i64),
    /// `N3Msg_TradeConfirm`: a player trade's Accept button (the final accept follows the "Are you sure" dialog).
    Confirm,
}

/// The credits of a trade with a player, as Gamecode keeps them: what each side puts in while its trade is under way
/// (the character's state 8, set by Open and put out by its own Complete or by a Decline).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PlayerCash {
    pub partner: u32,
    ours: Option<i64>,
    theirs: Option<i64>,
}

impl PlayerCash {
    /// Open (FUN_1006692a, FUN_10066705): both sides' trades start with no cash.
    pub fn open(partner: u32) -> Self {
        Self { partner, ours: Some(0), theirs: Some(0) }
    }

    /// Whether this character is the partner and its side is still under way: its messages are still the trade's.
    pub fn awaits(&self, who: u32) -> bool {
        self.partner == who && self.theirs.is_some()
    }

    /// Action 7 (FUN_1006780d) addressed as one side: its cash, the message's second word as a signed number, taken
    /// while that side's trade is under way and the number is not below nothing. The partner's is what their field
    /// shows (the signal GUI.dll's FUN_100e074d takes); the client's own, the server's echo, shows nowhere.
    pub fn set(&mut self, ours: bool, word: u32) -> Option<i64> {
        let amount = word as i32;
        let side = if ours { &mut self.ours } else { &mut self.theirs };
        if side.is_none() || amount < 0 {
            return None;
        }
        *side = Some(i64::from(amount));
        (!ours).then_some(i64::from(amount))
    }

    /// Complete (4, FUN_10066e17) addressed as one side, whose trade ends with it: the client's credits after it,
    /// less its own cash at its own Complete and more by the partner's at theirs, never below nothing.
    pub fn complete(&mut self, ours: bool, credits: i64) -> i64 {
        let side = if ours { &mut self.ours } else { &mut self.theirs };
        match side.take() {
            Some(cash) => (if ours { credits - cash } else { credits + cash }).max(0),
            None => credits,
        }
    }

    /// Decline (2, FUN_10066be9): the trade of the character addressed ends, and its partner's with it.
    pub fn end(&mut self) {
        (self.ours, self.theirs) = (None, None);
    }
}

/// How long after the last change of the typed credits they are sent: `TradeView_c`'s timer at +0x200, started once
/// for 1,000,000 microseconds by the slot at GUI.dll 0x100e011c, which hangs on the field's signal at +0x84: a key
/// let go in it (`WindowController_c::HandleKeyUp`, 0x1015744b; read again 2026-11-25: not `TextReplaced`, which is
/// +0x19c). FUN_100e0231 sends the field's number when it runs out. Here the timer starts over when the text changes
/// (a key that changes nothing does not start it: left so). Enter sends nothing: it only ends the typing
/// (`TextInputView_c::SlotEnterPressed`, 0x1014896f); the number goes by the timer, or by Accept first.
pub const CASH_DELAY: std::time::Duration = std::time::Duration::from_secs(1);

/// A shop's pricing stats: 427 (what it sells at, in percent of the value), 426 (what it buys at) and 156 (its type).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rates {
    pub buy: i64,
    pub sell: i64,
    pub kind: i64,
}

impl Rates {
    /// From the shop's template (the original's `GetSkill` falls back to it): a type of 0 or none is 61.
    pub fn of(template: &mao_formats::item::Item) -> Rates {
        let stat = |s: u32| template.stat(s).map(|v| v as i32 as i64);
        Rates { buy: stat(427).unwrap_or(0), sell: stat(426).unwrap_or(0), kind: stat(156).filter(|&k| k != 0).unwrap_or(CREDITS_SHOP) }
    }

    /// Whether the shop only sells (Gamecode FUN_10099b27, FUN_1006692a): it is not paid in credits. A shop whose
    /// type is not known (0) is taken for one of credits, as one without the stat is.
    pub fn buy_only(&self) -> bool {
        self.kind != 0 && self.kind != CREDITS_SHOP
    }
}

/// A shop that was opened: the booth, its name and its stock.
pub struct ShopState {
    pub shop: (u32, u32),
    pub name: String,
    pub stock: Vec<Slot>,
    /// The shop takes nothing in (`Rates::buy_only`): the view `ShopBuy`.
    pub buy_only: bool,
}

/// FUN_100cb909: a value between the low and high templates' at a quality, on the line between their qualities
/// (rounded); the low one's when the values or qualities agree, the high one's at its own quality.
fn interpolate(low: i64, high: i64, ql_low: u16, ql_high: u16, ql: u16) -> i64 {
    if low == high || ql_low == ql_high || ql_low == ql {
        return low;
    }
    if ql_high == ql {
        return high;
    }
    let (ql, ql_low, ql_high) = (ql as f64, ql_low as f64, ql_high as f64);
    if low < high {
        ((ql - ql_low) * (high - low) as f64 / (ql_high - ql_low) + 0.5) as i64 + low
    } else {
        ((ql - ql_high) * (low - high) as f64 / (ql_low - ql_high) + 0.5) as i64 + high
    }
}

/// FUN_100cbb68: a value moved onto the curve between the two (`t * t` of the way along, in single precision).
fn curve(v: i64, a: i64, b: i64) -> i64 {
    if a == b || v == a || v == b {
        return v;
    }
    let (lo, hi) = (a.min(b) as f32, a.max(b) as f32);
    let range = hi - lo;
    if range == 0.0 {
        return v;
    }
    let t = (v as f32 - lo) / range;
    (t as f64 * t as f64 * range as f64 + lo as f64) as i64
}

/// An item's value at a quality (FUN_10099991 for stat 74): the low and high templates' values (none reads 0) between
/// their qualities (stat 54), then onto the curve.
pub fn value_at(low: &mao_formats::item::Item, high: &mao_formats::item::Item, ql: u32) -> i64 {
    let value = |t: &mao_formats::item::Item| t.stat(74).filter(|&v| v != NO_VALUE).map_or(0, |v| v as i32 as i64);
    let (a, b) = (value(low), value(high));
    let (ql_low, ql_high) = (low.stat(54).unwrap_or(1), high.stat(54).unwrap_or(1));
    let mut v = a;
    if ql_low != ql_high {
        v = interpolate(a, b, ql_low as u16, ql_high as u16, ql as u16);
    }
    curve(v, a, b)
}

/// The Computer Literacy points the prices use: a tenth of the skill (up to 3000) as a quarter.
fn literacy(computer_literacy: i64) -> i64 {
    (computer_literacy.min(3000) as f64 / 10.0 * 0.25) as i64
}

/// FUN_10099e9b: what a stock item of this value costs: the shop's rate of it, less the Computer Literacy points (at most
/// 90) in percent at a shop of type 61.
pub fn buy_price(value: i64, rates: Rates, computer_literacy: i64) -> i64 {
    let price = (value as f64 * rates.buy as f64 / 100.0) as i64;
    if rates.kind != CREDITS_SHOP {
        return price;
    }
    let discount = literacy(computer_literacy).min(90);
    price + (discount as f64 * price as f64 / -100.0) as i64
}

/// FUN_1009a12d: what a stack of an item of this value fetches: the value (in single precision, divided by the item's
/// stat 212 when it has one), plus the Computer Literacy points in percent at a shop of type 61, times the count and the
/// shop's rate.
pub fn sell_price(value: i64, divisor: Option<u32>, count: u32, rates: Rates, computer_literacy: i64) -> i64 {
    let mut v = value as f32;
    if let Some(d) = divisor.filter(|&d| d != NO_VALUE && (d as i32) > 0) {
        v /= d as f32;
    }
    if rates.kind == CREDITS_SHOP {
        let bonus = (literacy(computer_literacy) as f64 * v as f64 / 100.0) as i64;
        v = (bonus as f64 + v as f64) as f32;
    }
    (rates.sell as f64 * (count as f64 * v as f64) / 100.0) as i64
}

fn template(db: &mao_formats::resource::ResourceDatabase, id: u32) -> Option<mao_formats::item::Item> {
    db.get(mao_formats::resource::Id { kind: mao_formats::item::TEMPLATE, instance: id }).ok().flatten().and_then(|d| mao_formats::item::Item::parse(&d))
}

/// A stock item as the window shows it: its template's name, description and icon, and its price here.
pub fn slot(db: &mao_formats::resource::ResourceDatabase, icon: &dyn Fn(u32) -> Option<Arc<Icon>>, (low, high, quality): (u32, u32, u32), rates: Rates, computer_literacy: i64) -> Slot {
    let (lo, hi) = (template(db, low), template(db, high));
    let price = match (&lo, hi.as_ref().or(lo.as_ref())) {
        (Some(l), Some(h)) => buy_price(value_at(l, h, quality), rates, computer_literacy),
        _ => 0,
    };
    match lo.or(hi) {
        Some(t) => Slot { low, high, quality, icon: t.icon().and_then(icon), rarity: crate::gear::rarity(Some(&t)), name: t.name, description: t.description, price },
        None => Slot { low, high, quality, name: format!("Item #{low:x}"), description: String::new(), icon: None, price, rarity: 0 },
    }
}

/// One of your own items put in, as the sold list shows it.
pub fn sold_row(db: &mao_formats::resource::ResourceDatabase, icon: &dyn Fn(u32) -> Option<Arc<Icon>>, item: [u32; 4], entry: &mao_net::inventory::Entry, rates: Rates, computer_literacy: i64) -> Row {
    let (lo, hi) = (template(db, entry.low_id), template(db, entry.high_id));
    let count = entry.count.max(1) as u32;
    let price = match (&lo, hi.as_ref().or(lo.as_ref())) {
        (Some(l), Some(h)) => sell_price(value_at(l, h, entry.quality), l.stat(212), count, rates, computer_literacy),
        _ => 0,
    };
    let template = lo.or(hi);
    let rarity = crate::gear::rarity(template.as_ref());
    let (name, icon) = template.map_or_else(|| (format!("Item #{:x}", entry.low_id), None), |t| (t.name.clone(), t.icon().and_then(icon)));
    Row { item, name, icon, count, quality: entry.quality, price, rarity, low: entry.low_id, high: entry.high_id, bag: entry.container.0 == mao_net::inventory::BAG }
}

/// A side's trade inventory as Gamecode keeps it: an item put in takes the first free slot (FUN_1004af49 and, for a
/// backpack, FUN_100474cf: FUN_1002a371(0)), one taken out frees its slot, and what is left when the trade ends goes
/// out in the slots' order (Decline, FUN_10066be9; Complete, FUN_10066e17). The server names an item in a trade by
/// this slot (the page 0x6c), so both sides' are kept: one's own to take an item out, the partner's to know which
/// of theirs went.
#[derive(Debug)]
pub struct TradeSlots<T>(Vec<Option<T>>);

impl<T> Default for TradeSlots<T> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<T> TradeSlots<T> {
    /// An item in: the slot it took.
    pub fn put(&mut self, item: T) -> u32 {
        let slot = self.0.iter().position(Option::is_none).unwrap_or(self.0.len());
        if slot == self.0.len() {
            self.0.push(None);
        }
        self.0[slot] = Some(item);
        slot as u32
    }

    /// The item of a slot out, if it holds one.
    pub fn take(&mut self, slot: u32) -> Option<T> {
        self.0.get_mut(slot as usize).and_then(Option::take)
    }

    /// The first slot whose item answers `found`.
    pub fn slot_where(&self, found: impl Fn(&T) -> bool) -> Option<u32> {
        self.0.iter().position(|s| s.as_ref().is_some_and(&found)).map(|s| s as u32)
    }

    /// All that is in it, in the slots' order; it is empty after.
    pub fn drain(&mut self) -> Vec<T> {
        std::mem::take(&mut self.0).into_iter().flatten().collect()
    }
}

/// A trade partner's item in their trade inventory: the item (low id, high id, quality), how many, and a backpack's
/// container.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TheirItem {
    pub ids: (u32, u32, u32),
    pub count: u32,
    pub container: Option<u32>,
}

/// What a `TemplateAction` addressed to the client's character says of the partner's side of a trade with a player
/// (the live trades of 2026-12-25).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PartnerNote {
    /// Action 0x55 at the page 0x68: the partner's item put in, from this place of their inventory.
    In { ids: (u32, u32, u32), count: u32, place: u32 },
    /// Action 0x56 at the page 0x6c: the partner's item of this trade slot taken out (`Trade` 6 naming the partner and
    /// the slot comes with it).
    Out { slot: u32 },
}

/// The partner's note of a `TemplateAction`: a byte, the item's low and high template, its quality, how many, the
/// action, and an identity (the page and the place or slot).
pub fn partner_note(data: &[u8]) -> Option<PartnerNote> {
    let word = |at: usize| data.get(at..at + 4).map(|w| u32::from_be_bytes(w.try_into().unwrap()));
    match (word(17)?, word(21)?) {
        (0x55, 0x68) => Some(PartnerNote::In { ids: (word(1)?, word(5)?, word(9)?), count: word(13)?, place: word(25)? }),
        (0x56, 0x6c) => Some(PartnerNote::Out { slot: word(25)? }),
        _ => None,
    }
}

/// A trade partner's item as their list shows it: the trade's four words for it, the item by its ids, how many, and
/// whether it is a backpack.
pub fn partner_row(db: &mao_formats::resource::ResourceDatabase, icon: &dyn Fn(u32) -> Option<Arc<Icon>>, item: [u32; 4], ids: (u32, u32, u32), count: u32, bag: bool) -> Row {
    let s = slot(db, icon, ids, Rates { buy: 0, sell: 0, kind: 0 }, 0);
    Row { item, name: s.name, icon: s.icon, count: count.max(1), quality: ids.2, price: 0, rarity: s.rarity, low: ids.0, high: ids.1, bag }
}

/// Credits written out for a trade's final question: the number with its thousands grouped and, from a thousand on,
/// its size in words, "about" where the words leave digits out. A missing or an extra zero shows in the word.
pub fn credits_words(credits: i64) -> String {
    let grouped = crate::vitals::grouped(credits);
    let (unit, word) = match credits {
        1 => return "1 credit".into(),
        n if n >= 1_000_000_000 => (1_000_000_000, "billion"),
        n if n >= 1_000_000 => (1_000_000, "million"),
        n if n >= 1_000 => (1_000, "thousand"),
        _ => return format!("{grouped} credits"),
    };
    let (hundredths, exact) = (credits / (unit / 100), credits % (unit / 100) == 0);
    let size = match hundredths % 100 {
        0 => format!("{}", hundredths / 100),
        part if part % 10 == 0 => format!("{}.{}", hundredths / 100, part / 10),
        part => format!("{}.{part:02}", hundredths / 100),
    };
    format!("{grouped} credits ({}{size} {word})", if exact { "" } else { "about " })
}

/// An item of a trade in words: how many of it (when more than one), its name and its quality.
pub fn item_line(row: &Row) -> String {
    if row.count > 1 { format!("{} x {} (QL {})", row.count, row.name, row.quality) } else { format!("{} (QL {})", row.name, row.quality) }
}

/// What is said of a backpack in a trade with a player: the partner's does not show what it holds (the server names
/// the backpack alone), one's own goes with all that is in it.
pub fn bag_note(theirs: bool) -> &'static str {
    if theirs { "A backpack: what is in it is not shown before the trade." } else { "A backpack: everything in it goes with it." }
}

/// How long the final Yes is held after the partner's side of a trade changed.
pub const CHANGE_HOLD: std::time::Duration = std::time::Duration::from_secs(2);
/// The colour of a trade's warnings (a side that gives nothing, an offer changed late, a backpack's line).
const WARNING: egui::Color32 = egui::Color32::from_rgb(0xff, 0xc8, 0x40);

/// The three docks' lists: the stock (`ShopInventoryDock`, FUN_100e07b9), the partner's items or those bought
/// (`PartnerInventoryDock`, FUN_100e0942) and one's own or those sold (`OurInventoryDock`, FUN_100e0b00).
const DOCKS: [&str; 3] = ["ShopInventoryDock", "PartnerInventoryDock", "OurInventoryDock"];

/// The columns an item list can have (FUN_100ce55d): the id, the bit of the list's column flags that adds it (none for
/// the icon's, always there), the program's name for it, its width and its flags (the icon's sortable; the others
/// resizable, movable and sortable; the price's also 0x10 with the list's flag 0x10, which no trade list has).
const COLUMNS: [(i32, u32, &str, f32, u32); 5] = [(0, 0, "Icon", 16.0, 8), (1, 2, "Name", 200.0, 0xe), (2, 1, "Count", 30.0, 0xe), (3, 4, "Price", 100.0, 0xe), (4, 8, "Quality", 100.0, 0xe)];

/// A dock's list as the trade view makes it (FUN_100e07b9, FUN_100e0942, FUN_100e0b00): its column flags and the most
/// cells it asks room for downwards (the fewest are one by one, the most across 1000, which `SetViewCellCounts` makes
/// 50, as it makes 1000 down). The stock has every column (0xf) and room for many rows; the partner's list has the
/// price only at a shop (0xf, else 0xb) and one row of room beside a stock list, many without one (a player trade);
/// one's own list has no price (0xb) and one row.
pub fn dock_list(dock: usize, shop: bool) -> (u32, usize) {
    match dock {
        0 => (0xf, 1000),
        1 if shop => (0xf, 1),
        1 => (0xb, 1000),
        _ => (0xb, 1),
    }
}

/// The columns a list with these column flags has (FUN_100ce55d's `AddColumn`s): id, name, width, flags.
pub fn columns(flags: u32) -> Vec<(i32, &'static str, f32, u32)> {
    COLUMNS.iter().filter(|c| c.1 == 0 || flags & c.1 != 0).map(|c| (c.0, c.2, c.3, c.4)).collect()
}

/// A list's row (`InventoryListViewItem_c`, FUN_1003dee6): the name, how many (nothing counted reads 1) and the quality,
/// and where the list has the price column the shop's price (FUN_100cded9: `N3Msg_GetShopItemStat(item, 74)`, which
/// is `VendingMachine_t`'s FUN_10099e9b, what the shop sells it for), written with the thousands grouped
/// (`FormatNumeric`, FUN_1003d7d0); sorted by the order it came in (the icon's column), the name without its case and
/// the numbers.
pub fn row(id: i64, icon: Option<egui::TextureId>, name: &str, count: u32, quality: u32, price: Option<i64>) -> multilist::Item {
    use multilist::CellView::Text;
    let mut cells = vec![(1, Text(name.to_string())), (2, Text(count.max(1).to_string()))];
    let mut keys = vec![(0, format!("{id:08}")), (1, name.to_lowercase()), (2, format!("{:010}", count.max(1)))];
    if let Some(price) = price {
        cells.push((3, Text(crate::vitals::grouped(price))));
        keys.push((3, format!("{:020}", price.max(0))));
    }
    cells.push((4, Text(quality.to_string())));
    keys.push((4, format!("{quality:010}")));
    multilist::Item { id, icon, count: count.max(1), cells, keys, ..Default::default() }
}

/// The window: the trade view's tree from the skin and the lists it shows.
#[derive(Default)]
pub struct ShopWindow {
    pub open: bool,
    pub shop: (u32, u32),
    pub name: String,
    pub stock: Vec<Slot>,
    pub bought: Vec<Row>,
    pub sold: Vec<Row>,
    /// An item's page for the Info window (a row clicked with Shift: `itemref://low/high/ql`), until taken.
    pub info_url: Option<String>,
    /// When the right button went down.
    right_since: Option<std::time::Instant>,
    window: Option<crate::gui::window::XmlWindow>,
    /// A trade with another player (`TradeView_c`'s mode 0, the skin's `PlayerTrade` view): the partner, the credits they put
    /// in, whether each side has confirmed, and whether "Are you sure you want to complete this trade?" is up.
    pub partner: Option<u32>,
    pub partner_credits: i64,
    pub confirmed: (bool, bool),
    asking: bool,
    /// When the partner's side last changed (an item in or out, their credits), whether that was their credits, and
    /// whether a change came after this side had accepted: the final Yes is held [`CHANGE_HOLD`] after a change, and a
    /// late one is flagged.
    changed: Option<std::time::Instant>,
    changed_credits: bool,
    changed_late: bool,
    /// The view the window was built from (`ShopTrade`, `ShopBuy` or `PlayerTrade`).
    view: &'static str,
    /// The shop only sells: nothing of one's own goes in.
    pub buy_only: bool,
    /// The credits last sent, and a confirm waiting for the frame after them.
    credits_sent: i64,
    pending_confirm: bool,
    /// When the typed credits are due out ([`CASH_DELAY`] after their last change).
    cash_due: Option<std::time::Instant>,
    /// The docks' lists (none where the view has no such dock), the rows each last showed, and the keepers of their
    /// widths and list sorts.
    lists: [Option<crate::gui::view::Id>; 3],
    shown: [Vec<multilist::Item>; 3],
    keepers: [multilist::Keeper; 3],
    /// The stock list's (in a player trade the partner's) list mode and grid order, as kept ([`ShopWindow::config`]).
    in_list: Option<bool>,
    grid_sort: Option<(i32, i32)>,
    /// The window's menu (FUN_100e03c7) and its entries' keys.
    popup: Option<crate::gui::popup::PopupMenu>,
    menu: Option<Vec<Vec<String>>>,
}

impl ShopWindow {
    pub fn set(&mut self, state: ShopState) {
        self.partner = None;
        self.buy_only = state.buy_only;
        self.shop = state.shop;
        self.name = state.name;
        self.stock = state.stock;
        self.bought.clear();
        self.sold.clear();
        self.open = true;
    }

    /// The server's echo of an item put in or taken out, or the end of the trade.
    pub fn apply(&mut self, change: Change) {
        match change {
            Change::Bought(row) => {
                // (with a player the row is the partner's item, one to a place of theirs)
                if self.partner.is_some() {
                    self.bought.retain(|r| r.item != row.item);
                    self.partner_changed(false);
                }
                self.bought.push(row);
            }
            Change::Sold(row) => {
                if self.partner.is_some() {
                    self.sold.retain(|r| r.item != row.item);
                }
                self.sold.push(row);
            }
            Change::Removed(item) => {
                let before = self.bought.len();
                self.bought.retain(|r| r.item != item);
                self.sold.retain(|r| r.item != item);
                if self.partner.is_some() && self.bought.len() != before {
                    self.partner_changed(false);
                }
            }
            Change::Complete => {
                self.bought.clear();
                self.sold.clear();
                // (a player trade's window closes when it goes through)
                if self.partner.take().is_some() {
                    self.open = false;
                    self.asking = false;
                }
            }
            Change::PlayerOpen { partner, name } => {
                let (window, lists) = (self.window.take(), self.lists);
                *self = ShopWindow { partner: Some(partner), name, open: true, window, lists, view: self.view, ..Default::default() };
            }
            Change::PartnerCredits(credits) => {
                if credits != self.partner_credits {
                    self.partner_changed(true);
                }
                self.partner_credits = credits;
            }
            Change::Confirmed { ours } => {
                if ours {
                    self.confirmed.0 = true;
                } else {
                    self.confirmed.1 = true;
                }
            }
            // (both sides done: FUN_100e0f5b's "TradeDoubleConfirmDlg")
            Change::BothAccepted => {
                self.confirmed = (true, true);
                self.asking = self.partner.is_some();
            }
            Change::Declined => {
                self.partner = None;
                self.open = false;
                self.asking = false;
                self.cash_due = None;
                self.bought.clear();
                self.sold.clear();
            }
        }
    }

    /// The partner's side of a trade with a player changed.
    fn partner_changed(&mut self, credits: bool) {
        self.changed = Some(std::time::Instant::now());
        self.changed_credits = credits;
        if self.confirmed.0 || self.asking {
            self.changed_late = true;
        }
    }

    /// Whether the partner's side changed within [`CHANGE_HOLD`] before `now`: the final Yes waits.
    fn held(&self, now: std::time::Instant) -> bool {
        self.changed.is_some_and(|at| now.saturating_duration_since(at) < CHANGE_HOLD)
    }

    /// For a picture: the partner's last change is long ago.
    pub fn settle(&mut self) {
        self.changed = None;
    }

    /// The final question of a trade with a player, the original's "Are you sure you want to complete this trade?"
    /// (FUN_100e0f5b) with what this client adds under it: both sides written out, each item with its picture, how
    /// many and its quality (its name a link to its page), the credits in digits and in words, "Nothing" for a side
    /// that gives nothing, a backpack's line, and a line when the partner's side changed after one's own accept. Yes
    /// cannot be pressed for [`CHANGE_HOLD`] after the partner's side changed. Answers as [`crate::chrome::dialog`].
    fn final_check(&mut self, ctx: &egui::Context, gear: &mut GearWindow, palette: &Palette) -> Option<Option<usize>> {
        const WIDTH: f32 = 300.0;
        const ICON: f32 = 24.0;
        let held = self.held(std::time::Instant::now());
        if held {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        let font = crate::gui::font::FontId::NORMAL;
        let text = crate::chrome::rgb(palette.text);
        let labels = crate::chrome::yes_no();
        let buttons = [(labels[0].as_str(), !held), (labels[1].as_str(), true)];
        let sides = [("You give:", &self.sold, self.credits_sent, false), ("You get:", &self.bought, self.partner_credits, true)];
        let late = self.changed_late.then(|| format!("{} changed the offer after you accepted. Check it again.", self.name));
        let mut page = None;
        let answer = crate::chrome::dialog_body(ctx, palette, "TradeDoubleConfirmDlg", "Trade", WIDTH, false, &buttons, |ui| {
            use crate::gui::controls::markup;
            markup(ui, palette, "Are you sure you want to complete this trade?", font, text);
            if let Some(late) = &late {
                ui.add_space(6.0);
                markup(ui, palette, late, font, WARNING);
            }
            for (heading, rows, credits, theirs) in sides {
                ui.add_space(10.0);
                markup(ui, palette, heading, font, text);
                let indented = |ui: &mut egui::Ui, line: &str, colour: egui::Color32| {
                    ui.add_space(3.0);
                    ui.horizontal(|ui| {
                        ui.add_space(10.0);
                        ui.allocate_ui_with_layout(egui::vec2(WIDTH - 10.0, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| markup(ui, palette, line, font, colour));
                    });
                };
                for row in rows.iter() {
                    ui.add_space(3.0);
                    ui.horizontal(|ui| {
                        ui.add_space(10.0);
                        let (rect, _) = ui.allocate_exact_size(egui::vec2(ICON, ICON), egui::Sense::hover());
                        if let Some(icon) = &row.icon {
                            ui.painter().image(gear.texture(ui.ctx(), icon), rect, egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
                        }
                        ui.add_space(6.0);
                        ui.allocate_ui_with_layout(egui::vec2(WIDTH - 16.0 - ICON, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                            // (the item's name its page's link, where the row has the item's ids)
                            let line = if row.low != 0 { format!("<a href=\"itemref://{}/{}/{}\">{}</a>", row.low, row.high, row.quality, item_line(row)) } else { item_line(row) };
                            if let Some(link) = markup(ui, palette, &line, font, text) {
                                page = Some(link);
                            }
                            if row.bag {
                                markup(ui, palette, bag_note(theirs), font, WARNING);
                            }
                        });
                    });
                }
                if credits > 0 {
                    indented(ui, &credits_words(credits), text);
                }
                if rows.is_empty() && credits <= 0 {
                    indented(ui, "Nothing", WARNING);
                }
            }
        });
        if page.is_some() {
            self.info_url = page;
        }
        answer
    }

    /// The view of the trade's kind (FUN_100e1074).
    fn wanted_view(&self) -> &'static str {
        if self.partner.is_some() {
            "PlayerTrade"
        } else if self.buy_only {
            "ShopBuy"
        } else {
            "ShopTrade"
        }
    }

    /// The trade's config (FUN_100e121e: `TradeViewConfig` with a player, `ShopViewConfig` at a shop), the list whose mode
    /// and order it keeps and that list's entry in it: at a shop the stock's (`shop_listview_config`), with a player the
    /// partner's (`partner_listview_config`). They are the lists the window's menu acts on (FUN_100e03c7).
    fn config(&self) -> (&'static str, usize, &'static str) {
        if self.partner.is_some() { ("TradeViewConfig", 1, "partner_listview_config") } else { ("ShopViewConfig", 0, "shop_listview_config") }
    }

    /// FUN_100e1074 and the docks: `ShopTrade` (or, trading with a player, `PlayerTrade`) of the skin's `TradeGUI.xml`, each
    /// dock given its `ItemContainerView_c` (FUN_100ce55d) and the fields given room.
    fn load(&mut self, ctx: &egui::Context) {
        let view = self.wanted_view();
        self.view = view;
        let dirs: Vec<std::path::PathBuf> = crate::skin::skin(ctx).map(|s| s.dirs().into_iter().map(|d| d.to_path_buf()).collect()).unwrap_or_default();
        let Some((mut tree, root)) = crate::gui::load_view(&dirs, "TradeGUI.xml", view) else { return };
        // (the text measured from the start, so the first layout gives the labels their width)
        tree.measure = crate::gui::font::Measure { ctx: Some(ctx.clone()) };
        self.lists = add_lists(&mut tree, root);
        self.shown = Default::default();
        self.keepers = Default::default();
        for field in ["PartnerName", "PartnerCashView", "OurCashView"] {
            if let Some(id) = tree.find(root, field) {
                let node = tree.get_mut(id);
                node.min_size = crate::gui::geom::Point::new(node.min_size.x.max(90.0), 16.0);
            }
        }
        // (the partner's status beside the buttons: GUI.dll fills the dock with a view of its own)
        if let Some(id) = tree.find(root, "PartnerStatusDock") {
            tree.get_mut(id).min_size = crate::gui::geom::Point::new(110.0, 16.0);
        }
        self.window = Some(crate::gui::window::XmlWindow::new("Shop", "Shop", tree, root, egui::vec2(TRADE_SIZE.0, TRADE_SIZE.1)));
    }

    /// Draws the window; returns what to send, if anything.
    pub fn show(&mut self, ctx: &egui::Context, gear: &mut GearWindow, items: &[GearItem], palette: &Palette) -> Option<ShopCommand> {
        if ctx.input(|i| i.pointer.button_pressed(egui::PointerButton::Secondary)) {
            self.right_since = Some(std::time::Instant::now());
        }
        let right_held = self.right_since.map_or(0.0, |t| t.elapsed().as_secs_f32());
        let wanted = self.wanted_view();
        // (made from another skin: the theme or the skin folder was switched): the credits typed carried over
        let old = self.window.take_if(|w| w.stale());
        if self.window.is_none() || self.view != wanted {
            self.load(ctx);
            if let (Some(old), Some(w)) = (&old, self.window.as_mut()) {
                w.carry_from(old);
            }
        }
        let player = self.partner.is_some();
        // ("Are you sure you want to complete this trade?": yes accepts, no aborts, FUN_100e0132)
        let mut answer = None;
        if self.asking {
            match self.final_check(ctx, gear, palette) {
                Some(Some(k)) => answer = Some(k == 0),
                // (closed, or Escape: `SlotSelected(-1)`, which FUN_100e0132 ignores; the trade stays open)
                Some(None) => self.asking = false,
                None => {}
            }
        }
        if let Some(yes) = answer {
            self.asking = false;
            if !yes {
                self.partner = None;
                self.open = false;
            }
            return Some(if yes { ShopCommand::Accept } else { ShopCommand::Close });
        }
        let mut command = None;
        let text = egui::Color32::from_rgb(palette.text[0], palette.text[1], palette.text[2]);
        let green = egui::Color32::from_rgb(0x44, 0xdd, 0x44);
        // (the kept list mode and grid order of the list the trade's config keeps: as the original, a grid sorted by
        // name, FUN_100ce55d's `SetListSortColumn(1, 0)` and FUN_10041258(1), until the menu changes them;
        // `MAO_SHOP_LIST=1`: the list mode, for a picture)
        let (config, kept, entry) = self.config();
        let key = format!("{config}.{entry}");
        let in_list = *self.in_list.get_or_insert_with(|| std::env::var_os("MAO_SHOP_LIST").is_some() || crate::layout::tab(&format!("{key}.List")) == Some(1));
        let grid_sort = *self.grid_sort.get_or_insert_with(|| match crate::layout::tab(&format!("{key}.GridSort")) {
            Some(n) if n > 0 => (((n - 1) / 2) as i32, ((n - 1) % 2) as i32),
            _ => (1, 0),
        });
        let held = self.held(std::time::Instant::now());
        let w = self.window.as_mut()?;
        let skin = crate::skin::skin(ctx);
        let root = w.root;
        // (the lists' rows: the stock's with its price, the bought items' with the stock's price at a shop, one's own
        // without; each its place in its list as its id)
        let shop_prices = !player;
        // (each row's text in its item's rarity's colour: a quest item's blue, `multilist::Item::rarity`)
        let rows: [Vec<multilist::Item>; 3] = [
            self.stock.iter().enumerate().map(|(i, s)| multilist::Item { rarity: Some(s.rarity), ..row(i as i64, s.icon.as_ref().map(|c| gear.texture(ctx, c)), &s.name, 1, s.quality, Some(s.price)) }).collect(),
            self.bought.iter().enumerate().map(|(i, r)| multilist::Item { rarity: Some(r.rarity), ..row(i as i64, r.icon.as_ref().map(|c| gear.texture(ctx, c)), &r.name, r.count, r.quality, shop_prices.then_some(r.price)) }).collect(),
            self.sold.iter().enumerate().map(|(i, r)| multilist::Item { rarity: Some(r.rarity), ..row(i as i64, r.icon.as_ref().map(|c| gear.texture(ctx, c)), &r.name, r.count, r.quality, None) }).collect(),
        ];
        for (k, rows) in rows.into_iter().enumerate() {
            let Some(list) = self.lists[k] else { continue };
            let tree = &mut w.tree;
            let list_mode = k == kept && in_list;
            multilist::set_list_mode(tree, list, list_mode);
            // (a list of icons shows a slot in every cell of its view, empty or not, as the original's: none of the
            // three has a number of places. Until 2026-12-21 slots showed only under items, and the bought and the
            // sold items' rooms were bare)
            if !list_mode {
                multilist::fill_view_rows(tree, list);
            }
            self.keepers[k].before(&format!("{config}.{}", DOCKS[k]), tree, list, (!list_mode).then_some(if k == kept { grid_sort } else { (1, 0) }));
            multilist::update(tree, list);
            if self.shown[k] != rows {
                let prices = rows.iter().filter_map(|r| r.keys.iter().find(|c| c.0 == 3).and_then(|c| c.1.parse::<i64>().ok()).map(|p| (r.id, p))).collect();
                multilist::set_items(tree, list, rows.clone());
                multilist::set_prices(tree, list, prices);
                self.shown[k] = rows;
            }
        }
        let min = crate::gui::host::preferred_pixels(&w.tree, root, false);
        let tree = &mut w.tree;
        let lists = self.lists;
        let (stock, bought, sold, info_url) = (&self.stock, &self.bought, &self.sold, &mut self.info_url);
        let buy_only = self.buy_only && self.partner.is_none();
        let name = if self.name.is_empty() { format!("Booth {:x}", self.shop.1 & 0xffff) } else { self.name.clone() };
        let (partner_credits, confirmed) = (self.partner_credits, self.confirmed);
        // (the partner's side just changed: its list, or its credits, flashes; changed after one's own accept, the
        // status says so)
        let flash = held.then_some(if self.changed_credits { "PartnerCashView" } else { DOCKS[1] });
        let changed_late = self.changed_late;
        if flash.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
        }
        // (the partner's credits in their field, `PartnerCashView`, which the player does not type in: FUN_100e074d,
        // the number as `FormatNumeric` writes it)
        let partner_cash = crate::vitals::grouped(partner_credits);
        if self.partner.is_some()
            && let Some(id) = tree.find(root, "PartnerCashView")
            && crate::gui::textinput::text(tree, id) != Some(partner_cash.as_str())
        {
            crate::gui::textinput::set_text(tree, id, &partner_cash);
        }
        // (the partner's name in its `ScrollingTextView`, started over only when it changes)
        if let Some(id) = tree.find(root, "PartnerName") {
            if tree.control::<crate::gui::scrolling::ScrollingText>(id).is_some_and(|v| v.text.text != name) {
                crate::gui::scrolling::set_text(tree, id, &name, None, false);
            }
        }
        let dragged = crate::gear::DRAGGED.load(std::sync::atomic::Ordering::Relaxed);
        let mut is_open = self.open;
        let menu_up = self.popup.is_some();
        // (the shop's name in the title too: the skins' `ShopTrade` views leave `PartnerName` out)
        let title = name.clone();
        let shift = ctx.input(|i| i.modifiers.shift);
        // (a list's row a right click acted on, and an item's page asked for: the list and the row)
        let (mut right_act, mut page): (Option<(usize, usize)>, Option<(usize, usize)>) = (None, None);
        crate::chrome::window(ctx, palette, "Shop", &title, &mut is_open, |w| w.default_size(min.max(egui::vec2(TRADE_SIZE.0, TRADE_SIZE.1))).resizable(true), |ui| {
            // (the views over the whole window, laid out from the bottom so the window does not grow)
            ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                let response = crate::gui::host::show(ui, tree, root, skin.as_deref(), palette);
                let origin = response.rect.min;
                let rect_of = |tree: &crate::gui::view::Tree, name: &str| tree.find(root, name).map(|id| crate::gui::host::screen_rect(tree, id, origin));
                let font = egui::FontId::proportional(12.0);
                // (each side's cost in the green GUI.dll gives the cash fields, 0x44dd44; with a player, the partner's
                // credits, and our own field is typed in)
                if player {
                    if let Some(r) = rect_of(tree, "PartnerStatusDock") {
                        let (status, colour) = match (changed_late, confirmed.1) {
                            (true, _) => ("Offer changed", WARNING),
                            (false, true) => ("Partner accepted", green),
                            (false, false) => ("Partner trading", text),
                        };
                        ui.painter().text(r.left_center() + egui::vec2(4.0, 0.0), egui::Align2::LEFT_CENTER, status, font.clone(), colour);
                    }
                    if let Some(r) = flash.and_then(|name| rect_of(tree, name)) {
                        let pulse = (ui.input(|i| i.time) * 10.0).sin().abs() as f32;
                        ui.painter().rect_stroke(r, 2.0, egui::Stroke::new(2.0, WARNING.gamma_multiply(0.35 + 0.65 * pulse)), egui::StrokeKind::Inside);
                    }
                }
                for (field, rows) in [("PartnerCashView", bought), ("OurCashView", sold)] {
                    if player {
                        break;
                    }
                    if let Some(r) = rect_of(tree, field) {
                        ui.painter().rect_stroke(r, 2.0, egui::Stroke::new(1.0, egui::Color32::from_white_alpha(40)), egui::StrokeKind::Inside);
                        ui.painter().text(r.right_center() - egui::vec2(4.0, 0.0), egui::Align2::RIGHT_CENTER, rows.iter().map(|r| r.price).sum::<i64>().to_string(), font.clone(), green);
                    }
                }
                // (the row under the pointer, in which list)
                let pointer = ui.input(|i| i.pointer.hover_pos());
                let hovered = pointer.and_then(|at| lists.iter().enumerate().find_map(|(k, l)| l.and_then(|l| multilist::item_at(tree, l, origin, at)).map(|i| (k, i as usize))));
                // (a right click on a row: the list's click signal, unless the button was held for the menu's delay
                // (`row_click`); beside the rows, the window's menu, FUN_100e03c7. The original's is the frame's menu
                // button.)
                // (beside the rows the right button does nothing, FUN_10041aa4; until 2026-11-25 it opened the menu)
                if ui.input(|i| i.pointer.secondary_clicked())
                    && !menu_up
                    && let Some(at) = hovered
                    && row_click(true, shift, right_held) == RowClick::Act
                {
                    right_act = Some(at);
                }
                // (an inventory item dropped on any of the three lists goes in: in shop mode FUN_100e121e gives each
                // list's drop signal, +0x2dc, FUN_100e015f, which adds an "inventory/item" drag to the trade)
                let areas: Vec<egui::Rect> = DOCKS.iter().filter_map(|d| rect_of(tree, d)).collect();
                let dropped = crate::gear::letting_go(ui.ctx()) && ui.input(|i| i.pointer.interact_pos().is_some_and(|p| areas.iter().any(|a| a.contains(p))));
                if dragged != u32::MAX && !buy_only && dropped {
                    command = Some(ShopCommand::Sell(dragged));
                }
                // (a stock row's description as its tip; with a player, this client's own: what the item is, how many,
                // its quality, and a backpack's line)
                let tip = match hovered {
                    Some((0, i)) => stock.get(i).map(|s| s.description.replace("\r\n", "\n")).filter(|t| !t.is_empty()),
                    Some((k, i)) if player => [bought, sold][k - 1].get(i).map(|r| if r.bag { format!("{}\n{}", item_line(r), bag_note(k == 1)) } else { item_line(r) }),
                    _ => None,
                };
                if let Some(tip) = tip {
                    response.on_hover_text(tip);
                }
            });
        });
        // (a left click: the click signal, or with Shift the item's page, `row_click`; a press that moves is nothing)
        for list in lists.into_iter().flatten() {
            multilist::click_only(tree, list);
        }
        for (list, event) in multilist::take_events(tree) {
            let multilist::ItemEvent::Clicked(i, _) = event else { continue };
            let Some(k) = lists.iter().position(|l| *l == Some(list)) else { continue };
            match row_click(false, shift, 0.0) {
                RowClick::Act => right_act = Some((k, i as usize)),
                RowClick::Page => page = Some((k, i as usize)),
                RowClick::Nothing => {}
            }
        }
        // (a stock item clicked goes in, one of it a click; one in either list clicked comes out; with Shift the click
        // shows the item's page. The original's pages are `shopitemid://type/instance` for a stock row, which adds
        // the shop's price (FUN_10031fda), and `itemid://type/instance` for the others: here the client's own
        // `shopitemid://low/high/quality/price` for a stock row and the item's own page for the other two.)
        // (a row that has its item's ids names its page itself: a partner's place is not one of one's own)
        let page_of = |row: &Row| match row.item[2] {
            _ if row.low != 0 => Some(format!("itemref://{}/{}/{}", row.low, row.high, row.quality)),
            0x6f => stock.get(row.item[3] as usize).map(|s| format!("itemref://{}/{}/{}", s.low, s.high, s.quality)),
            _ => items.iter().find(|g| g.slot == row.item[3]).map(|g| format!("itemref://{}/{}/{}", g.item_id, g.high_id, g.quality)),
        };
        match right_act {
            Some((0, i)) if i < stock.len() => command = Some(ShopCommand::Buy(i)),
            // (a partner's item is theirs to take out: the original asks the server all the same, FUN_100dffa3)
            Some((1, _)) if player => {}
            Some((1, i)) => command = bought.get(i).map(|r| ShopCommand::Remove(r.item)).or(command),
            Some((2, i)) => command = sold.get(i).map(|r| ShopCommand::Remove(r.item)).or(command),
            _ => {}
        }
        match page {
            Some((0, i)) => {
                if let Some(s) = stock.get(i) {
                    *info_url = Some(format!("shopitemid://{}/{}/{}/{}", s.low, s.high, s.quality, s.price));
                }
            }
            Some((1, i)) => {
                if let Some(url) = bought.get(i).and_then(page_of) {
                    *info_url = Some(url);
                }
            }
            Some((2, i)) => {
                if let Some(url) = sold.get(i).and_then(page_of) {
                    *info_url = Some(url);
                }
            }
            _ => {}
        }
        for (k, list) in lists.iter().enumerate() {
            if let Some(list) = *list {
                self.keepers[k].after(&format!("{config}.{}", DOCKS[k]), tree, list, k == kept && in_list);
            }
        }
        // (the window's menu, FUN_100e03c7: "List Mode" with its mark, and "Auto Arrange" with FUN_10041637(0)'s sub-menu,
        // dead in list mode, for the list the config keeps; then the frame's own entry)
        if let Some(list) = lists[kept]
            && let Some(at) = crate::chrome::frame_menu("Shop")
        {
            use crate::gui::popup::Entry;
            let text = |name: &str, own: &str| crate::gui::xml::ldb_named(10000, name, own);
            let labels: Vec<(i32, String)> = multilist::columns(tree, list).into_iter().map(|c| (c.id, c.label)).collect();
            let (arrange_keys, arrange) = crate::nanoprograms::arrange_menu(&labels, Some(grid_sort), false);
            let keys = vec![vec!["list".to_string()], arrange_keys, vec!["close".to_string()]];
            let entries = vec![Entry::marked(text("GTK_Container_ListMode", "As a list"), true, in_list), Entry::submenu(text("GTK_Container_AutoArrange", "Order"), !in_list, arrange), Entry::text(crate::chrome::close_entry(), true)];
            self.popup = Some(crate::chrome::menu_of(ctx, at, entries));
            self.menu = Some(keys);
        }
        if let Some(crate::chrome::Picked::Entry(path)) = crate::chrome::menu_path(ctx, palette, "shop-menu", &mut self.popup)
            && let Some(keys) = self.menu.take()
            && let Some(chosen) = path.first().and_then(|k| keys.get(*k)).and_then(|k| k.get(path.get(1).copied().unwrap_or(0)))
        {
            match chosen.as_str() {
                "close" => crate::chrome::close_next("Shop"),
                "list" => {
                    self.in_list = Some(!in_list);
                    crate::layout::set_tab(&format!("{key}.List"), usize::from(!in_list));
                }
                other => {
                    if let Some(Some(new)) = crate::loot::arrange_choice(other, Some(grid_sort)) {
                        self.grid_sort = Some(new);
                        crate::layout::set_tab(&format!("{key}.GridSort"), 1 + (new.0 * 2 + new.1) as usize);
                    }
                }
            }
        }
        if self.popup.is_none() {
            self.menu = None;
        }
        // (a player trade: the credits typed in, `OurCashView`'s text as a number)
        let typed = tree.find(root, "OurCashView").and_then(|id| crate::gui::textinput::text(tree, id)).map(|t| t.chars().filter(char::is_ascii_digit).collect::<String>().parse::<i64>().unwrap_or(0));
        let signals: Vec<(crate::gui::host::Signal, String)> = std::mem::take(&mut tree.signals).into_iter().map(|(id, signal)| (signal, tree.get(id).name.clone())).collect();
        // (Enter in the credits field ends the typing, `TextInputView_c::SlotEnterPressed`)
        if player && signals.iter().any(|(signal, name)| matches!(signal, crate::gui::host::Signal::Enter) && name == "OurCashView") {
            crate::gui::host::set_focus(tree, None);
        }
        for (signal, name) in signals {
            match (signal, name.as_str()) {
                // (FUN_100e0622: the cash sent, then a player trade confirmed, a shop's accepted)
                (crate::gui::host::Signal::Clicked, "AcceptButton") if player => command = Some(self.accept_player(typed)),
                (crate::gui::host::Signal::Clicked, "AcceptButton") => command = Some(ShopCommand::Accept),
                // (FUN_100e00ff: the timer stopped, the trade aborted)
                (crate::gui::host::Signal::Clicked, "DeclineButton") => is_open = false,
                // (the typed credits changed: they go a second after the last change)
                (crate::gui::host::Signal::Edited, "OurCashView") if player => self.cash_edited(std::time::Instant::now()),
                // (Enter in the field ends the typing and sends nothing, `TextInputView_c::SlotEnterPressed`: the
                // credits go by the timer or by Accept. Until 2026-11-25 Enter sent them at once.)
                (crate::gui::host::Signal::Enter, "OurCashView") if player => {}
                _ => {}
            }
        }
        // (the Accept after the credits went: the confirm the next frame)
        if command.is_none() && std::mem::take(&mut self.pending_confirm) {
            command = Some(ShopCommand::Confirm);
        }
        // (the typed credits' timer run out; a frame is asked for at its end)
        if command.is_none() {
            command = self.cash_timed(std::time::Instant::now(), typed);
        }
        if let Some(due) = self.cash_due {
            ctx.request_repaint_after(due.saturating_duration_since(std::time::Instant::now()));
        }
        if !is_open && self.open {
            self.open = false;
            self.partner = None;
            self.cash_due = None;
            command = Some(ShopCommand::Close);
        }
        if SCRIPT_REMOVE.swap(false, std::sync::atomic::Ordering::Relaxed)
            && let Some(row) = self.sold.last()
        {
            command = Some(ShopCommand::Remove(row.item));
        }
        // (one's own accept: the server answers it only when the partner has accepted too)
        if player && command == Some(ShopCommand::Confirm) {
            self.confirmed.0 = true;
        }
        command
    }

    /// The credits typed in a trade with a player changed: their timer starts over ([`CASH_DELAY`]).
    fn cash_edited(&mut self, now: std::time::Instant) {
        self.cash_due = Some(now + CASH_DELAY);
    }

    /// The timer run out: the typed credits go (FUN_100e0231, `N3Msg_TradeSetCash` with the field's number, whatever
    /// went before).
    fn cash_timed(&mut self, now: std::time::Instant, typed: Option<i64>) -> Option<ShopCommand> {
        if !self.cash_due.is_some_and(|due| now >= due) {
            return None;
        }
        self.cash_due = None;
        let credits = typed?;
        self.credits_sent = credits;
        Some(ShopCommand::Credits(credits))
    }

    /// A player trade's Accept (FUN_100e0622): a running timer is stopped and its credits sent first, the confirm
    /// then following them; with none running the confirm alone (and the credits before it all the same when the
    /// field's number is not the one last sent, which the original cannot come to).
    fn accept_player(&mut self, typed: Option<i64>) -> ShopCommand {
        let running = self.cash_due.take().is_some();
        match typed.filter(|&c| running || c != self.credits_sent) {
            Some(credits) => {
                self.credits_sent = credits;
                self.pending_confirm = true;
                ShopCommand::Credits(credits)
            }
            None => ShopCommand::Confirm,
        }
    }
}

/// `TradeView_c`'s own size as it is made (FUN_100e121e: `Rect(0, 0, 119, 452)`), the window's to start with where the
/// view needs no more.
const TRADE_SIZE: (f32, f32) = (119.0, 452.0);

/// Each dock of the view its `ItemContainerView_c` (FUN_100ce55d) as the trade view makes them (FUN_100e07b9,
/// FUN_100e0942, FUN_100e0b00; the stock's only at a shop, FUN_100e121e): a grid-mode list (`MultiListView_c` starts in
/// it, layout mode 0) of the columns its flags give, sorted by name in both modes and arranged (`SetListSortColumn(1, 0)`,
/// FUN_10041258(1)), no slots beyond its items (no `SetMaxItemCount`), the vertical bar always there
/// (`SetVScrollBarMode(1)`), and room for one cell to as many as [`dock_list`] gives (`SetViewCellCounts`); the dock's
/// `LayoutNode` puts it over the whole dock. The original's horizontal bar is never shown (`SetHScrollBarMode(0)`):
/// here it is shown when needed, which an arranged grid never is, so that the grid's width does not hold the window's.
fn add_lists(tree: &mut crate::gui::view::Tree, root: crate::gui::view::Id) -> [Option<crate::gui::view::Id>; 3] {
    let shop = tree.find(root, DOCKS[0]).is_some();
    let mut lists = [None; 3];
    for (k, dock) in DOCKS.iter().enumerate() {
        let Some(at) = tree.find(root, dock) else { continue };
        let (flags, rows) = dock_list(k, shop);
        let list = multilist::create_grid(tree, "ItemContainerView", -1, 1);
        for (id, label, width, column_flags) in columns(flags) {
            multilist::add_column(tree, list, id, label, width, column_flags);
        }
        multilist::set_sort(tree, list, 1, 0);
        multilist::set_scroll_modes(tree, list, 2, 1);
        multilist::set_view_cells(tree, list, (1, 1), (1000, rows));
        multilist::click_only(tree, list);
        tree.get_mut(at).layout = crate::gui::view::Layout::Base;
        tree.add_child(at, list);
        lists[k] = Some(list);
    }
    lists
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A stock item carries its rarity (stat 688), which names its row's colour in the list: a mission's item (a
    /// Bronto Burger) the quest colour, a tool the normal one, an item without the stat the unknown one, as the
    /// original's shop list shows them (white rows, and yellow ones for the sheets of carbonum plating, in the
    /// 2026-10-30 capture's pictures).
    #[test]
    fn a_stock_item_carries_its_rarity() {
        let Some(game) = std::env::var_os("MAO_GAME") else { return };
        let db = mao_formats::resource::ResourceDatabase::open_game(std::path::Path::new(&game)).unwrap();
        let rarity = |id: u32| slot(&db, &|_| None, (id, id, 1), Rates { buy: 0, sell: 0, kind: 0 }, 0).rarity;
        assert_eq!((rarity(0x1fe3f), rarity(0x24d8a), rarity(0x26170)), (4, 2, 0));
        let names = [0x1fe3f, 0x24d8a, 0x26170].map(|id| crate::gui::iteminfo::rarity_name(i64::from(rarity(id))));
        assert_eq!(names, ["CCItemQuest", "CCItemNormal", "CCItemUnknown"]);
        // (an item the game does not have: as one without the stat)
        assert_eq!(rarity(0x7fff_fff0), 0);
    }

    /// The 2026-10-31 15:05 capture's trade with a player: opened, our side accepted first (which the server does not
    /// answer), then both sides' accept (3 naming us: the "Are you sure" dialog), the partner's Yes (1 naming them),
    /// complete (the window closes).
    #[test]
    fn a_player_trade_runs_as_captured() {
        let mut w = ShopWindow::default();
        w.apply(Change::PlayerOpen { partner: 0x57d8, name: "Partner".into() });
        assert!(w.open && w.partner == Some(0x57d8));
        w.apply(Change::PartnerCredits(500));
        w.apply(Change::Confirmed { ours: true });
        assert!(!w.asking);
        w.apply(Change::BothAccepted);
        assert!(w.asking && w.partner_credits == 500);
        w.apply(Change::Confirmed { ours: false });
        assert!(w.asking);
        w.apply(Change::Complete);
        assert!(!w.open && w.partner.is_none() && !w.asking);
    }

    /// The live trades of 2026-12-25, the partner accepting first: 1 naming us shows them as accepted and asks
    /// nothing; our own accept then brings 3 naming us, and the question. Until then the question never came this way.
    #[test]
    fn the_final_question_comes_when_the_partner_accepts_first() {
        let mut w = ShopWindow::default();
        w.apply(Change::PlayerOpen { partner: 0x7b1a0021, name: "Partner".into() });
        w.apply(Change::Confirmed { ours: false });
        assert!(w.confirmed == (false, true) && !w.asking);
        w.apply(Change::BothAccepted);
        assert!(w.confirmed == (true, true) && w.asking);
        // (declined: all of it gone)
        w.apply(Change::Declined);
        assert!(!w.open && !w.asking);
        // (at a shop the message asks nothing)
        let mut shop = ShopWindow::default();
        shop.apply(Change::BothAccepted);
        assert!(!shop.asking);
    }

    /// A partner's item as the live trades told it: the `TemplateAction` with action 0x55 names the item, how many and
    /// the partner's place; the same message with another action (an item put on, 6) is no trade's.
    #[test]
    fn a_partners_item_is_read_from_its_message() {
        let hex = |s: &str| (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect::<Vec<u8>>();
        // (Robot Junk at the one character's place 0x48, and 235 Cluster Bullets at the other's 0x4a)
        assert_eq!(partner_note(&hex("000000a67c0000a67c00000001000000010000005500000068000000480000000000000000")), Some(PartnerNote::In { ids: (0xa67c, 0xa67c, 1), count: 1, place: 0x48 }));
        assert_eq!(partner_note(&hex("0000026ce700026ce80000000a000000eb00000055000000680000004a0000000000000000")), Some(PartnerNote::In { ids: (0x26ce7, 0x26ce8, 10), count: 235, place: 0x4a }));
        // (the Robot Junk taken out again by its trade slot, 0: action 0x56 at the page 0x6c)
        assert_eq!(partner_note(&hex("000000a67c0000a67c0000000100000001000000560000006c000000000000000000000000")), Some(PartnerNote::Out { slot: 0 }));
        assert_eq!(partner_note(&hex("000001ca4a0001775800000022000000010000000600000065000000010000000000000000")), None);
        assert_eq!(partner_note(&[0; 12]), None);
    }

    /// A trade inventory's slots: the first free one is taken, a freed one is taken again before a new one, and what is
    /// left goes out in the slots' order.
    #[test]
    fn a_trade_inventory_fills_its_first_free_slot() {
        let mut slots = TradeSlots::default();
        assert_eq!((slots.put("a"), slots.put("b"), slots.put("c")), (0, 1, 2));
        assert_eq!((slots.take(1), slots.take(1), slots.take(9)), (Some("b"), None, None));
        assert_eq!(slots.slot_where(|i| *i == "c"), Some(2));
        assert_eq!((slots.put("d"), slots.put("e")), (1, 3));
        assert_eq!(slots.take(0), Some("a"));
        assert_eq!(slots.drain(), vec!["d", "c", "e"]);
        assert_eq!((slots.drain().len(), slots.put("f")), (0, 0));
    }

    /// Each side's rows are kept under that side's identity and the item's slot in its trade inventory: taking the
    /// partner's out leaves one's own item of the same slot number in, and a slot told twice shows once.
    #[test]
    fn a_trades_rows_go_by_their_side_and_slot() {
        let (own, partner) = (0x7b1e546c, 0x7b1a0021);
        let row = |item: [u32; 4], name: &str, bag: bool| Row { item, name: name.into(), icon: None, count: 1, quality: 1, price: 0, rarity: 0, low: 1, high: 1, bag };
        let mut w = ShopWindow::default();
        w.apply(Change::PlayerOpen { partner, name: "Partner".into() });
        w.apply(Change::Sold(row([0xc350, own, 0x6c, 0], "Robot Junk", false)));
        w.apply(Change::Bought(row([0xc350, partner, 0x6c, 0], "Screwdriver", false)));
        w.apply(Change::Bought(row([0xc350, partner, 0x6c, 0], "Screwdriver", false)));
        w.apply(Change::Bought(row([0xc350, partner, 0x6c, 1], "Colonist Survival Pack", true)));
        assert_eq!((w.sold.len(), w.bought.len()), (1, 2));
        w.apply(Change::Removed([0xc350, partner, 0x6c, 0]));
        assert_eq!((w.sold.len(), w.bought.len()), (1, 1));
        assert!(w.bought[0].bag);
        w.apply(Change::Removed([0xc350, partner, 0x6c, 1]));
        w.apply(Change::Removed([0xc350, own, 0x6c, 0]));
        assert!(w.sold.is_empty() && w.bought.is_empty());
    }

    /// The final Yes waits two seconds after the partner's side changed, whatever changed (an item in, an item out,
    /// their credits; one's own side does not count), and a change after one's own accept is flagged for the box.
    #[test]
    fn a_change_of_the_partners_side_holds_the_final_yes() {
        let partner = 0x57d8;
        let row = |item: [u32; 4]| Row { item, name: "Item".into(), icon: None, count: 1, quality: 1, price: 0, rarity: 0, low: 1, high: 1, bag: false };
        let mut w = ShopWindow::default();
        w.apply(Change::PlayerOpen { partner, name: "Partner".into() });
        let now = std::time::Instant::now();
        assert!(!w.held(now));
        // (one's own item, the partner's credits told as they were, a row that was not there: no change of theirs)
        w.apply(Change::Sold(row([0xc350, 1, 0x6c, 0])));
        w.apply(Change::PartnerCredits(0));
        w.apply(Change::Removed([0xc350, partner, 0x6c, 1]));
        assert!(!w.held(std::time::Instant::now()));
        w.apply(Change::Bought(row([0xc350, partner, 0x6c, 1])));
        let at = w.changed.unwrap();
        assert!(w.held(at) && w.held(at + CHANGE_HOLD - std::time::Duration::from_millis(1)) && !w.held(at + CHANGE_HOLD));
        assert!(!w.changed_late && !w.changed_credits);
        // (after one's own accept: flagged, and the credits' change marks their field)
        w.settle();
        w.apply(Change::Confirmed { ours: true });
        w.apply(Change::PartnerCredits(25_000));
        assert!(w.changed_late && w.changed_credits && w.held(std::time::Instant::now()));
        // (and with the question up: an item taken out)
        let mut asked = ShopWindow::default();
        asked.apply(Change::PlayerOpen { partner, name: "Partner".into() });
        asked.apply(Change::Bought(row([0xc350, partner, 0x6c, 1])));
        asked.settle();
        asked.apply(Change::BothAccepted);
        assert!(!asked.changed_late && !asked.held(std::time::Instant::now()));
        asked.apply(Change::Removed([0xc350, partner, 0x6c, 1]));
        assert!(asked.changed_late && asked.held(std::time::Instant::now()));
    }

    /// Credits in words: the size from a thousand on, two places at most, "about" where digits are left out.
    #[test]
    fn credits_are_written_out() {
        assert_eq!(credits_words(2_500_000), "2,500,000 credits (2.5 million)");
        assert_eq!(credits_words(250_000), "250,000 credits (250 thousand)");
        assert_eq!(credits_words(25_000_000), "25,000,000 credits (25 million)");
        assert_eq!(credits_words(549_977_999), "549,977,999 credits (about 549.97 million)");
        assert_eq!(credits_words(1_050_000_000), "1,050,000,000 credits (1.05 billion)");
        assert_eq!(credits_words(1_999), "1,999 credits (about 1.99 thousand)");
        assert_eq!((credits_words(950), credits_words(1), credits_words(0)), ("950 credits".to_string(), "1 credit".to_string(), "0 credits".to_string()));
    }

    /// An item's line: how many only when more than one; a backpack's note by whose it is.
    #[test]
    fn a_trades_item_reads_as_a_line() {
        let row = |count: u32| Row { item: [0; 4], name: "Cluster Bullets".into(), icon: None, count, quality: 10, price: 0, rarity: 0, low: 1, high: 1, bag: false };
        assert_eq!((item_line(&row(235)), item_line(&row(1))), ("235 x Cluster Bullets (QL 10)".to_string(), "Cluster Bullets (QL 10)".to_string()));
        assert!(bag_note(true).contains("not shown") && bag_note(false).contains("goes with it"));
    }

    /// A shop stays open after a purchase (the server opens it anew) and closes with its trade's Decline, as when the
    /// character leaves the playfield (the user's log of 2026-12-16).
    #[test]
    fn a_declined_shop_closes() {
        let shop = || ShopState { shop: (0xc75b, 0x1333b714), name: "Basic".into(), stock: Vec::new(), buy_only: false };
        let mut w = ShopWindow::default();
        w.set(shop());
        w.apply(Change::Bought(Row { item: [0xc75b, 0x1333b714, 0x6f, 1], name: "Backpack".into(), icon: None, count: 1, quality: 1, price: 1, rarity: 0, low: 0, high: 0, bag: false }));
        w.apply(Change::Complete);
        assert!(w.open && w.bought.is_empty());
        w.apply(Change::Declined);
        assert!(!w.open);
        w.set(shop());
        assert!(w.open);
    }

    /// The user's log of 2026-11-23 (own character 0x630193db giving 549,977,999 credits to 0x4deb9279): Open, the
    /// server's echo of the client's own cash under its own identity, which is not the partner's and shows nowhere,
    /// then Complete addressed as the client's character (its credits go) and as the partner (who put nothing in).
    #[test]
    fn the_credits_given_in_a_player_trade_leave_the_total() {
        let mut cash = PlayerCash::open(0x4deb9279);
        assert!(cash.awaits(0x4deb9279) && !cash.awaits(0x630193db));
        // (`0000000002070000 00000000 20c7ff8f ...` from c350:630193db)
        assert_eq!(cash.set(true, 0x20c7ff8f), None);
        // (`...0204 c350 4deb9279 ...` from c350:630193db: 549,977,999 of 550,000,000 go)
        let after = cash.complete(true, 550_000_000);
        assert_eq!(after, 22_001);
        // (the same from c350:4deb9279: the partner's side, nothing put in; their side is over with it)
        assert!(cash.awaits(0x4deb9279));
        assert_eq!(cash.complete(false, after), 22_001);
        assert!(!cash.awaits(0x4deb9279));
        // (a Complete come twice moves nothing more)
        assert_eq!((cash.complete(true, after), cash.complete(false, after)), (22_001, 22_001));
    }

    /// The other side of the same trade: the partner's cash comes addressed as them and shows in their field, and
    /// their Complete adds it to the client's credits. A number below nothing is not taken (FUN_1006780d's
    /// `-1 < amount`), the credits never go below nothing (FUN_10066e17), and a Decline ends both sides.
    #[test]
    fn the_credits_taken_in_a_player_trade_join_the_total() {
        let mut cash = PlayerCash::open(0x630193db);
        assert_eq!(cash.set(false, 0x20c7ff8f), Some(549_977_999));
        assert_eq!(cash.set(false, 0xffff_ffff), None);
        // (the 2026-10-31 15:05 capture's own cash, 100000 then 1000000: the last one counts)
        assert_eq!((cash.set(true, 100_000), cash.set(true, 1_000_000)), (None, None));
        assert_eq!(cash.complete(true, 250_000), 0);
        assert_eq!(cash.complete(false, 0), 549_977_999);
        let mut declined = PlayerCash::open(7);
        declined.set(true, 500);
        declined.end();
        assert!(!declined.awaits(7));
        assert_eq!((declined.set(false, 9), declined.complete(true, 1000), declined.complete(false, 1000)), (None, 1000, 1000));
        // (no trade: nothing is taken)
        assert_eq!(PlayerCash::default().set(false, 5), None);
    }

    /// The typed credits go a second after their last change (`TradeView_c`'s timer), each change starting the
    /// second over; Accept with the timer running sends them at once and confirms after them, and without it
    /// confirms alone.
    #[test]
    fn typed_credits_go_a_second_after_the_last_change() {
        let mut w = ShopWindow::default();
        w.apply(Change::PlayerOpen { partner: 0x57d8, name: "Partner".into() });
        let start = std::time::Instant::now();
        let ms = |n: u64| start + std::time::Duration::from_millis(n);
        assert_eq!(w.cash_timed(ms(5000), Some(0)), None);
        w.cash_edited(ms(0));
        w.cash_edited(ms(600));
        assert_eq!(w.cash_timed(ms(1500), Some(100_000)), None);
        assert_eq!(w.cash_timed(ms(1600), Some(100_000)), Some(ShopCommand::Credits(100_000)));
        assert_eq!(w.cash_timed(ms(9000), Some(100_000)), None);
        // (the capture: 1000000 typed and Accept pressed within the second, the cash and the confirm together)
        w.cash_edited(ms(2000));
        assert_eq!(w.accept_player(Some(1_000_000)), ShopCommand::Credits(1_000_000));
        assert!(w.pending_confirm && w.cash_due.is_none());
        w.pending_confirm = false;
        assert_eq!(w.accept_player(Some(1_000_000)), ShopCommand::Confirm);
    }

    /// FUN_1004141b for a list whose flags have bit 2: a left click and a right click raise the click signal, a
    /// left click with Shift the other one, and a right button held for the hold delay raises neither.
    #[test]
    fn one_click_on_a_row_acts() {
        assert_eq!(row_click(false, false, 0.0), RowClick::Act);
        assert_eq!(row_click(true, false, 0.1), RowClick::Act);
        assert_eq!(row_click(false, true, 0.0), RowClick::Page);
        // (the right button's release tests no key)
        assert_eq!(row_click(true, true, 0.1), RowClick::Act);
        assert_eq!(row_click(true, false, HOLD), RowClick::Nothing);
    }

    #[test]
    fn prices_follow_the_vending_machine() {
        // (Old Athens' booths: the template 0x184f1 sells at 105 % and buys at 4 %, type 61 by default)
        let rates = Rates { buy: 105, sell: 4, kind: CREDITS_SHOP };
        // 1000 at 105 % is 1050; 400 Computer Literacy is 10 points, 10 % off
        assert_eq!(buy_price(1000, rates, 400), 945);
        // (3000 and more Computer Literacy is 75 points; the cap of 90 is never reached)
        assert_eq!(buy_price(1000, rates, 5000), 1050 - 787);
        // another type of shop has no discount
        assert_eq!(buy_price(1000, Rates { kind: 1, ..rates }, 400), 1050);
        // a stack of 5 at 1000 each, 10 points of bonus: 1100 * 5 * 4 %
        assert_eq!(sell_price(1000, None, 5, rates, 400), 220);
        // stat 212 divides the value first
        assert_eq!(sell_price(1000, Some(10), 1, rates, 0), 4);
    }

    /// `MAO_GAME`: the game's `TradeGUI.xml` has the shop view's docks, fields and buttons.
    #[test]
    fn the_skin_has_the_shop_view() {
        let Some(game) = std::env::var_os("MAO_GAME") else { return };
        let dir = std::path::Path::new(&game).join("cd_image/gui/Default");
        let (tree, root) = crate::gui::load_view(&[dir], "TradeGUI.xml", "ShopTrade").unwrap();
        for name in ["PartnerName", "ShopInventoryDock", "PartnerInventoryDock", "OurInventoryDock", "PartnerCashView", "OurCashView", "AcceptButton", "DeclineButton"] {
            assert!(tree.find(root, name).is_some(), "{name}");
        }
        // (the buy-only view: the stock and the bought items, and no place for one's own)
        let dir = std::path::Path::new(&game).join("cd_image/gui/Default");
        let (tree, root) = crate::gui::load_view(&[dir], "TradeGUI.xml", "ShopBuy").unwrap();
        for name in ["PartnerName", "ShopInventoryDock", "PartnerInventoryDock", "PartnerCashView", "AcceptButton", "DeclineButton"] {
            assert!(tree.find(root, name).is_some(), "{name}");
        }
        assert!(tree.find(root, "OurInventoryDock").is_none() && tree.find(root, "OurCashView").is_none());
    }

    /// A shop paid in something else than credits only sells; one without a type, or of none known, is paid in
    /// credits. `MAO_GAME`: the veterans' vendor (0x3f2ea) is paid in stat 68 and an Ofab vendor (0x41142) in 669,
    /// so they only sell; Old Athens' booth (0x184f1) takes credits.
    #[test]
    fn a_shop_of_another_type_only_sells() {
        let rates = |kind| Rates { buy: 100, sell: 10, kind };
        assert!(!rates(CREDITS_SHOP).buy_only() && !rates(0).buy_only());
        assert!(rates(0x3e).buy_only() && rates(1).buy_only());
        let mut w = ShopWindow::default();
        assert_eq!(w.wanted_view(), "ShopTrade");
        w.buy_only = true;
        assert_eq!(w.wanted_view(), "ShopBuy");
        w.partner = Some(7);
        assert_eq!(w.wanted_view(), "PlayerTrade");
        let Some(game) = std::env::var_os("MAO_GAME") else { return };
        let db = mao_formats::resource::ResourceDatabase::open_game(std::path::Path::new(&game)).unwrap();
        let of = |instance: u32| Rates::of(&template(&db, instance).unwrap());
        assert_eq!((of(0x3f2ea).kind, of(0x41142).kind, of(0x184f1).kind), (68, 669, CREDITS_SHOP));
        assert!(of(0x3f2ea).buy_only() && of(0x41142).buy_only() && !of(0x184f1).buy_only());
    }

    /// WIN-035: the docks' lists have FUN_100ce55d's columns by the trade view's flags (FUN_100e07b9, FUN_100e0942,
    /// FUN_100e0b00); a row's cells (FUN_1003dee6, FUN_100cded9, the price grouped as `FormatNumeric` writes it) and
    /// what it sorts by, the name without its case first.
    #[test]
    fn the_docks_lists_have_the_originals_columns() {
        let ids = |flags| columns(flags).iter().map(|c| c.0).collect::<Vec<_>>();
        assert_eq!(dock_list(0, true), (0xf, 1000));
        assert_eq!((ids(dock_list(0, true).0), ids(dock_list(1, true).0)), (vec![0, 1, 2, 3, 4], vec![0, 1, 2, 3, 4]));
        // (no price with a player, nor in one's own list)
        assert_eq!((ids(dock_list(1, false).0), ids(dock_list(2, true).0)), (vec![0, 1, 2, 4], vec![0, 1, 2, 4]));
        // (one row of room for the bought and the sold items beside the stock; a player's list room for many)
        assert_eq!((dock_list(1, true).1, dock_list(1, false).1, dock_list(2, false).1), (1, 1000, 1));
        assert_eq!(columns(0xf)[3], (3, "Price", 100.0, 0xe));
        assert_eq!(columns(0xb)[0], (0, "Icon", 16.0, 8));
        use multilist::CellView::Text;
        let r = row(2, None, "Bolt", 0, 25, Some(12_345));
        assert_eq!(r.count, 1);
        assert_eq!(r.cells, vec![(1, Text("Bolt".into())), (2, Text("1".into())), (3, Text("12,345".into())), (4, Text("25".into()))]);
        assert!(row(3, None, "Bolt", 2, 25, None).cells.iter().all(|c| c.0 != 3));
        // (sorted by name, as the lists start: `SetListSortColumn(1, 0)`)
        let mut tree = crate::gui::view::Tree::default();
        let list = multilist::create_grid(&mut tree, "ItemContainerView", -1, 1);
        for (id, label, width, flags) in columns(0xf) {
            multilist::add_column(&mut tree, list, id, label, width, flags);
        }
        multilist::set_sort(&mut tree, list, 1, 0);
        multilist::set_items(&mut tree, list, vec![row(0, None, "zeta", 1, 1, Some(5)), row(1, None, "Alpha", 1, 1, Some(500)), row(2, None, "beta", 1, 1, Some(50))]);
        assert_eq!(multilist::order(&tree, list), [1, 2, 0]);
        // (by price, the numbers' order, the dearest first)
        multilist::set_sort(&mut tree, list, 3, 1);
        assert_eq!(multilist::order(&tree, list), [1, 2, 0]);
    }

    /// WIN-035, `MAO_GAME`: in the game's `ShopTrade` view the bought and sold items' lists are one row of cells high
    /// and the stock's takes the rest of the window's height; a player's trade has the two lists only.
    #[test]
    fn the_docks_are_sized_by_their_lists() {
        let Some(game) = std::env::var_os("MAO_GAME") else { return };
        let dir = std::path::Path::new(&game).join("cd_image/gui/Default");
        let (mut tree, root) = crate::gui::load_view(std::slice::from_ref(&dir), "TradeGUI.xml", "ShopTrade").unwrap();
        let lists = add_lists(&mut tree, root);
        assert!(lists.iter().all(Option::is_some));
        for l in lists.iter().flatten() {
            multilist::update(&mut tree, *l);
        }
        crate::gui::host::fit(&mut tree, root, egui::vec2(TRADE_SIZE.0 + 100.0, TRADE_SIZE.1));
        let h = |k: usize| tree.get(lists[k].unwrap()).frame.height();
        assert_eq!((h(1), h(2)), (59.0, 59.0));
        assert!(h(0) > 59.0);
        let (mut tree, root) = crate::gui::load_view(&[dir], "TradeGUI.xml", "PlayerTrade").unwrap();
        let lists = add_lists(&mut tree, root);
        assert!(lists[0].is_none() && lists[1].is_some() && lists[2].is_some());
        assert_eq!(multilist::columns(&tree, lists[1].unwrap()).len(), 4);
    }

    #[test]
    fn values_lie_between_the_templates() {
        // (FUN_100cb909: QL 1 to 100 between 10 and 1000, at 50: 10 + 49 * 990 / 99 + 0.5)
        assert_eq!(interpolate(10, 1000, 1, 100, 50), 500);
        assert_eq!(interpolate(10, 1000, 1, 100, 100), 1000);
        assert_eq!(interpolate(10, 1000, 1, 100, 1), 10);
        // (FUN_100cbb68: half way along is a quarter of the way up)
        assert_eq!(curve(505, 10, 1000), 257);
        assert_eq!(curve(10, 10, 1000), 10);
    }
}
