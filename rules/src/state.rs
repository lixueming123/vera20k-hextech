//! Persistent in-memory state for `hextech-rules` v3.1 (automatically saved and
//! hashed by VERA20k's Wasm sandbox alongside `vera.vars`).

use core::sync::atomic::{AtomicI32, AtomicI64, AtomicU32, AtomicU64, Ordering::Relaxed};

use hextech_data::{AugmentMask, Faction, MAX_HOUSES, MAX_ROUNDS, Tier, id};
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

/// Per-house runtime tracking (atomics avoid `static mut` UB in `no_std`,
/// and `mask_lo`/`mask_hi` provide 128-bit ownership masks on `wasm32`).
pub struct HouseSlot {
    pub active: AtomicU32,
    pub house: AtomicI64,
    pub house_index: AtomicU32,
    pub side: AtomicU32,
    pub human: AtomicU32,
    pub mask_words: [AtomicU64; 2],
    /// Packed 6 augment slots (`p0 | .. | (p5 << 40)`).
    pub picked_packed: AtomicU64,
    /// Scheduled logic frame for AI auto-pick (`0` = none).
    pub ai_pick_frame: AtomicI32,
    /// Queued staggered AI draft offer (`round_num`, `tier as u8`; `0` = none).
    pub pending_offer_round: AtomicU32,
    pub pending_offer_tier: AtomicU32,
    /// Periodic effect timers (last triggered frame).
    pub last_subsidy: AtomicI32,
    pub last_building_heal: AtomicI32,
    pub last_vehicle_heal: AtomicI32,
    pub last_iron: AtomicI32,
    pub last_paradrop: AtomicI32,
    pub last_orbital: AtomicI32,
    pub last_iron_tide_heal: AtomicI32,
    pub last_p09_catchup: AtomicI32,
    pub last_p22_reset: AtomicI32,
    /// Frame at which `P14_SECRET_PROTOCOL` temporary `IgnorePrerequisites` expires (`0` = inactive).
    pub ignore_prereq_until: AtomicI32,
    /// Bitmask of the 6 shell-disableable superweapons currently granted by the P14 fallback.
    pub p14_sw_granted_mask: AtomicU32,

    // ---- Batch 2 per-house state ----
    /// `S13_OVERLOAD_GRID`: last 60-frame power poll & cached surplus tier (`0..=5`).
    pub last_power_poll: AtomicI32,
    pub s13_power_tier: AtomicU32,
    /// `S14_WAR_INSURANCE`: `1` once the one-time emergency MCV drop has fired.
    pub s14_mcv_used: AtomicU32,
    /// `S14_WAR_INSURANCE`: queued anchor cell for same-frame MCV spawn (and 1-frame defeat veto).
    pub s14_pending_mcv_cell: AtomicI64,
    /// `S16_BULK_ORDER`: current production count (`0..6`) and accumulated cost.
    pub s16_count: AtomicU32,
    pub s16_cost_sum: AtomicU32,
    /// `S17_QUEST_TYCOON`: unloaded ore bales (`0..=320`), completion flag, and 60s subsidy timer.
    pub s17_bales: AtomicU32,
    pub s17_done: AtomicU32,
    pub last_tycoon_subsidy: AtomicI32,
    /// `G13_WOLF_PACK`: round-robin `Find::objects` pagination cursor.
    pub g13_cursor: AtomicI64,
    /// `G16_LAST_STAND`: cached total asset value, hysteresis active flag, and 30s subsidy timer.
    pub g16_assets: AtomicI64,
    pub g16_active: AtomicU32,
    pub g16_last_subsidy: AtomicI32,
    /// `G18_QUEST_SLAYER`: enemy combat kills (`0..=40`), completion flag, and paginated buff state.
    pub g18_kills: AtomicU32,
    pub g18_done: AtomicU32,
    pub g18_buff_pending: AtomicU32,
    pub g18_buff_cursor: AtomicI64,
    pub g18_buff_pages: AtomicU32,
    /// `P20_IRON_HIVE`: last spawn frame and handle table of up to 8 live hive tanks.
    pub p20_last_spawn: AtomicI32,
    pub p20_hive_units: [AtomicI64; 8],

    // ---- Batch 3 per-house state ----
    /// `S21_FIELD_MEDIC`: last infantry heal frame.
    pub s21_last_inf_heal: AtomicI32,
    /// `S22_WAR_LOAN`: next installment frame, installments billed (0..=8), unpaid debt,
    /// completed installments (0..=8), and build-penalty active flag.
    pub s22_next_due: AtomicI32,
    pub s22_billed: AtomicU32,
    pub s22_debt: AtomicI32,
    pub s22_paid_count: AtomicU32,
    pub s22_penalty_on: AtomicU32,
    /// `S23_PEOPLES_MOBILIZATION`: paid infantry counter (`0..5`).
    pub s23_inf_count: AtomicU32,
    /// `S24_ALLIED_COALITION`: cached prerequisite building bitmask refreshed every 15 frames.
    /// bit 0 = Airforce/Radar (`GAAIRC`/`AMRADR`), bit 1 = `GAWEAP`, bit 2 = `GAPILE`,
    /// bit 3 = `GACNST`, bit 4 = `GATECH`, bit 5 = any power plant.
    pub s24_prereq_mask: AtomicU32,
    /// `G23_MOBILE_ASSAULT`: last cargo heal frame.
    pub g23_last_cargo_heal: AtomicI32,
    /// `G24_SUPERWEAPON_OVERLOAD`: bitmask of superweapons already boosted to 26% this cycle.
    pub g24_boosted_mask: AtomicU32,
    /// `G26_FORTRESS_WORKS`: last defense building heal frame.
    pub g26_last_def_heal: AtomicI32,
    /// `G27_QUEST_DEMOLITION`: destroyed enemy buildings count (`0..=10`) and done flag.
    pub g27_bldg_kills: AtomicU32,
    pub g27_done: AtomicU32,
    /// `G29_BROTHERS_IN_ARMS`: round-robin pagination cursor.
    pub g29_cursor: AtomicI64,
    /// `P23_TIME_REWIND`: last rewind frame and 16-slot deterministic dead-unit table.
    pub p23_last_rewind: AtomicI32,
    pub p23_ty: [AtomicI64; 16],
    pub p23_rank: [AtomicU32; 16],
    pub p23_cost: [AtomicU32; 16],
    pub p23_frame: [AtomicI32; 16],
    pub p23_handle: [AtomicI64; 16],
    /// `P26_QUEST_LEGEND_LEGION`: cumulative combat promotions to 3-star (`0..=8`) & done flag.
    pub p26_peak: AtomicU32,
    pub p26_done: AtomicU32,
    /// `P27_IRON_PULSE`: next pulse frame (`0` = inactive).
    pub p27_next_pulse: AtomicI32,
    /// `P28_COMPOUND_VAULT`: last interest payout frame, last cash firepower poll frame, and tier (`0..=8`).
    pub p28_last_interest: AtomicI32,
    pub p28_last_fire_poll: AtomicI32,
    pub p28_fire_tier: AtomicU32,
    /// `P31_ORBITAL_SUPPLY`: next orbital supply drop frame (`0` = inactive).
    pub p31_next_supply: AtomicI32,
    /// Exact frame on which `DEC_DEFEAT` approved defeat so `Blowup_All` bypasses
    /// all defensive augments (`P03`/`P18`/`P27`/`G31`/`P32`/`P34`/`S26`).
    pub defeat_blowup_frame: AtomicI32,
}

impl HouseSlot {
    const NEW: Self = Self {
        active: AtomicU32::new(0),
        house: AtomicI64::new(NO_HANDLE),
        house_index: AtomicU32::new(0),
        side: AtomicU32::new(0),
        human: AtomicU32::new(0),
        mask_words: [const { AtomicU64::new(0) }; 2],
        picked_packed: AtomicU64::new(0),
        ai_pick_frame: AtomicI32::new(0),
        pending_offer_round: AtomicU32::new(0),
        pending_offer_tier: AtomicU32::new(0),
        last_subsidy: AtomicI32::new(0),
        last_building_heal: AtomicI32::new(0),
        last_vehicle_heal: AtomicI32::new(0),
        last_iron: AtomicI32::new(0),
        last_paradrop: AtomicI32::new(0),
        last_orbital: AtomicI32::new(0),
        last_iron_tide_heal: AtomicI32::new(0),
        last_p09_catchup: AtomicI32::new(0),
        last_p22_reset: AtomicI32::new(0),
        ignore_prereq_until: AtomicI32::new(0),
        p14_sw_granted_mask: AtomicU32::new(0),
        last_power_poll: AtomicI32::new(0),
        s13_power_tier: AtomicU32::new(0),
        s14_mcv_used: AtomicU32::new(0),
        s14_pending_mcv_cell: AtomicI64::new(NO_HANDLE),
        s16_count: AtomicU32::new(0),
        s16_cost_sum: AtomicU32::new(0),
        s17_bales: AtomicU32::new(0),
        s17_done: AtomicU32::new(0),
        last_tycoon_subsidy: AtomicI32::new(0),
        g13_cursor: AtomicI64::new(0),
        g16_assets: AtomicI64::new(0),
        g16_active: AtomicU32::new(0),
        g16_last_subsidy: AtomicI32::new(0),
        g18_kills: AtomicU32::new(0),
        g18_done: AtomicU32::new(0),
        g18_buff_pending: AtomicU32::new(0),
        g18_buff_cursor: AtomicI64::new(0),
        g18_buff_pages: AtomicU32::new(0),
        p20_last_spawn: AtomicI32::new(0),
        p20_hive_units: [const { AtomicI64::new(NO_HANDLE) }; 8],
        s21_last_inf_heal: AtomicI32::new(0),
        s22_next_due: AtomicI32::new(0),
        s22_billed: AtomicU32::new(0),
        s22_debt: AtomicI32::new(0),
        s22_paid_count: AtomicU32::new(0),
        s22_penalty_on: AtomicU32::new(0),
        s23_inf_count: AtomicU32::new(0),
        s24_prereq_mask: AtomicU32::new(0),
        g23_last_cargo_heal: AtomicI32::new(0),
        g24_boosted_mask: AtomicU32::new(0),
        g26_last_def_heal: AtomicI32::new(0),
        g27_bldg_kills: AtomicU32::new(0),
        g27_done: AtomicU32::new(0),
        g29_cursor: AtomicI64::new(0),
        p23_last_rewind: AtomicI32::new(0),
        p23_ty: [const { AtomicI64::new(NO_HANDLE) }; 16],
        p23_rank: [const { AtomicU32::new(0) }; 16],
        p23_cost: [const { AtomicU32::new(0) }; 16],
        p23_frame: [const { AtomicI32::new(0) }; 16],
        p23_handle: [const { AtomicI64::new(NO_HANDLE) }; 16],
        p26_peak: AtomicU32::new(0),
        p26_done: AtomicU32::new(0),
        p27_next_pulse: AtomicI32::new(0),
        p28_last_interest: AtomicI32::new(0),
        p28_last_fire_poll: AtomicI32::new(0),
        p28_fire_tier: AtomicU32::new(0),
        p31_next_supply: AtomicI32::new(0),
        defeat_blowup_frame: AtomicI32::new(-1),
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

    pub fn mask(&self) -> AugmentMask {
        AugmentMask([
            self.mask_words[0].load(Relaxed),
            self.mask_words[1].load(Relaxed),
        ])
    }

    pub fn add_mask_bit(&self, aug_id: u8) {
        if aug_id == 0 || aug_id >= 128 {
            return;
        }
        let word = (aug_id as usize) >> 6;
        let bit = 1u64 << ((aug_id as u32) & 63);
        let next = self.mask_words[word].load(Relaxed) | bit;
        self.mask_words[word].store(next, Relaxed);
    }

    pub fn picked(&self) -> [u8; MAX_ROUNDS] {
        hextech_data::unpack_picked(self.picked_packed.load(Relaxed) as i64)
    }

    pub fn record_pick(&self, round_idx: usize, aug_id: u8) -> i64 {
        let mut arr = self.picked();
        if round_idx < MAX_ROUNDS {
            arr[round_idx] = aug_id;
        }
        let packed = hextech_data::pack_picked(arr);
        self.picked_packed.store(packed as u64, Relaxed);
        self.add_mask_bit(aug_id);
        packed
    }
}

pub static HOUSES: [HouseSlot; MAX_HOUSES] = [const { HouseSlot::NEW }; MAX_HOUSES];
pub static HOUSE_COUNT: AtomicU32 = AtomicU32::new(0);

/// Round tier plan cached in memory (also mirrored in `HexTierPlan`).
static PLAN: AtomicI64 = AtomicI64::new(0);
/// Rounds already started (`0..=4`, mirrored in `HexRound`).
pub static STARTED_ROUND: AtomicU32 = AtomicU32::new(0);
/// Damped starting-credits economic scale percentage (`60..=250`, mirrored in `HexEconScale`).
static ECON_SCALE_PCT: AtomicI32 = AtomicI32::new(100);

pub fn scale_cash(base: i32) -> i32 {
    hextech_data::scale_cash(base, ECON_SCALE_PCT.load(Relaxed))
}

/// Samples combatant houses' starting `Prop::Money` once at scenario start,
/// computes the damped `HexEconScale` percentage (`60..=250`), and publishes it.
pub fn init_econ_scale() {
    let mut sum: i64 = 0;
    let mut cnt: i64 = 0;
    for slot in active_slots() {
        if let Ok(m) = get(slot.house(), Prop::Money) {
            if m > 0 {
                sum += m;
                cnt += 1;
            }
        }
    }
    let avg = if cnt > 0 { (sum / cnt) as i32 } else { 10_000 };
    let pct = hextech_data::econ_scale_for_credits(avg);
    ECON_SCALE_PCT.store(pct, Relaxed);
    let _ = crate::ECON_SCALE.set(i64::from(pct));
}

/// Lazy-enabled trigger handles (kept disabled until someone picks their augment).
pub static TRIG_SALVO_FIRE: AtomicI64 = AtomicI64::new(NO_HANDLE);
pub static TRIG_DAMAGE_DECIDE: AtomicI64 = AtomicI64::new(NO_HANDLE);
pub static TRIG_BERSERK: AtomicI64 = AtomicI64::new(NO_HANDLE);
pub static TRIG_REFLECT: AtomicI64 = AtomicI64::new(NO_HANDLE);
pub static TRIG_PROMOTED: AtomicI64 = AtomicI64::new(NO_HANDLE);
pub static TRIG_FATAL_BLDG: AtomicI64 = AtomicI64::new(NO_HANDLE);
pub static TRIG_FATAL_CONYARD: AtomicI64 = AtomicI64::new(NO_HANDLE);
pub static TRIG_DEFEAT: AtomicI64 = AtomicI64::new(NO_HANDLE);
pub static TRIG_DEPLOYED: AtomicI64 = AtomicI64::new(NO_HANDLE);
pub static TRIG_GARRISON_ADD: AtomicI64 = AtomicI64::new(NO_HANDLE);
pub static TRIG_GARRISON_REM: AtomicI64 = AtomicI64::new(NO_HANDLE);
pub static TRIG_IFV_ADD: AtomicI64 = AtomicI64::new(NO_HANDLE);
pub static TRIG_IFV_REM: AtomicI64 = AtomicI64::new(NO_HANDLE);
pub static TRIG_CRUSHED: AtomicI64 = AtomicI64::new(NO_HANDLE);
pub static TRIG_MIND_TRANSFER: AtomicI64 = AtomicI64::new(NO_HANDLE);
pub static TRIG_ON_HIT_DMG: AtomicI64 = AtomicI64::new(NO_HANDLE);
// Batch 3 lazy-enabled triggers.
pub static TRIG_HOUSE_XFER_BLDG: AtomicI64 = AtomicI64::new(NO_HANDLE);
pub static TRIG_SPIED_BY: AtomicI64 = AtomicI64::new(NO_HANDLE);
pub static TRIG_TRANSPORT_EXIT: AtomicI64 = AtomicI64::new(NO_HANDLE);
pub static TRIG_SW_LAUNCHED: AtomicI64 = AtomicI64::new(NO_HANDLE);
pub static TRIG_PROD_ALLOWED: AtomicI64 = AtomicI64::new(NO_HANDLE);
pub static TRIG_FATAL_UNIT: AtomicI64 = AtomicI64::new(NO_HANDLE);
pub static TRIG_GATTLING_FIRE: AtomicI64 = AtomicI64::new(NO_HANDLE);

/// Cached once at scenario start: `1` if map has at least one cash-producing tech building (`S19`).
pub static MAP_HAS_CASH_TECH_BLDG: AtomicU32 = AtomicU32::new(0);

/// Round-robin house indices for staggered periodic scans (`G13`, `G16`, `G29`, `P21`).
pub static G13_HOUSE_IDX: AtomicU32 = AtomicU32::new(0);
pub static G29_HOUSE_IDX: AtomicU32 = AtomicU32::new(0);
pub static P21_HOUSE_IDX: AtomicU32 = AtomicU32::new(0);
pub static G16_LAST_EVAL: AtomicI32 = AtomicI32::new(0);
pub static G16_ASSET_CURSOR: AtomicU32 = AtomicU32::new(0);

/// Resolved superweapon warhead IDs for `G14` / `P18` (loaded from Rules at start).
const SW_WH_CAP: usize = 8;
static SW_WARHEAD_IDS: [AtomicI32; SW_WH_CAP] = [const { AtomicI32::new(-1) }; SW_WH_CAP];
static SW_WARHEAD_LEN: AtomicU32 = AtomicU32::new(0);
/// Resolved `[CombatDamage] C4Warhead=` ID (e.g. `Super`) used by engine forced kills
/// (`Blowup_All`, `Flag_To_Die`, bridge collapse, Chronosphere/IronCurtain organic kills).
static C4_WARHEAD_ID: AtomicI32 = AtomicI32::new(-1);

pub fn set_c4_warhead_id(wh_id: i32) {
    if wh_id >= 0 {
        C4_WARHEAD_ID.store(wh_id, Relaxed);
    }
}

pub fn c4_warhead_id() -> i32 {
    C4_WARHEAD_ID.load(Relaxed)
}

pub fn is_c4_warhead_id(wh_id: i32) -> bool {
    let c4 = C4_WARHEAD_ID.load(Relaxed);
    c4 >= 0 && wh_id == c4
}

pub fn push_sw_warhead_id(wh_id: i32) {
    if wh_id < 0 || is_sw_warhead_id(wh_id) {
        return;
    }
    let len = SW_WARHEAD_LEN.load(Relaxed) as usize;
    if len < SW_WH_CAP {
        SW_WARHEAD_IDS[len].store(wh_id, Relaxed);
        SW_WARHEAD_LEN.store((len + 1) as u32, Relaxed);
    }
}

pub fn is_sw_warhead_id(wh_id: i32) -> bool {
    if wh_id < 0 {
        return false;
    }
    let len = (SW_WARHEAD_LEN.load(Relaxed) as usize).min(SW_WH_CAP);
    for slot in &SW_WARHEAD_IDS[..len] {
        if slot.load(Relaxed) == wh_id {
            return true;
        }
    }
    false
}

/// Cached list of air TechnoTypes (`Category::Aircraft` + `JUMPJET`/`SCHP`/`DISK`)
/// for `P22_BACK_TO_BASICS` type forbidding.
const AIR_TYPE_CAP: usize = 64;
static AIR_TYPES: [AtomicI64; AIR_TYPE_CAP] = [const { AtomicI64::new(NO_HANDLE) }; AIR_TYPE_CAP];
static AIR_TYPE_LEN: AtomicU32 = AtomicU32::new(0);

pub fn push_air_type(ty: TypeRef) {
    if ty.is_none() {
        return;
    }
    let len = AIR_TYPE_LEN.load(Relaxed) as usize;
    for slot in &AIR_TYPES[..len.min(AIR_TYPE_CAP)] {
        if slot.load(Relaxed) == ty.0 {
            return;
        }
    }
    if len < AIR_TYPE_CAP {
        AIR_TYPES[len].store(ty.0, Relaxed);
        AIR_TYPE_LEN.store((len + 1) as u32, Relaxed);
    }
}

pub fn for_each_air_type(mut f: impl FnMut(TypeRef)) {
    let len = (AIR_TYPE_LEN.load(Relaxed) as usize).min(AIR_TYPE_CAP);
    for slot in &AIR_TYPES[..len] {
        let raw = slot.load(Relaxed);
        if raw != NO_HANDLE {
            f(TypeRef(raw));
        }
    }
}

/// Queue of units whose fatal hit was intercepted by Second Wind (P03) inside
/// read-only `on_decide`, to be buffed immediately in `on_frame`.
const SW_CAP: usize = 32;
static SW_QUEUE: [AtomicI64; SW_CAP] = [const { AtomicI64::new(NO_HANDLE) }; SW_CAP];
static SW_LEN: AtomicU32 = AtomicU32::new(0);

/// Active Second Wind (P03) units awaiting exact expiry frame (`now >= expire`).
const SW_ACTIVE_CAP: usize = 128;
static SW_ACTIVE_UNITS: [AtomicI64; SW_ACTIVE_CAP] =
    [const { AtomicI64::new(NO_HANDLE) }; SW_ACTIVE_CAP];
static SW_ACTIVE_EXPIRE: [AtomicI32; SW_ACTIVE_CAP] = [const { AtomicI32::new(0) }; SW_ACTIVE_CAP];
static SW_ACTIVE_LEN: AtomicU32 = AtomicU32::new(0);

/// Queue of Collector (P13) executions decided in `on_decide`.
const COLL_CAP: usize = 32;
static COLL_HOUSE: [AtomicI64; COLL_CAP] = [const { AtomicI64::new(NO_HANDLE) }; COLL_CAP];
static COLL_CELL: [AtomicI64; COLL_CAP] = [const { AtomicI64::new(NO_HANDLE) }; COLL_CAP];
static COLL_LEN: AtomicU32 = AtomicU32::new(0);

/// Queue of `S14_WAR_INSURANCE` building losses inspected while alive in read-only
/// `on_decide` (`FatalDamageDecision`), drained in `on_frame` for money refund & MCV drop.
const S14_Q_CAP: usize = 32;
static S14_Q_HOUSE: [AtomicI64; S14_Q_CAP] = [const { AtomicI64::new(NO_HANDLE) }; S14_Q_CAP];
static S14_Q_REFUND: [AtomicI32; S14_Q_CAP] = [const { AtomicI32::new(0) }; S14_Q_CAP];
static S14_Q_CONYARD_CELL: [AtomicI64; S14_Q_CAP] = [const { AtomicI64::new(NO_HANDLE) }; S14_Q_CAP];
static S14_Q_LEN: AtomicU32 = AtomicU32::new(0);
static S14_SEEN_VICTIM: [AtomicI64; S14_Q_CAP] = [const { AtomicI64::new(NO_HANDLE) }; S14_Q_CAP];
static S14_SEEN_CURSOR: AtomicU32 = AtomicU32::new(0);

pub fn queue_s14_bldg_loss(victim: Techno, house: House, refund: i32, conyard_cell: Cell) {
    let seen_idx = (S14_SEEN_CURSOR.fetch_add(1, Relaxed) as usize) % S14_Q_CAP;
    S14_SEEN_VICTIM[seen_idx].store(victim.0, Relaxed);
    let len = S14_Q_LEN.load(Relaxed) as usize;
    if len < S14_Q_CAP {
        S14_Q_HOUSE[len].store(house.0, Relaxed);
        S14_Q_REFUND[len].store(refund, Relaxed);
        S14_Q_CONYARD_CELL[len].store(conyard_cell.0, Relaxed);
        S14_Q_LEN.store((len + 1) as u32, Relaxed);
    }
}

pub fn s14_already_seen(victim: Techno) -> bool {
    if victim.is_none() {
        return false;
    }
    for slot in &S14_SEEN_VICTIM {
        if slot.load(Relaxed) == victim.0 {
            return true;
        }
    }
    false
}

pub fn drain_s14_bldg_losses(mut f: impl FnMut(House, i32, Cell)) {
    let len = (S14_Q_LEN.swap(0, Relaxed) as usize).min(S14_Q_CAP);
    if len == 0 {
        return;
    }
    let mut houses = [NO_HANDLE; S14_Q_CAP];
    let mut refunds = [0i32; S14_Q_CAP];
    let mut cells = [NO_HANDLE; S14_Q_CAP];
    for i in 0..len {
        houses[i] = S14_Q_HOUSE[i].swap(NO_HANDLE, Relaxed);
        refunds[i] = S14_Q_REFUND[i].swap(0, Relaxed);
        cells[i] = S14_Q_CONYARD_CELL[i].swap(NO_HANDLE, Relaxed);
    }
    for i in 0..len {
        if houses[i] != NO_HANDLE {
            f(House(houses[i]), refunds[i], Cell(cells[i]));
        }
    }
}

/// Queue of `P18_MICRO_DODGE` dodges decided in read-only `on_decide`, drained in `on_frame`.
const MISS_Q_CAP: usize = 32;
static MISS_Q_UNIT: [AtomicI64; MISS_Q_CAP] = [const { AtomicI64::new(NO_HANDLE) }; MISS_Q_CAP];
static MISS_Q_VHOUSE: [AtomicI64; MISS_Q_CAP] = [const { AtomicI64::new(NO_HANDLE) }; MISS_Q_CAP];
static MISS_Q_AHOUSE: [AtomicI64; MISS_Q_CAP] = [const { AtomicI64::new(NO_HANDLE) }; MISS_Q_CAP];
static MISS_Q_LEN: AtomicU32 = AtomicU32::new(0);

/// Per-unit throttle table for `P18` `"MISS"` floating text (prevents spam in big battles).
const MISS_CD_CAP: usize = 64;
static MISS_CD_UNIT: [AtomicI64; MISS_CD_CAP] = [const { AtomicI64::new(NO_HANDLE) }; MISS_CD_CAP];
static MISS_CD_UNTIL: [AtomicI32; MISS_CD_CAP] = [const { AtomicI32::new(0) }; MISS_CD_CAP];
static MISS_CD_CURSOR: AtomicU32 = AtomicU32::new(0);

pub fn queue_miss_dodge(victim: Techno, victim_house: House, attacker_house: House) {
    let len = MISS_Q_LEN.load(Relaxed) as usize;
    if len < MISS_Q_CAP {
        MISS_Q_UNIT[len].store(victim.0, Relaxed);
        MISS_Q_VHOUSE[len].store(victim_house.0, Relaxed);
        MISS_Q_AHOUSE[len].store(attacker_house.0, Relaxed);
        MISS_Q_LEN.store((len + 1) as u32, Relaxed);
    }
}

pub fn drain_miss_dodges(mut f: impl FnMut(Techno, House, House)) {
    let len = (MISS_Q_LEN.swap(0, Relaxed) as usize).min(MISS_Q_CAP);
    if len == 0 {
        return;
    }
    let mut units = [NO_HANDLE; MISS_Q_CAP];
    let mut vhouses = [NO_HANDLE; MISS_Q_CAP];
    let mut ahouses = [NO_HANDLE; MISS_Q_CAP];
    for i in 0..len {
        units[i] = MISS_Q_UNIT[i].swap(NO_HANDLE, Relaxed);
        vhouses[i] = MISS_Q_VHOUSE[i].swap(NO_HANDLE, Relaxed);
        ahouses[i] = MISS_Q_AHOUSE[i].swap(NO_HANDLE, Relaxed);
    }
    for i in 0..len {
        if units[i] != NO_HANDLE {
            f(Techno(units[i]), House(vhouses[i]), House(ahouses[i]));
        }
    }
}

/// Returns `true` if `unit` is allowed to emit a `"MISS"` popup at `now`,
/// and records a cooldown until `now + cooldown_frames`.
pub fn allow_miss_popup(unit: Techno, now: i32, cooldown_frames: i32) -> bool {
    for i in 0..MISS_CD_CAP {
        if MISS_CD_UNIT[i].load(Relaxed) == unit.0 {
            if now < MISS_CD_UNTIL[i].load(Relaxed) {
                return false;
            }
            MISS_CD_UNTIL[i].store(now + cooldown_frames, Relaxed);
            return true;
        }
    }
    for i in 0..MISS_CD_CAP {
        if MISS_CD_UNIT[i].load(Relaxed) == NO_HANDLE || now >= MISS_CD_UNTIL[i].load(Relaxed) {
            MISS_CD_UNIT[i].store(unit.0, Relaxed);
            MISS_CD_UNTIL[i].store(now + cooldown_frames, Relaxed);
            return true;
        }
    }
    let idx = (MISS_CD_CURSOR.fetch_add(1, Relaxed) as usize) % MISS_CD_CAP;
    MISS_CD_UNIT[idx].store(unit.0, Relaxed);
    MISS_CD_UNTIL[idx].store(now + cooldown_frames, Relaxed);
    true
}

/// Per-attacker 5-frame internal cooldown table for `P19_CHAIN_LIGHTNING`.
const CHAIN_CD_CAP: usize = 64;
static CHAIN_CD_UNIT: [AtomicI64; CHAIN_CD_CAP] =
    [const { AtomicI64::new(NO_HANDLE) }; CHAIN_CD_CAP];
static CHAIN_CD_UNTIL: [AtomicI32; CHAIN_CD_CAP] = [const { AtomicI32::new(0) }; CHAIN_CD_CAP];
static CHAIN_CD_CURSOR: AtomicU32 = AtomicU32::new(0);

pub fn allow_chain_lightning(attacker: Techno, now: i32, cooldown_frames: i32) -> bool {
    for i in 0..CHAIN_CD_CAP {
        if CHAIN_CD_UNIT[i].load(Relaxed) == attacker.0 {
            if now < CHAIN_CD_UNTIL[i].load(Relaxed) {
                return false;
            }
            CHAIN_CD_UNTIL[i].store(now + cooldown_frames, Relaxed);
            return true;
        }
    }
    for i in 0..CHAIN_CD_CAP {
        if CHAIN_CD_UNIT[i].load(Relaxed) == NO_HANDLE || now >= CHAIN_CD_UNTIL[i].load(Relaxed) {
            CHAIN_CD_UNIT[i].store(attacker.0, Relaxed);
            CHAIN_CD_UNTIL[i].store(now + cooldown_frames, Relaxed);
            return true;
        }
    }
    let idx = (CHAIN_CD_CURSOR.fetch_add(1, Relaxed) as usize) % CHAIN_CD_CAP;
    CHAIN_CD_UNIT[idx].store(attacker.0, Relaxed);
    CHAIN_CD_UNTIL[idx].store(now + cooldown_frames, Relaxed);
    true
}

/// `G14_COUNTER_PROTOCOL`: light/medium units mind-controlled from a G14 house,
/// automatically freed via `Action::clear_mind_control` after 60 frames (4 game sec).
const MC_RELEASE_CAP: usize = 64;
static MC_UNIT: [AtomicI64; MC_RELEASE_CAP] = [const { AtomicI64::new(NO_HANDLE) }; MC_RELEASE_CAP];
static MC_DUE: [AtomicI32; MC_RELEASE_CAP] = [const { AtomicI32::new(0) }; MC_RELEASE_CAP];
static MC_LEN: AtomicU32 = AtomicU32::new(0);

pub fn schedule_mc_release(unit: Techno, due_frame: i32) {
    let len = (MC_LEN.load(Relaxed) as usize).min(MC_RELEASE_CAP);
    for i in 0..len {
        if MC_UNIT[i].load(Relaxed) == unit.0 {
            MC_DUE[i].store(due_frame, Relaxed);
            return;
        }
    }
    if len < MC_RELEASE_CAP {
        MC_UNIT[len].store(unit.0, Relaxed);
        MC_DUE[len].store(due_frame, Relaxed);
        MC_LEN.store((len + 1) as u32, Relaxed);
    }
}

pub fn drain_due_mc_releases(now: i32, mut on_due: impl FnMut(Techno)) {
    let len = (MC_LEN.load(Relaxed) as usize).min(MC_RELEASE_CAP);
    if len == 0 {
        return;
    }
    let mut write = 0usize;
    for read in 0..len {
        let raw = MC_UNIT[read].load(Relaxed);
        let due = MC_DUE[read].load(Relaxed);
        if raw == NO_HANDLE {
            continue;
        }
        if now >= due {
            on_due(Techno(raw));
        } else {
            if write != read {
                MC_UNIT[write].store(raw, Relaxed);
                MC_DUE[write].store(due, Relaxed);
            }
            write += 1;
        }
    }
    for i in write..len {
        MC_UNIT[i].store(NO_HANDLE, Relaxed);
        MC_DUE[i].store(0, Relaxed);
    }
    MC_LEN.store(write as u32, Relaxed);
}

/// `S12_VEIN_RESONANCE` / `S17_QUEST_TYCOON`: per-harvester & per-slave `Storage`
/// tracker to detect positive unload deltas safely across ticks.
const MINER_CAP: usize = 256;
static MINER_HANDLE: [AtomicI64; MINER_CAP] = [const { AtomicI64::new(NO_HANDLE) }; MINER_CAP];
static MINER_STORAGE: [AtomicI32; MINER_CAP] = [const { AtomicI32::new(0) }; MINER_CAP];
static MINER_SEEN_FRAME: [AtomicI32; MINER_CAP] = [const { AtomicI32::new(0) }; MINER_CAP];
static MINER_LEN: AtomicU32 = AtomicU32::new(0);

/// Updates tracked storage for a live harvester/slave and returns the positive
/// decrease in bales (`prev - current`) when `prev > current`.
pub fn update_miner_storage(unit: Techno, current: i32, now: i32) -> i32 {
    let len = MINER_LEN.load(Relaxed) as usize;
    for i in 0..len {
        let h = MINER_HANDLE[i].load(Relaxed);
        if h == unit.0 {
            let prev = MINER_STORAGE[i].swap(current, Relaxed);
            MINER_SEEN_FRAME[i].store(now, Relaxed);
            return (prev - current).max(0);
        }
    }
    if len < MINER_CAP {
        MINER_HANDLE[len].store(unit.0, Relaxed);
        MINER_STORAGE[len].store(current, Relaxed);
        MINER_SEEN_FRAME[len].store(now, Relaxed);
        MINER_LEN.store((len + 1) as u32, Relaxed);
    }
    0
}

pub fn prune_stale_miners(now: i32) {
    let mut len = MINER_LEN.load(Relaxed) as usize;
    let mut i = 0;
    while i < len {
        if now - MINER_SEEN_FRAME[i].load(Relaxed) > 45 {
            len -= 1;
            MINER_HANDLE[i].store(MINER_HANDLE[len].load(Relaxed), Relaxed);
            MINER_STORAGE[i].store(MINER_STORAGE[len].load(Relaxed), Relaxed);
            MINER_SEEN_FRAME[i].store(MINER_SEEN_FRAME[len].load(Relaxed), Relaxed);
        } else {
            i += 1;
        }
    }
    MINER_LEN.store(len as u32, Relaxed);
}

/// Queue of berserk-tracked units (P07) so we can cleanly strip the red tint
/// and buff if they get healed back above 50% HP.
const BERSERK_CAP: usize = 128;
static BERSERK_UNITS: [AtomicI64; BERSERK_CAP] = [const { AtomicI64::new(NO_HANDLE) }; BERSERK_CAP];
static BERSERK_LEN: AtomicU32 = AtomicU32::new(0);

/// Queue of newly created in-limbo factory objects (`OnMap == 0` at `Event::BIRTH`)
/// waiting to exit onto the map (`OnMap == 1`) before finalizing hooks.
const LIMBO_CAP: usize = 256;
static LIMBO_UNITS: [AtomicI64; LIMBO_CAP] = [const { AtomicI64::new(NO_HANDLE) }; LIMBO_CAP];
static LIMBO_LEN: AtomicU32 = AtomicU32::new(0);

/// In-memory mirror of free/summoned unit handles so `S08_FIELD_SALVAGE` and
/// `G22_BONE_FORGE` still recognize free units even if `ObjectVar::get`
/// returns `Status::Gone` on a dead object during `Event::KILLED`.
const FREE_CAP: usize = 512;
static FREE_HANDLES: [AtomicI64; FREE_CAP] = [const { AtomicI64::new(NO_HANDLE) }; FREE_CAP];
static FREE_LEN: AtomicU32 = AtomicU32::new(0);
static FREE_CURSOR: AtomicU32 = AtomicU32::new(0);

/// Cached list of non-multiplayer / unbuildable TechnoTypes for `P14_SECRET_PROTOCOL`.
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
        .unwrap_or(Tier::Gold)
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
            slot.mask_words[0].store(0, Relaxed);
            slot.mask_words[1].store(0, Relaxed);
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

pub fn house_mask(house: House) -> AugmentMask {
    slot_of(house).map_or(AugmentMask::EMPTY, HouseSlot::mask)
}

pub fn active_slots() -> &'static [HouseSlot] {
    let n = (HOUSE_COUNT.load(Relaxed) as usize).min(MAX_HOUSES);
    &HOUSES[..n]
}

/// Each batch visits each house once per 15 frames. On large maps use the
/// twelve non-draft frames and offset batches so a single army's scans don't
/// coincide. Keep the original frame boundary for small matches.
pub fn periodic_slots(now: i32, offset: usize) -> &'static [HouseSlot] {
    let slots = active_slots();
    if slots.len() <= 6 {
        return if now % 15 == 0 { slots } else { &[] };
    }
    let phase = now as usize % 15;
    if phase % 5 == 0 {
        return &[];
    }
    let bucket = (phase - phase / 5 - 1 + offset) % 12;
    &slots[bucket * slots.len() / 12..(bucket + 1) * slots.len() / 12]
}

pub fn periodic_phase(now: i32, phase: i32) -> bool {
    now % 15 == if active_slots().len() <= 6 { 0 } else { phase }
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
    let enable = |h: i64| {
        if h != NO_HANDLE {
            let _ = TriggerRef(h).set_enabled(true);
        }
    };
    crate::effects_b4::enable_triggers(aug_id);
    match aug_id {
        id::P02_DOUBLE_SALVO | id::P10_IRON_TIDE | id::P11_PRISM_MATRIX => {
            enable(TRIG_SALVO_FIRE.load(Relaxed));
        }
        id::P03_SECOND_WIND
        | id::P06_DRONE_INFECTION
        | id::S09_JEWELED_ROUNDS
        | id::G10_GIANT_SLAYER
        | id::G12_ARMOR_PIERCER
        | id::P13_THE_COLLECTOR
        | id::G14_COUNTER_PROTOCOL
        | id::P18_MICRO_DODGE
        | id::P19_CHAIN_LIGHTNING => {
            enable(TRIG_DAMAGE_DECIDE.load(Relaxed));
            if aug_id == id::G14_COUNTER_PROTOCOL {
                enable(TRIG_MIND_TRANSFER.load(Relaxed));
            }
            if aug_id == id::P19_CHAIN_LIGHTNING {
                enable(TRIG_ON_HIT_DMG.load(Relaxed));
            }
        }
        id::G20_TESLA_PARALYSIS => {
            enable(TRIG_ON_HIT_DMG.load(Relaxed));
        }
        id::P07_BERSERKER_BLOOD => enable(TRIG_BERSERK.load(Relaxed)),
        id::G04_REACTIVE_ARMOR => enable(TRIG_REFLECT.load(Relaxed)),
        id::G11_VETERAN_CRADLE => {
            enable(TRIG_PROMOTED.load(Relaxed));
            enable(TRIG_FATAL_UNIT.load(Relaxed));
        }
        id::P26_QUEST_LEGEND_LEGION => enable(TRIG_PROMOTED.load(Relaxed)),
        id::S14_WAR_INSURANCE => {
            enable(TRIG_FATAL_BLDG.load(Relaxed));
            enable(TRIG_FATAL_CONYARD.load(Relaxed));
            enable(TRIG_DEFEAT.load(Relaxed));
        }
        id::S15_FORTIFY_POSITION => {
            enable(TRIG_DEPLOYED.load(Relaxed));
            enable(TRIG_GARRISON_ADD.load(Relaxed));
            enable(TRIG_GARRISON_REM.load(Relaxed));
        }
        id::G15_IRON_CHARGE => {
            enable(TRIG_CRUSHED.load(Relaxed));
        }
        id::G21_IFV_ARMOR => {
            enable(TRIG_IFV_ADD.load(Relaxed));
            enable(TRIG_IFV_REM.load(Relaxed));
        }
        id::G36_GATTLING_OVERDRIVE => {
            enable(TRIG_GATTLING_FIRE.load(Relaxed));
        }
        // Batch 3 lazy triggers
        id::S18_INFILTRATION_EXPERT => {
            enable(TRIG_HOUSE_XFER_BLDG.load(Relaxed));
            enable(TRIG_SPIED_BY.load(Relaxed));
        }
        id::S19_OIL_TYCOON => {
            enable(TRIG_HOUSE_XFER_BLDG.load(Relaxed));
        }
        id::S20_FLAK_NETWORK | id::G25_SHARPSHOOTER | id::P27_IRON_PULSE => {
            enable(TRIG_DAMAGE_DECIDE.load(Relaxed));
        }
        id::S24_ALLIED_COALITION => {
            enable(TRIG_PROD_ALLOWED.load(Relaxed));
        }
        id::S25_SLAVE_CONTRACT => {
            enable(TRIG_FATAL_BLDG.load(Relaxed));
            enable(TRIG_FATAL_UNIT.load(Relaxed));
        }
        id::G23_MOBILE_ASSAULT => {
            enable(TRIG_TRANSPORT_EXIT.load(Relaxed));
        }
        id::G24_SUPERWEAPON_OVERLOAD => {
            enable(TRIG_SW_LAUNCHED.load(Relaxed));
        }
        id::G27_QUEST_DEMOLITION => {
            enable(TRIG_DAMAGE_DECIDE.load(Relaxed));
            enable(TRIG_FATAL_BLDG.load(Relaxed));
        }
        id::S08_FIELD_SALVAGE | id::G01_BLOOD_BOUNTY => {
            enable(TRIG_FATAL_UNIT.load(Relaxed));
        }
        id::G28_BLOOD_VENGEANCE | id::P23_TIME_REWIND | id::P24_CHAIN_DETONATION => {
            enable(TRIG_FATAL_UNIT.load(Relaxed));
        }
        id::P25_LIFE_LEECH => {
            enable(TRIG_ON_HIT_DMG.load(Relaxed));
        }
        id::P30_FORCE_REQUISITION => {
            enable(TRIG_DAMAGE_DECIDE.load(Relaxed));
        }
        _ => {}
    }
}

// ------------------------------------------------------------ Batch 3 queues & throttles

/// Per-attacker 15-frame cooldown table for `G25_SHARPSHOOTER` execute.
const G25_CD_CAP: usize = 64;
static G25_CD_UNIT: [AtomicI64; G25_CD_CAP] = [const { AtomicI64::new(NO_HANDLE) }; G25_CD_CAP];
static G25_CD_UNTIL: [AtomicI32; G25_CD_CAP] = [const { AtomicI32::new(0) }; G25_CD_CAP];
static G25_CD_CURSOR: AtomicU32 = AtomicU32::new(0);

pub fn allow_g25_execute(attacker: Techno, now: i32, cooldown_frames: i32) -> bool {
    for i in 0..G25_CD_CAP {
        if G25_CD_UNIT[i].load(Relaxed) == attacker.0 {
            if now < G25_CD_UNTIL[i].load(Relaxed) {
                return false;
            }
            G25_CD_UNTIL[i].store(now + cooldown_frames, Relaxed);
            return true;
        }
    }
    for i in 0..G25_CD_CAP {
        if G25_CD_UNIT[i].load(Relaxed) == NO_HANDLE || now >= G25_CD_UNTIL[i].load(Relaxed) {
            G25_CD_UNIT[i].store(attacker.0, Relaxed);
            G25_CD_UNTIL[i].store(now + cooldown_frames, Relaxed);
            return true;
        }
    }
    let idx = (G25_CD_CURSOR.fetch_add(1, Relaxed) as usize) % G25_CD_CAP;
    G25_CD_UNIT[idx].store(attacker.0, Relaxed);
    G25_CD_UNTIL[idx].store(now + cooldown_frames, Relaxed);
    true
}

/// Queue of enemy building kills sampled in read-only `decide_fatal_building`
/// for `G27_QUEST_DEMOLITION`, `P28_PLUNDER_PROTOCOL`, and `S25_SLAVE_CONTRACT` (`YAREFN`).
const B3_BLDG_Q_CAP: usize = 32;
static B3_BLDG_KILLER_H: [AtomicI64; B3_BLDG_Q_CAP] =
    [const { AtomicI64::new(NO_HANDLE) }; B3_BLDG_Q_CAP];
static B3_BLDG_VICTIM_H: [AtomicI64; B3_BLDG_Q_CAP] =
    [const { AtomicI64::new(NO_HANDLE) }; B3_BLDG_Q_CAP];
static B3_BLDG_COST: [AtomicI32; B3_BLDG_Q_CAP] = [const { AtomicI32::new(0) }; B3_BLDG_Q_CAP];
static B3_BLDG_IS_SLAVE_MINER: [AtomicU32; B3_BLDG_Q_CAP] =
    [const { AtomicU32::new(0) }; B3_BLDG_Q_CAP];
static B3_BLDG_Q_LEN: AtomicU32 = AtomicU32::new(0);

pub fn queue_b3_bldg_fatal(
    victim_house: House,
    killer_house: House,
    cost: i32,
    is_slave_miner: bool,
) {
    let len = B3_BLDG_Q_LEN.load(Relaxed) as usize;
    if len < B3_BLDG_Q_CAP {
        B3_BLDG_VICTIM_H[len].store(victim_house.0, Relaxed);
        B3_BLDG_KILLER_H[len].store(killer_house.0, Relaxed);
        B3_BLDG_COST[len].store(cost, Relaxed);
        B3_BLDG_IS_SLAVE_MINER[len].store(u32::from(is_slave_miner), Relaxed);
        B3_BLDG_Q_LEN.store((len + 1) as u32, Relaxed);
    }
}

pub fn drain_b3_bldg_fatals(mut f: impl FnMut(House, House, i32, bool)) {
    let len = (B3_BLDG_Q_LEN.swap(0, Relaxed) as usize).min(B3_BLDG_Q_CAP);
    if len == 0 {
        return;
    }
    let mut vhs = [NO_HANDLE; B3_BLDG_Q_CAP];
    let mut khs = [NO_HANDLE; B3_BLDG_Q_CAP];
    let mut costs = [0i32; B3_BLDG_Q_CAP];
    let mut smins = [0u32; B3_BLDG_Q_CAP];
    for i in 0..len {
        vhs[i] = B3_BLDG_VICTIM_H[i].swap(NO_HANDLE, Relaxed);
        khs[i] = B3_BLDG_KILLER_H[i].swap(NO_HANDLE, Relaxed);
        costs[i] = B3_BLDG_COST[i].swap(0, Relaxed);
        smins[i] = B3_BLDG_IS_SLAVE_MINER[i].swap(0, Relaxed);
    }
    for i in 0..len {
        if vhs[i] != NO_HANDLE {
            f(House(vhs[i]), House(khs[i]), costs[i], smins[i] != 0);
        }
    }
}

/// Queue of live combat unit fatalities sampled in read-only `decide_fatal_unit`
/// for `S25` (`SMIN`), `G28` (Blood Vengeance), `P23` (Time Rewind), and `P24` (Chain Detonation).
pub struct UnitFatalSample {
    pub victim_handle: i64,
    pub victim_house: House,
    pub killer_house: House,
    pub killer_unit: Techno,
    pub ty: TypeRef,
    pub rank: u32,
    pub cost: u32,
    pub strength: i32,
    pub flags: u32, // bit 0 = free, bit 1 = air, bit 2 = slave_miner, bit 3 = non_combat_util, bit 4 = burst_wh
    pub cell: Cell,
    pub pos_x: i32,
    pub pos_y: i32,
}

const B3_UNIT_Q_CAP: usize = 48;
static UQ_VHANDLE: [AtomicI64; B3_UNIT_Q_CAP] = [const { AtomicI64::new(NO_HANDLE) }; B3_UNIT_Q_CAP];
static UQ_VHOUSE: [AtomicI64; B3_UNIT_Q_CAP] = [const { AtomicI64::new(NO_HANDLE) }; B3_UNIT_Q_CAP];
static UQ_KHOUSE: [AtomicI64; B3_UNIT_Q_CAP] = [const { AtomicI64::new(NO_HANDLE) }; B3_UNIT_Q_CAP];
static UQ_KUNIT: [AtomicI64; B3_UNIT_Q_CAP] = [const { AtomicI64::new(NO_HANDLE) }; B3_UNIT_Q_CAP];
static UQ_TY: [AtomicI64; B3_UNIT_Q_CAP] = [const { AtomicI64::new(NO_HANDLE) }; B3_UNIT_Q_CAP];
static UQ_RANK: [AtomicU32; B3_UNIT_Q_CAP] = [const { AtomicU32::new(0) }; B3_UNIT_Q_CAP];
static UQ_COST: [AtomicU32; B3_UNIT_Q_CAP] = [const { AtomicU32::new(0) }; B3_UNIT_Q_CAP];
static UQ_STR: [AtomicI32; B3_UNIT_Q_CAP] = [const { AtomicI32::new(0) }; B3_UNIT_Q_CAP];
static UQ_FLAGS: [AtomicU32; B3_UNIT_Q_CAP] = [const { AtomicU32::new(0) }; B3_UNIT_Q_CAP];
static UQ_CELL: [AtomicI64; B3_UNIT_Q_CAP] = [const { AtomicI64::new(NO_HANDLE) }; B3_UNIT_Q_CAP];
static UQ_POSX: [AtomicI32; B3_UNIT_Q_CAP] = [const { AtomicI32::new(0) }; B3_UNIT_Q_CAP];
static UQ_POSY: [AtomicI32; B3_UNIT_Q_CAP] = [const { AtomicI32::new(0) }; B3_UNIT_Q_CAP];
static UQ_LEN: AtomicU32 = AtomicU32::new(0);
static UQ_HEAD: AtomicU32 = AtomicU32::new(0);

pub fn queue_unit_fatal(s: UnitFatalSample) {
    let len = UQ_LEN.load(Relaxed) as usize;
    if len < B3_UNIT_Q_CAP {
        let i = (UQ_HEAD.load(Relaxed) as usize + len) % B3_UNIT_Q_CAP;
        UQ_VHANDLE[i].store(s.victim_handle, Relaxed);
        UQ_VHOUSE[i].store(s.victim_house.0, Relaxed);
        UQ_KHOUSE[i].store(s.killer_house.0, Relaxed);
        UQ_KUNIT[i].store(s.killer_unit.0, Relaxed);
        UQ_TY[i].store(s.ty.0, Relaxed);
        UQ_RANK[i].store(s.rank, Relaxed);
        UQ_COST[i].store(s.cost, Relaxed);
        UQ_STR[i].store(s.strength, Relaxed);
        UQ_FLAGS[i].store(s.flags, Relaxed);
        UQ_CELL[i].store(s.cell.0, Relaxed);
        UQ_POSX[i].store(s.pos_x, Relaxed);
        UQ_POSY[i].store(s.pos_y, Relaxed);
        UQ_LEN.store((len + 1) as u32, Relaxed);
    }
}

pub fn drain_unit_fatals(mut f: impl FnMut(UnitFatalSample)) {
    // Keep unprocessed G28/P24 effects in FIFO order after a mass casualty.
    // Deaths caused by this batch of explosions belong to the next frame.
    for _ in 0..UQ_LEN.load(Relaxed) {
        if budget_left() < 165_000 {
            break;
        }
        let i = UQ_HEAD.load(Relaxed) as usize;
        UQ_HEAD.store(((i + 1) % B3_UNIT_Q_CAP) as u32, Relaxed);
        UQ_LEN.fetch_sub(1, Relaxed);
        let vh = UQ_VHANDLE[i].swap(NO_HANDLE, Relaxed);
        let vhouse = House(UQ_VHOUSE[i].swap(NO_HANDLE, Relaxed));
        let khouse = House(UQ_KHOUSE[i].swap(NO_HANDLE, Relaxed));
        let kunit = Techno(UQ_KUNIT[i].swap(NO_HANDLE, Relaxed));
        let ty = TypeRef(UQ_TY[i].swap(NO_HANDLE, Relaxed));
        let rank = UQ_RANK[i].swap(0, Relaxed);
        let cost = UQ_COST[i].swap(0, Relaxed);
        let strength = UQ_STR[i].swap(0, Relaxed);
        let flags = UQ_FLAGS[i].swap(0, Relaxed);
        let cell = Cell(UQ_CELL[i].swap(NO_HANDLE, Relaxed));
        let pos_x = UQ_POSX[i].swap(0, Relaxed);
        let pos_y = UQ_POSY[i].swap(0, Relaxed);
        if vh != NO_HANDLE {
            f(UnitFatalSample {
                victim_handle: vh,
                victim_house: vhouse,
                killer_house: khouse,
                killer_unit: kunit,
                ty,
                rank,
                cost,
                strength,
                flags,
                cell,
                pos_x,
                pos_y,
            });
        }
    }
}

/// Queue of enemy vehicles spared at 1 HP by `P30_FORCE_REQUISITION` inside read-only
/// `decide_take_damage`, to be transferred to `new_owner` and healed to 50% in `flush_same_frame_b3`.
const P30_Q_CAP: usize = 32;
static P30_VICTIM: [AtomicI64; P30_Q_CAP] = [const { AtomicI64::new(NO_HANDLE) }; P30_Q_CAP];
static P30_NEW_OWNER: [AtomicI64; P30_Q_CAP] = [const { AtomicI64::new(NO_HANDLE) }; P30_Q_CAP];
static P30_Q_LEN: AtomicU32 = AtomicU32::new(0);

pub fn is_p30_pending(victim: Techno) -> bool {
    let len = (P30_Q_LEN.load(Relaxed) as usize).min(P30_Q_CAP);
    for slot in &P30_VICTIM[..len] {
        if slot.load(Relaxed) == victim.0 {
            return true;
        }
    }
    false
}

pub fn queue_p30_requisition(victim: Techno, new_owner: House) {
    let idx = P30_Q_LEN.load(Relaxed) as usize;
    if idx < P30_Q_CAP {
        P30_VICTIM[idx].store(victim.0, Relaxed);
        P30_NEW_OWNER[idx].store(new_owner.0, Relaxed);
        P30_Q_LEN.store((idx + 1) as u32, Relaxed);
    }
}

pub fn drain_p30_requisitions(mut f: impl FnMut(Techno, House)) {
    let len = (P30_Q_LEN.swap(0, Relaxed) as usize).min(P30_Q_CAP);
    for i in 0..len {
        let v = P30_VICTIM[i].swap(NO_HANDLE, Relaxed);
        let h = P30_NEW_OWNER[i].swap(NO_HANDLE, Relaxed);
        if v != NO_HANDLE && h != NO_HANDLE {
            f(Techno(v), House(h));
        }
    }
}

/// Per-oil-derrick extra cash payout timer for `S19_OIL_TYCOON`.
const OIL_CAP: usize = 64;
static OIL_HANDLE: [AtomicI64; OIL_CAP] = [const { AtomicI64::new(NO_HANDLE) }; OIL_CAP];
static OIL_LAST_PAY: [AtomicI32; OIL_CAP] = [const { AtomicI32::new(0) }; OIL_CAP];
static OIL_CURSOR: AtomicU32 = AtomicU32::new(0);

/// Checks whether an oil derrick is due for its `S19` bonus payout (`delay` frames).
pub fn poll_oil_derrick_due(bldg: Techno, now: i32, delay: i32) -> bool {
    let delay = delay.max(15);
    for i in 0..OIL_CAP {
        if OIL_HANDLE[i].load(Relaxed) == bldg.0 {
            let last = OIL_LAST_PAY[i].load(Relaxed);
            if now - last >= delay {
                OIL_LAST_PAY[i].store(now, Relaxed);
                return true;
            }
            return false;
        }
    }
    let idx = (0..OIL_CAP)
        .find(|&i| OIL_HANDLE[i].load(Relaxed) == NO_HANDLE)
        .unwrap_or_else(|| (OIL_CURSOR.fetch_add(1, Relaxed) as usize) % OIL_CAP);
    OIL_HANDLE[idx].store(bldg.0, Relaxed);
    OIL_LAST_PAY[idx].store(now, Relaxed);
    false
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

/// Lightweight runtime captive tracker for non-P09 stock `MIND` units.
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

pub fn drain_expired_or_defeated_second_wind(
    now: i32,
    mut is_defeated: impl FnMut(Techno) -> bool,
    mut on_expire: impl FnMut(Techno),
    mut on_defeated: impl FnMut(Techno),
) {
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
        let unit = Techno(raw);
        if is_defeated(unit) {
            on_defeated(unit);
        } else if now >= exp {
            on_expire(unit);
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
    let len = FREE_LEN.load(Relaxed) as usize;
    let idx = if len < FREE_CAP {
        FREE_LEN.store((len + 1) as u32, Relaxed);
        len
    } else {
        (FREE_CURSOR.fetch_add(1, Relaxed) as usize) % FREE_CAP
    };
    FREE_HANDLES[idx].store(unit.0, Relaxed);
}

fn free_index(unit: Techno) -> Option<usize> {
    let len = FREE_LEN.load(Relaxed) as usize;
    FREE_HANDLES[..len].iter().position(|slot| slot.load(Relaxed) == unit.0)
}

pub fn is_free_unit_cached(unit: Techno) -> bool {
    free_index(unit).is_some()
}

/// Exact cost cache sampled synchronously in `decide_fatal_unit` before `uninit`,
/// consumed by `handle_killed` so `S08`/`G01`/`G11` never fall back to fake costs
/// when the dead handle is already `Status::Gone`.
const FATAL_COST_CAP: usize = 64;
static FATAL_COST_HANDLE: [AtomicI64; FATAL_COST_CAP] =
    [const { AtomicI64::new(NO_HANDLE) }; FATAL_COST_CAP];
static FATAL_COST_VAL: [AtomicI32; FATAL_COST_CAP] = [const { AtomicI32::new(0) }; FATAL_COST_CAP];
static FATAL_COST_CURSOR: AtomicU32 = AtomicU32::new(0);

pub fn record_fatal_unit_cost(victim: Techno, cost: i32) {
    if victim.is_none() || cost < 0 {
        return;
    }
    for i in 0..FATAL_COST_CAP {
        if FATAL_COST_HANDLE[i].load(Relaxed) == victim.0 {
            FATAL_COST_VAL[i].store(cost, Relaxed);
            return;
        }
    }
    let idx = (0..FATAL_COST_CAP)
        .find(|&i| FATAL_COST_HANDLE[i].load(Relaxed) == NO_HANDLE)
        .unwrap_or_else(|| (FATAL_COST_CURSOR.fetch_add(1, Relaxed) as usize) % FATAL_COST_CAP);
    FATAL_COST_HANDLE[idx].store(victim.0, Relaxed);
    FATAL_COST_VAL[idx].store(cost, Relaxed);
}

pub fn take_fatal_unit_cost(victim: Techno) -> Option<i32> {
    if victim.is_none() {
        return None;
    }
    for i in 0..FATAL_COST_CAP {
        if FATAL_COST_HANDLE[i].load(Relaxed) == victim.0 {
            FATAL_COST_HANDLE[i].store(NO_HANDLE, Relaxed);
            return Some(FATAL_COST_VAL[i].swap(0, Relaxed));
        }
    }
    None
}

/// Birth-time cost cache for mobile units (covers non-damage kills such as tank crushes
/// that bypass `FatalDamageDecision` and arrive in `Event::KILLED` as `Status::Gone`).
const UNIT_COST_CAP: usize = 4096;
const UNIT_COST_MASK: usize = UNIT_COST_CAP - 1;
static UNIT_COST_HANDLE: [AtomicI64; UNIT_COST_CAP] =
    [const { AtomicI64::new(NO_HANDLE) }; UNIT_COST_CAP];
static UNIT_COST_VAL: [AtomicI32; UNIT_COST_CAP] = [const { AtomicI32::new(0) }; UNIT_COST_CAP];
pub static UNIT_COSTS_SEEDED: AtomicU32 = AtomicU32::new(0);

fn unit_cost_hash(k: i64) -> usize {
    let mut x = (k as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    x ^= x >> 29;
    x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^= x >> 32;
    (x as usize) & UNIT_COST_MASK
}

pub fn record_unit_cost(unit: Techno, cost: i32) {
    if unit.is_none() || cost <= 0 {
        return;
    }
    let start = unit_cost_hash(unit.0);
    let mut empty = None;
    for off in 0..8 {
        let idx = (start + off) & UNIT_COST_MASK;
        let cur = UNIT_COST_HANDLE[idx].load(Relaxed);
        if cur == unit.0 {
            UNIT_COST_VAL[idx].store(cost, Relaxed);
            return;
        }
        if cur == NO_HANDLE && empty.is_none() {
            empty = Some(idx);
        }
    }
    let idx = empty.unwrap_or(start);
    UNIT_COST_HANDLE[idx].store(unit.0, Relaxed);
    UNIT_COST_VAL[idx].store(cost, Relaxed);
}

pub fn take_unit_cost(unit: Techno) -> Option<i32> {
    if unit.is_none() {
        return None;
    }
    let start = unit_cost_hash(unit.0);
    for off in 0..8 {
        let idx = (start + off) & UNIT_COST_MASK;
        if UNIT_COST_HANDLE[idx].load(Relaxed) == unit.0 {
            UNIT_COST_HANDLE[idx].store(NO_HANDLE, Relaxed);
            return Some(UNIT_COST_VAL[idx].swap(0, Relaxed));
        }
    }
    None
}

pub fn take_free_unit(unit: Techno) -> bool {
    let Some(i) = free_index(unit) else { return false };
    let last = FREE_LEN.fetch_sub(1, Relaxed) as usize - 1;
    FREE_HANDLES[i].store(FREE_HANDLES[last].load(Relaxed), Relaxed);
    true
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

// ------------------------------------------------------------ G22 / P06 deferred spawns & G22 diagnostics

const DEFER_SPAWN_CAP: usize = 64;

static G22_Q_HOUSE: [AtomicI64; DEFER_SPAWN_CAP] =
    [const { AtomicI64::new(NO_HANDLE) }; DEFER_SPAWN_CAP];
static G22_Q_CELL: [AtomicI64; DEFER_SPAWN_CAP] =
    [const { AtomicI64::new(NO_HANDLE) }; DEFER_SPAWN_CAP];
static G22_Q_RETRIES: [AtomicU32; DEFER_SPAWN_CAP] = [const { AtomicU32::new(0) }; DEFER_SPAWN_CAP];
static G22_Q_LEN: AtomicU32 = AtomicU32::new(0);

static P06_Q_HOUSE: [AtomicI64; DEFER_SPAWN_CAP] =
    [const { AtomicI64::new(NO_HANDLE) }; DEFER_SPAWN_CAP];
static P06_Q_CELL: [AtomicI64; DEFER_SPAWN_CAP] =
    [const { AtomicI64::new(NO_HANDLE) }; DEFER_SPAWN_CAP];
static P06_Q_RETRIES: [AtomicU32; DEFER_SPAWN_CAP] = [const { AtomicU32::new(0) }; DEFER_SPAWN_CAP];
static P06_Q_LEN: AtomicU32 = AtomicU32::new(0);

pub fn queue_g22_spawn(house: House, cell: Cell) -> bool {
    if house.is_none() || cell.is_none() {
        return false;
    }
    let len = G22_Q_LEN.load(Relaxed) as usize;
    if len >= DEFER_SPAWN_CAP {
        return false;
    }
    G22_Q_HOUSE[len].store(house.0, Relaxed);
    G22_Q_CELL[len].store(cell.0, Relaxed);
    G22_Q_RETRIES[len].store(0, Relaxed);
    G22_Q_LEN.store((len + 1) as u32, Relaxed);
    true
}

/// Calls `f(house, cell, retries)` for each queued G22 spawn in FIFO order.
/// Return `true` to keep the entry for next frame (budget deferral) and stop draining this frame.
pub fn drain_g22_spawns(mut f: impl FnMut(House, Cell, u32) -> bool) {
    let len = G22_Q_LEN.load(Relaxed) as usize;
    if len == 0 {
        return;
    }
    let mut keep_from = len;
    for i in 0..len {
        let h = House(G22_Q_HOUSE[i].load(Relaxed));
        let c = Cell(G22_Q_CELL[i].load(Relaxed));
        let r = G22_Q_RETRIES[i].load(Relaxed);
        if f(h, c, r) {
            G22_Q_RETRIES[i].store(r.saturating_add(1), Relaxed);
            keep_from = i;
            break;
        }
    }
    if keep_from == 0 {
        return;
    }
    let rem = len - keep_from;
    for i in 0..rem {
        G22_Q_HOUSE[i].store(G22_Q_HOUSE[keep_from + i].load(Relaxed), Relaxed);
        G22_Q_CELL[i].store(G22_Q_CELL[keep_from + i].load(Relaxed), Relaxed);
        G22_Q_RETRIES[i].store(G22_Q_RETRIES[keep_from + i].load(Relaxed), Relaxed);
    }
    G22_Q_LEN.store(rem as u32, Relaxed);
}

pub fn queue_p06_spawn(house: House, cell: Cell) {
    if house.is_none() || cell.is_none() {
        return;
    }
    let len = P06_Q_LEN.load(Relaxed) as usize;
    if len >= DEFER_SPAWN_CAP {
        return;
    }
    P06_Q_HOUSE[len].store(house.0, Relaxed);
    P06_Q_CELL[len].store(cell.0, Relaxed);
    P06_Q_RETRIES[len].store(0, Relaxed);
    P06_Q_LEN.store((len + 1) as u32, Relaxed);
}

/// Calls `f(house, cell, retries)` for each queued P06 spawn in FIFO order.
/// Return `true` to keep the entry for next frame (budget deferral) and stop draining this frame.
pub fn drain_p06_spawns(mut f: impl FnMut(House, Cell, u32) -> bool) {
    let len = P06_Q_LEN.load(Relaxed) as usize;
    if len == 0 {
        return;
    }
    let mut keep_from = len;
    for i in 0..len {
        let h = House(P06_Q_HOUSE[i].load(Relaxed));
        let c = Cell(P06_Q_CELL[i].load(Relaxed));
        let r = P06_Q_RETRIES[i].load(Relaxed);
        if f(h, c, r) {
            P06_Q_RETRIES[i].store(r.saturating_add(1), Relaxed);
            keep_from = i;
            break;
        }
    }
    if keep_from == 0 {
        return;
    }
    let rem = len - keep_from;
    for i in 0..rem {
        P06_Q_HOUSE[i].store(P06_Q_HOUSE[keep_from + i].load(Relaxed), Relaxed);
        P06_Q_CELL[i].store(P06_Q_CELL[keep_from + i].load(Relaxed), Relaxed);
        P06_Q_RETRIES[i].store(P06_Q_RETRIES[keep_from + i].load(Relaxed), Relaxed);
    }
    P06_Q_LEN.store(rem as u32, Relaxed);
}
