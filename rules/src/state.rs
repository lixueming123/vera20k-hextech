//! Persistent in-memory state for `hextech-rules` (automatically saved and
//! hashed by VERA20k's Wasm sandbox alongside `vera.vars`).

use core::sync::atomic::{AtomicI32, AtomicI64, AtomicU32, AtomicU64, Ordering::Relaxed};

use hextech_data::{Faction, MAX_HOUSES, MAX_ROUNDS, Tier, augment_bit, id};
use vera20k_sdk::prelude::*;
use vera20k_sdk::{NO_HANDLE, get};

#[repr(u8)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Side {
    Allied = 0,
    Soviet = 1,
    Yuri = 2,
}

impl Side {
    const fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Soviet,
            2 => Self::Yuri,
            _ => Self::Allied,
        }
    }

    pub const fn to_faction(self) -> Faction {
        match self {
            Self::Allied => Faction::Allied,
            Self::Soviet => Faction::Soviet,
            Self::Yuri => Faction::Yuri,
        }
    }
}

/// Per-house runtime tracking (atomics avoid `static mut` UB in `no_std`).
pub struct HouseSlot {
    pub active: AtomicU32,
    pub house: AtomicI64,
    pub house_index: AtomicU32,
    pub side: AtomicU32,
    pub human: AtomicU32,
    pub mask: AtomicU64,
    /// Packed `p0 | (p1 << 8) | (p2 << 16)`.
    pub picked_packed: AtomicU32,
    /// Scheduled logic frame for AI auto-pick (`0` = none).
    pub ai_pick_frame: AtomicI32,
    /// Periodic effect timers (last triggered frame).
    pub last_subsidy: AtomicI32,
    pub last_building_heal: AtomicI32,
    pub last_vehicle_heal: AtomicI32,
    pub last_iron: AtomicI32,
    pub last_paradrop: AtomicI32,
    pub last_orbital: AtomicI32,
    pub last_iron_tide_heal: AtomicI32,
    /// Frame at which `P14_SECRET_PROTOCOL` temporary `IgnorePrerequisites` expires (`0` = inactive).
    pub ignore_prereq_until: AtomicI32,
    /// Bitmask of the 6 shell-disableable superweapons currently granted by the P14 fallback
    /// (for matches where the lobby `SuperWeapons` switch is OFF).
    pub p14_sw_granted_mask: AtomicU32,
    /// `1` when `P15_ENCORE_DRAFT` has queued a bonus Gold round (slot 4) for this house.
    pub encore_pending: AtomicU32,
}

impl HouseSlot {
    const NEW: Self = Self {
        active: AtomicU32::new(0),
        house: AtomicI64::new(NO_HANDLE),
        house_index: AtomicU32::new(0),
        side: AtomicU32::new(0),
        human: AtomicU32::new(0),
        mask: AtomicU64::new(0),
        picked_packed: AtomicU32::new(0),
        ai_pick_frame: AtomicI32::new(0),
        last_subsidy: AtomicI32::new(0),
        last_building_heal: AtomicI32::new(0),
        last_vehicle_heal: AtomicI32::new(0),
        last_iron: AtomicI32::new(0),
        last_paradrop: AtomicI32::new(0),
        last_orbital: AtomicI32::new(0),
        last_iron_tide_heal: AtomicI32::new(0),
        ignore_prereq_until: AtomicI32::new(0),
        p14_sw_granted_mask: AtomicU32::new(0),
        encore_pending: AtomicU32::new(0),
    };

    pub fn is_active(&self) -> bool {
        self.active.load(Relaxed) != 0
    }

    pub fn house(&self) -> House {
        House(self.house.load(Relaxed))
    }

    pub fn side(&self) -> Side {
        Side::from_u8(self.side.load(Relaxed) as u8)
    }

    pub fn is_human(&self) -> bool {
        self.human.load(Relaxed) != 0
    }

    pub fn mask(&self) -> u64 {
        self.mask.load(Relaxed)
    }

    pub fn picked(&self) -> [u8; MAX_ROUNDS] {
        let p = self.picked_packed.load(Relaxed);
        [
            (p & 0xFF) as u8,
            ((p >> 8) & 0xFF) as u8,
            ((p >> 16) & 0xFF) as u8,
            ((p >> 24) & 0xFF) as u8,
        ]
    }

    pub fn record_pick(&self, round_idx: usize, aug_id: u8) -> i64 {
        let mut arr = self.picked();
        if round_idx < MAX_ROUNDS {
            arr[round_idx] = aug_id;
        }
        let packed = (arr[0] as u32)
            | ((arr[1] as u32) << 8)
            | ((arr[2] as u32) << 16)
            | ((arr[3] as u32) << 24);
        self.picked_packed.store(packed, Relaxed);
        let new_mask = self.mask() | augment_bit(aug_id);
        self.mask.store(new_mask, Relaxed);
        i64::from(packed)
    }
}

pub static HOUSES: [HouseSlot; MAX_HOUSES] = [const { HouseSlot::NEW }; MAX_HOUSES];
pub static HOUSE_COUNT: AtomicU32 = AtomicU32::new(0);

/// Round tier plan cached in memory (also mirrored in `HexTierPlan`).
static PLAN: AtomicI64 = AtomicI64::new(0);
/// Rounds already started (`0..=3`, mirrored in `HexRound`).
pub static STARTED_ROUND: AtomicU32 = AtomicU32::new(0);

/// Lazy-enabled heavy trigger handles (kept disabled until someone picks their augment).
pub static TRIG_FIRE_DECIDE: AtomicI64 = AtomicI64::new(NO_HANDLE);
pub static TRIG_DAMAGE_DECIDE: AtomicI64 = AtomicI64::new(NO_HANDLE);
pub static TRIG_BERSERK: AtomicI64 = AtomicI64::new(NO_HANDLE);
pub static TRIG_REFLECT: AtomicI64 = AtomicI64::new(NO_HANDLE);
pub static TRIG_PROMOTED: AtomicI64 = AtomicI64::new(NO_HANDLE);

/// Queue of units whose fatal hit was intercepted by Second Wind (P03) inside
/// read-only `on_decide`, to be buffed immediately in `on_frame`.
const SW_CAP: usize = 32;
static SW_QUEUE: [AtomicI64; SW_CAP] = [const { AtomicI64::new(NO_HANDLE) }; SW_CAP];
static SW_LEN: AtomicU32 = AtomicU32::new(0);

/// Active Second Wind (P03) units awaiting exact expiry frame (`now >= expire`)
/// to receive the 25% max-HP post-invulnerability survival heal.
const SW_ACTIVE_CAP: usize = 128;
static SW_ACTIVE_UNITS: [AtomicI64; SW_ACTIVE_CAP] =
    [const { AtomicI64::new(NO_HANDLE) }; SW_ACTIVE_CAP];
static SW_ACTIVE_EXPIRE: [AtomicI32; SW_ACTIVE_CAP] = [const { AtomicI32::new(0) }; SW_ACTIVE_CAP];
static SW_ACTIVE_LEN: AtomicU32 = AtomicU32::new(0);

/// Queue of Collector (P13) executions decided in `on_decide`: `(killer_house, victim_unit)`.
const COLL_CAP: usize = 32;
static COLL_HOUSE: [AtomicI64; COLL_CAP] = [const { AtomicI64::new(NO_HANDLE) }; COLL_CAP];
static COLL_CELL: [AtomicI64; COLL_CAP] = [const { AtomicI64::new(NO_HANDLE) }; COLL_CAP];
static COLL_LEN: AtomicU32 = AtomicU32::new(0);

/// Queue of berserk-tracked units (P07) so we can cleanly strip the red tint
/// and buff if they get healed back above 50% HP.
const BERSERK_CAP: usize = 128;
static BERSERK_UNITS: [AtomicI64; BERSERK_CAP] = [const { AtomicI64::new(NO_HANDLE) }; BERSERK_CAP];
static BERSERK_LEN: AtomicU32 = AtomicU32::new(0);

/// Queue of newly created in-limbo factory objects (`OnMap == 0` at `Event::BIRTH`)
/// waiting to exit onto the map (`OnMap == 1`) before finalizing G05/S03/P09/passives.
const LIMBO_CAP: usize = 128;
static LIMBO_UNITS: [AtomicI64; LIMBO_CAP] = [const { AtomicI64::new(NO_HANDLE) }; LIMBO_CAP];
static LIMBO_LEN: AtomicU32 = AtomicU32::new(0);

/// In-memory mirror of free/summoned unit handles so `S08_FIELD_SALVAGE` and
/// `G05_SWARM_DOCTRINE` still recognize free units even if `ObjectVar::get`
/// returns `Status::Gone` on a dead object during `Event::KILLED`.
const FREE_CAP: usize = 256;
static FREE_HANDLES: [AtomicI64; FREE_CAP] = [const { AtomicI64::new(NO_HANDLE) }; FREE_CAP];
static FREE_CURSOR: AtomicU32 = AtomicU32::new(0);

/// Cached list of non-multiplayer / unbuildable TechnoTypes (TechLevel outside
/// `1..=10`, zero/negative Cost, no playable Owner, or `Slaved=yes`), populated
/// once during `setup_triggers`. `P14_SECRET_PROTOCOL` forbids these via
/// `Action::allow_type(..., false)` before setting `IgnorePrerequisites = 1` so
/// civilians, animals, campaign/cut units, `MISSING CAMEO` placeholders, dry-map
/// shipyards, and internal clones (`YURI2`, etc.) never pollute the sidebar.
const NON_PLAYABLE_CAP: usize = 1024;
static NON_PLAYABLE_TYPES: [AtomicI64; NON_PLAYABLE_CAP] =
    [const { AtomicI64::new(NO_HANDLE) }; NON_PLAYABLE_CAP];
static NON_PLAYABLE_LEN: AtomicU32 = AtomicU32::new(0);

pub fn set_plan(packed: i64) {
    PLAN.store(packed, Relaxed);
}

pub fn round_tier(round_num: u8) -> Tier {
    if round_num == 0 {
        return Tier::Silver;
    }
    hextech_data::unpack_plan_tier(PLAN.load(Relaxed), (round_num - 1) as usize)
        .unwrap_or(Tier::Silver)
}

/// Discovers all combatant houses (excludes Neutral / Special / Civilian / Mutant).
pub fn init_houses() {
    let mut buf = [0i64; MAX_HOUSES];
    let mut count = 0usize;
    let mut after = 0;
    loop {
        let Ok((n, next)) = Find::houses().page(&mut buf, after) else {
            break;
        };
        for &raw in &buf[..n] {
            if count >= MAX_HOUSES {
                break;
            }
            let h = House(raw);
            let Some(side) = detect_combatant_side(h) else {
                continue;
            };
            let idx = get(h, Prop::Index).unwrap_or(count as i64) as u32;
            let human = u32::from(get(h, Prop::IsHuman) == Ok(1));
            let slot = &HOUSES[count];
            slot.active.store(1, Relaxed);
            slot.house.store(h.0, Relaxed);
            slot.house_index.store(idx, Relaxed);
            slot.side.store(side as u32, Relaxed);
            slot.human.store(human, Relaxed);
            slot.mask.store(0, Relaxed);
            slot.picked_packed.store(0, Relaxed);
            slot.ai_pick_frame.store(0, Relaxed);
            count += 1;
        }
        if next == 0 || count >= MAX_HOUSES {
            break;
        }
        after = next;
    }
    HOUSE_COUNT.store(count as u32, Relaxed);
}

fn detect_combatant_side(house: House) -> Option<Side> {
    let country_ref = TypeRef(get(house, Prop::Country).ok()?);
    let mut name_buf = [0u8; 64];
    let country_name = vera20k_sdk::name_of(NameKind::Country, country_ref.id(), &mut name_buf).ok()?;
    if eq_ignore_ascii_case(country_name, "Neutral")
        || eq_ignore_ascii_case(country_name, "Special")
    {
        return None;
    }
    let mut side_buf = [0u8; 64];
    if let Ok(side_str) = Rules::get(country_name, "Side", &mut side_buf) {
        let trimmed = trim_ascii(side_str);
        if eq_ignore_ascii_case(trimmed, "Civilian") || eq_ignore_ascii_case(trimmed, "Mutant") {
            return None;
        }
        if eq_ignore_ascii_case(trimmed, "GDI") {
            return Some(Side::Allied);
        }
        if eq_ignore_ascii_case(trimmed, "Nod") {
            return Some(Side::Soviet);
        }
        if eq_ignore_ascii_case(trimmed, "ThirdSide") {
            return Some(Side::Yuri);
        }
    }
    // Fallback by known YR country names.
    if eq_ignore_ascii_case(country_name, "YuriCountry") {
        Some(Side::Yuri)
    } else if eq_ignore_ascii_case(country_name, "Russians")
        || eq_ignore_ascii_case(country_name, "Confederation")
        || eq_ignore_ascii_case(country_name, "Africans")
        || eq_ignore_ascii_case(country_name, "Arabs")
    {
        Some(Side::Soviet)
    } else {
        Some(Side::Allied)
    }
}

pub fn slot_of(house: House) -> Option<&'static HouseSlot> {
    let n = (HOUSE_COUNT.load(Relaxed) as usize).min(MAX_HOUSES);
    for slot in &HOUSES[..n] {
        if slot.is_active() && slot.house() == house {
            return Some(slot);
        }
    }
    None
}

pub fn house_mask(house: House) -> u64 {
    slot_of(house).map_or(0, HouseSlot::mask)
}

pub fn active_slots() -> &'static [HouseSlot] {
    let n = (HOUSE_COUNT.load(Relaxed) as usize).min(MAX_HOUSES);
    &HOUSES[..n]
}

/// Returns `true` only in single-player skirmish matches (strictly 1 human house).
pub fn is_single_player() -> bool {
    let mut humans = 0usize;
    for slot in active_slots() {
        if slot.is_active() && slot.is_human() {
            humans += 1;
        }
    }
    humans == 1
}

pub fn slot_by_house_index(house_index: u8) -> Option<&'static HouseSlot> {
    let want = u32::from(house_index);
    for slot in active_slots() {
        if slot.is_active() && slot.house_index.load(Relaxed) == want {
            return Some(slot);
        }
    }
    None
}

pub fn enable_lazy_trigger_for(aug_id: u8) {
    let handle = match aug_id {
        id::P02_DOUBLE_SALVO | id::P10_IRON_TIDE | id::P11_PRISM_MATRIX => {
            TRIG_FIRE_DECIDE.load(Relaxed)
        }
        id::P03_SECOND_WIND
        | id::S09_JEWELED_ROUNDS
        | id::G10_GIANT_SLAYER
        | id::G12_ARMOR_PIERCER
        | id::P13_THE_COLLECTOR => TRIG_DAMAGE_DECIDE.load(Relaxed),
        id::P07_BERSERKER_BLOOD => TRIG_BERSERK.load(Relaxed),
        id::G04_REACTIVE_ARMOR => TRIG_REFLECT.load(Relaxed),
        id::G11_VETERAN_CRADLE => TRIG_PROMOTED.load(Relaxed),
        _ => NO_HANDLE,
    };
    if handle != NO_HANDLE {
        let _ = TriggerRef(handle).set_enabled(true);
    }
}

pub fn queue_collector_exec(house: House, cell: Cell) {
    let len = COLL_LEN.load(Relaxed) as usize;
    if len < COLL_CAP {
        COLL_HOUSE[len].store(house.0, Relaxed);
        COLL_CELL[len].store(cell.0, Relaxed);
        COLL_LEN.store((len + 1) as u32, Relaxed);
    }
}

pub fn drain_collector_exec(mut f: impl FnMut(House, Cell)) {
    let len = (COLL_LEN.swap(0, Relaxed) as usize).min(COLL_CAP);
    if len == 0 {
        return;
    }
    let mut houses = [NO_HANDLE; COLL_CAP];
    let mut cells = [NO_HANDLE; COLL_CAP];
    for i in 0..len {
        houses[i] = COLL_HOUSE[i].swap(NO_HANDLE, Relaxed);
        cells[i] = COLL_CELL[i].swap(NO_HANDLE, Relaxed);
    }
    for i in 0..len {
        if houses[i] != NO_HANDLE {
            f(House(houses[i]), Cell(cells[i]));
        }
    }
}

/// Lightweight runtime captive tracker for non-P09 stock `MIND` units so they
/// still take normal 50-damage overload ticks at 4..6 captives even though
/// `[CombatDamage] OverloadCount` starts at 6 (keeping P09 `MIND2` free of
/// overload sparks/sound/rocking at 1..6 captives).
const STOCK_MIND_CAP: usize = 16;
const STOCK_MIND_CAPTIVES: usize = 8;

struct StockMindSlot {
    mind: AtomicI64,
    last_tick: AtomicI32,
    captives: [AtomicI64; STOCK_MIND_CAPTIVES],
}

impl StockMindSlot {
    const NEW: Self = Self {
        mind: AtomicI64::new(NO_HANDLE),
        last_tick: AtomicI32::new(0),
        captives: [const { AtomicI64::new(NO_HANDLE) }; STOCK_MIND_CAPTIVES],
    };
}

static STOCK_MINDS: [StockMindSlot; STOCK_MIND_CAP] = [const { StockMindSlot::NEW }; STOCK_MIND_CAP];

pub fn record_stock_mind_captive(mind: Techno, victim: Techno) {
    if mind.is_none() || victim.is_none() {
        return;
    }
    let mut free_idx = None;
    let mut slot_idx = None;
    for (i, slot) in STOCK_MINDS.iter().enumerate() {
        let cur = slot.mind.load(Relaxed);
        if cur == mind.0 {
            slot_idx = Some(i);
            break;
        }
        if cur == NO_HANDLE && free_idx.is_none() {
            free_idx = Some(i);
        }
    }
    let idx = match slot_idx.or(free_idx) {
        Some(i) => i,
        None => return,
    };
    let slot = &STOCK_MINDS[idx];
    if slot_idx.is_none() {
        slot.mind.store(mind.0, Relaxed);
        slot.last_tick.store(0, Relaxed);
        for c in &slot.captives {
            c.store(NO_HANDLE, Relaxed);
        }
    }
    let mut empty_c = None;
    for (j, c) in slot.captives.iter().enumerate() {
        let v = c.load(Relaxed);
        if v == victim.0 {
            return;
        }
        if v == NO_HANDLE && empty_c.is_none() {
            empty_c = Some(j);
        }
    }
    if let Some(j) = empty_c {
        slot.captives[j].store(victim.0, Relaxed);
    }
}

/// Visits every tracked stock `MIND`, pruning stale captives via `still_held`
/// and invoking `on_overload(mind)` when a live non-P09 `MIND` holds 4..=6
/// captives and 60 frames have elapsed since its last tick.
pub fn tick_stock_minds(
    now: i32,
    mut mind_owner: impl FnMut(Techno) -> Option<House>,
    mut still_held: impl FnMut(House, Techno) -> bool,
    mut on_overload: impl FnMut(Techno),
) {
    for slot in &STOCK_MINDS {
        let raw_mind = slot.mind.load(Relaxed);
        if raw_mind == NO_HANDLE {
            continue;
        }
        let mind = Techno(raw_mind);
        let Some(owner) = mind_owner(mind) else {
            slot.mind.store(NO_HANDLE, Relaxed);
            slot.last_tick.store(0, Relaxed);
            for c in &slot.captives {
                c.store(NO_HANDLE, Relaxed);
            }
            continue;
        };
        let mut live_count = 0usize;
        for c in &slot.captives {
            let v = c.load(Relaxed);
            if v == NO_HANDLE {
                continue;
            }
            if still_held(owner, Techno(v)) {
                live_count += 1;
            } else {
                c.store(NO_HANDLE, Relaxed);
            }
        }
        if live_count == 0 {
            slot.mind.store(NO_HANDLE, Relaxed);
            slot.last_tick.store(0, Relaxed);
            continue;
        }
        if (4..=6).contains(&live_count) {
            let last = slot.last_tick.load(Relaxed);
            if last == 0 {
                // Match retail OverloadFrames[0]=30 grace delay before first tick.
                slot.last_tick.store(now - 30, Relaxed);
            } else if now - last >= 60 {
                slot.last_tick.store(now, Relaxed);
                on_overload(mind);
            }
        } else {
            slot.last_tick.store(0, Relaxed);
        }
    }
}

pub fn queue_second_wind(unit: Techno) {
    if second_wind_contains(unit) {
        return;
    }
    let len = SW_LEN.load(Relaxed) as usize;
    if len < SW_CAP {
        SW_QUEUE[len].store(unit.0, Relaxed);
        SW_LEN.store((len + 1) as u32, Relaxed);
    }
}

pub fn second_wind_contains(unit: Techno) -> bool {
    let len = (SW_LEN.load(Relaxed) as usize).min(SW_CAP);
    for slot in &SW_QUEUE[..len] {
        if slot.load(Relaxed) == unit.0 {
            return true;
        }
    }
    false
}

pub fn drain_second_wind(mut f: impl FnMut(Techno)) {
    let len = (SW_LEN.swap(0, Relaxed) as usize).min(SW_CAP);
    if len == 0 {
        return;
    }
    let mut local = [NO_HANDLE; SW_CAP];
    for (dst, src) in local[..len].iter_mut().zip(&SW_QUEUE[..len]) {
        *dst = src.swap(NO_HANDLE, Relaxed);
    }
    for &raw in &local[..len] {
        if raw != NO_HANDLE {
            f(Techno(raw));
        }
    }
}

pub fn track_second_wind_active(unit: Techno, expire_frame: i32) {
    let len = (SW_ACTIVE_LEN.load(Relaxed) as usize).min(SW_ACTIVE_CAP);
    for i in 0..len {
        if SW_ACTIVE_UNITS[i].load(Relaxed) == unit.0 {
            SW_ACTIVE_EXPIRE[i].store(expire_frame, Relaxed);
            return;
        }
    }
    if len < SW_ACTIVE_CAP {
        SW_ACTIVE_UNITS[len].store(unit.0, Relaxed);
        SW_ACTIVE_EXPIRE[len].store(expire_frame, Relaxed);
        SW_ACTIVE_LEN.store((len + 1) as u32, Relaxed);
    }
}

pub fn drain_expired_second_wind(now: i32, mut on_expire: impl FnMut(Techno)) {
    let len = (SW_ACTIVE_LEN.load(Relaxed) as usize).min(SW_ACTIVE_CAP);
    if len == 0 {
        return;
    }
    let mut write = 0usize;
    for read in 0..len {
        let raw = SW_ACTIVE_UNITS[read].load(Relaxed);
        let exp = SW_ACTIVE_EXPIRE[read].load(Relaxed);
        if raw == NO_HANDLE {
            continue;
        }
        if now >= exp {
            on_expire(Techno(raw));
        } else {
            if write != read {
                SW_ACTIVE_UNITS[write].store(raw, Relaxed);
                SW_ACTIVE_EXPIRE[write].store(exp, Relaxed);
            }
            write += 1;
        }
    }
    for i in write..len {
        SW_ACTIVE_UNITS[i].store(NO_HANDLE, Relaxed);
        SW_ACTIVE_EXPIRE[i].store(0, Relaxed);
    }
    SW_ACTIVE_LEN.store(write as u32, Relaxed);
}

pub fn track_berserk(unit: Techno) {
    let len = (BERSERK_LEN.load(Relaxed) as usize).min(BERSERK_CAP);
    for slot in &BERSERK_UNITS[..len] {
        if slot.load(Relaxed) == unit.0 {
            return;
        }
    }
    if len < BERSERK_CAP {
        BERSERK_UNITS[len].store(unit.0, Relaxed);
        BERSERK_LEN.store((len + 1) as u32, Relaxed);
    }
}

pub fn retain_berserk(mut keep: impl FnMut(Techno) -> bool) {
    let len = (BERSERK_LEN.load(Relaxed) as usize).min(BERSERK_CAP);
    let mut write = 0usize;
    for read in 0..len {
        let raw = BERSERK_UNITS[read].load(Relaxed);
        if raw != NO_HANDLE && keep(Techno(raw)) {
            if write != read {
                BERSERK_UNITS[write].store(raw, Relaxed);
            }
            write += 1;
        }
    }
    for slot in &BERSERK_UNITS[write..len] {
        slot.store(NO_HANDLE, Relaxed);
    }
    BERSERK_LEN.store(write as u32, Relaxed);
}

pub fn track_limbo(unit: Techno) {
    if unit.is_none() {
        return;
    }
    let len = (LIMBO_LEN.load(Relaxed) as usize).min(LIMBO_CAP);
    for slot in &LIMBO_UNITS[..len] {
        if slot.load(Relaxed) == unit.0 {
            return;
        }
    }
    if len < LIMBO_CAP {
        LIMBO_UNITS[len].store(unit.0, Relaxed);
        LIMBO_LEN.store((len + 1) as u32, Relaxed);
    }
}

pub fn retain_limbo(mut keep: impl FnMut(Techno) -> bool) {
    let len = (LIMBO_LEN.load(Relaxed) as usize).min(LIMBO_CAP);
    if len == 0 {
        return;
    }
    // Snapshot current entries so callbacks spawning new objects cannot corrupt iteration.
    let mut local = [NO_HANDLE; LIMBO_CAP];
    for (dst, src) in local[..len].iter_mut().zip(&LIMBO_UNITS[..len]) {
        *dst = src.swap(NO_HANDLE, Relaxed);
    }
    LIMBO_LEN.store(0, Relaxed);
    for &raw in &local[..len] {
        if raw != NO_HANDLE && keep(Techno(raw)) {
            track_limbo(Techno(raw));
        }
    }
}

pub fn record_free_unit(unit: Techno) {
    if unit.is_none() || is_free_unit_cached(unit) {
        return;
    }
    for slot in &FREE_HANDLES {
        if slot.load(Relaxed) == NO_HANDLE {
            slot.store(unit.0, Relaxed);
            return;
        }
    }
    let idx = (FREE_CURSOR.fetch_add(1, Relaxed) as usize) % FREE_CAP;
    FREE_HANDLES[idx].store(unit.0, Relaxed);
}

pub fn is_free_unit_cached(unit: Techno) -> bool {
    if unit.is_none() {
        return false;
    }
    for slot in &FREE_HANDLES {
        if slot.load(Relaxed) == unit.0 {
            return true;
        }
    }
    false
}

pub fn clear_free_unit(unit: Techno) {
    if unit.is_none() {
        return;
    }
    for slot in &FREE_HANDLES {
        if slot.load(Relaxed) == unit.0 {
            slot.store(NO_HANDLE, Relaxed);
        }
    }
}

pub fn push_non_playable_type(ty: TypeRef) {
    if ty.is_none() {
        return;
    }
    let idx = NON_PLAYABLE_LEN.load(Relaxed) as usize;
    if idx < NON_PLAYABLE_CAP {
        NON_PLAYABLE_TYPES[idx].store(ty.0, Relaxed);
        NON_PLAYABLE_LEN.store((idx + 1) as u32, Relaxed);
    }
}

pub fn for_each_non_playable_type(mut f: impl FnMut(TypeRef)) {
    let len = (NON_PLAYABLE_LEN.load(Relaxed) as usize).min(NON_PLAYABLE_CAP);
    for slot in &NON_PLAYABLE_TYPES[..len] {
        let raw = slot.load(Relaxed);
        if raw != NO_HANDLE {
            f(TypeRef(raw));
        }
    }
}

pub fn is_americans(house: House) -> bool {
    let Ok(country_ref) = get(house, Prop::Country) else {
        return false;
    };
    let mut name_buf = [0u8; 64];
    let Ok(country_name) =
        vera20k_sdk::name_of(NameKind::Country, TypeRef(country_ref).id(), &mut name_buf)
    else {
        return false;
    };
    eq_ignore_ascii_case(country_name, "Americans")
}

pub fn eq_ignore_ascii_case(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    let mut i = 0;
    while i < a.len() {
        if a[i].to_ascii_lowercase() != b[i].to_ascii_lowercase() {
            return false;
        }
        i += 1;
    }
    true
}

pub fn trim_ascii(s: &str) -> &str {
    let bytes = s.as_bytes();
    let mut start = 0;
    let mut end = bytes.len();
    while start < end && bytes[start].is_ascii_whitespace() {
        start += 1;
    }
    while end > start && bytes[end - 1].is_ascii_whitespace() {
        end -= 1;
    }
    &s[start..end]
}
