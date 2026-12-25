//! Hextech Protocol — `ui.wasm` (LoL Arena / TFT-inspired Hextech Augment UI).
//!
//! Renders:
//! - Non-blocking top-center ready badge & countdown bar while a draft is open
//! - Floating LoL-style Hextech header banner + 3 tall tier-colored portrait cards
//!   (Silver / Gold / Prismatic) with circular glowing emblems, filigree dividers
//!   and multi-state PNG buttons (F6 / Alt+1..3 / Alt+R)
//! - Top-right compact Hextech HUD beside the sidebar + All-Players Intel list
#![no_std]

use core::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, Ordering::Relaxed};

use hextech_data::{
    Line, MAX_HOUSES, MAX_ROUNDS, PICK_WINDOW_FRAMES, ROUND_FRAMES, Tier, augment_icon,
    augment_micro_icon, augment_mini_icon, by_id, id, msg, notify, tier_name, unpack_offer,
    unpack_picked, unpack_plan_tier, var,
};
use vera20k_sdk::Find;
use vera20k_sdk::client::{self, prelude::*};

// ------------------------------------------------------------------ Layout

const TOP: i64 = 1;
const TOP_RIGHT: i64 = 2;
const MIDDLE: i64 = 4;

/// Leaves room for the right-hand YR sidebar (`TopRight` X is inset inward from right edge).
const SIDEBAR_OFFSET: i64 = 180;
const HUD_TOP: i64 = 20;

/// Center-to-center spacing of the 3 floating portrait cards (`256 x 356` each).
const CARD_STEP: i64 = 276;
const CARD_CY: i64 = -4;
/// Top edge of each card in `MIDDLE` coordinates (`CARD_CY - 356 / 2`).
const CARD_TOP: i64 = CARD_CY - 178;

// ------------------------------------------------------------ Change-tracked Node

struct Item {
    node: NodeSlot,
    label: AtomicU32,
    art: AtomicU32,
    state: AtomicI32,
    fill: AtomicI32,
}

impl Item {
    const NEW: Self = Self {
        node: NodeSlot::new(),
        label: AtomicU32::new(0),
        art: AtomicU32::new(0),
        state: AtomicI32::new(-1),
        fill: AtomicI32::new(-1),
    };

    fn node(&self) -> Node {
        self.node.get()
    }

    fn create(&self, kind: NodeKind, parent: Node, props: &[(Prop, i64)]) -> Node {
        let node = Ui::create_with(kind, parent, props).unwrap_or(Node(NO_HANDLE));
        if kind == NodeKind::Button && !node.is_none() {
            let _ = node.set_clickable(true);
        }
        self.node.set(node);
        node
    }

    fn label(&self, text: &str) {
        let hash = fnv(text);
        if self.label.load(Relaxed) != hash && self.node().set_label(text).is_ok() {
            self.label.store(hash, Relaxed);
        }
    }

    fn art(&self, name: &str) {
        let hash = fnv(name);
        if self.art.load(Relaxed) != hash && self.node().set_art(name).is_ok() {
            self.art.store(hash, Relaxed);
        }
    }

    fn show(&self, visible: bool) {
        let state = i32::from(visible);
        if self.state.load(Relaxed) != state && self.node().set_visible(visible).is_ok() {
            self.state.store(state, Relaxed);
        }
    }

    fn button(&self, visible: bool, enabled: bool) {
        let state = i32::from(visible) | (i32::from(enabled) << 1);
        if self.state.load(Relaxed) == state {
            return;
        }
        let node = self.node();
        if node.set_visible(visible).is_ok() && node.set_enabled(enabled).is_ok() {
            self.state.store(state, Relaxed);
        }
    }

    fn fill(&self, percent: i32) {
        let clamped = percent.clamp(0, 100);
        if self.fill.load(Relaxed) != clamped && self.node().set_fill(clamped).is_ok() {
            self.fill.store(clamped, Relaxed);
        }
    }

    fn is(&self, node: Node) -> bool {
        !node.is_none() && self.node() == node
    }
}

fn fnv(text: &str) -> u32 {
    let mut hash: u32 = 0x811c_9dc5;
    for &b in text.as_bytes() {
        hash = (hash ^ u32::from(b)).wrapping_mul(0x0100_0193);
    }
    hash.max(1)
}

// ------------------------------------------------------------------ UI Tree

struct OfferCard {
    frame: Item,
    emblem: Item,
    header: Item,
    tag: Item,
    desc1: Item,
    desc2: Item,
    pick_btn: Item,
}

impl OfferCard {
    const NEW: Self = Self {
        frame: Item::NEW,
        emblem: Item::NEW,
        header: Item::NEW,
        tag: Item::NEW,
        desc1: Item::NEW,
        desc2: Item::NEW,
        pick_btn: Item::NEW,
    };

    fn show_all(&self, visible: bool) {
        self.frame.show(visible);
        self.emblem.show(visible);
        self.header.show(visible);
        self.tag.show(visible);
        self.desc1.show(visible);
        self.desc2.show(visible);
        if !visible {
            self.pick_btn.button(false, false);
        }
    }
}

// Top-center non-blocking notification badge + countdown bar
static BADGE_COL: Item = Item::NEW;
static BADGE_BTN: Item = Item::NEW;
static BADGE_BAR: Item = Item::NEW;

// Center LoL-style floating Hextech draft overlay
static DRAFT_HEADER_BG: Item = Item::NEW;
static DRAFT_TITLE: Item = Item::NEW;
static CARDS: [OfferCard; 3] = [const { OfferCard::NEW }; 3];
static REROLL_BTN: Item = Item::NEW;
static MINIMIZE_BTN: Item = Item::NEW;

// Top-right compact HUD (beside sidebar): 3 hoverable Hextech icon medallions
static HUD_BG: Item = Item::NEW;
static HUD_PLAN: Item = Item::NEW;
static HUD_SLOT_FRAMES: [Item; MAX_ROUNDS] = [const { Item::NEW }; MAX_ROUNDS];
static HUD_SLOT_ICONS: [Item; MAX_ROUNDS] = [const { Item::NEW }; MAX_ROUNDS];
static INTEL_BTN: Item = Item::NEW;

struct IntelRow {
    bg: Item,
    label: Item,
    frames: [Item; MAX_ROUNDS],
    icons: [Item; MAX_ROUNDS],
    house_idx: AtomicU32,
    is_human: AtomicBool,
    picked_packed: AtomicU32,
    visible: AtomicBool,
}

impl IntelRow {
    const NEW: Self = Self {
        bg: Item::NEW,
        label: Item::NEW,
        frames: [const { Item::NEW }; MAX_ROUNDS],
        icons: [const { Item::NEW }; MAX_ROUNDS],
        house_idx: AtomicU32::new(0),
        is_human: AtomicBool::new(false),
        picked_packed: AtomicU32::new(0),
        visible: AtomicBool::new(false),
    };

    fn hide(&self) {
        self.visible.store(false, Relaxed);
        self.bg.show(false);
        self.label.show(false);
        for i in 0..MAX_ROUNDS {
            self.frames[i].show(false);
            self.icons[i].show(false);
        }
    }
}

static INTEL_ROWS: [IntelRow; MAX_HOUSES] = [const { IntelRow::NEW }; MAX_HOUSES];
static INTEL_EMPTY_BG: Item = Item::NEW;
static INTEL_EMPTY_TXT: Item = Item::NEW;

// Floating Hextech hover tooltip card (appears to the left of the HUD)
static TOOLTIP_BG: Item = Item::NEW;
static TOOLTIP_TITLE: Item = Item::NEW;
static TOOLTIP_TAG: Item = Item::NEW;
static TOOLTIP_DESC1: Item = Item::NEW;
static TOOLTIP_DESC2: Item = Item::NEW;

// Local UI state
static EXPANDED: AtomicBool = AtomicBool::new(false);
static INTEL_OPEN: AtomicBool = AtomicBool::new(false);
/// Hover target encoding: `-1` none, `0..3` own HUD medallion, `100 + row * 3 + slot` Intel medallion.
static HOVERED_TARGET: AtomicI32 = AtomicI32::new(-1);
static LAST_SEEN_ROUND: AtomicI32 = AtomicI32::new(0);
static LAST_OFFER_PACKED: AtomicU32 = AtomicU32::new(0);
static PENDING_LOCK_ROUND: AtomicI32 = AtomicI32::new(0);

// Hotkey IDs resolved after registration
static HK_TOGGLE: AtomicI32 = AtomicI32::new(-1);
static HK_PICK1: AtomicI32 = AtomicI32::new(-1);
static HK_PICK2: AtomicI32 = AtomicI32::new(-1);
static HK_PICK3: AtomicI32 = AtomicI32::new(-1);
static HK_REROLL: AtomicI32 = AtomicI32::new(-1);

// Simulation declared variables & notifications
static VAR_TIER_PLAN: ClientVar = ClientVar::new(var::TIER_PLAN);
static VAR_ROUND: ClientVar = ClientVar::new(var::ROUND);
static VAR_PICKED: ClientVar = ClientVar::new(var::PICKED);
static VAR_OFFER_ROUND: ClientVar = ClientVar::new(var::OFFER_ROUND);
static VAR_OFFER_CARDS: ClientVar = ClientVar::new(var::OFFER_CARDS);
static VAR_OFFER_DEADLINE: ClientVar = ClientVar::new(var::OFFER_DEADLINE);
static VAR_REROLLS: ClientVar = ClientVar::new(var::REROLLS);

static NOTIFY_OFFER: NotifyName = NotifyName::new(notify::OFFER);
static NOTIFY_PICKED: NotifyName = NotifyName::new(notify::PICKED);
static NOTIFY_REROLLED: NotifyName = NotifyName::new(notify::REROLLED);
static NOTIFY_SPAWN: NotifyName = NotifyName::new(notify::SPAWN);

fn card_frame_art(tier: Tier) -> &'static str {
    match tier {
        Tier::Silver => "hex_card_silver.png",
        Tier::Gold => "hex_card_gold.png",
        Tier::Prismatic => "hex_card_prism.png",
    }
}

fn pick_btn_art(tier: Tier) -> &'static str {
    match tier {
        Tier::Silver => "hex_btn_silver.png",
        Tier::Gold => "hex_btn_gold.png",
        Tier::Prismatic => "hex_btn_prism.png",
    }
}

fn slot_frame_art(tier: Option<Tier>) -> &'static str {
    match tier {
        Some(Tier::Silver) => "hex_slot_silver.png",
        Some(Tier::Gold) => "hex_slot_gold.png",
        Some(Tier::Prismatic) => "hex_slot_prism.png",
        None => "hex_slot_empty.png",
    }
}

fn intel_slot_frame_art(tier: Option<Tier>) -> &'static str {
    match tier {
        Some(Tier::Silver) => "hex_intel_slot_silver.png",
        Some(Tier::Gold) => "hex_intel_slot_gold.png",
        Some(Tier::Prismatic) => "hex_intel_slot_prism.png",
        None => "hex_intel_slot_empty.png",
    }
}

fn tooltip_bg_art(tier: Option<Tier>) -> &'static str {
    match tier {
        Some(Tier::Silver) => "hex_tooltip_silver.png",
        Some(Tier::Gold) => "hex_tooltip_gold.png",
        Some(Tier::Prismatic) => "hex_tooltip_prism.png",
        None => "hex_tooltip_empty.png",
    }
}

// ------------------------------------------------------------------ Setup

fn start() {
    let root = Node(NO_HANDLE);

    // 1. Top-center non-blocking ready badge + countdown bar
    let badge_col = BADGE_COL.create(
        NodeKind::Column,
        root,
        &[(Prop::Hold, TOP), (Prop::Y, 18), (Prop::Gap, 3)],
    );
    BADGE_BTN.create(
        NodeKind::Button,
        badge_col,
        &[(Prop::Width, 408), (Prop::Height, 28)],
    );
    BADGE_BTN.art("hex_btn_badge.png");
    BADGE_BAR.create(
        NodeKind::Bar,
        badge_col,
        &[(Prop::Width, 408), (Prop::Height, 5)],
    );
    BADGE_COL.show(false);

    // 2. Floating LoL-style Hextech Header Banner
    DRAFT_HEADER_BG.create(
        NodeKind::Image,
        root,
        &[(Prop::Hold, MIDDLE), (Prop::X, 0), (Prop::Y, -220)],
    );
    DRAFT_HEADER_BG.art("hex_header.png");
    DRAFT_HEADER_BG.show(false);

    DRAFT_TITLE.create(
        NodeKind::Text,
        root,
        &[
            (Prop::Hold, MIDDLE),
            (Prop::X, 0),
            (Prop::Y, -220),
            (Prop::Backdrop, 0),
        ],
    );
    DRAFT_TITLE.show(false);

    // 3. Three tall centered LoL-style Hextech portrait cards
    // Each element is created in painter's order (frame -> emblem -> text -> button)
    // and individually centered on `card_cx` via `Hold::Middle`.
    for (idx, card) in CARDS.iter().enumerate() {
        let cx = (idx as i64 - 1) * CARD_STEP;

        card.frame.create(
            NodeKind::Image,
            root,
            &[(Prop::Hold, MIDDLE), (Prop::X, cx), (Prop::Y, CARD_CY)],
        );
        card.frame.art("hex_card_silver.png");

        card.emblem.create(
            NodeKind::Image,
            root,
            &[(Prop::Hold, MIDDLE), (Prop::X, cx), (Prop::Y, CARD_TOP + 84)],
        );
        card.emblem.art("hex_ico_econ.png");

        card.header.create(
            NodeKind::Text,
            root,
            &[
                (Prop::Hold, MIDDLE),
                (Prop::X, cx),
                (Prop::Y, CARD_TOP + 152),
                (Prop::Backdrop, 0),
            ],
        );
        card.tag.create(
            NodeKind::Text,
            root,
            &[
                (Prop::Hold, MIDDLE),
                (Prop::X, cx),
                (Prop::Y, CARD_TOP + 196),
                (Prop::Backdrop, 0),
            ],
        );
        card.desc1.create(
            NodeKind::Text,
            root,
            &[
                (Prop::Hold, MIDDLE),
                (Prop::X, cx),
                (Prop::Y, CARD_TOP + 233),
                (Prop::Backdrop, 0),
            ],
        );
        card.desc2.create(
            NodeKind::Text,
            root,
            &[
                (Prop::Hold, MIDDLE),
                (Prop::X, cx),
                (Prop::Y, CARD_TOP + 258),
                (Prop::Backdrop, 0),
            ],
        );
        card.pick_btn.create(
            NodeKind::Button,
            root,
            &[
                (Prop::Hold, MIDDLE),
                (Prop::X, cx),
                (Prop::Y, CARD_TOP + 310),
                (Prop::Width, 204),
                (Prop::Height, 32),
            ],
        );
        card.pick_btn.art("hex_btn_silver.png");
        card.show_all(false);
    }

    // 4. Floating bottom action bar (Reroll + Hide/Minimize)
    REROLL_BTN.create(
        NodeKind::Button,
        root,
        &[
            (Prop::Hold, MIDDLE),
            (Prop::X, -110),
            (Prop::Y, 204),
            (Prop::Width, 204),
            (Prop::Height, 32),
        ],
    );
    REROLL_BTN.art("hex_btn_reroll.png");
    REROLL_BTN.button(false, false);

    MINIMIZE_BTN.create(
        NodeKind::Button,
        root,
        &[
            (Prop::Hold, MIDDLE),
            (Prop::X, 106),
            (Prop::Y, 204),
            (Prop::Width, 172),
            (Prop::Height, 32),
        ],
    );
    MINIMIZE_BTN.art("hex_btn_ghost.png");
    MINIMIZE_BTN.label("隐藏界面 [F6]");
    MINIMIZE_BTN.button(false, false);

    // 5. Top-right compact Hextech HUD (218 x 128 beside sidebar) with 3 icon medallions
    HUD_BG.create(
        NodeKind::Image,
        root,
        &[
            (Prop::Hold, TOP_RIGHT),
            (Prop::X, SIDEBAR_OFFSET),
            (Prop::Y, HUD_TOP),
        ],
    );
    HUD_BG.art("hex_hud_panel.png");

    HUD_PLAN.create(
        NodeKind::Text,
        root,
        &[
            (Prop::Hold, TOP_RIGHT),
            (Prop::X, SIDEBAR_OFFSET + 12),
            (Prop::Y, HUD_TOP + 10),
            (Prop::Width, 194),
            (Prop::Backdrop, 0),
        ],
    );

    // 3 horizontal 54x54 Hextech medallions (index 0 leftmost -> index 2 rightmost)
    // In TOP_RIGHT coordinates, X is distance inward from the right screen edge.
    const SLOT_W: i64 = 54;
    const SLOT_GAP: i64 = 14;
    const SLOT_RIGHT_INSET: i64 = SIDEBAR_OFFSET + 14;
    const SLOT_Y: i64 = HUD_TOP + 34;
    for i in 0..MAX_ROUNDS {
        let rev = (MAX_ROUNDS - 1 - i) as i64;
        let sx = SLOT_RIGHT_INSET + rev * (SLOT_W + SLOT_GAP);
        let frame_node = HUD_SLOT_FRAMES[i].create(
            NodeKind::Image,
            root,
            &[
                (Prop::Hold, TOP_RIGHT),
                (Prop::X, sx),
                (Prop::Y, SLOT_Y),
                (Prop::Width, SLOT_W),
                (Prop::Height, SLOT_W),
            ],
        );
        let _ = frame_node.set_hoverable(true);
        HUD_SLOT_FRAMES[i].art("hex_slot_empty.png");

        // 36x36 mini archetype emblem centered inside the 54x54 medallion (+9 px)
        HUD_SLOT_ICONS[i].create(
            NodeKind::Image,
            root,
            &[
                (Prop::Hold, TOP_RIGHT),
                (Prop::X, sx + 9),
                (Prop::Y, SLOT_Y + 9),
                (Prop::Width, 36),
                (Prop::Height, 36),
            ],
        );
        HUD_SLOT_ICONS[i].show(false);
    }

    INTEL_BTN.create(
        NodeKind::Button,
        root,
        &[
            (Prop::Hold, TOP_RIGHT),
            (Prop::X, SIDEBAR_OFFSET + 14),
            (Prop::Y, HUD_TOP + 96),
            (Prop::Width, 190),
            (Prop::Height, 22),
        ],
    );
    INTEL_BTN.art("hex_btn_hud.png");
    INTEL_BTN.label("查看全员海克斯");

    // 5a. All-Players Hextech Intel icon rows (up to 8 players, each 218 x 36 with 3 hoverable 30x30 medallions)
    const INTEL_TOP: i64 = HUD_TOP + 134;
    const INTEL_ROW_STEP: i64 = 38;
    const INTEL_SLOT_W: i64 = 30;
    const INTEL_SLOT_GAP: i64 = 10;
    const INTEL_RIGHT_INSET: i64 = SIDEBAR_OFFSET + 14;
    for (r, row) in INTEL_ROWS.iter().enumerate() {
        let ry = INTEL_TOP + (r as i64) * INTEL_ROW_STEP;
        row.bg.create(
            NodeKind::Image,
            root,
            &[
                (Prop::Hold, TOP_RIGHT),
                (Prop::X, SIDEBAR_OFFSET),
                (Prop::Y, ry),
                (Prop::Width, 218),
                (Prop::Height, 36),
            ],
        );
        row.bg.art("hex_intel_row.png");
        row.bg.show(false);

        row.label.create(
            NodeKind::Text,
            root,
            &[
                (Prop::Hold, TOP_RIGHT),
                (Prop::X, INTEL_RIGHT_INSET + 3 * INTEL_SLOT_W + 2 * INTEL_SLOT_GAP + 8),
                (Prop::Y, ry + 10),
                (Prop::Width, 76),
                (Prop::Backdrop, 0),
            ],
        );
        row.label.show(false);

        for s in 0..MAX_ROUNDS {
            let rev = (MAX_ROUNDS - 1 - s) as i64;
            let sx = INTEL_RIGHT_INSET + rev * (INTEL_SLOT_W + INTEL_SLOT_GAP);
            let fnode = row.frames[s].create(
                NodeKind::Image,
                root,
                &[
                    (Prop::Hold, TOP_RIGHT),
                    (Prop::X, sx),
                    (Prop::Y, ry + 3),
                    (Prop::Width, INTEL_SLOT_W),
                    (Prop::Height, INTEL_SLOT_W),
                ],
            );
            let _ = fnode.set_hoverable(true);
            row.frames[s].art("hex_intel_slot_empty.png");
            row.frames[s].show(false);

            row.icons[s].create(
                NodeKind::Image,
                root,
                &[
                    (Prop::Hold, TOP_RIGHT),
                    (Prop::X, sx + 4),
                    (Prop::Y, ry + 7),
                    (Prop::Width, 22),
                    (Prop::Height, 22),
                ],
            );
            row.icons[s].show(false);
        }
    }

    INTEL_EMPTY_BG.create(
        NodeKind::Image,
        root,
        &[
            (Prop::Hold, TOP_RIGHT),
            (Prop::X, SIDEBAR_OFFSET),
            (Prop::Y, INTEL_TOP),
            (Prop::Width, 218),
            (Prop::Height, 36),
        ],
    );
    INTEL_EMPTY_BG.art("hex_intel_row.png");
    INTEL_EMPTY_BG.show(false);

    INTEL_EMPTY_TXT.create(
        NodeKind::Text,
        root,
        &[
            (Prop::Hold, TOP_RIGHT),
            (Prop::X, SIDEBAR_OFFSET + 12),
            (Prop::Y, INTEL_TOP + 10),
            (Prop::Width, 194),
            (Prop::Backdrop, 0),
        ],
    );
    INTEL_EMPTY_TXT.label("暂无阵营激活海克斯");
    INTEL_EMPTY_TXT.show(false);

    // 5b. Floating Hextech hover tooltip card (296 x 112, placed cleanly to the left of HUD)
    const TIP_X: i64 = SIDEBAR_OFFSET + 226;
    const TIP_Y: i64 = HUD_TOP + 8;
    TOOLTIP_BG.create(
        NodeKind::Image,
        root,
        &[
            (Prop::Hold, TOP_RIGHT),
            (Prop::X, TIP_X),
            (Prop::Y, TIP_Y),
            (Prop::Width, 296),
            (Prop::Height, 112),
        ],
    );
    TOOLTIP_BG.art("hex_tooltip_empty.png");
    TOOLTIP_BG.show(false);

    TOOLTIP_TITLE.create(
        NodeKind::Text,
        root,
        &[
            (Prop::Hold, TOP_RIGHT),
            (Prop::X, TIP_X + 14),
            (Prop::Y, TIP_Y + 11),
            (Prop::Width, 268),
            (Prop::Backdrop, 0),
        ],
    );
    TOOLTIP_TITLE.show(false);

    TOOLTIP_TAG.create(
        NodeKind::Text,
        root,
        &[
            (Prop::Hold, TOP_RIGHT),
            (Prop::X, TIP_X + 14),
            (Prop::Y, TIP_Y + 31),
            (Prop::Width, 268),
            (Prop::Backdrop, 0),
        ],
    );
    TOOLTIP_TAG.show(false);

    TOOLTIP_DESC1.create(
        NodeKind::Text,
        root,
        &[
            (Prop::Hold, TOP_RIGHT),
            (Prop::X, TIP_X + 14),
            (Prop::Y, TIP_Y + 60),
            (Prop::Width, 268),
            (Prop::Backdrop, 0),
        ],
    );
    TOOLTIP_DESC1.show(false);

    TOOLTIP_DESC2.create(
        NodeKind::Text,
        root,
        &[
            (Prop::Hold, TOP_RIGHT),
            (Prop::X, TIP_X + 14),
            (Prop::Y, TIP_Y + 80),
            (Prop::Width, 268),
            (Prop::Backdrop, 0),
        ],
    );
    TOOLTIP_DESC2.show(false);

    // 6. Register non-conflicting hotkeys (Alt+1/2/3 keeps native 1/2/3 control groups intact)
    register_hotkey("HexToggle", "F6", &HK_TOGGLE);
    register_hotkey("HexPick1", "Alt+1", &HK_PICK1);
    register_hotkey("HexPick2", "Alt+2", &HK_PICK2);
    register_hotkey("HexPick3", "Alt+3", &HK_PICK3);
    register_hotkey("HexReroll", "Alt+R", &HK_REROLL);

    // 7. Restore expanded draft immediately if loading a save mid-draft.
    let me = Client::viewer();
    if !me.is_none() {
        let pending = VAR_OFFER_ROUND.get_house(me).unwrap_or(0) as i32;
        if pending > 0 {
            LAST_SEEN_ROUND.store(pending, Relaxed);
            EXPANDED.store(true, Relaxed);
        }
    }
}

fn register_hotkey(name: &str, chord: &str, slot: &AtomicI32) {
    let _ = Local::register_hotkey(name, chord);
    if let Ok(id) = Hotkey::id(name) {
        slot.store(id, Relaxed);
    }
}

// ------------------------------------------------------------------ Render

fn render(_dt: f32, _alpha: f32) {
    let now = client::frame();
    let me = Client::viewer();
    let is_spec = Client::is_spectator() || me.is_none();

    render_hud(now, me, is_spec);

    if is_spec {
        hide_draft_ui();
        return;
    }

    let offer_round = VAR_OFFER_ROUND.get_house(me).unwrap_or(0) as i32;
    if offer_round <= 0 {
        LAST_SEEN_ROUND.store(0, Relaxed);
        PENDING_LOCK_ROUND.store(0, Relaxed);
        EXPANDED.store(false, Relaxed);
        hide_draft_ui();
        return;
    }

    // Automatically expand once when a brand-new round opens (even if notify was missed).
    if LAST_SEEN_ROUND.load(Relaxed) != offer_round {
        LAST_SEEN_ROUND.store(offer_round, Relaxed);
        PENDING_LOCK_ROUND.store(0, Relaxed);
        EXPANDED.store(true, Relaxed);
    }

    let packed_cards = VAR_OFFER_CARDS.get_house(me).unwrap_or(0);
    let packed_u32 = packed_cards as u32;
    if LAST_OFFER_PACKED.swap(packed_u32, Relaxed) != packed_u32 {
        // Freshly rolled/rerolled cards arrived — unlock buttons immediately.
        PENDING_LOCK_ROUND.store(0, Relaxed);
    }
    let (cards, tier_opt) = unpack_offer(packed_cards);
    let tier = tier_opt.unwrap_or(Tier::Silver);
    let deadline = VAR_OFFER_DEADLINE.get_house(me).unwrap_or(0) as i32;
    let rerolls = VAR_REROLLS.get_house(me).unwrap_or(0);
    let frames_left = (deadline - now).max(0);
    let secs_left = (frames_left + 14) / 15;
    let fill_pct = ((frames_left * 100) / PICK_WINDOW_FRAMES.max(1)).clamp(0, 100);
    let locked = PENDING_LOCK_ROUND.load(Relaxed) == offer_round;
    let expanded = EXPANDED.load(Relaxed);

    // Top badge always visible while an offer is open.
    BADGE_COL.show(true);
    let mut badge_text = Line::<160>::new();
    badge_text
        .text("◆ 第 ")
        .num(i64::from(offer_round))
        .text(" 轮【")
        .text(tier_name(tier))
        .text("】海克斯就绪 (")
        .num(i64::from(secs_left))
        .text(") — ");
    if expanded {
        badge_text.text("收起 [F6]");
    } else {
        badge_text.text("展开选卡 [F6]");
    }
    BADGE_BTN.label(badge_text.as_str());
    BADGE_BTN.button(true, true);
    BADGE_BAR.fill(fill_pct);

    // Center LoL-style draft overlay
    DRAFT_HEADER_BG.show(expanded);
    DRAFT_TITLE.show(expanded);
    if expanded {
        let mut title = Line::<160>::new();
        title
            .text("选择一件【")
            .text(tier_name(tier))
            .text("】海克斯强化  ·  第 ")
            .num(i64::from(offer_round))
            .text("/")
            .num(MAX_ROUNDS as i64)
            .text(" 轮");
        DRAFT_TITLE.label(title.as_str());

        let mut reroll_lbl = Line::<64>::new();
        reroll_lbl
            .text("刷新强化 (剩 ")
            .num(rerolls)
            .text(") [Alt+R]");
        REROLL_BTN.label(reroll_lbl.as_str());
        REROLL_BTN.button(true, !locked && rerolls > 0);
        MINIMIZE_BTN.button(true, true);
    } else {
        REROLL_BTN.button(false, false);
        MINIMIZE_BTN.button(false, false);
    }

    for (idx, card) in CARDS.iter().enumerate() {
        let aug_id = cards[idx];
        let show_card = expanded && aug_id != 0;
        if !show_card {
            card.show_all(false);
            continue;
        }
        if let Some(def) = by_id(aug_id) {
            card.frame.art(card_frame_art(def.tier));
            card.emblem.art(augment_icon(def.id));
            card.pick_btn.art(pick_btn_art(def.tier));

            let mut hdr = Line::<96>::new();
            hdr.text(def.name);
            card.header.label(hdr.as_str());

            let mut tag = Line::<64>::new();
            tag.text("◆ ")
                .text(tier_name(def.tier))
                .text(" · ")
                .text(def.tag)
                .text(" ◆");
            card.tag.label(tag.as_str());

            card.desc1.label(def.desc_line1);
            card.desc2.label(def.desc_line2);

            let mut btn = Line::<48>::new();
            btn.text("选择强化 [Alt+").num((idx + 1) as i64).text("]");
            card.pick_btn.label(btn.as_str());

            card.show_all(true);
            card.pick_btn.button(true, !locked);
        } else {
            card.show_all(false);
        }
    }
}

fn hide_draft_ui() {
    BADGE_COL.show(false);
    DRAFT_HEADER_BG.show(false);
    DRAFT_TITLE.show(false);
    REROLL_BTN.button(false, false);
    MINIMIZE_BTN.button(false, false);
    for card in &CARDS {
        card.show_all(false);
    }
}

fn render_hud(now: i32, me: House, is_spec: bool) {
    let plan = VAR_TIER_PLAN.get().unwrap_or(0);
    let round = VAR_ROUND.get().unwrap_or(0) as usize;

    let mut line = Line::<160>::new();
    line.text("海克斯 ");
    for r in 0..MAX_ROUNDS {
        if r > 0 {
            line.text("→");
        }
        if let Some(t) = unpack_plan_tier(plan, r) {
            line.text(tier_name(t));
        } else {
            line.text("?");
        }
    }
    if round < MAX_ROUNDS {
        let next_frame = ROUND_FRAMES[round];
        let secs = ((next_frame - now).max(0) + 14) / 15;
        line.text(" | 下轮 ").num(i64::from(secs)).text("s");
    } else {
        line.text(" | 已全发");
    }
    HUD_PLAN.label(line.as_str());

    let my_picked = if !is_spec {
        let picked = unpack_picked(VAR_PICKED.get_house(me).unwrap_or(0));
        for i in 0..MAX_ROUNDS {
            HUD_SLOT_FRAMES[i].show(true);
            let aug_id = picked[i];
            if let Some(def) = by_id(aug_id) {
                HUD_SLOT_FRAMES[i].art(slot_frame_art(Some(def.tier)));
                HUD_SLOT_ICONS[i].art(augment_mini_icon(def.id));
                HUD_SLOT_ICONS[i].show(true);
            } else {
                HUD_SLOT_FRAMES[i].art(slot_frame_art(None));
                HUD_SLOT_ICONS[i].show(false);
            }
        }
        picked
    } else {
        for i in 0..MAX_ROUNDS {
            HUD_SLOT_FRAMES[i].show(false);
            HUD_SLOT_ICONS[i].show(false);
        }
        [0; MAX_ROUNDS]
    };

    let intel_open = INTEL_OPEN.load(Relaxed);
    INTEL_BTN.label(if intel_open {
        "收起全员海克斯"
    } else {
        "查看全员海克斯"
    });
    if intel_open {
        refresh_intel_rows(me);
    } else {
        hide_intel_rows();
    }

    render_tooltip(now, me, is_spec, plan, my_picked);
}

fn hide_intel_rows() {
    INTEL_EMPTY_BG.show(false);
    INTEL_EMPTY_TXT.show(false);
    for row in &INTEL_ROWS {
        row.hide();
    }
    if HOVERED_TARGET.load(Relaxed) >= 100 {
        HOVERED_TARGET.store(-1, Relaxed);
    }
}

fn hide_tooltip() {
    TOOLTIP_BG.show(false);
    TOOLTIP_TITLE.show(false);
    TOOLTIP_TAG.show(false);
    TOOLTIP_DESC1.show(false);
    TOOLTIP_DESC2.show(false);
}

fn render_tooltip(now: i32, me: House, is_spec: bool, plan: i64, my_picked: [u8; MAX_ROUNDS]) {
    let target = HOVERED_TARGET.load(Relaxed);
    if target < 0 {
        hide_tooltip();
        return;
    }

    // Case A: Hovering one of our own 3 HUD medallions (target in 0..MAX_ROUNDS).
    if target < MAX_ROUNDS as i32 {
        if is_spec {
            hide_tooltip();
            return;
        }
        let i = target as usize;
        let aug_id = my_picked[i];
        if let Some(def) = by_id(aug_id) {
            TOOLTIP_BG.art(tooltip_bg_art(Some(def.tier)));
            TOOLTIP_TITLE.label(def.name);

            let mut tag = Line::<64>::new();
            tag.text("◆ ")
                .text(tier_name(def.tier))
                .text(" · ")
                .text(def.tag)
                .text(" ◆");
            TOOLTIP_TAG.label(tag.as_str());
            TOOLTIP_DESC1.label(def.desc_line1);
            TOOLTIP_DESC2.label(def.desc_line2);
        } else {
            let planned_tier = unpack_plan_tier(plan, i);
            TOOLTIP_BG.art(tooltip_bg_art(planned_tier));

            let mut title = Line::<64>::new();
            title.text("第 ").num((i + 1) as i64).text(" 轮 · ");
            if let Some(t) = planned_tier {
                title.text(tier_name(t)).text("海克斯");
            } else {
                title.text("海克斯强化");
            }
            TOOLTIP_TITLE.label(title.as_str());

            let offer_round = VAR_OFFER_ROUND.get_house(me).unwrap_or(0) as usize;
            if offer_round == i + 1 {
                TOOLTIP_TAG.label("◆ 当前可选 ◆");
                TOOLTIP_DESC1.label("按 F6 或点击顶部金色横幅");
                TOOLTIP_DESC2.label("立即打开海克斯三选一界面");
            } else {
                TOOLTIP_TAG.label("◆ 尚未解锁 ◆");
                let rem_secs = ((ROUND_FRAMES[i] - now).max(0) + 14) / 15;
                let mins = rem_secs / 60;
                let secs = rem_secs % 60;
                let mut d1 = Line::<64>::new();
                d1.text("预计 ").num(i64::from(mins)).text(" 分 ");
                if secs < 10 {
                    d1.text("0");
                }
                d1.num(i64::from(secs)).text(" 秒后开启三选一");
                TOOLTIP_DESC1.label(d1.as_str());
                TOOLTIP_DESC2.label("选择后鼠标悬停此图标即可查看详情");
            }
        }
    } else if target >= 100 {
        // Case B: Hovering an All-Players Intel icon medallion (100 + row * 3 + slot).
        let enc = (target - 100) as usize;
        let r = enc / MAX_ROUNDS;
        let s = enc % MAX_ROUNDS;
        if r >= MAX_HOUSES || !INTEL_ROWS[r].visible.load(Relaxed) {
            hide_tooltip();
            return;
        }
        let row = &INTEL_ROWS[r];
        let picked = unpack_picked(i64::from(row.picked_packed.load(Relaxed)));
        let aug_id = picked[s];
        let h_idx = i64::from(row.house_idx.load(Relaxed));
        let owner_prefix = if row.is_human.load(Relaxed) { "P" } else { "AI" };

        if let Some(def) = by_id(aug_id) {
            TOOLTIP_BG.art(tooltip_bg_art(Some(def.tier)));
            TOOLTIP_TITLE.label(def.name);

            let mut tag = Line::<64>::new();
            tag.text("◆ ")
                .text(owner_prefix)
                .num(h_idx)
                .text(" · ")
                .text(tier_name(def.tier))
                .text(" · ")
                .text(def.tag)
                .text(" ◆");
            TOOLTIP_TAG.label(tag.as_str());
            TOOLTIP_DESC1.label(def.desc_line1);
            TOOLTIP_DESC2.label(def.desc_line2);
        } else {
            let planned_tier = unpack_plan_tier(plan, s);
            TOOLTIP_BG.art(tooltip_bg_art(planned_tier));

            let mut title = Line::<64>::new();
            title
                .text(owner_prefix)
                .num(h_idx)
                .text(" · 第 ")
                .num((s + 1) as i64)
                .text(" 轮");
            TOOLTIP_TITLE.label(title.as_str());
            TOOLTIP_TAG.label("◆ 尚未激活 ◆");
            TOOLTIP_DESC1.label("该阵营尚未选择本轮海克斯强化");
            TOOLTIP_DESC2.label("激活后悬停此处即可查看强化详情");
        }
    } else {
        hide_tooltip();
        return;
    }

    TOOLTIP_BG.show(true);
    TOOLTIP_TITLE.show(true);
    TOOLTIP_TAG.show(true);
    TOOLTIP_DESC1.show(true);
    TOOLTIP_DESC2.show(true);
}

fn refresh_intel_rows(me: House) {
    let mut houses = [0i64; MAX_HOUSES];
    let mut q = Find::houses();
    let Ok((count, _)) = client::find_page(&mut q, &mut houses, 0) else {
        return;
    };

    let mut row_idx = 0usize;
    for &raw in &houses[..count] {
        if row_idx >= MAX_HOUSES {
            break;
        }
        let h = House(raw);
        let packed = VAR_PICKED.get_house(h).unwrap_or(0);
        let offer_r = VAR_OFFER_ROUND.get_house(h).unwrap_or(0);
        let is_human = client::get(h, Prop::IsHuman) == Ok(1);
        if packed == 0 && offer_r == 0 && !is_human {
            continue;
        }

        let idx = (client::get(h, Prop::Index).unwrap_or(0) + 1).max(1) as u32;
        let picked = unpack_picked(packed);
        let row = &INTEL_ROWS[row_idx];
        row.house_idx.store(idx, Relaxed);
        row.is_human.store(is_human, Relaxed);
        row.picked_packed.store(packed as u32, Relaxed);
        row.visible.store(true, Relaxed);

        let mut lbl = Line::<32>::new();
        lbl.text(if is_human { "P" } else { "AI" }).num(i64::from(idx));
        if h == me {
            lbl.text(" (我)");
        }
        row.label.label(lbl.as_str());
        row.bg.show(true);
        row.label.show(true);

        for s in 0..MAX_ROUNDS {
            row.frames[s].show(true);
            if let Some(def) = by_id(picked[s]) {
                row.frames[s].art(intel_slot_frame_art(Some(def.tier)));
                row.icons[s].art(augment_micro_icon(def.id));
                row.icons[s].show(true);
            } else {
                row.frames[s].art(intel_slot_frame_art(None));
                row.icons[s].show(false);
            }
        }
        row_idx += 1;
    }

    for r in row_idx..MAX_HOUSES {
        INTEL_ROWS[r].hide();
    }

    let empty = row_idx == 0;
    INTEL_EMPTY_BG.show(empty);
    INTEL_EMPTY_TXT.show(empty);
}

// ------------------------------------------------------------------ Events

fn on_hover(e: &ClientEventRecord) {
    let node = e.node();
    let entered = e.value != 0;
    for (idx, frame) in HUD_SLOT_FRAMES.iter().enumerate() {
        if frame.is(node) {
            let code = idx as i32;
            if entered {
                HOVERED_TARGET.store(code, Relaxed);
            } else if HOVERED_TARGET.load(Relaxed) == code {
                HOVERED_TARGET.store(-1, Relaxed);
            }
            return;
        }
    }
    for (r, row) in INTEL_ROWS.iter().enumerate() {
        for (s, frame) in row.frames.iter().enumerate() {
            if frame.is(node) {
                let code = 100 + (r * MAX_ROUNDS + s) as i32;
                if entered {
                    HOVERED_TARGET.store(code, Relaxed);
                } else if HOVERED_TARGET.load(Relaxed) == code {
                    HOVERED_TARGET.store(-1, Relaxed);
                }
                return;
            }
        }
    }
}

fn on_click(e: &ClientEventRecord) {
    let node = e.node();
    if BADGE_BTN.is(node) || MINIMIZE_BTN.is(node) {
        let cur = EXPANDED.load(Relaxed);
        EXPANDED.store(!cur, Relaxed);
        return;
    }
    if INTEL_BTN.is(node) {
        let cur = INTEL_OPEN.load(Relaxed);
        INTEL_OPEN.store(!cur, Relaxed);
        return;
    }
    if REROLL_BTN.is(node) {
        send_reroll();
        return;
    }
    for (idx, card) in CARDS.iter().enumerate() {
        if card.pick_btn.is(node) {
            send_pick(idx as u8);
            return;
        }
    }
}

fn on_hotkey(e: &ClientEventRecord) {
    let id = e.id;
    if id == HK_TOGGLE.load(Relaxed) {
        let me = Client::viewer();
        if !me.is_none() && VAR_OFFER_ROUND.get_house(me).unwrap_or(0) > 0 {
            let cur = EXPANDED.load(Relaxed);
            EXPANDED.store(!cur, Relaxed);
        }
        return;
    }
    if !EXPANDED.load(Relaxed) {
        return;
    }
    if id == HK_PICK1.load(Relaxed) {
        send_pick(0);
    } else if id == HK_PICK2.load(Relaxed) {
        send_pick(1);
    } else if id == HK_PICK3.load(Relaxed) {
        send_pick(2);
    } else if id == HK_REROLL.load(Relaxed) {
        send_reroll();
    }
}

fn on_notify(e: &ClientEventRecord) {
    let data = e.data();
    if NOTIFY_OFFER.is(e) && data.len() >= 2 {
        LAST_SEEN_ROUND.store(i32::from(data[0]), Relaxed);
        PENDING_LOCK_ROUND.store(0, Relaxed);
        EXPANDED.store(true, Relaxed);
        let _ = Local::play_speech("EVA_NewConstructionOptions");
        let tier = Tier::from_u8(data[1]).unwrap_or(Tier::Silver);
        let mut msg_line = Line::<128>::new();
        msg_line
            .text("海克斯强化：第 ")
            .num(i64::from(data[0]))
            .text(" 轮【")
            .text(tier_name(tier))
            .text("】已到达！");
        let _ = Local::show_message(msg_line.as_str(), 0);
    } else if NOTIFY_PICKED.is(e) && data.len() >= 3 {
        EXPANDED.store(false, Relaxed);
        PENDING_LOCK_ROUND.store(0, Relaxed);
        let _ = Local::play_speech("EVA_UnitReady");
        if let Some(def) = by_id(data[1]) {
            let mut msg_line = Line::<128>::new();
            msg_line.text("已激活海克斯【").text(def.name).text("】");
            if data[2] != 0 {
                msg_line.text("（超时自动选择）");
            }
            let _ = Local::show_message(msg_line.as_str(), 0);
        }
    } else if NOTIFY_REROLLED.is(e) {
        PENDING_LOCK_ROUND.store(0, Relaxed);
        let _ = Local::play_speech("EVA_NewConstructionOptions");
    } else if NOTIFY_SPAWN.is(e) && data.len() >= 6 {
        let aug_id = data[0];
        let count = i64::from(data[1]);
        let cx = u16::from_le_bytes([data[2], data[3]]);
        let cy = u16::from_le_bytes([data[4], data[5]]);
        let _ = Local::play_speech("EVA_ReinforcementsHaveArrived");
        let mut msg_line = Line::<160>::new();
        match aug_id {
            id::P05_CHRONO_VANGUARD => {
                msg_line
                    .text("超时空奇袭：")
                    .num(count)
                    .text(" 辆满星重装单位已传送就位 @ (")
                    .num(i64::from(cx))
                    .text(", ")
                    .num(i64::from(cy))
                    .text(")！");
            }
            id::G08_ELITE_PARADROP => {
                msg_line
                    .text("精英伞兵营：")
                    .num(count)
                    .text(" 名三星精锐步兵已空降基地！");
            }
            id::S05_RECON_COMMAND => {
                msg_line
                    .text("前线侦察令：")
                    .num(count)
                    .text(" 辆快速侦察载具已抵达基地！");
            }
            id::P09_PSYCHIC_OVERCLOCK => {
                msg_line
                    .text("心灵超频：复制人/尤里X/心控塔双倍心控，脑车控 6 人才过载！(获赠老兵复制人)");
            }
            id::P10_IRON_TIDE => {
                msg_line
                    .text("钢铁洪流：苏军重装全面进化，1 辆老兵天启坦克已抵达 @ (")
                    .num(i64::from(cx))
                    .text(", ")
                    .num(i64::from(cy))
                    .text(")！");
            }
            id::P11_PRISM_MATRIX => {
                msg_line
                    .text("光棱矩阵：盟军光棱折射强化激活，1 辆老兵光棱坦克已抵达 @ (")
                    .num(i64::from(cx))
                    .text(", ")
                    .num(i64::from(cy))
                    .text(")！");
            }
            _ => return,
        }
        let _ = Local::show_message(msg_line.as_str(), 0);
    }
}

fn send_pick(slot: u8) {
    let me = Client::viewer();
    if me.is_none() || Client::is_spectator() {
        return;
    }
    let round = VAR_OFFER_ROUND.get_house(me).unwrap_or(0) as i32;
    if round <= 0 || PENDING_LOCK_ROUND.load(Relaxed) == round {
        return;
    }
    let packet = [msg::OP_PICK, round as u8, slot];
    if Client::send_message(&packet).is_ok() {
        PENDING_LOCK_ROUND.store(round, Relaxed);
    }
}

fn send_reroll() {
    let me = Client::viewer();
    if me.is_none() || Client::is_spectator() {
        return;
    }
    let round = VAR_OFFER_ROUND.get_house(me).unwrap_or(0) as i32;
    let rerolls = VAR_REROLLS.get_house(me).unwrap_or(0);
    if round <= 0 || rerolls <= 0 || PENDING_LOCK_ROUND.load(Relaxed) == round {
        return;
    }
    let packet = [msg::OP_REROLL, round as u8];
    if Client::send_message(&packet).is_ok() {
        PENDING_LOCK_ROUND.store(round, Relaxed);
    }
}

vera20k_sdk::on_start!(start);
vera20k_sdk::on_render!(render);
vera20k_sdk::on_client_event!(
    ClientEvent::Hover => on_hover,
    ClientEvent::Click => on_click,
    ClientEvent::Hotkey => on_hotkey,
    ClientEvent::Notify => on_notify,
);
