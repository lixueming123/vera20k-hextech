//! Hextech Protocol — `ui.wasm` (LoL ARAM Mayhem / Arena-aligned Hextech Augment UI).
//!
//! Renders:
//! - Compact top-center glowing badge + bar ONLY while a draft is minimized
//! - Floating LoL-style Hextech header banner + integrated countdown bar
//! - 3 whole-card clickable 4-state portrait cards (Silver / Gold / Prismatic)
//!   with circular glowing emblems, filigree dividers and soft translucent lower glass
//! - Per-card independent Hextech Dice reroll buttons directly beneath each card
//!   (`Shift+1/2/3`, 1 free reroll per card per round, +2 with `S10_DICE_MANIAC`)
//! - Top-right 6-slot pointy-top hexagonal HUD + paginated All-Players Intel (up to 36 players, 8/page)
//! - Bottom-center click-to-inspect Opponent Hextech Popup (click any enemy/ally unit to view
//!   its 6 hex medallions and hover any icon for full details)
#![no_std]

use core::sync::atomic::{AtomicBool, AtomicI32, AtomicI64, AtomicU32, AtomicU64, Ordering::Relaxed};

use hextech_data::{
    AUGMENTS, BASE_ROUNDS, Faction, Line, MAX_HOUSES, MAX_INTEL_ROWS, MAX_ROUNDS,
    PICK_WINDOW_FRAMES, ROUND_FRAMES, Tier, augment_icon, augment_micro_icon, augment_mini_icon,
    by_id, format_desc_line1, format_desc_line2, id, mask_from_picked, msg, notify, quest_status,
    tier_name, unpack_offer, unpack_picked, unpack_plan_tier, unpack_rerolls, var,
};
use vera20k_sdk::client::{self, prelude::*};
use vera20k_sdk::{Find, Op, Relation};

// ------------------------------------------------------------------ Layout

const TOP: i64 = 1;
const TOP_RIGHT: i64 = 2;
const MIDDLE: i64 = 4;
const BOTTOM: i64 = 7;
const BOTTOM_RIGHT: i64 = 8;

/// Horizontal centers of the 6 `50 x 50` hex medallions inside the bottom-center
/// Target Hextech Inspector (`352 x 118`, exact `11px` outer symmetry with `6px` gaps).
const TGT_SLOT_XS: [i64; MAX_ROUNDS] = [-140, -84, -28, 28, 84, 140];

/// Leaves room for the right-hand YR sidebar (`TopRight` X is inset inward from right edge).
const SIDEBAR_OFFSET: i64 = 180;
const HUD_TOP: i64 = 20;

/// Native RA2/YR superweapon timer geometry (`super_timers.rs`: 168px sidebar + 3px margin,
/// `font_height(17) + 2 = 19px` per row, stacked upward from the bottom-right corner).
const DEFAULT_TIMER_RIGHT_X: i64 = 171;
const DEFAULT_TIMER_BOTTOM_Y: i64 = 36;
const TIMER_ROW_STEP: i64 = 19;
const MAX_TIMER_ROWS: usize = 6;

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
    pos_x: AtomicI32,
    pos_y: AtomicI32,
}

impl Item {
    const NEW: Self = Self {
        node: NodeSlot::new(),
        label: AtomicU32::new(0),
        art: AtomicU32::new(0),
        state: AtomicI32::new(-1),
        fill: AtomicI32::new(-1),
        pos_x: AtomicI32::new(i32::MIN),
        pos_y: AtomicI32::new(i32::MIN),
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
        self.pos_x.store(i32::MIN, Relaxed);
        self.pos_y.store(i32::MIN, Relaxed);
        node
    }

    fn pos(&self, x: i64, y: i64) {
        let xi = x as i32;
        let yi = y as i32;
        let node = self.node();
        if node.is_none() {
            return;
        }
        if self.pos_x.load(Relaxed) != xi && client::set(node, Prop::X, x).is_ok() {
            self.pos_x.store(xi, Relaxed);
        }
        if self.pos_y.load(Relaxed) != yi && client::set(node, Prop::Y, y).is_ok() {
            self.pos_y.store(yi, Relaxed);
        }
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

/// One LoL-style whole-card clickable augment slot + its dedicated dice reroll button.
struct OfferCard {
    /// Whole `256 x 356` clickable/hoverable 4-state LoL card button (empty label so overlay text centers cleanly).
    card_btn: Item,
    emblem: Item,
    header: Item,
    tag: Item,
    desc1: Item,
    desc2: Item,
    hint: Item,
    /// Per-card independent dice reroll button (`216 x 32`) underneath this card.
    reroll_btn: Item,
    reroll_lbl: Item,
}

impl OfferCard {
    const NEW: Self = Self {
        card_btn: Item::NEW,
        emblem: Item::NEW,
        header: Item::NEW,
        tag: Item::NEW,
        desc1: Item::NEW,
        desc2: Item::NEW,
        hint: Item::NEW,
        reroll_btn: Item::NEW,
        reroll_lbl: Item::NEW,
    };

    fn show_overlay(&self, visible: bool) {
        self.emblem.show(visible);
        self.header.show(visible);
        self.tag.show(visible);
        self.desc1.show(visible);
        self.desc2.show(visible);
        self.hint.show(visible);
        self.reroll_lbl.show(visible);
    }

    fn hide_all(&self) {
        self.card_btn.button(false, false);
        self.reroll_btn.button(false, false);
        self.show_overlay(false);
    }
}

// Top-center minimized notification badge + bar (ONLY shown when a draft is minimized)
static BADGE_BTN: Item = Item::NEW;
static BADGE_LBL: Item = Item::NEW;
static BADGE_BAR: Item = Item::NEW;

// Center LoL-style floating Hextech draft overlay
static DRAFT_HEADER_BG: Item = Item::NEW;
static DRAFT_TITLE: Item = Item::NEW;
static DRAFT_BAR: Item = Item::NEW;
static CARDS: [OfferCard; 5] = [const { OfferCard::NEW }; 5];
static CARD_LAYOUT: AtomicI32 = AtomicI32::new(-1);
static LAST_GOLDEN_STATE: AtomicI64 = AtomicI64::new(0);
static VAR_GOLDEN_CARDS: ClientVar = ClientVar::new(var::GOLDEN_CARDS);
static VAR_GOLDEN_STATE: ClientVar = ClientVar::new(var::GOLDEN_STATE);
static VAR_FLAGSHIP_HUD: ClientVar = ClientVar::new(var::FLAGSHIP_HUD);
static VAR_FLAGSHIP_OBJ: ClientVar = ClientVar::new(var::FLAGSHIP_OBJ);
static VAR_MOBILIZATION: ClientVar = ClientVar::new(var::MOBILIZATION);
static FLAGSHIP_RING: NodeSlot = NodeSlot::new();
static FLAGSHIP_RING_ANCHOR: AtomicI64 = AtomicI64::new(NO_HANDLE);
static HK_PICK4: AtomicI32 = AtomicI32::new(-1);
static HK_PICK5: AtomicI32 = AtomicI32::new(-1);
static MINIMIZE_BTN: Item = Item::NEW;
static MINIMIZE_LBL: Item = Item::NEW;

// Top-right compact 6-slot hexagonal HUD (352 x 126 beside sidebar)
static HUD_BG: Item = Item::NEW;
static HUD_PLAN: Item = Item::NEW;
static HUD_SLOT_FRAMES: [Item; MAX_ROUNDS] = [const { Item::NEW }; MAX_ROUNDS];
static HUD_SLOT_ICONS: [Item; MAX_ROUNDS] = [const { Item::NEW }; MAX_ROUNDS];
static HUD_SLOT_QBARS: [Item; MAX_ROUNDS] = [const { Item::NEW }; MAX_ROUNDS];
static HUD_SLOT_QLBLS: [Item; MAX_ROUNDS] = [const { Item::NEW }; MAX_ROUNDS];
static INTEL_BTN: Item = Item::NEW;
static INTEL_LBL: Item = Item::NEW;

// Pooled world-space `"MISS"` floating text decorations for `P18_MICRO_DODGE`.
const MISS_POOL_CAP: usize = 12;
const MISS_DURATION_FRAMES: i32 = 18;
static MISS_NODES: [NodeSlot; MISS_POOL_CAP] = [const { NodeSlot::new() }; MISS_POOL_CAP];
static MISS_ANCHOR: [AtomicI64; MISS_POOL_CAP] = [const { AtomicI64::new(NO_HANDLE) }; MISS_POOL_CAP];
static MISS_START: [AtomicI32; MISS_POOL_CAP] = [const { AtomicI32::new(0) }; MISS_POOL_CAP];
static MISS_EXPIRE: [AtomicI32; MISS_POOL_CAP] = [const { AtomicI32::new(0) }; MISS_POOL_CAP];
static MISS_CURSOR: AtomicU32 = AtomicU32::new(0);

const ROW_REL_ENEMY: u32 = 0;
const ROW_REL_SELF: u32 = 1;
const ROW_REL_ALLY: u32 = 2;
const ROW_FLAG_DEFEATED: u32 = 0x10;

struct IntelRow {
    bg: Item,
    label: Item,
    frames: [Item; MAX_ROUNDS],
    icons: [Item; MAX_ROUNDS],
    /// 1-based display row matching the in-game Diplomacy / Kills dialog order.
    display_num: AtomicU32,
    is_human: AtomicBool,
    country_code: AtomicU32,
    rel_flags: AtomicU32,
    picked_packed: AtomicU64,
    quest_prog: AtomicI64,
    visible: AtomicBool,
}

impl IntelRow {
    const NEW: Self = Self {
        bg: Item::NEW,
        label: Item::NEW,
        frames: [const { Item::NEW }; MAX_ROUNDS],
        icons: [const { Item::NEW }; MAX_ROUNDS],
        display_num: AtomicU32::new(0),
        is_human: AtomicBool::new(false),
        country_code: AtomicU32::new(0),
        rel_flags: AtomicU32::new(0),
        picked_packed: AtomicU64::new(0),
        quest_prog: AtomicI64::new(0),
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

static INTEL_ROWS: [IntelRow; MAX_INTEL_ROWS] = [const { IntelRow::NEW }; MAX_INTEL_ROWS];
static INTEL_EMPTY_BG: Item = Item::NEW;
static INTEL_EMPTY_TXT: Item = Item::NEW;
static INTEL_PAGER_BG: Item = Item::NEW;
static INTEL_PREV_BTN: Item = Item::NEW;
static INTEL_PAGE_LBL: Item = Item::NEW;
static INTEL_NEXT_BTN: Item = Item::NEW;
static INTEL_PAGE: AtomicU32 = AtomicU32::new(0);
static INTEL_TOTAL_PAGES: AtomicU32 = AtomicU32::new(1);

/// Multi-page house scan buffer (covers 32 combatants + Neutral/Special/Observer).
const ALL_HOUSES_CAP: usize = 48;
static COUNTRY_CACHE_HANDLE: [AtomicI64; ALL_HOUSES_CAP] =
    [const { AtomicI64::new(NO_HANDLE) }; ALL_HOUSES_CAP];
/// Packed `(code & 0xFF) | (is_multiplay << 8) | (is_passive << 9) | (1 << 16)`.
static COUNTRY_CACHE_DATA: [AtomicU32; ALL_HOUSES_CAP] =
    [const { AtomicU32::new(0) }; ALL_HOUSES_CAP];

// Bottom-right native RA2/YR superweapon-style countdown stack (all Hextech timers:
// next round, pick window, G06 Iron Curtain recharge, P14 Secret Protocol,
// G08 Elite Paradrop, P04 Orbital Strike), aligned flush with native superweapon timers.
static TIMER_ROWS: [Item; MAX_TIMER_ROWS] = [const { Item::NEW }; MAX_TIMER_ROWS];
static ENGINE_SIDE_NODE: NodeSlot = NodeSlot::new();
static ENGINE_BAR_NODE: NodeSlot = NodeSlot::new();

/// Cached `ShowTimer=` flags per SuperWeapon `TypeRef` so counting native bottom-right
/// superweapon timer lines costs zero `rules_get` calls after first encounter.
const SW_TIMER_CACHE_CAP: usize = 16;
static SW_TIMER_CACHE_TY: [AtomicI64; SW_TIMER_CACHE_CAP] =
    [const { AtomicI64::new(NO_HANDLE) }; SW_TIMER_CACHE_CAP];
/// `0` = empty, `1` = ShowTimer=no, `2` = ShowTimer=yes.
static SW_TIMER_CACHE_FLAG: [AtomicU32; SW_TIMER_CACHE_CAP] =
    [const { AtomicU32::new(0) }; SW_TIMER_CACHE_CAP];

// Floating Hextech hover tooltip card (304 x 114, placed cleanly to the left of HUD)
static TOOLTIP_BG: Item = Item::NEW;
static TOOLTIP_TITLE: Item = Item::NEW;
static TOOLTIP_TAG: Item = Item::NEW;
static TOOLTIP_DESC1: Item = Item::NEW;
static TOOLTIP_DESC2: Item = Item::NEW;

// Bottom-center Selected-Target Hextech Inspector (246 x 118, pops up when clicking
// any enemy/ally unit on the battlefield, or any player's unit while spectating).
static TGT_BG: Item = Item::NEW;
static TGT_TITLE: Item = Item::NEW;
static TGT_HINT: Item = Item::NEW;
static TGT_SLOT_FRAMES: [Item; MAX_ROUNDS] = [const { Item::NEW }; MAX_ROUNDS];
static TGT_SLOT_ICONS: [Item; MAX_ROUNDS] = [const { Item::NEW }; MAX_ROUNDS];
static TGT_SLOT_QBARS: [Item; MAX_ROUNDS] = [const { Item::NEW }; MAX_ROUNDS];
static TGT_SLOT_QLBLS: [Item; MAX_ROUNDS] = [const { Item::NEW }; MAX_ROUNDS];
static TGT_TIP_BG: Item = Item::NEW;
static TGT_TIP_TITLE: Item = Item::NEW;
static TGT_TIP_TAG: Item = Item::NEW;
static TGT_TIP_DESC1: Item = Item::NEW;
static TGT_TIP_DESC2: Item = Item::NEW;

static SEL_DIRTY: AtomicBool = AtomicBool::new(true);
static SEL_LAST_POLL: AtomicI32 = AtomicI32::new(-100);
static INSPECT_HOUSE: AtomicI64 = AtomicI64::new(NO_HANDLE);
static INSPECT_DISP_NUM: AtomicU32 = AtomicU32::new(0);
static INSPECT_IS_HUMAN: AtomicBool = AtomicBool::new(false);
static INSPECT_CCODE: AtomicU32 = AtomicU32::new(0);
static INSPECT_REL_FLAGS: AtomicU32 = AtomicU32::new(0);

// Single-player Debug Augment Picker (`Shift+F8`, auto-disabled in multiplayer; 3x8 = 24 slots)
const DBG_GRID_SLOTS: usize = 24;
static DBG_BG: Item = Item::NEW;
static DBG_TITLE: Item = Item::NEW;
static DBG_TAB_SILVER: Item = Item::NEW;
static DBG_TAB_GOLD: Item = Item::NEW;
static DBG_TAB_PRISM: Item = Item::NEW;
static DBG_TARGET_BTN: Item = Item::NEW;
static DBG_DRAFT_BTN: Item = Item::NEW;
static DBG_CLOSE_BTN: Item = Item::NEW;
static DBG_PREV_BTN: Item = Item::NEW;
static DBG_PAGE_LBL: Item = Item::NEW;
static DBG_NEXT_BTN: Item = Item::NEW;
static DBG_GRID: [Item; DBG_GRID_SLOTS] = [const { Item::NEW }; DBG_GRID_SLOTS];
static DBG_DESC1: Item = Item::NEW;
static DBG_DESC2: Item = Item::NEW;

// Local UI state
static EXPANDED: AtomicBool = AtomicBool::new(false);
static INTEL_OPEN: AtomicBool = AtomicBool::new(false);
static DEBUG_OPEN: AtomicBool = AtomicBool::new(false);
/// Selected tier tab inside Debug Picker (`1` Silver, `2` Gold, `3` Prismatic).
static DEBUG_TIER: AtomicU32 = AtomicU32::new(3);
/// Current page index inside Debug Picker (24 slots per page).
static DEBUG_PAGE: AtomicU32 = AtomicU32::new(0);
static DEBUG_TOTAL_PAGES: AtomicU32 = AtomicU32::new(1);
/// Target ordinal among active combatant houses (`0` = self, `1..` = AI/other).
static DEBUG_TARGET_ORD: AtomicU32 = AtomicU32::new(0);
/// Resolved engine `House::Index` (`0..31`) of the current Debug Picker target.
static DEBUG_TARGET_HOUSE_IDX: AtomicU32 = AtomicU32::new(0);
/// Currently displayed `aug_id` for each of the 14 Debug Picker buttons.
static DEBUG_SLOT_IDS: [AtomicU32; DBG_GRID_SLOTS] = [const { AtomicU32::new(0) }; DBG_GRID_SLOTS];
/// Hovered Debug Picker slot (`-1` = none, `0..14` = grid button index).
static DEBUG_HOVERED: AtomicI32 = AtomicI32::new(-1);
/// Hover target encoding: `-1` none, `0..MAX_ROUNDS` own HUD hex slot,
/// `100 + row * MAX_ROUNDS + slot` Intel hex slot,
/// `200 + slot` Selected-Target Inspector hex slot.
static HOVERED_TARGET: AtomicI32 = AtomicI32::new(-1);
static LAST_SEEN_ROUND: AtomicI32 = AtomicI32::new(0);
static LAST_OFFER_PACKED: AtomicU32 = AtomicU32::new(0);
static LAST_REROLLS_PACKED: AtomicU32 = AtomicU32::new(0);
static PENDING_LOCK_ROUND: AtomicI32 = AtomicI32::new(0);

// Hotkey IDs resolved after registration
static HK_TOGGLE: AtomicI32 = AtomicI32::new(-1);
static HK_PICK1: AtomicI32 = AtomicI32::new(-1);
static HK_PICK2: AtomicI32 = AtomicI32::new(-1);
static HK_PICK3: AtomicI32 = AtomicI32::new(-1);
static HK_REROLL1: AtomicI32 = AtomicI32::new(-1);
static HK_REROLL2: AtomicI32 = AtomicI32::new(-1);
static HK_REROLL3: AtomicI32 = AtomicI32::new(-1);
static HK_DEBUG: AtomicI32 = AtomicI32::new(-1);

// Simulation declared variables & notifications
static VAR_TIER_PLAN: ClientVar = ClientVar::new(var::TIER_PLAN);
static VAR_ROUND: ClientVar = ClientVar::new(var::ROUND);
static VAR_PICKED: ClientVar = ClientVar::new(var::PICKED);
static VAR_OFFER_ROUND: ClientVar = ClientVar::new(var::OFFER_ROUND);
static VAR_OFFER_CARDS: ClientVar = ClientVar::new(var::OFFER_CARDS);
static VAR_OFFER_DEADLINE: ClientVar = ClientVar::new(var::OFFER_DEADLINE);
static VAR_REROLLS: ClientVar = ClientVar::new(var::REROLLS);
static VAR_IRON_NEXT: ClientVar = ClientVar::new(var::IRON_NEXT);
static VAR_PARADROP_NEXT: ClientVar = ClientVar::new(var::PARADROP_NEXT);
static VAR_ORBITAL_NEXT: ClientVar = ClientVar::new(var::ORBITAL_NEXT);
static VAR_SECRET_UNTIL: ClientVar = ClientVar::new(var::SECRET_UNTIL);
static VAR_QUEST_PROG: ClientVar = ClientVar::new(var::QUEST_PROG);
static VAR_LAST_STAND: ClientVar = ClientVar::new(var::LAST_STAND_ON);
static VAR_NATIVE_SW_TIMERS: ClientVar = ClientVar::new(var::NATIVE_SW_TIMERS);
static VAR_ECON_SCALE: ClientVar = ClientVar::new(var::ECON_SCALE);
static VAR_SUPPLY_NEXT: ClientVar = ClientVar::new(var::SUPPLY_NEXT);

fn econ_scale() -> i32 {
    let v = VAR_ECON_SCALE.get().unwrap_or(100) as i32;
    if v >= 60 { v } else { 100 }
}

static NOTIFY_OFFER: NotifyName = NotifyName::new(notify::OFFER);
static NOTIFY_PICKED: NotifyName = NotifyName::new(notify::PICKED);
static NOTIFY_REROLLED: NotifyName = NotifyName::new(notify::REROLLED);
static NOTIFY_SPAWN: NotifyName = NotifyName::new(notify::SPAWN);
static NOTIFY_QUEST_DONE: NotifyName = NotifyName::new(notify::QUEST_DONE);
static NOTIFY_MISS: NotifyName = NotifyName::new(notify::MISS);

fn card_frame_art(tier: Tier) -> &'static str {
    match tier {
        Tier::Silver => "hex_card_silver.png",
        Tier::Gold => "hex_card_gold.png",
        Tier::Prismatic => "hex_card_prism.png",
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
    INTEL_PAGE.store(0, Relaxed);
    INTEL_TOTAL_PAGES.store(1, Relaxed);
    SEL_DIRTY.store(true, Relaxed);
    SEL_LAST_POLL.store(-100, Relaxed);
    INSPECT_HOUSE.store(NO_HANDLE, Relaxed);
    for i in 0..ALL_HOUSES_CAP {
        COUNTRY_CACHE_HANDLE[i].store(NO_HANDLE, Relaxed);
        COUNTRY_CACHE_DATA[i].store(0, Relaxed);
    }
    for i in 0..SW_TIMER_CACHE_CAP {
        SW_TIMER_CACHE_TY[i].store(NO_HANDLE, Relaxed);
        SW_TIMER_CACHE_FLAG[i].store(0, Relaxed);
    }
    ENGINE_SIDE_NODE.set(Ui::find("Side").unwrap_or(Node(NO_HANDLE)));
    ENGINE_BAR_NODE.set(Ui::find("Bar").unwrap_or(Node(NO_HANDLE)));

    let root = Node(NO_HANDLE);

    // 1. Top-center minimized notification badge + countdown bar
    // Shown ONLY when an offer is active and the user has minimized the draft overlay.
    BADGE_BTN.create(
        NodeKind::Button,
        root,
        &[
            (Prop::Hold, TOP),
            (Prop::X, 0),
            (Prop::Y, 14),
            (Prop::Width, 380),
            (Prop::Height, 28),
        ],
    );
    BADGE_BTN.art("hex_btn_badge.png");
    BADGE_BTN.label("");
    BADGE_BTN.button(false, false);

    BADGE_LBL.create(
        NodeKind::Text,
        root,
        &[
            (Prop::Hold, TOP),
            (Prop::X, 0),
            (Prop::Y, 21),
            (Prop::Backdrop, 0),
        ],
    );
    BADGE_LBL.show(false);

    BADGE_BAR.create(
        NodeKind::Bar,
        root,
        &[
            (Prop::Hold, TOP),
            (Prop::X, 0),
            (Prop::Y, 44),
            (Prop::Width, 380),
            (Prop::Height, 5),
        ],
    );
    BADGE_BAR.show(false);

    // 2. Floating LoL-style Hextech Header Banner + integrated countdown bar
    DRAFT_HEADER_BG.create(
        NodeKind::Image,
        root,
        &[(Prop::Hold, MIDDLE), (Prop::X, 0), (Prop::Y, -232)],
    );
    DRAFT_HEADER_BG.art("hex_header.png");
    DRAFT_HEADER_BG.show(false);

    DRAFT_TITLE.create(
        NodeKind::Text,
        root,
        &[
            (Prop::Hold, MIDDLE),
            (Prop::X, 0),
            (Prop::Y, -232),
            (Prop::Backdrop, 0),
        ],
    );
    DRAFT_TITLE.show(false);

    DRAFT_BAR.create(
        NodeKind::Bar,
        root,
        &[
            (Prop::Hold, MIDDLE),
            (Prop::X, 0),
            (Prop::Y, -198),
            (Prop::Width, 440),
            (Prop::Height, 6),
        ],
    );
    DRAFT_BAR.show(false);

    // 3. Three whole-card clickable LoL Hextech portrait cards + per-card dice reroll buttons.
    // Created in painter's order (whole-card Button -> non-clickable emblem & text overlays).
    // Non-clickable overlays pass hover & click straight through to `card_btn`!
    for (idx, card) in CARDS.iter().enumerate() {
        let cx = (idx as i64 - 1) * CARD_STEP;

        card.card_btn.create(
            NodeKind::Button,
            root,
            &[
                (Prop::Hold, MIDDLE),
                (Prop::X, cx),
                (Prop::Y, CARD_CY),
                (Prop::Width, 256),
                (Prop::Height, 356),
            ],
        );
        card.card_btn.art("hex_card_silver.png");
        card.card_btn.label("");

        card.emblem.create(
            NodeKind::Image,
            root,
            &[
                (Prop::Hold, MIDDLE),
                (Prop::X, cx),
                (Prop::Y, CARD_TOP + 92),
                (Prop::Width, 60),
                (Prop::Height, 60),
            ],
        );
        card.emblem.art("hex_ico_econ.png");

        card.header.create(
            NodeKind::Text,
            root,
            &[
                (Prop::Hold, MIDDLE),
                (Prop::X, cx),
                (Prop::Y, CARD_TOP + 156),
                (Prop::Backdrop, 0),
            ],
        );
        card.tag.create(
            NodeKind::Text,
            root,
            &[
                (Prop::Hold, MIDDLE),
                (Prop::X, cx),
                (Prop::Y, CARD_TOP + 178),
                (Prop::Backdrop, 0),
            ],
        );
        card.desc1.create(
            NodeKind::Text,
            root,
            &[
                (Prop::Hold, MIDDLE),
                (Prop::X, cx),
                (Prop::Y, CARD_TOP + 238),
                (Prop::Backdrop, 0),
            ],
        );
        card.desc2.create(
            NodeKind::Text,
            root,
            &[
                (Prop::Hold, MIDDLE),
                (Prop::X, cx),
                (Prop::Y, CARD_TOP + 264),
                (Prop::Backdrop, 0),
            ],
        );
        card.hint.create(
            NodeKind::Text,
            root,
            &[
                (Prop::Hold, MIDDLE),
                (Prop::X, cx),
                (Prop::Y, CARD_TOP + 318),
                (Prop::Backdrop, 0),
            ],
        );

        let reroll_y = CARD_CY + 198;
        card.reroll_btn.create(
            NodeKind::Button,
            root,
            &[
                (Prop::Hold, MIDDLE),
                (Prop::X, cx),
                (Prop::Y, reroll_y),
                (Prop::Width, 216),
                (Prop::Height, 32),
            ],
        );
        card.reroll_btn.art("hex_btn_reroll.png");
        card.reroll_btn.label("");

        // Shifted +10px right so text centers cleanly to the right of the left 3D Hextech die icon.
        card.reroll_lbl.create(
            NodeKind::Text,
            root,
            &[
                (Prop::Hold, MIDDLE),
                (Prop::X, cx + 10),
                (Prop::Y, reroll_y),
                (Prop::Backdrop, 0),
            ],
        );
        card.hide_all();
    }

    // 4. Compact centered Hide/Minimize button below the 3 per-card dice buttons
    let hide_y = CARD_CY + 240;
    MINIMIZE_BTN.create(
        NodeKind::Button,
        root,
        &[
            (Prop::Hold, MIDDLE),
            (Prop::X, 0),
            (Prop::Y, hide_y),
            (Prop::Width, 180),
            (Prop::Height, 30),
        ],
    );
    MINIMIZE_BTN.art("hex_btn_ghost.png");
    MINIMIZE_BTN.label("");
    MINIMIZE_BTN.button(false, false);

    MINIMIZE_LBL.create(
        NodeKind::Text,
        root,
        &[
            (Prop::Hold, MIDDLE),
            (Prop::X, 0),
            (Prop::Y, hide_y),
            (Prop::Backdrop, 0),
        ],
    );
    MINIMIZE_LBL.label("隐藏界面 [F6]");
    MINIMIZE_LBL.show(false);

    // 5. Top-right compact 6-slot hexagonal Hextech HUD (`352 x 126` beside sidebar)
    HUD_BG.create(
        NodeKind::Image,
        root,
        &[
            (Prop::Hold, TOP_RIGHT),
            (Prop::X, SIDEBAR_OFFSET),
            (Prop::Y, HUD_TOP),
            (Prop::Width, 352),
            (Prop::Height, 126),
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
            (Prop::Width, 328),
            (Prop::Backdrop, 0),
        ],
    );

    // 6 horizontal 50x50 pointy-top LoL hex rune slots (index 0 leftmost -> index 5 rightmost)
    // Math: 11 + 6*50 + 5*6 + 11 = 352px (exact symmetry).
    const SLOT_W: i64 = 50;
    const SLOT_GAP: i64 = 6;
    const SLOT_RIGHT_INSET: i64 = SIDEBAR_OFFSET + 11;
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

        // 34x34 mini archetype emblem centered inside the 50x50 hex medallion (+8 px)
        HUD_SLOT_ICONS[i].create(
            NodeKind::Image,
            root,
            &[
                (Prop::Hold, TOP_RIGHT),
                (Prop::X, sx + 8),
                (Prop::Y, SLOT_Y + 8),
                (Prop::Width, 34),
                (Prop::Height, 34),
            ],
        );
        HUD_SLOT_ICONS[i].show(false);

        // Compact quest progress mini-bar & counter overlaid at the bottom of the hex medallion.
        HUD_SLOT_QBARS[i].create(
            NodeKind::Bar,
            root,
            &[
                (Prop::Hold, TOP_RIGHT),
                (Prop::X, sx + 5),
                (Prop::Y, SLOT_Y + 46),
                (Prop::Width, 40),
                (Prop::Height, 4),
            ],
        );
        HUD_SLOT_QBARS[i].show(false);

        HUD_SLOT_QLBLS[i].create(
            NodeKind::Text,
            root,
            &[
                (Prop::Hold, TOP_RIGHT),
                (Prop::X, sx + 2),
                (Prop::Y, SLOT_Y + 33),
                (Prop::Width, 46),
                (Prop::Backdrop, 1),
            ],
        );
        HUD_SLOT_QLBLS[i].show(false);
    }

    // Pooled world-space `"MISS"` decorations for `P18_MICRO_DODGE`.
    for slot in &MISS_NODES {
        let node = Ui::create_with(
            NodeKind::Decoration,
            root,
            &[(Prop::Visible, 0), (Prop::X, 0), (Prop::Y, -18)],
        )
        .unwrap_or(Node(NO_HANDLE));
        if !node.is_none() {
            let _ = node.set_label("MISS");
        }
        slot.set(node);
    }

    // 6-cell golden aura ring + radar dot anchored to viewer's own `P35_FLAGSHIP`.
    let ring = Ui::create_with(
        NodeKind::MapMarker,
        root,
        &[
            (Prop::Visible, 0),
            (Prop::Hold, 0),
            (Prop::Width, 6 * 256),
            (Prop::Tint, 0xFFD700),
        ],
    )
    .unwrap_or(Node(NO_HANDLE));
    FLAGSHIP_RING.set(ring);
    FLAGSHIP_RING_ANCHOR.store(NO_HANDLE, Relaxed);

    INTEL_BTN.create(
        NodeKind::Button,
        root,
        &[
            (Prop::Hold, TOP_RIGHT),
            (Prop::X, SIDEBAR_OFFSET + 12),
            (Prop::Y, HUD_TOP + 94),
            (Prop::Width, 328),
            (Prop::Height, 22),
        ],
    );
    INTEL_BTN.art("hex_btn_hud.png");
    INTEL_BTN.label("");

    INTEL_LBL.create(
        NodeKind::Text,
        root,
        &[
            (Prop::Hold, TOP_RIGHT),
            (Prop::X, SIDEBAR_OFFSET + 134),
            (Prop::Y, HUD_TOP + 98),
            (Prop::Backdrop, 0),
        ],
    );
    INTEL_LBL.label("查看全员海克斯");

    // 5a. All-Players Hextech Intel icon rows (up to 8 players, each 352 x 36 with 6 hex slots)
    const INTEL_TOP: i64 = HUD_TOP + 132;
    const INTEL_ROW_STEP: i64 = 38;
    const INTEL_SLOT_W: i64 = 28;
    const INTEL_SLOT_GAP: i64 = 5;
    const INTEL_RIGHT_INSET: i64 = SIDEBAR_OFFSET + 10;
    for (r, row) in INTEL_ROWS.iter().enumerate() {
        let ry = INTEL_TOP + (r as i64) * INTEL_ROW_STEP;
        row.bg.create(
            NodeKind::Image,
            root,
            &[
                (Prop::Hold, TOP_RIGHT),
                (Prop::X, SIDEBAR_OFFSET),
                (Prop::Y, ry),
                (Prop::Width, 352),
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
                (
                    Prop::X,
                    INTEL_RIGHT_INSET
                        + (MAX_ROUNDS as i64) * INTEL_SLOT_W
                        + ((MAX_ROUNDS - 1) as i64) * INTEL_SLOT_GAP
                        + 8,
                ),
                (Prop::Y, ry + 10),
                (Prop::Width, 130),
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
                    (Prop::Y, ry + 4),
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
                    (Prop::Y, ry + 8),
                    (Prop::Width, 20),
                    (Prop::Height, 20),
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
            (Prop::Width, 352),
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
            (Prop::X, SIDEBAR_OFFSET + 14),
            (Prop::Y, INTEL_TOP + 10),
            (Prop::Width, 324),
            (Prop::Backdrop, 0),
        ],
    );
    INTEL_EMPTY_TXT.label("暂无阵营激活海克斯");
    INTEL_EMPTY_TXT.show(false);

    // Pagination footer shown automatically when > 8 combatant houses are in the match.
    // Note: under `Hold = TOP_RIGHT`, larger `X` is further LEFT.
    const INTEL_PAGER_Y: i64 = INTEL_TOP + (MAX_INTEL_ROWS as i64) * INTEL_ROW_STEP;
    INTEL_PAGER_BG.create(
        NodeKind::Image,
        root,
        &[
            (Prop::Hold, TOP_RIGHT),
            (Prop::X, SIDEBAR_OFFSET),
            (Prop::Y, INTEL_PAGER_Y),
            (Prop::Width, 352),
            (Prop::Height, 32),
        ],
    );
    INTEL_PAGER_BG.art("hex_intel_row.png");
    INTEL_PAGER_BG.show(false);

    INTEL_PREV_BTN.create(
        NodeKind::Button,
        root,
        &[
            (Prop::Hold, TOP_RIGHT),
            (Prop::X, SIDEBAR_OFFSET + 280),
            (Prop::Y, INTEL_PAGER_Y + 4),
            (Prop::Width, 64),
            (Prop::Height, 24),
        ],
    );
    INTEL_PREV_BTN.label("◀ 上页");
    INTEL_PREV_BTN.button(false, false);

    INTEL_PAGE_LBL.create(
        NodeKind::Text,
        root,
        &[
            (Prop::Hold, TOP_RIGHT),
            (Prop::X, SIDEBAR_OFFSET + 132),
            (Prop::Y, INTEL_PAGER_Y + 8),
            (Prop::Width, 88),
            (Prop::Backdrop, 0),
        ],
    );
    INTEL_PAGE_LBL.show(false);

    INTEL_NEXT_BTN.create(
        NodeKind::Button,
        root,
        &[
            (Prop::Hold, TOP_RIGHT),
            (Prop::X, SIDEBAR_OFFSET + 8),
            (Prop::Y, INTEL_PAGER_Y + 4),
            (Prop::Width, 64),
            (Prop::Height, 24),
        ],
    );
    INTEL_NEXT_BTN.label("下页 ▶");
    INTEL_NEXT_BTN.button(false, false);

    // 5b. Bottom-right native RA2/YR superweapon-style countdown stack (1px black
    // backdrop, faction-colored text, right-aligned flush against the YR sidebar).
    for (idx, row) in TIMER_ROWS.iter().enumerate() {
        row.create(
            NodeKind::Text,
            root,
            &[
                (Prop::Hold, BOTTOM_RIGHT),
                (Prop::X, DEFAULT_TIMER_RIGHT_X),
                (Prop::Y, DEFAULT_TIMER_BOTTOM_Y + (idx as i64) * TIMER_ROW_STEP),
                (Prop::Backdrop, 1),
            ],
        );
        row.show(false);
    }

    // 5c. Floating Hextech hover tooltip card (304 x 114, aligned cleanly beside 352px HUD).
    const TIP_X: i64 = SIDEBAR_OFFSET + 360;
    const TIP_Y: i64 = HUD_TOP + 6;
    TOOLTIP_BG.create(
        NodeKind::Image,
        root,
        &[
            (Prop::Hold, TOP_RIGHT),
            (Prop::X, TIP_X),
            (Prop::Y, TIP_Y),
            (Prop::Width, 304),
            (Prop::Height, 114),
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
            (Prop::Width, 276),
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
            (Prop::Width, 276),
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
            (Prop::Width, 276),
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
            (Prop::Width, 276),
            (Prop::Backdrop, 0),
        ],
    );
    TOOLTIP_DESC2.show(false);

    // 5c-bis. Bottom-center Selected-Target Hextech Inspector (`352 x 118` + `304 x 114` tooltip)
    // Pops up whenever the player clicks an opponent/ally unit on the battlefield (or any unit
    // while spectating), displaying their 6 hex medallions with hoverable detail tooltips.
    const TGT_INIT_Y: i64 = DEFAULT_TIMER_BOTTOM_Y + 4;
    TGT_BG.create(
        NodeKind::Image,
        root,
        &[
            (Prop::Hold, BOTTOM),
            (Prop::X, 0),
            (Prop::Y, TGT_INIT_Y),
            (Prop::Width, 352),
            (Prop::Height, 118),
        ],
    );
    TGT_BG.art("hex_hud_panel.png");
    TGT_BG.show(false);

    TGT_TITLE.create(
        NodeKind::Text,
        root,
        &[
            (Prop::Hold, BOTTOM),
            (Prop::X, 0),
            (Prop::Y, TGT_INIT_Y + 92),
            (Prop::Width, 328),
            (Prop::Backdrop, 0),
        ],
    );
    TGT_TITLE.show(false);

    for i in 0..MAX_ROUNDS {
        let sx = TGT_SLOT_XS[i];
        let fnode = TGT_SLOT_FRAMES[i].create(
            NodeKind::Image,
            root,
            &[
                (Prop::Hold, BOTTOM),
                (Prop::X, sx),
                (Prop::Y, TGT_INIT_Y + 35),
                (Prop::Width, 50),
                (Prop::Height, 50),
            ],
        );
        let _ = fnode.set_hoverable(true);
        TGT_SLOT_FRAMES[i].art("hex_slot_empty.png");
        TGT_SLOT_FRAMES[i].show(false);

        TGT_SLOT_ICONS[i].create(
            NodeKind::Image,
            root,
            &[
                (Prop::Hold, BOTTOM),
                (Prop::X, sx),
                (Prop::Y, TGT_INIT_Y + 43),
                (Prop::Width, 34),
                (Prop::Height, 34),
            ],
        );
        TGT_SLOT_ICONS[i].show(false);

        TGT_SLOT_QBARS[i].create(
            NodeKind::Bar,
            root,
            &[
                (Prop::Hold, BOTTOM),
                (Prop::X, sx),
                (Prop::Y, TGT_INIT_Y + 35),
                (Prop::Width, 40),
                (Prop::Height, 4),
            ],
        );
        TGT_SLOT_QBARS[i].show(false);

        TGT_SLOT_QLBLS[i].create(
            NodeKind::Text,
            root,
            &[
                (Prop::Hold, BOTTOM),
                (Prop::X, sx),
                (Prop::Y, TGT_INIT_Y + 37),
                (Prop::Width, 46),
                (Prop::Backdrop, 1),
            ],
        );
        TGT_SLOT_QLBLS[i].show(false);
    }

    TGT_HINT.create(
        NodeKind::Text,
        root,
        &[
            (Prop::Hold, BOTTOM),
            (Prop::X, 0),
            (Prop::Y, TGT_INIT_Y + 10),
            (Prop::Width, 328),
            (Prop::Backdrop, 0),
        ],
    );
    TGT_HINT.show(false);

    const TGT_TIP_INIT_Y: i64 = TGT_INIT_Y + 124;
    TGT_TIP_BG.create(
        NodeKind::Image,
        root,
        &[
            (Prop::Hold, BOTTOM),
            (Prop::X, 0),
            (Prop::Y, TGT_TIP_INIT_Y),
            (Prop::Width, 304),
            (Prop::Height, 114),
        ],
    );
    TGT_TIP_BG.art("hex_tooltip_empty.png");
    TGT_TIP_BG.show(false);

    TGT_TIP_TITLE.create(
        NodeKind::Text,
        root,
        &[
            (Prop::Hold, BOTTOM),
            (Prop::X, 0),
            (Prop::Y, TGT_TIP_INIT_Y + 86),
            (Prop::Width, 276),
            (Prop::Backdrop, 0),
        ],
    );
    TGT_TIP_TITLE.show(false);

    TGT_TIP_TAG.create(
        NodeKind::Text,
        root,
        &[
            (Prop::Hold, BOTTOM),
            (Prop::X, 0),
            (Prop::Y, TGT_TIP_INIT_Y + 66),
            (Prop::Width, 276),
            (Prop::Backdrop, 0),
        ],
    );
    TGT_TIP_TAG.show(false);

    TGT_TIP_DESC1.create(
        NodeKind::Text,
        root,
        &[
            (Prop::Hold, BOTTOM),
            (Prop::X, 0),
            (Prop::Y, TGT_TIP_INIT_Y + 37),
            (Prop::Width, 276),
            (Prop::Backdrop, 0),
        ],
    );
    TGT_TIP_DESC1.show(false);

    TGT_TIP_DESC2.create(
        NodeKind::Text,
        root,
        &[
            (Prop::Hold, BOTTOM),
            (Prop::X, 0),
            (Prop::Y, TGT_TIP_INIT_Y + 17),
            (Prop::Width, 276),
            (Prop::Backdrop, 0),
        ],
    );
    TGT_TIP_DESC2.show(false);

    // 5d. Single-player Debug Augment Picker (`Shift+F8`, hidden by default, 3x8 = 24 grid slots)
    DBG_BG.create(
        NodeKind::Image,
        root,
        &[
            (Prop::Hold, MIDDLE),
            (Prop::X, 0),
            (Prop::Y, 0),
            (Prop::Width, 780),
            (Prop::Height, 438),
        ],
    );
    DBG_BG.art("hex_debug_panel.png");
    DBG_BG.show(false);

    DBG_TITLE.create(
        NodeKind::Text,
        root,
        &[
            (Prop::Hold, MIDDLE),
            (Prop::X, 0),
            (Prop::Y, -199),
            (Prop::Backdrop, 0),
        ],
    );
    DBG_TITLE.label("海克斯测试选卡器 v3.1 (102卡)  [Shift+F8 开关 · 仅单人局生效]");
    DBG_TITLE.show(false);

    DBG_TAB_SILVER.create(
        NodeKind::Button,
        root,
        &[
            (Prop::Hold, MIDDLE),
            (Prop::X, -326),
            (Prop::Y, -163),
            (Prop::Width, 92),
            (Prop::Height, 26),
        ],
    );
    DBG_TAB_SILVER.button(false, false);

    DBG_TAB_GOLD.create(
        NodeKind::Button,
        root,
        &[
            (Prop::Hold, MIDDLE),
            (Prop::X, -228),
            (Prop::Y, -163),
            (Prop::Width, 92),
            (Prop::Height, 26),
        ],
    );
    DBG_TAB_GOLD.button(false, false);

    DBG_TAB_PRISM.create(
        NodeKind::Button,
        root,
        &[
            (Prop::Hold, MIDDLE),
            (Prop::X, -130),
            (Prop::Y, -163),
            (Prop::Width, 92),
            (Prop::Height, 26),
        ],
    );
    DBG_TAB_PRISM.button(false, false);

    DBG_TARGET_BTN.create(
        NodeKind::Button,
        root,
        &[
            (Prop::Hold, MIDDLE),
            (Prop::X, 60),
            (Prop::Y, -163),
            (Prop::Width, 160),
            (Prop::Height, 26),
        ],
    );
    DBG_TARGET_BTN.button(false, false);

    DBG_DRAFT_BTN.create(
        NodeKind::Button,
        root,
        &[
            (Prop::Hold, MIDDLE),
            (Prop::X, 212),
            (Prop::Y, -163),
            (Prop::Width, 112),
            (Prop::Height, 26),
        ],
    );
    DBG_DRAFT_BTN.label("立即三选一");
    DBG_DRAFT_BTN.button(false, false);

    DBG_CLOSE_BTN.create(
        NodeKind::Button,
        root,
        &[
            (Prop::Hold, MIDDLE),
            (Prop::X, 326),
            (Prop::Y, -163),
            (Prop::Width, 64),
            (Prop::Height, 26),
        ],
    );
    DBG_CLOSE_BTN.label("关闭");
    DBG_CLOSE_BTN.button(false, false);

    for (idx, btn) in DBG_GRID.iter().enumerate() {
        let col = (idx % 3) as i64;
        let row = (idx / 3) as i64;
        let gx = (col - 1) * 252;
        let gy = -125 + row * 32;
        let node = btn.create(
            NodeKind::Button,
            root,
            &[
                (Prop::Hold, MIDDLE),
                (Prop::X, gx),
                (Prop::Y, gy),
                (Prop::Width, 242),
                (Prop::Height, 26),
            ],
        );
        let _ = node.set_hoverable(true);
        btn.button(false, false);
    }

    DBG_DESC1.create(
        NodeKind::Text,
        root,
        &[
            (Prop::Hold, MIDDLE),
            (Prop::X, -48),
            (Prop::Y, 156),
            (Prop::Backdrop, 0),
        ],
    );
    DBG_DESC1.show(false);

    DBG_PREV_BTN.create(
        NodeKind::Button,
        root,
        &[
            (Prop::Hold, MIDDLE),
            (Prop::X, 240),
            (Prop::Y, 164),
            (Prop::Width, 58),
            (Prop::Height, 24),
        ],
    );
    DBG_PREV_BTN.label("◀上页");
    DBG_PREV_BTN.button(false, false);

    DBG_PAGE_LBL.create(
        NodeKind::Text,
        root,
        &[
            (Prop::Hold, MIDDLE),
            (Prop::X, 294),
            (Prop::Y, 164),
            (Prop::Backdrop, 0),
        ],
    );
    DBG_PAGE_LBL.show(false);

    DBG_NEXT_BTN.create(
        NodeKind::Button,
        root,
        &[
            (Prop::Hold, MIDDLE),
            (Prop::X, 348),
            (Prop::Y, 164),
            (Prop::Width, 58),
            (Prop::Height, 24),
        ],
    );
    DBG_NEXT_BTN.label("下页▶");
    DBG_NEXT_BTN.button(false, false);

    DBG_DESC2.create(
        NodeKind::Text,
        root,
        &[
            (Prop::Hold, MIDDLE),
            (Prop::X, 0),
            (Prop::Y, 184),
            (Prop::Backdrop, 0),
        ],
    );
    DBG_DESC2.show(false);

    // 6. Register non-conflicting hotkeys
    // (`Alt+1/2/3` pick cards, `Shift+1/2/3` per-card dice reroll, `F6` hide/show,
    // `Shift+F8` single-player test picker)
    register_hotkey("HexToggle", "F6", &HK_TOGGLE);
    register_hotkey("HexPick1", "Alt+1", &HK_PICK1);
    register_hotkey("HexPick2", "Alt+2", &HK_PICK2);
    register_hotkey("HexPick3", "Alt+3", &HK_PICK3);
    register_hotkey("HexPick4", "Alt+4", &HK_PICK4);
    register_hotkey("HexPick5", "Alt+5", &HK_PICK5);
    register_status_templates();
    CARD_LAYOUT.store(-1, Relaxed);
    LAST_GOLDEN_STATE.store(0, Relaxed);
    register_hotkey("HexReroll1", "Shift+1", &HK_REROLL1);
    register_hotkey("HexReroll2", "Shift+2", &HK_REROLL2);
    register_hotkey("HexReroll3", "Shift+3", &HK_REROLL3);
    register_hotkey("HexDebug", "Shift+F8", &HK_DEBUG);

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
    render_flagship_ring(me, is_spec);
    render_miss_popups(now);
    render_debug_picker(me, is_spec);
    render_target_inspector(now, me, is_spec);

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

    let golden_state = VAR_GOLDEN_STATE.get_house(me).unwrap_or(0);
    let golden_stage = (golden_state & 0xFF) as u8;
    if LAST_GOLDEN_STATE.swap(golden_state, Relaxed) != golden_state {
        PENDING_LOCK_ROUND.store(0, Relaxed);
        if golden_stage != 0 {
            EXPANDED.store(true, Relaxed);
        }
    }
    layout_cards(golden_stage != 0);

    let packed_cards = VAR_OFFER_CARDS.get_house(me).unwrap_or(0);
    let packed_rerolls = VAR_REROLLS.get_house(me).unwrap_or(0);
    let cards_changed = LAST_OFFER_PACKED.swap(packed_cards as u32, Relaxed) != (packed_cards as u32);
    let rerolls_changed =
        LAST_REROLLS_PACKED.swap(packed_rerolls as u32, Relaxed) != (packed_rerolls as u32);
    if cards_changed || rerolls_changed {
        // Freshly rolled/rerolled state arrived — unlock buttons immediately.
        PENDING_LOCK_ROUND.store(0, Relaxed);
    }

    let (cards, tier_opt) = unpack_offer(packed_cards);
    let tier = tier_opt.unwrap_or(Tier::Silver);
    let rerolls = unpack_rerolls(packed_rerolls);
    let deadline = VAR_OFFER_DEADLINE.get_house(me).unwrap_or(0) as i32;
    let frames_left = (deadline - now).max(0);
    let fill_pct = ((frames_left * 100) / PICK_WINDOW_FRAMES.max(1)).clamp(0, 100);
    let locked = PENDING_LOCK_ROUND.load(Relaxed) == offer_round;
    let expanded = EXPANDED.load(Relaxed);

    // Minimized top-center badge: ONLY visible while minimized (numeric countdown lives in bottom-right).
    if !expanded {
        let mut badge_text = Line::<160>::new();
        if golden_stage != 0 {
            badge_text.text("◆ 黄金时代 · 选择第 ").num(i64::from(golden_stage)).text("/2 张黄金海克斯 · 展开 [F6]");
        } else if offer_round > BASE_ROUNDS as i32 {
            badge_text
                .text("◆ 额外奖励【")
                .text(tier_name(tier))
                .text("】海克斯就绪 · 展开 [F6]");
        } else {
            badge_text
                .text("◆ 第 ")
                .num(i64::from(offer_round))
                .text(" 轮【")
                .text(tier_name(tier))
                .text("】海克斯就绪 · 展开 [F6]");
        }
        BADGE_BTN.button(true, true);
        BADGE_LBL.label(badge_text.as_str());
        BADGE_LBL.show(true);
        BADGE_BAR.fill(fill_pct);
        BADGE_BAR.show(true);
    } else {
        BADGE_BTN.button(false, false);
        BADGE_LBL.show(false);
        BADGE_BAR.show(false);
    }

    // Center LoL-style draft overlay
    DRAFT_HEADER_BG.show(expanded);
    DRAFT_TITLE.show(expanded);
    DRAFT_BAR.show(expanded);
    if expanded {
        let mut title = Line::<160>::new();
        if golden_stage == 1 {
            title.text("黄金时代 · 从以下黄金海克斯中选择第 1 张（共 2 张）");
        } else if golden_stage == 2 {
            title.text("黄金时代 · 选择第 2 张");
            if let Some(first) = by_id((golden_state >> 40) as u8) {
                title.text("  ·  已选【").text(first.name).text("】");
            }
        } else if offer_round > BASE_ROUNDS as i32 {
            title
                .text("额外奖励 · 选择一件【")
                .text(tier_name(tier))
                .text("】海克斯");
        } else {
            title
                .text("选择一件【")
                .text(tier_name(tier))
                .text("】海克斯强化  ·  第 ")
                .num(i64::from(offer_round))
                .text("/")
                .num(BASE_ROUNDS as i64)
                .text(" 轮");
        }
        DRAFT_TITLE.label(title.as_str());
        DRAFT_BAR.fill(fill_pct);
        MINIMIZE_BTN.button(true, true);
        MINIMIZE_LBL.show(true);
    } else {
        MINIMIZE_BTN.button(false, false);
        MINIMIZE_LBL.show(false);
    }

    for (idx, card) in CARDS.iter().enumerate() {
        let aug_id = if golden_stage != 0 {
            hextech_data::unpack_golden(VAR_GOLDEN_CARDS.get_house(me).unwrap_or(0))[idx]
        } else if idx < 3 {
            cards[idx]
        } else {
            0
        };
        let show_card = expanded && aug_id != 0;
        if !show_card {
            card.hide_all();
            continue;
        }
        if let Some(def) = by_id(aug_id) {
            if golden_stage != 0 {
                card.card_btn.art("hex_card_gold_compact.png");
            } else {
                card.card_btn.art(card_frame_art(def.tier));
            }
            card.emblem.art(augment_icon(def.id));
            card.header.label(def.name);

            let mut tag = Line::<64>::new();
            tag.text("◆ ")
                .text(tier_name(def.tier))
                .text(" · ")
                .text(def.tag)
                .text(" ◆");
            card.tag.label(tag.as_str());

            let scale = econ_scale();
            let d1 = format_desc_line1(def, scale);
            let d2 = format_desc_line2(def, scale);
            card.desc1.label(d1.as_str());
            card.desc2.label(d2.as_str());

            let disabled = golden_stage != 0 && ((golden_state >> 32) & (1 << idx)) != 0;
            let mut hint = Line::<48>::new();
            if disabled {
                hint.text("与已选海克斯不兼容");
            } else {
                hint.text("点击选择 [Alt+").num((idx + 1) as i64).text("]");
            }
            card.hint.label(hint.as_str());

            let rem = if idx < 3 && golden_stage == 0 { rerolls[idx] } else { 0 };
            let mut r_lbl = Line::<48>::new();
            if rem > 0 {
                r_lbl
                    .text("刷新 (")
                    .num(i64::from(rem))
                    .text(") [Shift+")
                    .num((idx + 1) as i64)
                    .text("]");
            } else {
                r_lbl.text("已刷新完");
            }
            card.reroll_lbl.label(r_lbl.as_str());

            card.card_btn.button(true, !locked && !disabled);
            card.show_overlay(true);
            if golden_stage != 0 {
                card.reroll_btn.button(false, false);
                card.reroll_lbl.show(false);
            } else {
                card.reroll_btn.button(true, !locked && rem > 0);
            }
        } else {
            card.hide_all();
        }
    }
}

fn layout_cards(golden: bool) {
    let mode = i32::from(golden);
    if CARD_LAYOUT.load(Relaxed) == mode {
        return;
    }
    let size = |item: &Item, w: i64, h: i64| {
        let n = item.node();
        if !n.is_none() {
            let _ = client::set(n, Prop::Width, w);
            let _ = client::set(n, Prop::Height, h);
        }
    };
    for (idx, card) in CARDS.iter().enumerate() {
        if golden {
            let (cx, cy) = if idx < 3 {
                ((idx as i64 - 1) * 270, -96)
            } else {
                ((idx as i64 - 3) * 270 - 135, 98)
            };
            card.card_btn.pos(cx, cy);
            size(&card.card_btn, 260, 184);
            card.emblem.pos(cx - 94, cy - 40);
            size(&card.emblem, 40, 40);
            card.header.pos(cx + 20, cy - 52);
            card.tag.pos(cx + 20, cy - 29);
            card.desc1.pos(cx, cy + 4);
            card.desc2.pos(cx, cy + 30);
            card.hint.pos(cx, cy + 66);
        } else {
            let cx = (idx as i64 - 1) * CARD_STEP;
            card.card_btn.pos(cx, CARD_CY);
            size(&card.card_btn, 256, 356);
            card.emblem.pos(cx, CARD_TOP + 92);
            size(&card.emblem, 60, 60);
            card.header.pos(cx, CARD_TOP + 156);
            card.tag.pos(cx, CARD_TOP + 178);
            card.desc1.pos(cx, CARD_TOP + 238);
            card.desc2.pos(cx, CARD_TOP + 264);
            card.hint.pos(cx, CARD_TOP + 318);
        }
    }
    let hide_y = if golden { CARD_CY + 220 } else { CARD_CY + 240 };
    MINIMIZE_BTN.pos(0, hide_y);
    MINIMIZE_LBL.pos(0, hide_y);
    CARD_LAYOUT.store(mode, Relaxed);
}

/// Battlefield indicators for batch 4 shields, armor plates, kinetic charges,
/// delayed damage and flagships.
fn register_status_templates() {
    const TEMPLATES: [&str; 6] = [
        // P32 Energy Shield — Vehicle/Aircraft (36x4 outer / 34x2 fill, exact pixel match to PIPBRD0 -17..+18,-28..-25; shown like vanilla HP bar).
        "Name=HexShieldVeh\nCategory=Vehicle,Aircraft\nState=Selected,Hovered\nWhen1=AtLeast,Var:HexB4ShieldMax/1,1\nElement1=Bar,-17,-32,36,4,Var:HexB4ShieldMax/1,none,0:#04101AE6\nElement2=Bar,-16,-31,34,2,Var:HexB4Shield/Var:HexB4ShieldMax,#081A28E8,60:#38D6FF,25:#1E9CE6,0:#F0A830\nElement3=Bar,-16,-31,34,1,Var:HexB4Shield/Var:HexB4ShieldMax,none,60:#D8F8FF77,25:#AEE6FF66,0:#FFE2A077",
        // P32 Energy Shield — Infantry (18x4 outer / 16x2 fill, exact pixel match to PIPBRD1 -7..+10,-27..-24; shown like vanilla HP bar).
        "Name=HexShieldInf\nCategory=Infantry\nState=Selected,Hovered\nWhen1=AtLeast,Var:HexB4ShieldMax/1,1\nElement1=Bar,-7,-31,18,4,Var:HexB4ShieldMax/1,none,0:#04101AE6\nElement2=Bar,-6,-30,16,2,Var:HexB4Shield/Var:HexB4ShieldMax,#081A28E8,60:#38D6FF,25:#1E9CE6,0:#F0A830\nElement3=Bar,-6,-30,16,1,Var:HexB4Shield/Var:HexB4ShieldMax,none,60:#D8F8FF77,25:#AEE6FF66,0:#FFE2A077",
        // G31 Reactive Armor — 2 steel ERA plate pips mirrored on the left of the HP/shield cluster.
        "Name=HexPlates\nCategory=Vehicle\nWhen1=AtLeast,Var:HexB4PlatesOn/1,1\nElement1=Segments,-36,-33,8,10,9,0,2,Var:HexB4Plates/2,hex_plate_on.png,hex_plate_off.png",
        // P37 Kinetic Shell — 2 AP shell pips docked beside the HP/shield cluster (no bar/number clutter).
        "Name=HexKinetic\nCategory=Vehicle\nWhen1=AtLeast,Var:HexB4KineticOn/1,1\nElement1=Segments,21,-33,8,10,9,0,2,Var:HexB4Kinetic/2,hex_kinetic_on.png,hex_kinetic_off.png",
        "Name=HexDelayed\nCategory=Vehicle,Infantry,Aircraft\nWhen1=AtLeast,Var:HexB4Delayed,1\nElement1=Number,-16,-24,Var:HexB4Delayed,#FF9A20",
        // P35 Flagship — high-contrast golden crown floating above the health/shield bar.
        "Name=HexFlagship\nCategory=Vehicle\nWhen1=AtLeast,Var:HexB4Flagship/1,1\nElement1=Icon,-12,-53,24,18,hex_flagship_crown.png",
    ];
    for t in TEMPLATES {
        if client::StatusTemplates::set(t).is_err() {
            vera20k_sdk::client::log("Hextech: failed to register battlefield status template");
        }
    }
}

fn render_flagship_ring(me: House, is_spec: bool) {
    let node = FLAGSHIP_RING.get();
    if node.is_none() {
        return;
    }
    let anchor = if is_spec || me.is_none() {
        NO_HANDLE
    } else {
        let raw = VAR_FLAGSHIP_OBJ.get_house(me).unwrap_or(0);
        if raw != 0 && client::get(Techno(raw), Prop::Health).is_ok() {
            raw
        } else {
            NO_HANDLE
        }
    };
    let prev = FLAGSHIP_RING_ANCHOR.load(Relaxed);
    if anchor != prev {
        FLAGSHIP_RING_ANCHOR.store(anchor, Relaxed);
        if anchor == NO_HANDLE {
            let _ = node.set_visible(false);
            let _ = node.set(Prop::Anchor, 0);
        } else {
            let _ = node.set(Prop::Anchor, anchor);
            let _ = node.set_visible(true);
        }
    }
}

fn flagship_label(value: i64) -> Line<16> {
    let mut l = Line::<16>::new();
    if value < 0 {
        l.num(-value).text("s");
    } else if value > 0 {
        let mut buf = [0u8; 48];
        let ty = TypeRef(value);
        if let Ok(name) = client::name_of(NameKind::TechnoType, ty.id(), &mut buf) {
            let short = match name.trim_ascii() {
                "HTNK" => "犀牛",
                "MTNK" => "灰熊",
                "APOC" => "天启",
                "LTNK" => "狂风",
                "TTNK" => "磁暴",
                "SREF" => "光棱",
                "HTK" => "防空",
                "FV" => "IFV",
                "MGTK" => "幻影",
                "V3" => "V3",
                "SENGINEER" => "工程师",
                "YTNK" => "加特林",
                "CAOS" => "混沌",
                "BFRT" => "堡垒",
                "TNKD" => "歼击",
                "SMCV" | "AMCV" | "PCV" => "基地",
                "ROBO" => "遥控",
                "SCHP" => "直升机",
                other => other,
            };
            l.text(short);
        } else {
            l.text("旗舰");
        }
    } else {
        l.text("待任命");
    }
    l
}

fn hide_draft_ui() {
    BADGE_BTN.button(false, false);
    BADGE_LBL.show(false);
    BADGE_BAR.show(false);
    DRAFT_HEADER_BG.show(false);
    DRAFT_TITLE.show(false);
    DRAFT_BAR.show(false);
    MINIMIZE_BTN.button(false, false);
    MINIMIZE_LBL.show(false);
    for card in &CARDS {
        card.hide_all();
    }
}

fn render_hud(now: i32, me: House, is_spec: bool) {
    let plan = VAR_TIER_PLAN.get().unwrap_or(0);
    let round = VAR_ROUND.get().unwrap_or(0) as usize;

    let mut line = Line::<160>::new();
    for r in 0..BASE_ROUNDS {
        if r > 0 {
            line.text("→");
        }
        if let Some(t) = unpack_plan_tier(plan, r) {
            line.text(tier_name(t));
        } else {
            line.text("?");
        }
    }
    if round < BASE_ROUNDS {
        let rem = (ROUND_FRAMES[round] - now).max(0);
        line.text(" · 第 ")
            .num((round + 1) as i64)
            .text(" 轮 ");
        append_mmss(&mut line, rem);
    } else {
        line.text(" · 四轮已发");
    }
    HUD_PLAN.label(line.as_str());

    let my_quest_prog = if !is_spec {
        VAR_QUEST_PROG.get_house(me).unwrap_or(0)
    } else {
        0
    };
    let my_picked = if !is_spec {
        let picked = unpack_picked(VAR_PICKED.get_house(me).unwrap_or(0));
        for i in 0..MAX_ROUNDS {
            HUD_SLOT_FRAMES[i].show(true);
            let aug_id = picked[i];
            if let Some(def) = by_id(aug_id) {
                let qinfo = quest_status(aug_id, my_quest_prog);
                // Completed quests upgrade their medallion rim glow (Silver->Gold, Gold->Prismatic).
                let rim_tier = match qinfo {
                    Some((_, _, true)) => match def.tier {
                        Tier::Silver => Tier::Gold,
                        _ => Tier::Prismatic,
                    },
                    _ => def.tier,
                };
                HUD_SLOT_FRAMES[i].art(slot_frame_art(Some(rim_tier)));
                HUD_SLOT_ICONS[i].art(augment_mini_icon(def.id));
                HUD_SLOT_ICONS[i].show(true);

                if let Some((cur, target, done)) = qinfo {
                    if done {
                        HUD_SLOT_QBARS[i].show(false);
                        HUD_SLOT_QLBLS[i].label(if aug_id == id::S22_WAR_LOAN {
                            "★结清"
                        } else {
                            "★完成"
                        });
                        HUD_SLOT_QLBLS[i].show(true);
                    } else {
                        let pct = ((i32::from(cur) * 100) / i32::from(target.max(1))).clamp(0, 100);
                        HUD_SLOT_QBARS[i].fill(pct);
                        HUD_SLOT_QBARS[i].show(true);
                        let mut ql = Line::<16>::new();
                        ql.num(i64::from(cur)).text("/").num(i64::from(target));
                        HUD_SLOT_QLBLS[i].label(ql.as_str());
                        HUD_SLOT_QLBLS[i].show(true);
                    }
                } else if aug_id == id::P35_FLAGSHIP {
                    HUD_SLOT_QBARS[i].show(false);
                    let l = flagship_label(VAR_FLAGSHIP_HUD.get_house(me).unwrap_or(0));
                    HUD_SLOT_QLBLS[i].label(l.as_str());
                    HUD_SLOT_QLBLS[i].show(true);
                } else if aug_id == id::G33_MOBILIZATION {
                    let cur = VAR_MOBILIZATION.get_house(me).unwrap_or(0).max(0);
                    let target = i64::from(hextech_data::scale_cash(2000, econ_scale())).max(1);
                    HUD_SLOT_QBARS[i].fill((cur * 100 / target) as i32);
                    HUD_SLOT_QBARS[i].show(true);
                    let mut l = Line::<16>::new();
                    l.num(cur * 100 / target).text("%");
                    HUD_SLOT_QLBLS[i].label(l.as_str());
                    HUD_SLOT_QLBLS[i].show(true);
                } else {
                    HUD_SLOT_QBARS[i].show(false);
                    HUD_SLOT_QLBLS[i].show(false);
                }
            } else {
                HUD_SLOT_FRAMES[i].art(slot_frame_art(None));
                HUD_SLOT_ICONS[i].show(false);
                HUD_SLOT_QBARS[i].show(false);
                HUD_SLOT_QLBLS[i].show(false);
            }
        }
        picked
    } else {
        for i in 0..MAX_ROUNDS {
            HUD_SLOT_FRAMES[i].show(false);
            HUD_SLOT_ICONS[i].show(false);
            HUD_SLOT_QBARS[i].show(false);
            HUD_SLOT_QLBLS[i].show(false);
        }
        [0; MAX_ROUNDS]
    };

    let intel_open = INTEL_OPEN.load(Relaxed);
    INTEL_LBL.label(if intel_open {
        "收起全员海克斯"
    } else {
        "查看全员海克斯"
    });
    if intel_open {
        refresh_intel_rows(me, is_spec);
    } else {
        hide_intel_rows();
    }

    render_timers(now, me, is_spec, my_picked);
    render_tooltip(now, me, is_spec, plan, my_picked);
}

fn append_mmss<const N: usize>(line: &mut Line<N>, frames_left: i32) {
    let secs = (frames_left.max(0) + 14) / 15;
    let mins = secs / 60;
    let rem = secs % 60;
    if mins < 10 {
        line.text("0");
    }
    line.num(i64::from(mins)).text(":");
    if rem < 10 {
        line.text("0");
    }
    line.num(i64::from(rem));
}

fn has_picked(picked: [u8; MAX_ROUNDS], aug_id: u8) -> bool {
    picked.iter().any(|&p| p == aug_id)
}

#[derive(Clone, Copy)]
struct SwRef(i64);

impl Ref for SwRef {
    fn raw(self) -> i64 {
        self.0
    }
}

fn sw_type_shows_timer(ty: TypeRef) -> bool {
    let mut empty = None;
    for i in 0..SW_TIMER_CACHE_CAP {
        let cached = SW_TIMER_CACHE_TY[i].load(Relaxed);
        if cached == ty.0 {
            let flag = SW_TIMER_CACHE_FLAG[i].load(Relaxed);
            if flag != 0 {
                return flag == 2;
            }
        } else if empty.is_none() && cached == NO_HANDLE {
            empty = Some(i);
        }
    }
    let mut name_buf = [0u8; 48];
    let mut val_buf = [0u8; 16];
    let shows = client::name_of(NameKind::SuperWeapon, ty.id(), &mut name_buf)
        .ok()
        .and_then(|name| client::rules_get(name.trim_ascii(), "ShowTimer", &mut val_buf).ok())
        .map(ini_truthy)
        .unwrap_or(false);
    if let Some(i) = empty {
        SW_TIMER_CACHE_TY[i].store(ty.0, Relaxed);
        SW_TIMER_CACHE_FLAG[i].store(if shows { 2 } else { 1 }, Relaxed);
    }
    shows
}

/// Counts native bottom-right superweapon timer lines currently visible to this player
/// so Hextech countdowns stack cleanly right above them without ever overlapping.
fn count_native_super_timers() -> usize {
    let mut buf = [0i64; 32];
    let mut q = Find::super_weapons();
    let Ok((n, _)) = client::find_page(&mut q, &mut buf, 0) else {
        return 0;
    };
    let mut shown = 0usize;
    for &raw in &buf[..n] {
        if let Ok(ty_raw) = client::get(SwRef(raw), Prop::Type) {
            if sw_type_shows_timer(TypeRef(ty_raw)) {
                shown += 1;
            }
        }
    }
    shown.min(8)
}

/// Resolves the live bottom-right anchor `(right_inset_x, bottom_inset_y)` matching
/// the native YR sidebar width and optional bottom command bar height.
fn bottom_right_timer_origin() -> (i64, i64) {
    let side = ENGINE_SIDE_NODE.get();
    let right_x = if !side.is_none() && client::get(side, Prop::Visible) != Ok(0) {
        let w = client::get(side, Prop::Width).unwrap_or(0);
        if (80..=600).contains(&w) {
            w + 3
        } else {
            DEFAULT_TIMER_RIGHT_X
        }
    } else {
        DEFAULT_TIMER_RIGHT_X
    };

    let bar = ENGINE_BAR_NODE.get();
    let bottom_y = if !bar.is_none() {
        if client::get(bar, Prop::Visible) != Ok(0) {
            let h = client::get(bar, Prop::Height).unwrap_or(32).clamp(0, 120);
            h + 4
        } else {
            4
        }
    } else {
        DEFAULT_TIMER_BOTTOM_Y
    };

    (right_x, bottom_y)
}

/// Renders player-specific Hextech countdowns in the bottom-right corner using the
/// exact same style as native RA2/YR superweapon timers (`标签  MM:SS`, 1px black
/// backdrop, faction-colored text), stacked cleanly above ALL houses' native
/// superweapon timers via `HexNativeSw` so enemy superweapons never overlap them.
fn render_timers(now: i32, me: House, is_spec: bool, my_picked: [u8; MAX_ROUNDS]) {
    if is_spec || me.is_none() {
        for item in &TIMER_ROWS {
            item.show(false);
        }
        return;
    }

    let (right_x, bottom_base) = bottom_right_timer_origin();
    let global_native = VAR_NATIVE_SW_TIMERS.get().unwrap_or(0).max(0) as usize;
    let native_rows = global_native.max(count_native_super_timers()).min(8);
    let start_y = bottom_base
        + if native_rows > 0 {
            (native_rows as i64) * TIMER_ROW_STEP + 4
        } else {
            0
        };

    let mut row_idx = 0usize;
    let mut push_row = |text: &str| {
        if row_idx < MAX_TIMER_ROWS {
            let item = &TIMER_ROWS[row_idx];
            item.pos(right_x, start_y + (row_idx as i64) * TIMER_ROW_STEP);
            item.label(text);
            item.show(true);
            row_idx += 1;
        }
    };

    // 1. Active draft pick window countdown.
    let offer_round = VAR_OFFER_ROUND.get_house(me).unwrap_or(0) as i32;
    if offer_round > 0 {
        let deadline = VAR_OFFER_DEADLINE.get_house(me).unwrap_or(0) as i32;
        let rem = deadline - now;
        if rem > 0 {
            let mut line = Line::<64>::new();
            if offer_round > BASE_ROUNDS as i32 {
                line.text("额外海克斯选卡  ");
            } else {
                line.text("海克斯选卡  ");
            }
            append_mmss(&mut line, rem);
            push_row(line.as_str());
        }
    }

    // 2. G06 Iron Support — ONLY counts down once the granted Iron Curtain is used!
    if has_picked(my_picked, id::G06_IRON_SUPPORT) {
        let next = VAR_IRON_NEXT.get_house(me).unwrap_or(0) as i32;
        if next > now {
            let mut line = Line::<64>::new();
            line.text("紧急铁幕支援  ");
            append_mmss(&mut line, next - now);
            push_row(line.as_str());
        }
    }

    // 3. P14 Secret Protocol remaining free-tech window.
    if has_picked(my_picked, id::P14_SECRET_PROTOCOL) {
        let until = VAR_SECRET_UNTIL.get_house(me).unwrap_or(0) as i32;
        if until > now {
            let mut line = Line::<64>::new();
            line.text("秘密科技协议  ");
            append_mmss(&mut line, until - now);
            push_row(line.as_str());
        }
    }

    // 4. G08 Elite Paradrop next drop countdown.
    if has_picked(my_picked, id::G08_ELITE_PARADROP) {
        let next = VAR_PARADROP_NEXT.get_house(me).unwrap_or(0) as i32;
        if next > now {
            let mut line = Line::<64>::new();
            line.text("精英伞兵营  ");
            append_mmss(&mut line, next - now);
            push_row(line.as_str());
        }
    }

    // 5. P04 Orbital Strike next strike countdown.
    if has_picked(my_picked, id::P04_ORBITAL_STRIKE) {
        let next = VAR_ORBITAL_NEXT.get_house(me).unwrap_or(0) as i32;
        if next > now {
            let mut line = Line::<64>::new();
            line.text("天基打击  ");
            append_mmss(&mut line, next - now);
            push_row(line.as_str());
        }
    }

    // 6. P31 Orbital Supply next crate drop countdown.
    if has_picked(my_picked, id::P31_ORBITAL_SUPPLY) {
        let next = VAR_SUPPLY_NEXT.get_house(me).unwrap_or(0) as i32;
        if next > now {
            let mut line = Line::<64>::new();
            line.text("轨道补给  ");
            append_mmss(&mut line, next - now);
            push_row(line.as_str());
        }
    }

    for item in &TIMER_ROWS[row_idx..] {
        item.show(false);
    }
}

fn hide_intel_rows() {
    INTEL_EMPTY_BG.show(false);
    INTEL_EMPTY_TXT.show(false);
    INTEL_PAGER_BG.show(false);
    INTEL_PREV_BTN.button(false, false);
    INTEL_PAGE_LBL.show(false);
    INTEL_NEXT_BTN.button(false, false);
    for row in &INTEL_ROWS {
        row.hide();
    }
    let hov = HOVERED_TARGET.load(Relaxed);
    if (100..200).contains(&hov) {
        HOVERED_TARGET.store(-1, Relaxed);
    }
}

fn hide_target_tooltip() {
    TGT_TIP_BG.show(false);
    TGT_TIP_TITLE.show(false);
    TGT_TIP_TAG.show(false);
    TGT_TIP_DESC1.show(false);
    TGT_TIP_DESC2.show(false);
}

fn hide_target_inspector() {
    TGT_BG.show(false);
    TGT_TITLE.show(false);
    TGT_HINT.show(false);
    for i in 0..MAX_ROUNDS {
        TGT_SLOT_FRAMES[i].show(false);
        TGT_SLOT_ICONS[i].show(false);
        TGT_SLOT_QBARS[i].show(false);
        TGT_SLOT_QLBLS[i].show(false);
    }
    hide_target_tooltip();
    if HOVERED_TARGET.load(Relaxed) >= 200 {
        HOVERED_TARGET.store(-1, Relaxed);
    }
}

/// Resolves the Diplomacy/Kills 1-based display number of `target_house`, matching
/// `refresh_intel_rows` so the Target Inspector label is 100% consistent with the scoreboard.
fn house_display_num(target_house: House, me: House, is_spec: bool) -> u32 {
    let mut houses = [0i64; ALL_HOUSES_CAP];
    let count = collect_all_houses(&mut houses);
    if !is_spec && !me.is_none() {
        if let Some(pos) = houses[..count].iter().position(|&raw| House(raw) == me) {
            if pos > 0 {
                houses.swap(0, pos);
            }
        }
    }
    let mut num = 0u32;
    for &raw in &houses[..count] {
        let h = House(raw);
        let packed = VAR_PICKED.get_house(h).unwrap_or(0);
        let offer_r = VAR_OFFER_ROUND.get_house(h).unwrap_or(0);
        let is_human = client::get(h, Prop::IsHuman) == Ok(1);
        let is_self = !is_spec && h == me;
        let (_, is_multiplay, is_passive) = inspect_house_country(h);
        let relation = client::get(h, Prop::Relation).ok();
        if !is_self
            && (is_passive || relation == Some(Relation::Neutral as i64))
            && packed == 0
            && offer_r == 0
        {
            continue;
        }
        if !is_multiplay && packed == 0 && offer_r == 0 && !is_human {
            continue;
        }
        num += 1;
        if h == target_house {
            return num;
        }
    }
    (client::get(target_house, Prop::Index).unwrap_or(0).max(0) as u32) + 1
}

/// Checks the player's currently selected battlefield object and updates `INSPECT_*`
/// when an opponent/ally unit (or any combatant's unit while spectating) is selected.
fn refresh_inspected_house(me: House, is_spec: bool) {
    let mut buf = [0i64; 4];
    let mut q = Find::objects().where_prop(Prop::Selected, Op::Eq, 1);
    let Ok((n, _)) = client::find_page(&mut q, &mut buf, 0) else {
        INSPECT_HOUSE.store(NO_HANDLE, Relaxed);
        return;
    };
    if n == 0 {
        INSPECT_HOUSE.store(NO_HANDLE, Relaxed);
        return;
    }
    let Ok(owner_raw) = client::get(Techno(buf[0]), Prop::Owner) else {
        INSPECT_HOUSE.store(NO_HANDLE, Relaxed);
        return;
    };
    let owner = House(owner_raw);
    if owner.is_none() || (!is_spec && owner == me) {
        INSPECT_HOUSE.store(NO_HANDLE, Relaxed);
        return;
    }

    let packed = VAR_PICKED.get_house(owner).unwrap_or(0);
    let offer_r = VAR_OFFER_ROUND.get_house(owner).unwrap_or(0);
    let is_human = client::get(owner, Prop::IsHuman) == Ok(1);
    let (ccode, is_multiplay, is_passive) = inspect_house_country(owner);
    let relation = client::get(owner, Prop::Relation).ok();
    if (is_passive || relation == Some(Relation::Neutral as i64)) && packed == 0 && offer_r == 0 {
        INSPECT_HOUSE.store(NO_HANDLE, Relaxed);
        return;
    }
    if !is_multiplay && !is_human && packed == 0 && offer_r == 0 {
        INSPECT_HOUSE.store(NO_HANDLE, Relaxed);
        return;
    }

    let prev = INSPECT_HOUSE.swap(owner.0, Relaxed);
    if prev != owner.0 {
        let disp_num = house_display_num(owner, me, is_spec);
        INSPECT_DISP_NUM.store(disp_num, Relaxed);
        INSPECT_IS_HUMAN.store(is_human, Relaxed);
        INSPECT_CCODE.store(ccode, Relaxed);
    }
    let is_defeated = client::get(owner, Prop::IsDefeated) == Ok(1);
    let rel_kind = if relation == Some(Relation::Ally as i64) {
        ROW_REL_ALLY
    } else {
        ROW_REL_ENEMY
    };
    INSPECT_REL_FLAGS.store(
        rel_kind | if is_defeated { ROW_FLAG_DEFEATED } else { 0 },
        Relaxed,
    );
}

fn render_target_inspector(now: i32, me: House, is_spec: bool) {
    if EXPANDED.load(Relaxed) || DEBUG_OPEN.load(Relaxed) {
        hide_target_inspector();
        return;
    }

    let dirty = SEL_DIRTY.swap(false, Relaxed);
    let has_target = INSPECT_HOUSE.load(Relaxed) != NO_HANDLE;
    if dirty || (has_target && now - SEL_LAST_POLL.load(Relaxed) >= 15) {
        SEL_LAST_POLL.store(now, Relaxed);
        refresh_inspected_house(me, is_spec);
    }

    let target_raw = INSPECT_HOUSE.load(Relaxed);
    if target_raw == NO_HANDLE {
        hide_target_inspector();
        return;
    }
    let target_house = House(target_raw);

    let packed = VAR_PICKED.get_house(target_house).unwrap_or(0);
    let qprog = VAR_QUEST_PROG.get_house(target_house).unwrap_or(0);
    let last_stand = VAR_LAST_STAND.get_house(target_house).unwrap_or(0) != 0;
    let is_defeated = client::get(target_house, Prop::IsDefeated) == Ok(1);
    let rel_flags = (INSPECT_REL_FLAGS.load(Relaxed) & !ROW_FLAG_DEFEATED)
        | if is_defeated { ROW_FLAG_DEFEATED } else { 0 };
    INSPECT_REL_FLAGS.store(rel_flags, Relaxed);

    let base_y = bottom_right_timer_origin().1 + 4;
    TGT_BG.pos(0, base_y);
    TGT_BG.show(true);

    let disp_num = i64::from(INSPECT_DISP_NUM.load(Relaxed));
    let is_human = INSPECT_IS_HUMAN.load(Relaxed);
    let ccode = INSPECT_CCODE.load(Relaxed);
    let mut title = Line::<64>::new();
    title.text("目标 · ");
    append_intel_owner(&mut title, disp_num, is_human, ccode, rel_flags);
    if (rel_flags & 0x0F) == ROW_REL_ENEMY && (rel_flags & ROW_FLAG_DEFEATED) == 0 && !is_spec {
        title.text(" [敌]");
    }
    TGT_TITLE.pos(0, base_y + 92);
    TGT_TITLE.label(title.as_str());
    TGT_TITLE.show(true);

    let picked = unpack_picked(packed);
    for i in 0..MAX_ROUNDS {
        let sx = TGT_SLOT_XS[i];
        TGT_SLOT_FRAMES[i].pos(sx, base_y + 35);
        TGT_SLOT_FRAMES[i].show(true);
        let aug_id = picked[i];
        if let Some(def) = by_id(aug_id) {
            let qinfo = quest_status(aug_id, qprog);
            let rim_tier = match qinfo {
                Some((_, _, true)) => match def.tier {
                    Tier::Silver => Tier::Gold,
                    _ => Tier::Prismatic,
                },
                _ => def.tier,
            };
            TGT_SLOT_FRAMES[i].art(slot_frame_art(Some(rim_tier)));
            TGT_SLOT_ICONS[i].pos(sx, base_y + 43);
            TGT_SLOT_ICONS[i].art(augment_mini_icon(def.id));
            TGT_SLOT_ICONS[i].show(true);

            if let Some((cur, target, done)) = qinfo {
                if done {
                    TGT_SLOT_QBARS[i].show(false);
                    TGT_SLOT_QLBLS[i].pos(sx, base_y + 37);
                    TGT_SLOT_QLBLS[i].label("★完成");
                    TGT_SLOT_QLBLS[i].show(true);
                } else {
                    let pct = ((i32::from(cur) * 100) / i32::from(target.max(1))).clamp(0, 100);
                    TGT_SLOT_QBARS[i].pos(sx, base_y + 35);
                    TGT_SLOT_QBARS[i].fill(pct);
                    TGT_SLOT_QBARS[i].show(true);
                    let mut ql = Line::<16>::new();
                    ql.num(i64::from(cur)).text("/").num(i64::from(target));
                    TGT_SLOT_QLBLS[i].pos(sx, base_y + 37);
                    TGT_SLOT_QLBLS[i].label(ql.as_str());
                    TGT_SLOT_QLBLS[i].show(true);
                }
            } else {
                TGT_SLOT_QBARS[i].show(false);
                TGT_SLOT_QLBLS[i].show(false);
            }
        } else {
            TGT_SLOT_FRAMES[i].art(slot_frame_art(None));
            TGT_SLOT_ICONS[i].show(false);
            TGT_SLOT_QBARS[i].show(false);
            TGT_SLOT_QLBLS[i].show(false);
        }
    }

    TGT_HINT.pos(0, base_y + 10);
    TGT_HINT.label(if packed == 0 {
        "该阵营尚未激活海克斯"
    } else {
        "悬停图标查看海克斯详情"
    });
    TGT_HINT.show(true);

    // Render target hover tooltip cleanly right above the Target Inspector.
    let hov = HOVERED_TARGET.load(Relaxed);
    if !(200..(200 + MAX_ROUNDS as i32)).contains(&hov) {
        hide_target_tooltip();
        return;
    }
    let s = (hov - 200) as usize;
    let tip_y = base_y + 124;
    let plan = VAR_TIER_PLAN.get().unwrap_or(0);
    let aug_id = picked[s];

    TGT_TIP_BG.pos(0, tip_y);
    TGT_TIP_TITLE.pos(0, tip_y + 86);
    TGT_TIP_TAG.pos(0, tip_y + 66);
    TGT_TIP_DESC1.pos(0, tip_y + 37);
    TGT_TIP_DESC2.pos(0, tip_y + 17);

    if let Some(def) = by_id(aug_id) {
        TGT_TIP_BG.art(tooltip_bg_art(Some(def.tier)));
        TGT_TIP_TITLE.label(def.name);

        let mut tag = Line::<96>::new();
        tag.text("◆ ");
        append_intel_owner(&mut tag, disp_num, is_human, ccode, rel_flags);
        tag.text(" · ")
            .text(tier_name(def.tier))
            .text(" · ")
            .text(def.tag);
        if let Some((cur, target, done)) = quest_status(def.id, qprog) {
            if done {
                tag.text(" · ★已完成");
            } else {
                tag.text(" · ")
                    .num(i64::from(cur))
                    .text("/")
                    .num(i64::from(target));
            }
        } else if def.id == id::G16_LAST_STAND {
            tag.text(if last_stand {
                " · 激活中"
            } else {
                " · 待触发"
            });
        }
        tag.text(" ◆");
        TGT_TIP_TAG.label(tag.as_str());
        let scale = econ_scale();
        let d1 = format_desc_line1(def, scale);
        let d2 = format_desc_line2(def, scale);
        TGT_TIP_DESC1.label(d1.as_str());
        TGT_TIP_DESC2.label(d2.as_str());
    } else {
        let planned_tier = unpack_plan_tier(plan, s);
        TGT_TIP_BG.art(tooltip_bg_art(planned_tier));

        let mut t = Line::<64>::new();
        append_intel_owner(&mut t, disp_num, is_human, ccode, rel_flags);
        if s >= BASE_ROUNDS {
            t.text(" · 扩展槽位 ").num((s + 1) as i64);
            TGT_TIP_TITLE.label(t.as_str());
            TGT_TIP_TAG.label("◆ 扩展槽位 ◆");
            TGT_TIP_DESC1.label("用于承载【命运之轮】额外强化等");
            TGT_TIP_DESC2.label("激活后悬停此处即可查看强化详情");
        } else {
            t.text(" · 第 ").num((s + 1) as i64).text(" 轮");
            TGT_TIP_TITLE.label(t.as_str());
            TGT_TIP_TAG.label("◆ 尚未激活 ◆");
            TGT_TIP_DESC1.label("该阵营尚未选择本轮海克斯强化");
            TGT_TIP_DESC2.label("激活后悬停此处即可查看强化详情");
        }
    }

    TGT_TIP_BG.show(true);
    TGT_TIP_TITLE.show(true);
    TGT_TIP_TAG.show(true);
    TGT_TIP_DESC1.show(true);
    TGT_TIP_DESC2.show(true);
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

    // Case A: Hovering one of our own 4 HUD hex medallions (target in 0..MAX_ROUNDS).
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

            let mut tag = Line::<80>::new();
            tag.text("◆ ")
                .text(tier_name(def.tier))
                .text(" · ")
                .text(def.tag);
            match def.id {
                id::G06_IRON_SUPPORT => {
                    let next = VAR_IRON_NEXT.get_house(me).unwrap_or(0) as i32;
                    if next > now {
                        tag.text(" · 充能 ");
                        append_mmss(&mut tag, next - now);
                    } else {
                        tag.text(" · 已就绪");
                    }
                }
                id::G08_ELITE_PARADROP => {
                    let next = VAR_PARADROP_NEXT.get_house(me).unwrap_or(0) as i32;
                    if next > 0 {
                        tag.text(" · 下次 ");
                        append_mmss(&mut tag, next - now);
                    }
                }
                id::P04_ORBITAL_STRIKE => {
                    let next = VAR_ORBITAL_NEXT.get_house(me).unwrap_or(0) as i32;
                    if next > 0 {
                        tag.text(" · 下次 ");
                        append_mmss(&mut tag, next - now);
                    }
                }
                id::P14_SECRET_PROTOCOL => {
                    let until = VAR_SECRET_UNTIL.get_house(me).unwrap_or(0) as i32;
                    if until > now {
                        tag.text(" · 剩余 ");
                        append_mmss(&mut tag, until - now);
                    }
                }
                id::S17_QUEST_TYCOON
                | id::G18_QUEST_SLAYER
                | id::S22_WAR_LOAN
                | id::G27_QUEST_DEMOLITION
                | id::P26_QUEST_LEGEND_LEGION => {
                    let qp = VAR_QUEST_PROG.get_house(me).unwrap_or(0);
                    if let Some((cur, target, done)) = quest_status(def.id, qp) {
                        if done {
                            tag.text(if def.id == id::S22_WAR_LOAN {
                                " · ★已结清"
                            } else {
                                " · ★已完成"
                            });
                        } else if def.id == id::S22_WAR_LOAN {
                            tag.text(" · 已还 ")
                                .num(i64::from(cur))
                                .text("/")
                                .num(i64::from(target))
                                .text(" 期");
                        } else {
                            tag.text(" · ")
                                .num(i64::from(cur))
                                .text("/")
                                .num(i64::from(target));
                        }
                    }
                }
                id::G16_LAST_STAND => {
                    if VAR_LAST_STAND.get_house(me).unwrap_or(0) != 0 {
                        tag.text(" · 激活中");
                    } else {
                        tag.text(" · 待触发");
                    }
                }
                id::P31_ORBITAL_SUPPLY => {
                    let next = VAR_SUPPLY_NEXT.get_house(me).unwrap_or(0) as i32;
                    if next > now {
                        tag.text(" · 下次 ");
                        append_mmss(&mut tag, next - now);
                    }
                }
                _ => {}
            }
            tag.text(" ◆");
            TOOLTIP_TAG.label(tag.as_str());
            let scale = econ_scale();
            let d1 = format_desc_line1(def, scale);
            let d2 = format_desc_line2(def, scale);
            TOOLTIP_DESC1.label(d1.as_str());
            TOOLTIP_DESC2.label(d2.as_str());
        } else {
            let planned_tier = unpack_plan_tier(plan, i);
            TOOLTIP_BG.art(tooltip_bg_art(planned_tier));

            let offer_round = VAR_OFFER_ROUND.get_house(me).unwrap_or(0) as usize;
            if i >= BASE_ROUNDS {
                let mut title = Line::<64>::new();
                title.text("扩展槽位 · 第 ").num((i + 1) as i64).text(" 槽");
                TOOLTIP_TITLE.label(title.as_str());
                if offer_round == i + 1 {
                    TOOLTIP_TAG.label("◆ 当前可选 ◆");
                    TOOLTIP_DESC1.label("按 F6 或点击顶部金色横幅");
                    TOOLTIP_DESC2.label("立即打开海克斯三选一界面");
                } else {
                    TOOLTIP_TAG.label("◆ 扩展槽位 ◆");
                    TOOLTIP_DESC1.label("用于【命运之轮】额外强化或测试注入");
                    TOOLTIP_DESC2.label("激活后悬停此图标即可查看详情");
                }
            } else {
                let mut title = Line::<64>::new();
                title.text("第 ").num((i + 1) as i64).text(" 轮 · ");
                if let Some(t) = planned_tier {
                    title.text(tier_name(t)).text("海克斯");
                } else {
                    title.text("海克斯强化");
                }
                TOOLTIP_TITLE.label(title.as_str());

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
        }
    } else if (100..200).contains(&target) {
        // Case B: Hovering an All-Players Intel hex medallion (100 + row * MAX_ROUNDS + slot).
        let enc = (target - 100) as usize;
        let r = enc / MAX_ROUNDS;
        let s = enc % MAX_ROUNDS;
        if r >= MAX_INTEL_ROWS || !INTEL_ROWS[r].visible.load(Relaxed) {
            hide_tooltip();
            return;
        }
        let row = &INTEL_ROWS[r];
        let picked = unpack_picked(row.picked_packed.load(Relaxed) as i64);
        let aug_id = picked[s];
        let disp_num = i64::from(row.display_num.load(Relaxed));
        let is_human = row.is_human.load(Relaxed);
        let ccode = row.country_code.load(Relaxed);
        let rel_flags = row.rel_flags.load(Relaxed);

        if let Some(def) = by_id(aug_id) {
            TOOLTIP_BG.art(tooltip_bg_art(Some(def.tier)));
            TOOLTIP_TITLE.label(def.name);

            let mut tag = Line::<96>::new();
            tag.text("◆ ");
            append_intel_owner(&mut tag, disp_num, is_human, ccode, rel_flags);
            tag.text(" · ")
                .text(tier_name(def.tier))
                .text(" · ")
                .text(def.tag);
            if let Some((cur, target, done)) = quest_status(def.id, row.quest_prog.load(Relaxed)) {
                if done {
                    tag.text(if def.id == id::S22_WAR_LOAN {
                        " · ★已结清"
                    } else {
                        " · ★已完成"
                    });
                } else {
                    tag.text(" · ")
                        .num(i64::from(cur))
                        .text("/")
                        .num(i64::from(target));
                }
            }
            tag.text(" ◆");
            TOOLTIP_TAG.label(tag.as_str());
            let scale = econ_scale();
            let d1 = format_desc_line1(def, scale);
            let d2 = format_desc_line2(def, scale);
            TOOLTIP_DESC1.label(d1.as_str());
            TOOLTIP_DESC2.label(d2.as_str());
        } else {
            let planned_tier = unpack_plan_tier(plan, s);
            TOOLTIP_BG.art(tooltip_bg_art(planned_tier));

            let mut title = Line::<64>::new();
            append_intel_owner(&mut title, disp_num, is_human, ccode, rel_flags);
            if s >= BASE_ROUNDS {
                title.text(" · 扩展槽位 ").num((s + 1) as i64);
                TOOLTIP_TITLE.label(title.as_str());
                TOOLTIP_TAG.label("◆ 扩展槽位 ◆");
                TOOLTIP_DESC1.label("用于承载【命运之轮】额外强化等");
                TOOLTIP_DESC2.label("激活后悬停此处即可查看强化详情");
            } else {
                title.text(" · 第 ").num((s + 1) as i64).text(" 轮");
                TOOLTIP_TITLE.label(title.as_str());
                TOOLTIP_TAG.label("◆ 尚未激活 ◆");
                TOOLTIP_DESC1.label("该阵营尚未选择本轮海克斯强化");
                TOOLTIP_DESC2.label("激活后悬停此处即可查看强化详情");
            }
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

fn ini_truthy(val: &str) -> bool {
    matches!(
        val.trim_ascii().as_bytes().first(),
        Some(b'y' | b'Y' | b't' | b'T' | b'1')
    )
}

fn country_label(code: u32) -> &'static str {
    match code {
        1 => "美国",
        2 => "韩国",
        3 => "法国",
        4 => "德国",
        5 => "英国",
        6 => "苏联",
        7 => "古巴",
        8 => "利比亚",
        9 => "伊拉克",
        10 => "尤里",
        11 => "盟军",
        12 => "苏军",
        _ => "",
    }
}

fn country_code_from_name(name: &str) -> u32 {
    if name.eq_ignore_ascii_case("Americans") || name.eq_ignore_ascii_case("America") {
        1
    } else if name.eq_ignore_ascii_case("Alliance") || name.eq_ignore_ascii_case("Korea") {
        2
    } else if name.eq_ignore_ascii_case("French") || name.eq_ignore_ascii_case("France") {
        3
    } else if name.eq_ignore_ascii_case("Germans") || name.eq_ignore_ascii_case("Germany") {
        4
    } else if name.eq_ignore_ascii_case("British") || name.eq_ignore_ascii_case("GreatBritain") {
        5
    } else if name.eq_ignore_ascii_case("Russians")
        || name.eq_ignore_ascii_case("Russia")
        || name.eq_ignore_ascii_case("USSR")
    {
        6
    } else if name.eq_ignore_ascii_case("Confederation") || name.eq_ignore_ascii_case("Cuba") {
        7
    } else if name.eq_ignore_ascii_case("Africans") || name.eq_ignore_ascii_case("Libya") {
        8
    } else if name.eq_ignore_ascii_case("Arabs") || name.eq_ignore_ascii_case("Iraq") {
        9
    } else if name.eq_ignore_ascii_case("YuriCountry") || name.eq_ignore_ascii_case("Yuri") {
        10
    } else {
        0
    }
}

fn inspect_house_country(h: House) -> (u32, bool, bool) {
    let mut empty_slot = None;
    for i in 0..ALL_HOUSES_CAP {
        let cached_h = COUNTRY_CACHE_HANDLE[i].load(Relaxed);
        if cached_h == h.0 {
            let data = COUNTRY_CACHE_DATA[i].load(Relaxed);
            if (data & (1 << 16)) != 0 {
                return (data & 0xFF, (data & (1 << 8)) != 0, (data & (1 << 9)) != 0);
            }
        } else if empty_slot.is_none() && cached_h == NO_HANDLE {
            empty_slot = Some(i);
        }
    }

    let Ok(raw) = client::get(h, Prop::Country) else {
        return (0, false, false);
    };
    let mut name_buf = [0u8; 48];
    let Ok(cname) = client::name_of(NameKind::Country, TypeRef(raw).id(), &mut name_buf) else {
        return (0, false, false);
    };
    let cname = cname.trim_ascii();
    let res = if cname.eq_ignore_ascii_case("Neutral")
        || cname.eq_ignore_ascii_case("Special")
        || cname.eq_ignore_ascii_case("Civilian")
    {
        (0, false, true)
    } else {
        let mut val_buf = [0u8; 32];
        let is_passive = client::rules_get(cname, "MultiplayPassive", &mut val_buf)
            .map(ini_truthy)
            .unwrap_or(false);
        let is_multiplay = client::rules_get(cname, "Multiplay", &mut val_buf)
            .map(ini_truthy)
            .unwrap_or(false);

        let mut code = country_code_from_name(cname);
        if code == 0 {
            if let Ok(side) = client::rules_get(cname, "Side", &mut val_buf) {
                let side = side.trim_ascii();
                if side.eq_ignore_ascii_case("GDI") {
                    code = 11;
                } else if side.eq_ignore_ascii_case("Nod") {
                    code = 12;
                } else if side.eq_ignore_ascii_case("ThirdSide") {
                    code = 10;
                }
            }
        }
        (code, is_multiplay, is_passive)
    };

    if let Some(i) = empty_slot {
        let packed = (res.0 & 0xFF)
            | (u32::from(res.1) << 8)
            | (u32::from(res.2) << 9)
            | (1u32 << 16);
        COUNTRY_CACHE_HANDLE[i].store(h.0, Relaxed);
        COUNTRY_CACHE_DATA[i].store(packed, Relaxed);
    }
    res
}

fn append_intel_owner<const N: usize>(
    out: &mut Line<N>,
    disp_num: i64,
    is_human: bool,
    country_code: u32,
    rel_flags: u32,
) {
    let rel = rel_flags & 0x0F;
    let defeated = (rel_flags & ROW_FLAG_DEFEATED) != 0;
    let cname = country_label(country_code);

    if rel == ROW_REL_SELF {
        if !cname.is_empty() {
            out.text("我·").text(cname);
        } else {
            out.text("P").num(disp_num).text("(我)");
        }
    } else {
        out.text(if is_human { "P" } else { "AI" }).num(disp_num);
        if !cname.is_empty() {
            out.text("·").text(cname);
        }
    }

    if defeated {
        out.text("[亡]");
    } else if rel == ROW_REL_ALLY {
        out.text("[友]");
    }
}

fn intel_row_bg_art(rel_flags: u32) -> &'static str {
    if (rel_flags & ROW_FLAG_DEFEATED) != 0 {
        "hex_intel_row_defeated.png"
    } else {
        match rel_flags & 0x0F {
            ROW_REL_SELF => "hex_intel_row_self.png",
            ROW_REL_ALLY => "hex_intel_row_ally.png",
            _ => "hex_intel_row.png",
        }
    }
}

/// Fetches every house in the match across all `find_page` pages (handles 32-player
/// maps where Neutral/Special/Observer push combatant count past a single 32-slot page).
fn collect_all_houses(out: &mut [i64; ALL_HOUSES_CAP]) -> usize {
    let mut q = Find::houses();
    let mut count = 0usize;
    let mut after = 0i64;
    for _ in 0..8 {
        if count >= out.len() {
            break;
        }
        let Ok((n, next)) = client::find_page(&mut q, &mut out[count..], after) else {
            break;
        };
        count += n;
        if next == 0 || n == 0 {
            break;
        }
        after = next;
    }
    count
}

#[derive(Clone, Copy)]
struct EligibleHouse {
    house: House,
    packed: i64,
    is_human: bool,
    is_self: bool,
    country_code: u32,
    relation: Option<i64>,
}

impl EligibleHouse {
    const EMPTY: Self = Self {
        house: House(NO_HANDLE),
        packed: 0,
        is_human: false,
        is_self: false,
        country_code: 0,
        relation: None,
    };
}

fn refresh_intel_rows(me: House, is_spec: bool) {
    let mut houses = [0i64; ALL_HOUSES_CAP];
    let count = collect_all_houses(&mut houses);
    if count == 0 {
        return;
    }

    // Match the exact row ordering of the in-game Diplomacy / Kills dialog
    // (`diplomacy.rs::house_for_row`): row 0 is always the local player,
    // swapped with house index 0; all other houses remain in `houses.order()`.
    if !is_spec && !me.is_none() {
        if let Some(pos) = houses[..count].iter().position(|&raw| House(raw) == me) {
            if pos > 0 {
                houses.swap(0, pos);
            }
        }
    }

    let mut eligible = [EligibleHouse::EMPTY; MAX_HOUSES];
    let mut total = 0usize;
    for &raw in &houses[..count] {
        if total >= MAX_HOUSES {
            break;
        }
        let h = House(raw);
        let packed = VAR_PICKED.get_house(h).unwrap_or(0);
        let offer_r = VAR_OFFER_ROUND.get_house(h).unwrap_or(0);
        let is_human = client::get(h, Prop::IsHuman) == Ok(1);
        let is_self = !is_spec && h == me;
        let (country_code, is_multiplay, is_passive) = inspect_house_country(h);
        let relation = client::get(h, Prop::Relation).ok();

        if !is_self
            && (is_passive || relation == Some(Relation::Neutral as i64))
            && packed == 0
            && offer_r == 0
        {
            continue;
        }
        if !is_multiplay && packed == 0 && offer_r == 0 && !is_human {
            continue;
        }

        eligible[total] = EligibleHouse {
            house: h,
            packed,
            is_human,
            is_self,
            country_code,
            relation,
        };
        total += 1;
    }

    let total_pages = total.div_ceil(MAX_INTEL_ROWS).max(1);
    INTEL_TOTAL_PAGES.store(total_pages as u32, Relaxed);
    let mut page = INTEL_PAGE.load(Relaxed) as usize;
    if page >= total_pages {
        page = total_pages - 1;
        INTEL_PAGE.store(page as u32, Relaxed);
    }

    let start = page * MAX_INTEL_ROWS;
    let end = (start + MAX_INTEL_ROWS).min(total);
    let shown = end.saturating_sub(start);

    for (row_idx, entry) in eligible[start..end].iter().enumerate() {
        let h = entry.house;
        let is_defeated = client::get(h, Prop::IsDefeated) == Ok(1);
        let rel_kind = if entry.is_self {
            ROW_REL_SELF
        } else if entry.relation == Some(Relation::Ally as i64) {
            ROW_REL_ALLY
        } else {
            ROW_REL_ENEMY
        };
        let rel_flags = rel_kind | if is_defeated { ROW_FLAG_DEFEATED } else { 0 };
        let disp_num = (start + row_idx + 1) as u32;

        let picked = unpack_picked(entry.packed);
        let qprog = VAR_QUEST_PROG.get_house(h).unwrap_or(0);
        let row = &INTEL_ROWS[row_idx];
        row.display_num.store(disp_num, Relaxed);
        row.is_human.store(entry.is_human, Relaxed);
        row.country_code.store(entry.country_code, Relaxed);
        row.rel_flags.store(rel_flags, Relaxed);
        row.picked_packed.store(entry.packed as u64, Relaxed);
        row.quest_prog.store(qprog, Relaxed);
        row.visible.store(true, Relaxed);

        let mut lbl = Line::<40>::new();
        append_intel_owner(
            &mut lbl,
            i64::from(disp_num),
            entry.is_human,
            entry.country_code,
            rel_flags,
        );
        row.label.label(lbl.as_str());
        row.bg.art(intel_row_bg_art(rel_flags));
        row.bg.show(true);
        row.label.show(true);

        for s in 0..MAX_ROUNDS {
            row.frames[s].show(true);
            if let Some(def) = by_id(picked[s]) {
                let rim_tier = match quest_status(def.id, qprog) {
                    Some((_, _, true)) => match def.tier {
                        Tier::Silver => Tier::Gold,
                        _ => Tier::Prismatic,
                    },
                    _ => def.tier,
                };
                row.frames[s].art(intel_slot_frame_art(Some(rim_tier)));
                row.icons[s].art(augment_micro_icon(def.id));
                row.icons[s].show(true);
            } else {
                row.frames[s].art(intel_slot_frame_art(None));
                row.icons[s].show(false);
            }
        }
    }

    for r in shown..MAX_INTEL_ROWS {
        INTEL_ROWS[r].hide();
    }

    let empty = total == 0;
    INTEL_EMPTY_BG.show(empty);
    INTEL_EMPTY_TXT.show(empty);

    if total_pages > 1 {
        let mut pg = Line::<32>::new();
        pg.num((page + 1) as i64)
            .text("/")
            .num(total_pages as i64)
            .text(" · ")
            .num(total as i64)
            .text("家");
        INTEL_PAGER_BG.show(true);
        INTEL_PREV_BTN.button(true, true);
        INTEL_NEXT_BTN.button(true, true);
        INTEL_PAGE_LBL.label(pg.as_str());
        INTEL_PAGE_LBL.show(true);
    } else {
        INTEL_PAGER_BG.show(false);
        INTEL_PREV_BTN.button(false, false);
        INTEL_NEXT_BTN.button(false, false);
        INTEL_PAGE_LBL.show(false);
    }
}

fn hide_debug_picker() {
    DBG_BG.show(false);
    DBG_TITLE.show(false);
    DBG_TAB_SILVER.button(false, false);
    DBG_TAB_GOLD.button(false, false);
    DBG_TAB_PRISM.button(false, false);
    DBG_TARGET_BTN.button(false, false);
    DBG_DRAFT_BTN.button(false, false);
    DBG_CLOSE_BTN.button(false, false);
    DBG_PREV_BTN.button(false, false);
    DBG_NEXT_BTN.button(false, false);
    DBG_PAGE_LBL.show(false);
    for btn in &DBG_GRID {
        btn.button(false, false);
    }
    DBG_DESC1.show(false);
    DBG_DESC2.show(false);
    DEBUG_HOVERED.store(-1, Relaxed);
}

fn is_single_player_client(me: House, is_spec: bool) -> bool {
    if is_spec || me.is_none() {
        return false;
    }
    let mut houses = [0i64; ALL_HOUSES_CAP];
    let count = collect_all_houses(&mut houses);
    if count == 0 {
        return false;
    }
    let mut humans = 0usize;
    for &raw in &houses[..count] {
        if client::get(House(raw), Prop::IsHuman) == Ok(1) {
            humans += 1;
        }
    }
    humans == 1
}

fn collect_debug_targets(me: House, out: &mut [House; MAX_HOUSES]) -> usize {
    let mut houses = [0i64; ALL_HOUSES_CAP];
    let count = collect_all_houses(&mut houses);
    if count == 0 {
        return 0;
    }
    if let Some(pos) = houses[..count].iter().position(|&raw| House(raw) == me) {
        if pos > 0 {
            houses.swap(0, pos);
        }
    }
    let mut n = 0usize;
    for &raw in &houses[..count] {
        if n >= out.len() {
            break;
        }
        let h = House(raw);
        let is_self = h == me;
        let is_human = client::get(h, Prop::IsHuman) == Ok(1);
        let (_, is_multiplay, is_passive) = inspect_house_country(h);
        let relation = client::get(h, Prop::Relation).ok();
        if !is_self && (is_passive || relation == Some(Relation::Neutral as i64)) {
            continue;
        }
        if !is_multiplay && !is_human {
            continue;
        }
        if client::get(h, Prop::IsDefeated) == Ok(1) {
            continue;
        }
        out[n] = h;
        n += 1;
    }
    n
}

fn render_debug_picker(me: House, is_spec: bool) {
    if !DEBUG_OPEN.load(Relaxed) {
        hide_debug_picker();
        return;
    }
    if !is_single_player_client(me, is_spec) {
        DEBUG_OPEN.store(false, Relaxed);
        hide_debug_picker();
        return;
    }

    let mut targets = [House(NO_HANDLE); MAX_HOUSES];
    let tcount = collect_debug_targets(me, &mut targets);
    if tcount == 0 {
        hide_debug_picker();
        return;
    }
    let ord = (DEBUG_TARGET_ORD.load(Relaxed) as usize) % tcount;
    DEBUG_TARGET_ORD.store(ord as u32, Relaxed);
    let target_house = targets[ord];
    let target_idx = client::get(target_house, Prop::Index).unwrap_or(0).max(0) as u32;
    DEBUG_TARGET_HOUSE_IDX.store(target_idx, Relaxed);

    let target_is_self = target_house == me;
    let target_is_human = client::get(target_house, Prop::IsHuman) == Ok(1);
    let (target_ccode, _, _) = inspect_house_country(target_house);
    let target_rel = if target_is_self {
        ROW_REL_SELF
    } else if client::get(target_house, Prop::Relation) == Ok(Relation::Ally as i64) {
        ROW_REL_ALLY
    } else {
        ROW_REL_ENEMY
    };
    let mut tgt_lbl = Line::<40>::new();
    tgt_lbl.text("目标:");
    append_intel_owner(
        &mut tgt_lbl,
        (ord + 1) as i64,
        target_is_human,
        target_ccode,
        target_rel,
    );

    let sel_tier_u8 = DEBUG_TIER.load(Relaxed) as u8;
    let sel_tier = Tier::from_u8(sel_tier_u8).unwrap_or(Tier::Prismatic);

    DBG_BG.show(true);
    DBG_TITLE.show(true);
    DBG_TAB_SILVER.label(if sel_tier == Tier::Silver { "▶白银(25)" } else { "白银 (25)" });
    DBG_TAB_SILVER.button(true, true);
    DBG_TAB_GOLD.label(if sel_tier == Tier::Gold { "▶黄金(28)" } else { "黄金 (28)" });
    DBG_TAB_GOLD.button(true, true);
    DBG_TAB_PRISM.label(if sel_tier == Tier::Prismatic { "▶棱彩(30)" } else { "棱彩 (30)" });
    DBG_TAB_PRISM.button(true, true);
    DBG_TARGET_BTN.label(tgt_lbl.as_str());
    DBG_TARGET_BTN.button(true, tcount > 1);
    DBG_DRAFT_BTN.button(true, true);
    DBG_CLOSE_BTN.button(true, true);

    let owned_mask = mask_from_picked(VAR_PICKED.get_house(target_house).unwrap_or(0));

    let mut tier_total = 0usize;
    for def in &AUGMENTS {
        if def.tier == sel_tier {
            tier_total += 1;
        }
    }
    let total_pages = tier_total.div_ceil(DBG_GRID_SLOTS).max(1);
    DEBUG_TOTAL_PAGES.store(total_pages as u32, Relaxed);
    let page = (DEBUG_PAGE.load(Relaxed) as usize).min(total_pages - 1);
    DEBUG_PAGE.store(page as u32, Relaxed);
    let skip = page * DBG_GRID_SLOTS;

    let mut seen = 0usize;
    let mut slot = 0usize;
    for def in &AUGMENTS {
        if def.tier != sel_tier {
            continue;
        }
        if seen < skip {
            seen += 1;
            continue;
        }
        seen += 1;
        if slot >= DBG_GRID_SLOTS {
            break;
        }
        DEBUG_SLOT_IDS[slot].store(u32::from(def.id), Relaxed);
        let already = owned_mask.has(def.id);
        let mut lbl = Line::<48>::new();
        lbl.text(def.name);
        match def.faction {
            Faction::Allied => {
                lbl.text("(盟)");
            }
            Faction::Soviet => {
                lbl.text("(苏)");
            }
            Faction::Yuri => {
                lbl.text("(尤)");
            }
            Faction::Any => {}
        }
        if already {
            lbl.text(" [已有]");
        } else {
            lbl.text(" · ").text(def.tag);
        }
        DBG_GRID[slot].label(lbl.as_str());
        DBG_GRID[slot].button(true, !already);
        slot += 1;
    }
    for s in slot..DBG_GRID_SLOTS {
        DEBUG_SLOT_IDS[s].store(0, Relaxed);
        DBG_GRID[s].button(false, false);
    }

    if total_pages > 1 {
        DBG_PREV_BTN.button(true, true);
        DBG_NEXT_BTN.button(true, true);
        let mut pl = Line::<16>::new();
        pl.num((page + 1) as i64)
            .text("/")
            .num(total_pages as i64);
        DBG_PAGE_LBL.label(pl.as_str());
        DBG_PAGE_LBL.show(true);
    } else {
        DBG_PREV_BTN.button(false, false);
        DBG_NEXT_BTN.button(false, false);
        DBG_PAGE_LBL.show(false);
    }

    let hov = DEBUG_HOVERED.load(Relaxed);
    let hovered_def = if hov >= 0 && (hov as usize) < DBG_GRID_SLOTS {
        by_id(DEBUG_SLOT_IDS[hov as usize].load(Relaxed) as u8)
    } else {
        None
    };
    if let Some(def) = hovered_def {
        let scale = econ_scale();
        let line1 = format_desc_line1(def, scale);
        let line2 = format_desc_line2(def, scale);
        let mut d1 = Line::<128>::new();
        d1.text("【")
            .text(def.name)
            .text("】 ")
            .text(line1.as_str());
        DBG_DESC1.label(d1.as_str());
        DBG_DESC2.label(line2.as_str());
    } else {
        DBG_DESC1.label("点击任意海克斯立即生效 · 点「立即三选一」按当前品质直接弹出三选一");
        DBG_DESC2.label("点击「目标」可切换为电脑 AI 注入海克斯 · 多人联机自动禁用");
    }
    DBG_DESC1.show(true);
    DBG_DESC2.show(true);
}

// ------------------------------------------------------------------ Events

fn on_hover(e: &ClientEventRecord) {
    let node = e.node();
    let entered = e.value != 0;
    for (idx, btn) in DBG_GRID.iter().enumerate() {
        if btn.is(node) {
            let code = idx as i32;
            if entered {
                DEBUG_HOVERED.store(code, Relaxed);
            } else if DEBUG_HOVERED.load(Relaxed) == code {
                DEBUG_HOVERED.store(-1, Relaxed);
            }
            return;
        }
    }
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
    for (idx, frame) in TGT_SLOT_FRAMES.iter().enumerate() {
        if frame.is(node) {
            let code = 200 + idx as i32;
            if entered {
                HOVERED_TARGET.store(code, Relaxed);
            } else if HOVERED_TARGET.load(Relaxed) == code {
                HOVERED_TARGET.store(-1, Relaxed);
            }
            return;
        }
    }
}

fn on_selection_changed(_e: &ClientEventRecord) {
    SEL_DIRTY.store(true, Relaxed);
}

fn on_click(e: &ClientEventRecord) {
    let node = e.node();
    if DBG_CLOSE_BTN.is(node) {
        DEBUG_OPEN.store(false, Relaxed);
        return;
    }
    if DBG_TAB_SILVER.is(node) {
        DEBUG_TIER.store(Tier::Silver as u32, Relaxed);
        DEBUG_PAGE.store(0, Relaxed);
        DEBUG_HOVERED.store(-1, Relaxed);
        return;
    }
    if DBG_TAB_GOLD.is(node) {
        DEBUG_TIER.store(Tier::Gold as u32, Relaxed);
        DEBUG_PAGE.store(0, Relaxed);
        DEBUG_HOVERED.store(-1, Relaxed);
        return;
    }
    if DBG_TAB_PRISM.is(node) {
        DEBUG_TIER.store(Tier::Prismatic as u32, Relaxed);
        DEBUG_PAGE.store(0, Relaxed);
        DEBUG_HOVERED.store(-1, Relaxed);
        return;
    }
    if DBG_PREV_BTN.is(node) {
        let total = DEBUG_TOTAL_PAGES.load(Relaxed).max(1);
        let cur = DEBUG_PAGE.load(Relaxed);
        let next = if cur == 0 { total - 1 } else { cur - 1 };
        DEBUG_PAGE.store(next, Relaxed);
        DEBUG_HOVERED.store(-1, Relaxed);
        return;
    }
    if DBG_NEXT_BTN.is(node) {
        let total = DEBUG_TOTAL_PAGES.load(Relaxed).max(1);
        let cur = DEBUG_PAGE.load(Relaxed);
        DEBUG_PAGE.store((cur + 1) % total, Relaxed);
        DEBUG_HOVERED.store(-1, Relaxed);
        return;
    }
    if DBG_TARGET_BTN.is(node) {
        let cur = DEBUG_TARGET_ORD.load(Relaxed);
        DEBUG_TARGET_ORD.store(cur.wrapping_add(1), Relaxed);
        return;
    }
    if DBG_DRAFT_BTN.is(node) {
        let tier = DEBUG_TIER.load(Relaxed) as u8;
        let _ = Client::send_message(&[msg::OP_DEBUG_TRIGGER_ROUND, tier, 0]);
        DEBUG_OPEN.store(false, Relaxed);
        return;
    }
    for (idx, btn) in DBG_GRID.iter().enumerate() {
        if btn.is(node) {
            let aug_id = DEBUG_SLOT_IDS[idx].load(Relaxed) as u8;
            if aug_id != 0 {
                let target_idx = DEBUG_TARGET_HOUSE_IDX.load(Relaxed) as u8;
                let _ = Client::send_message(&[msg::OP_DEBUG_GRANT, target_idx, aug_id]);
            }
            return;
        }
    }
    if BADGE_BTN.is(node) || MINIMIZE_BTN.is(node) {
        let cur = EXPANDED.load(Relaxed);
        EXPANDED.store(!cur, Relaxed);
        if !cur {
            DEBUG_OPEN.store(false, Relaxed);
        }
        return;
    }
    if INTEL_BTN.is(node) {
        let cur = INTEL_OPEN.load(Relaxed);
        INTEL_OPEN.store(!cur, Relaxed);
        return;
    }
    if INTEL_PREV_BTN.is(node) {
        let total = INTEL_TOTAL_PAGES.load(Relaxed).max(1);
        let cur = INTEL_PAGE.load(Relaxed);
        let next = if cur == 0 { total - 1 } else { cur - 1 };
        INTEL_PAGE.store(next, Relaxed);
        if (100..200).contains(&HOVERED_TARGET.load(Relaxed)) {
            HOVERED_TARGET.store(-1, Relaxed);
        }
        return;
    }
    if INTEL_NEXT_BTN.is(node) {
        let total = INTEL_TOTAL_PAGES.load(Relaxed).max(1);
        let cur = INTEL_PAGE.load(Relaxed);
        let next = (cur + 1) % total;
        INTEL_PAGE.store(next, Relaxed);
        if (100..200).contains(&HOVERED_TARGET.load(Relaxed)) {
            HOVERED_TARGET.store(-1, Relaxed);
        }
        return;
    }
    for (idx, card) in CARDS.iter().enumerate() {
        if card.card_btn.is(node) {
            send_pick(idx as u8);
            return;
        }
        if card.reroll_btn.is(node) {
            send_reroll(idx as u8);
            return;
        }
    }
}

fn on_hotkey(e: &ClientEventRecord) {
    let id = e.id;
    if id == HK_DEBUG.load(Relaxed) {
        let me = Client::viewer();
        let is_spec = Client::is_spectator() || me.is_none();
        if is_single_player_client(me, is_spec) {
            let next = !DEBUG_OPEN.load(Relaxed);
            DEBUG_OPEN.store(next, Relaxed);
            if next {
                EXPANDED.store(false, Relaxed);
            }
        }
        return;
    }
    if id == HK_TOGGLE.load(Relaxed) {
        let me = Client::viewer();
        if !me.is_none() && VAR_OFFER_ROUND.get_house(me).unwrap_or(0) > 0 {
            let cur = EXPANDED.load(Relaxed);
            EXPANDED.store(!cur, Relaxed);
            if !cur {
                DEBUG_OPEN.store(false, Relaxed);
            }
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
    } else if id == HK_PICK4.load(Relaxed) {
        send_pick(3);
    } else if id == HK_PICK5.load(Relaxed) {
        send_pick(4);
    } else if id == HK_REROLL1.load(Relaxed) {
        send_reroll(0);
    } else if id == HK_REROLL2.load(Relaxed) {
        send_reroll(1);
    } else if id == HK_REROLL3.load(Relaxed) {
        send_reroll(2);
    }
}

fn on_notify(e: &ClientEventRecord) {
    let data = e.data();
    if NOTIFY_OFFER.is(e) && data.len() >= 2 {
        let round_num = data[0];
        LAST_SEEN_ROUND.store(i32::from(round_num), Relaxed);
        PENDING_LOCK_ROUND.store(0, Relaxed);
        DEBUG_OPEN.store(false, Relaxed);
        EXPANDED.store(true, Relaxed);
        let _ = Local::play_speech("EVA_NewConstructionOptions");
        let tier = Tier::from_u8(data[1]).unwrap_or(Tier::Silver);
        let mut msg_line = Line::<128>::new();
        if usize::from(round_num) > BASE_ROUNDS {
            msg_line
                .text("海克斯强化：额外奖励轮【")
                .text(tier_name(tier))
                .text("】已到达！");
        } else {
            msg_line
                .text("海克斯强化：第 ")
                .num(i64::from(round_num))
                .text(" 轮【")
                .text(tier_name(tier))
                .text("】已到达！");
        }
        let _ = Local::show_message(msg_line.as_str(), 0);
    } else if NOTIFY_PICKED.is(e) && data.len() >= 3 {
        let mode = data[2];
        if mode < 2 {
            let me = Client::viewer();
            let golden = !me.is_none() && VAR_GOLDEN_STATE.get_house(me).unwrap_or(0) & 0xFF != 0;
            EXPANDED.store(golden, Relaxed);
            PENDING_LOCK_ROUND.store(0, Relaxed);
        }
        let _ = Local::play_speech("EVA_UnitReady");
        if data[1] == id::P29_WHEEL_OF_FATE && data.len() >= 5 {
            let sub0 = by_id(data[3]);
            let sub1 = by_id(data[4]);
            let mut msg_line = Line::<160>::new();
            match mode {
                2 => {
                    msg_line.text("【测试】命运之轮激活：");
                }
                3 => {
                    msg_line.text("【测试】已为电脑 AI 触发命运之轮：");
                }
                _ => {
                    msg_line.text("命运之轮随机激活：");
                }
            }
            if let Some(d0) = sub0 {
                msg_line.text("【").text(d0.name).text("】");
            }
            if let Some(d1) = sub1 {
                if sub0.is_some() {
                    msg_line.text(" + ");
                }
                msg_line.text("【").text(d1.name).text("】");
            }
            if sub0.is_none() && sub1.is_none() {
                msg_line.text("卡池耗尽补贴 $4000");
            }
            let _ = Local::show_message(msg_line.as_str(), 0);
        } else if let Some(def) = by_id(data[1]) {
            let mut msg_line = Line::<128>::new();
            match mode {
                2 => {
                    msg_line.text("【测试】已立即激活海克斯【").text(def.name).text("】");
                }
                3 => {
                    msg_line.text("【测试】已为电脑 AI 注入海克斯【").text(def.name).text("】");
                }
                _ => {
                    msg_line.text("已激活海克斯【").text(def.name).text("】");
                    if mode != 0 {
                        msg_line.text("（超时自动选择）");
                    }
                }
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
        let speech = match aug_id {
            id::G06_IRON_SUPPORT => "EVA_IronCurtainReady",
            id::P04_ORBITAL_STRIKE => "EVA_LightningStormCreated",
            _ => "EVA_ReinforcementsHaveArrived",
        };
        let _ = Local::play_speech(speech);
        let mut msg_line = Line::<160>::new();
        match aug_id {
            id::G06_IRON_SUPPORT => {
                msg_line.text("紧急铁幕支援：免费铁幕装置已补充就绪！");
            }
            id::P04_ORBITAL_STRIKE => {
                msg_line
                    .text("天基打击：已对 ")
                    .num(count)
                    .text(" 处视野内敌方野战部队发动轨道轰炸 @ (")
                    .num(i64::from(cx))
                    .text(", ")
                    .num(i64::from(cy))
                    .text(")！");
            }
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
            id::G09_AIR_SUPREMACY => {
                msg_line
                    .text("制空霸权：")
                    .num(count)
                    .text(" 单位老兵空中增援已抵达基地！");
            }
            id::S05_RECON_COMMAND => {
                msg_line
                    .text("前线侦察令：")
                    .num(count)
                    .text(" 辆快速侦察载具已抵达基地！");
            }
            id::P09_PSYCHIC_OVERCLOCK => {
                msg_line
                    .text("心灵超频：复制人/尤里X/心控塔双倍心控，脑车超过 6 个单位才过载！(获赠 1 名尤里复制人)");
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
            id::P14_SECRET_PROTOCOL => {
                msg_line
                    .text("秘密科技协议：")
                    .num(count)
                    .text(" 辆跨阵营三星顶级重坦已空降 @ (")
                    .num(i64::from(cx))
                    .text(", ")
                    .num(i64::from(cy))
                    .text(")，8 分钟全阵营科技解锁！");
            }
            id::S14_WAR_INSURANCE => {
                msg_line
                    .text("战争保险：紧急基地车已空投就位 @ (")
                    .num(i64::from(cx))
                    .text(", ")
                    .num(i64::from(cy))
                    .text(")！");
            }
            id::G19_NAVAL_SUPREMACY => {
                msg_line
                    .text("海上霸主：")
                    .num(count)
                    .text(" 艘老兵主力舰已抵达船坞 @ (")
                    .num(i64::from(cx))
                    .text(", ")
                    .num(i64::from(cy))
                    .text(")！");
            }
            id::G21_IFV_ARMOR => {
                msg_line
                    .text("多功能装甲：")
                    .num(count)
                    .text(" 辆老兵多功能步兵车已抵达基地！");
            }
            id::G36_GATTLING_OVERDRIVE => {
                msg_line
                    .text("盖特超频：")
                    .num(count)
                    .text(" 辆老兵盖特坦克已抵达基地！");
            }
            id::P20_IRON_HIVE => {
                msg_line
                    .text("钢铁母巢：战车工厂免费产出 ")
                    .num(count)
                    .text(" 辆主战坦克！");
            }
            id::P31_ORBITAL_SUPPLY => match count {
                1 => {
                    msg_line.text("轨道补给：升级箱抵达！前线最多 3 个战斗单位直接升 1 级！");
                }
                2 => {
                    msg_line.text("轨道补给：强化箱抵达！前线最多 6 个战斗单位满血并永久攻防 +25%！");
                }
                _ => {
                    msg_line
                        .text("轨道补给：原版金钱箱抵达，获得 +$")
                        .num(i64::from(cx))
                        .text("！");
                }
            },
            _ => return,
        }
        let _ = Local::show_message(msg_line.as_str(), 0);
    } else if NOTIFY_QUEST_DONE.is(e) && data.len() >= 2 {
        let hidx = data[0];
        let aug_id = data[1];
        let _ = Local::play_speech("EVA_UnitPromoted");
        if let Some(def) = by_id(aug_id) {
            let mut msg_line = Line::<160>::new();
            msg_line
                .text("★ 海克斯任务完成：阵营 #")
                .num(i64::from(hidx) + 1)
                .text(" 达成了【")
                .text(def.name)
                .text("】！");
            let _ = Local::show_message(msg_line.as_str(), 0);
        }
    } else if NOTIFY_MISS.is(e) && !data.is_empty() {
        let count = usize::from(data[0]).min(16);
        let now = client::frame();
        for i in 0..count {
            let off = 1 + i * 8;
            if off + 8 > data.len() {
                break;
            }
            let raw = i64::from_le_bytes([
                data[off],
                data[off + 1],
                data[off + 2],
                data[off + 3],
                data[off + 4],
                data[off + 5],
                data[off + 6],
                data[off + 7],
            ]);
            spawn_miss_popup(raw, now);
        }
    }
}

fn spawn_miss_popup(anchor: i64, now: i32) {
    if anchor == NO_HANDLE {
        return;
    }
    let idx = (MISS_CURSOR.fetch_add(1, Relaxed) as usize) % MISS_POOL_CAP;
    let node = MISS_NODES[idx].get();
    if node.is_none() {
        return;
    }
    MISS_ANCHOR[idx].store(anchor, Relaxed);
    MISS_START[idx].store(now, Relaxed);
    MISS_EXPIRE[idx].store(now + MISS_DURATION_FRAMES, Relaxed);
    let _ = node.set(Prop::Anchor, anchor);
    let _ = node.set(Prop::X, 0);
    let _ = node.set(Prop::Y, -18);
    let _ = node.set_visible(true);
}

fn render_miss_popups(now: i32) {
    for i in 0..MISS_POOL_CAP {
        let anchor = MISS_ANCHOR[i].load(Relaxed);
        if anchor == NO_HANDLE {
            continue;
        }
        let node = MISS_NODES[i].get();
        let exp = MISS_EXPIRE[i].load(Relaxed);
        let alive = now < exp && client::get(Techno(anchor), Prop::Health).is_ok();
        if !alive {
            MISS_ANCHOR[i].store(NO_HANDLE, Relaxed);
            if !node.is_none() {
                let _ = node.set_visible(false);
                let _ = node.set(Prop::Anchor, 0);
            }
        } else if !node.is_none() {
            let elapsed = (now - MISS_START[i].load(Relaxed)).max(0);
            let _ = node.set(Prop::Y, i64::from(-18 - elapsed));
        }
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
    let golden_state = VAR_GOLDEN_STATE.get_house(me).unwrap_or(0);
    let stage = (golden_state & 0xFF) as u8;
    let sent = if stage != 0 {
        if slot >= 5 || (golden_state >> 32) & (1 << slot) != 0 {
            return;
        }
        Client::send_message(&[msg::OP_GOLDEN_PICK, round as u8, slot, stage])
    } else {
        if slot >= 3 {
            return;
        }
        Client::send_message(&[msg::OP_PICK, round as u8, slot])
    };
    if sent.is_ok() {
        PENDING_LOCK_ROUND.store(round, Relaxed);
    }
}

fn send_reroll(slot: u8) {
    let me = Client::viewer();
    if me.is_none() || Client::is_spectator() {
        return;
    }
    if slot >= 3 || VAR_GOLDEN_STATE.get_house(me).unwrap_or(0) & 0xFF != 0 {
        return;
    }
    let round = VAR_OFFER_ROUND.get_house(me).unwrap_or(0) as i32;
    let rerolls = unpack_rerolls(VAR_REROLLS.get_house(me).unwrap_or(0));
    if round <= 0 || rerolls[slot as usize] == 0 || PENDING_LOCK_ROUND.load(Relaxed) == round {
        return;
    }
    let packet = [msg::OP_REROLL, round as u8, slot];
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
    ClientEvent::SelectionChanged => on_selection_changed,
    ClientEvent::Notify => on_notify,
);
