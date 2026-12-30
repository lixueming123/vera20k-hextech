//! Batch 3 Hextech Augment implementations v2.0 (`S18`–`S25`, `G23`–`G29`, `P23`–`P29`).

use core::sync::atomic::Ordering::Relaxed;

use hextech_data::{AugmentMask, G27_QUEST_TARGET, P26_QUEST_TARGET, S22_LOAN_TARGET, id};
use vera20k_sdk::prelude::*;
use vera20k_sdk::{
    FatalDamageDecision, HouseTransferredEvent, NO_HANDLE, ProductionAllowedDecision, StockEvent,
    SuperWeaponLaunchedEvent, TakeDamageEvent, TransportExitedEvent, get, ini, lookup, set,
};

use crate::effects::{
    GRP_PICK_FLASH, ModDmgKind, SwRef, apply_passive_modifiers, collect_living_related_houses,
    collect_owned_of_type, deal_mod_damage, first_anim, first_warhead, has_deploys_into,
    is_free_slave_unit, is_free_unit, is_non_combat_utility_vehicle, is_trainable, mark_free_unit,
    matches_any_type, notify_spawn, object_category, spawn_near_compact, spawn_unit_for_house,
};
use crate::effects_b2::{
    HERO_TYPES, SUPERWEAPON_BUILDINGS, broadcast_quest_done, has_build_limit, is_defense_building,
    is_enemy_house, is_paid_factory_birth, is_wall_building, rule_truthy, spawn_naval_for_house,
    sync_quest_var,
};
use crate::rules_patch::{HEX_BURST_WH, HEX_CHAIN_WH, HEX_ORBITAL_WH, HEX_RAD_DEATH_WH, HEX_REFLECT_WH};
use crate::state::{self, HouseSlot, Side, UnitFatalSample};
use crate::{
    BORN_ELITE, CAP_PAID, G23_EXIT_CD, G26_PAID, IRON_PULSE_UNTIL, LEECH_CD, OIL_PAID,
    P26_COUNTED, P30_CAPTURED, P31_BUFFED, SPY_PAID, SUPPLY_NEXT, VENGE_STACKS,
};

// Distinct Batch 3 modifier groups (never collide with Batch 1 102..400 or Batch 2 512..551).
pub const GRP_S18_ARMOR: i32 = 600;
pub const GRP_S18_SPEED: i32 = 601;
pub const GRP_S18_CAP_ARMOR: i32 = 602;
pub const GRP_S19_TECH_ARMOR: i32 = 603;
pub const GRP_S20_FLAK_RANGE: i32 = 604;
pub const GRP_S22_DEBT_BUILD: i32 = 605;
pub const GRP_S23_INF_ARMOR: i32 = 606;
pub const GRP_S24_FIRE: i32 = 607;
pub const GRP_S24_ARMOR: i32 = 608;
pub const GRP_S25_SLAV_ARMOR: i32 = 609;
pub const GRP_S25_SLAV_SPEED: i32 = 610;
pub const GRP_G23_SPEED: i32 = 611;
pub const GRP_G23_ARMOR: i32 = 612;
pub const GRP_G23_EXIT_FIRE: i32 = 613;
pub const GRP_G24_SW_ARMOR: i32 = 614;
pub const GRP_G25_SNIPE_RANGE: i32 = 615;
pub const GRP_G26_DEF_ARMOR: i32 = 616;
pub const GRP_G28_VENGE_FIRE: i32 = 617;
pub const GRP_G28_VENGE_ROF: i32 = 618;
pub const GRP_G29_ALLY_FIRE: i32 = 619;
pub const GRP_P26_ELITE_FIRE: i32 = 620;
pub const GRP_P26_ELITE_ARMOR: i32 = 621;
pub const GRP_P27_PULSE_TINT: i32 = 622;
pub const GRP_P28_VAULT_FIRE: i32 = 623;
pub const GRP_P31_SUPPLY_FIRE: i32 = 624;
pub const GRP_P31_SUPPLY_ARMOR: i32 = 625;

const S18_CAP_ARMOR_FRAMES: i32 = 225;       // 15 game sec
const S21_HEAL_INTERVAL_FRAMES: i32 = 120;   // 8 game sec
const S22_FIRST_DUE_FRAMES: i32 = 900;       // 60 game sec
const S22_INSTALLMENT_FRAMES: i32 = 675;     // 45 game sec
const G23_CARGO_HEAL_FRAMES: i32 = 60;       // 4 game sec
const G23_EXIT_BUFF_FRAMES: i32 = 150;       // 10 game sec
const G23_EXIT_CD_FRAMES: i32 = 225;         // 15 game sec
const G26_DEF_HEAL_FRAMES: i32 = 90;         // 6 game sec
const G28_VENGE_FRAMES: i32 = 90;            // 6 game sec
const G29_AURA_FRAMES: i32 = 45;             // 3 game sec (refreshed every ~2s)
const P23_REWIND_INTERVAL_FRAMES: i32 = 3150;// 210 game sec (3.5 min)
const P25_LEECH_CD_FRAMES: i32 = 8;          // 8-frame per-attacker throttle
const P27_PULSE_INTERVAL_FRAMES: i32 = 900;  // 60 game sec
const P27_PULSE_RETRY_FRAMES: i32 = 225;     // 15 game sec when no damaged units
const P28_INTEREST_FRAMES: i32 = 675;        // 45 game sec
const P28_FIRE_POLL_FRAMES: i32 = 60;        // 4 game sec
const P31_SUPPLY_INTERVAL_FRAMES: i32 = 900; // 60 game sec
const P27_PULSE_DURATION_FRAMES: i32 = 210;  // 14 game sec (3.5s @ 60 TPS)

const INFILTRATORS: &[&str] = &["ENGINEER", "SENGINEER", "YENGINEER", "SPY"];
const FLAK_RANGE_WHITELIST: &[&str] = &[
    "NASAM", "AEGIS", "NAFLAK", "FLAKT", "HTK", "HYD", "YAGGUN",
];
const AERIAL_TARGETS: &[&str] = &["JUMPJET", "SCHP", "DISK"];
const ALLIED_COALITION_UNITS: &[&str] = &["BEAG", "GTGCAN", "TNKD", "SNIPE"];
const G25_RANGE_UNITS: &[&str] = &["SNIPE", "TANY", "GHOST"];
const P27_EXCLUDED_UNITS: &[&str] = &["DTRUCK", "TERROR", "DRON"];
const PARADROP_PLANES: &[&str] = &["PDPLANE", "SPYP"];
const FIXED_WING_AIR: &[&str] = &["ORCA", "BEAG"];

// S24 Allied Coalition prerequisite bitmask bits.
const PREREQ_AIR_RADAR: u32 = 1 << 0; // GAAIRC / AMRADR
const PREREQ_WEAP: u32 = 1 << 1;      // GAWEAP
const PREREQ_PILE: u32 = 1 << 2;      // GAPILE
const PREREQ_CNST: u32 = 1 << 3;      // GACNST
const PREREQ_TECH: u32 = 1 << 4;      // GATECH

// UnitFatalSample flags.
const UF_FREE: u32 = 1 << 0;
const UF_AIR: u32 = 1 << 1;
const UF_SLAVE_MINER: u32 = 1 << 2;
const UF_NON_COMBAT_UTIL: u32 = 1 << 3;
const UF_BURST_WH: u32 = 1 << 4;

fn has(mask: AugmentMask, aug_id: u8) -> bool {
    mask.has(aug_id)
}

// ------------------------------------------------------------ Startup scan

/// Scans the map once at scenario start to detect any cash-producing tech building
/// (`ProduceCashAmount > 0`, e.g. `CAOILD`) for `S19_OIL_TYCOON` eligibility.
pub fn scan_map_tech_buildings() {
    let mut buf = [0i64; 64];
    let mut after = 0;
    for _ in 0..16 {
        let Ok((n, next)) = Find::objects().page(&mut buf, after) else {
            break;
        };
        for &raw in &buf[..n] {
            let obj = Techno(raw);
            if object_category(obj) == Some(Category::Building) && produce_cash_amount(obj) > 0 {
                state::MAP_HAS_CASH_TECH_BLDG.store(1, Relaxed);
                return;
            }
        }
        if next == 0 {
            break;
        }
        after = next;
    }
}

// ------------------------------------------------------------ Draft eligibility helpers

pub fn house_owns_sw_building(house: House) -> bool {
    let mut buf = [NO_HANDLE; 32];
    for &(bldg_name, _) in &SUPERWEAPON_BUILDINGS {
        if let Ok(ty) = TypeRef::techno_type(bldg_name) {
            if collect_owned_of_type(house, ty, &mut buf) > 0 {
                return true;
            }
        }
    }
    false
}

pub fn house_has_sw_augment(mask: AugmentMask) -> bool {
    has(mask, id::G06_IRON_SUPPORT)
        || has(mask, id::P08_ARMS_RACE)
        || has(mask, id::P14_SECRET_PROTOCOL)
}

pub fn has_living_ally(house: House) -> bool {
    let mut buf = [NO_HANDLE; hextech_data::MAX_HOUSES];
    let Ok((n, _)) = Find::houses()
        .seen_by(house)
        .where_prop(Prop::Relation, Op::Eq, Relation::Ally as i64)
        .page(&mut buf, 0)
    else {
        return false;
    };
    for &raw in &buf[..n] {
        let ah = House(raw);
        if ah != house && state::slot_of(ah).is_some() && get(ah, Prop::IsDefeated) != Ok(1) {
            return true;
        }
    }
    false
}

pub fn enemy_has_air_supremacy(house: House) -> bool {
    for other in state::active_slots() {
        let eh = other.house();
        if eh != house
            && has(other.mask(), id::G09_AIR_SUPREMACY)
            && is_enemy_house(house, eh)
            && get(eh, Prop::IsDefeated) != Ok(1)
        {
            return true;
        }
    }
    false
}

// ------------------------------------------------------------ Pick handlers

pub fn on_augment_picked_b3(slot: &HouseSlot, aug_id: u8, now: i32) {
    let house = slot.house();
    let mask = slot.mask();
    match aug_id {
        id::S18_INFILTRATION_EXPERT => {
            let eng_name = match slot.side() {
                Side::Allied => "ENGINEER",
                Side::Soviet => "SENGINEER",
                Side::Yuri => "YENGINEER",
            };
            if let Ok(ty) = TypeRef::techno_type(eng_name) {
                if let Some((unit, cell)) = spawn_unit_for_house(house, ty, false) {
                    mark_free_unit(unit);
                    apply_passive_modifiers(unit, Category::Infantry, mask);
                    notify_spawn(slot, id::S18_INFILTRATION_EXPERT, 1, cell);
                }
            }
        }
        id::S21_FIELD_MEDIC => {
            slot.s21_last_inf_heal.store(now, Relaxed);
        }
        id::S22_WAR_LOAN => {
            let _ = Action::add_money(house, state::scale_cash(3500));
            slot.s22_next_due.store(now + S22_FIRST_DUE_FRAMES, Relaxed);
            slot.s22_billed.store(0, Relaxed);
            slot.s22_debt.store(0, Relaxed);
            slot.s22_paid_count.store(0, Relaxed);
            slot.s22_penalty_on.store(0, Relaxed);
            sync_quest_var(slot);
        }
        id::S24_ALLIED_COALITION => {
            refresh_s24_prereqs(slot);
        }
        id::G23_MOBILE_ASSAULT => {
            slot.g23_last_cargo_heal.store(now, Relaxed);
        }
        id::G24_SUPERWEAPON_OVERLOAD => {
            tick_g24_superweapon_boost(slot);
        }
        id::G26_FORTRESS_WORKS => {
            slot.g26_last_def_heal.store(now, Relaxed);
            // Mark existing completed defense buildings as already paid so picking G26
            // mid-game does not retro-refund buildings finished before the pick.
            mark_existing_defenses_paid(house);
        }
        id::G27_QUEST_DEMOLITION => {
            sync_quest_var(slot);
        }
        id::P26_QUEST_LEGEND_LEGION => {
            // Immediately credit any existing combat-earned (non-born-elite) 3-star units!
            seed_p26_existing_elites(slot);
        }
        id::G29_BROTHERS_IN_ARMS => {
            distribute_g29_ally_funds(house);
        }
        id::P23_TIME_REWIND => {
            slot.p23_last_rewind.store(now, Relaxed);
        }
        id::P27_IRON_PULSE => {
            // Fire first pulse soon (or immediately if someone is wounded).
            if run_p27_iron_pulse(slot, now) {
                slot.p27_next_pulse.store(now + P27_PULSE_INTERVAL_FRAMES, Relaxed);
            } else {
                slot.p27_next_pulse.store(now + P27_PULSE_RETRY_FRAMES, Relaxed);
            }
        }
        id::P28_COMPOUND_VAULT => {
            slot.p28_last_interest.store(now, Relaxed);
            slot.p28_last_fire_poll.store(now, Relaxed);
            refresh_p28_vault_fire(slot, true);
        }
        id::P31_ORBITAL_SUPPLY => {
            run_p31_orbital_supply(slot);
            let next = now + P31_SUPPLY_INTERVAL_FRAMES;
            slot.p31_next_supply.store(next, Relaxed);
            let _ = SUPPLY_NEXT.set(house, i64::from(next));
        }
        _ => {}
    }
}

// ------------------------------------------------------------ Passive modifiers

pub fn apply_passive_modifiers_b3(
    obj: Techno,
    cat: Category,
    slot: &HouseSlot,
    mask: AugmentMask,
) {
    let is_building = cat == Category::Building;
    let is_mobile = matches!(cat, Category::Infantry | Category::Vehicle | Category::Aircraft);

    // S18: Engineers & Spies +100% HP (Armor x2.0), +30% speed.
    if cat == Category::Infantry
        && has(mask, id::S18_INFILTRATION_EXPERT)
        && matches_any_type(obj, INFILTRATORS)
    {
        let _ = Modifier::new(
            obj,
            Prop::ArmorMultiplier,
            ModifierOp::Multiply,
            fixed(2.0),
            -1,
            0,
            GRP_S18_ARMOR,
        );
        let _ = Modifier::new(
            obj,
            Prop::SpeedMultiplier,
            ModifierOp::Multiply,
            fixed(1.30),
            -1,
            0,
            GRP_S18_SPEED,
        );
    }

    // S19: Owned tech buildings +50% armor.
    if is_building && has(mask, id::S19_OIL_TYCOON) && is_tech_building(obj) {
        let _ = Modifier::new(
            obj,
            Prop::ArmorMultiplier,
            ModifierOp::Multiply,
            fixed(1.50),
            -1,
            0,
            GRP_S19_TECH_ARMOR,
        );
    }

    // S20: Pure-AA whitelist +2 cells (+512 leptons) range.
    if has(mask, id::S20_FLAK_NETWORK) && matches_any_type(obj, FLAK_RANGE_WHITELIST) {
        let _ = Modifier::new(
            obj,
            Prop::WeaponRangeExtra,
            ModifierOp::Add,
            512,
            -1,
            0,
            GRP_S20_FLAK_RANGE,
        );
    }

    // S23: Conscripts & Flak Troopers +25% armor.
    if cat == Category::Infantry
        && has(mask, id::S23_PEOPLES_MOBILIZATION)
        && matches_any_type(obj, &["E2", "FLAKT"])
    {
        let _ = Modifier::new(
            obj,
            Prop::ArmorMultiplier,
            ModifierOp::Multiply,
            fixed(1.25),
            -1,
            0,
            GRP_S23_INF_ARMOR,
        );
    }

    // S24: Allied country-exclusive units +10% firepower & +10% armor.
    if has(mask, id::S24_ALLIED_COALITION) && matches_any_type(obj, ALLIED_COALITION_UNITS) {
        let _ = Modifier::new(
            obj,
            Prop::FirepowerMultiplier,
            ModifierOp::Multiply,
            fixed(1.10),
            -1,
            0,
            GRP_S24_FIRE,
        );
        let _ = Modifier::new(
            obj,
            Prop::ArmorMultiplier,
            ModifierOp::Multiply,
            fixed(1.10),
            -1,
            0,
            GRP_S24_ARMOR,
        );
    }

    // S25: Yuri Slaves +100% HP (Armor x2.0), +25% speed.
    if cat == Category::Infantry
        && has(mask, id::S25_SLAVE_CONTRACT)
        && matches_any_type(obj, &["SLAV"])
    {
        let _ = Modifier::new(
            obj,
            Prop::ArmorMultiplier,
            ModifierOp::Multiply,
            fixed(2.0),
            -1,
            0,
            GRP_S25_SLAV_ARMOR,
        );
        let _ = Modifier::new(
            obj,
            Prop::SpeedMultiplier,
            ModifierOp::Multiply,
            fixed(1.25),
            -1,
            0,
            GRP_S25_SLAV_SPEED,
        );
    }

    // G23: Transports (`Passengers > 0`, non-building) +25% speed, +30% armor.
    if matches!(cat, Category::Vehicle | Category::Aircraft)
        && has(mask, id::G23_MOBILE_ASSAULT)
        && is_transport_unit(obj)
    {
        let _ = Modifier::new(
            obj,
            Prop::SpeedMultiplier,
            ModifierOp::Multiply,
            fixed(1.25),
            -1,
            0,
            GRP_G23_SPEED,
        );
        let _ = Modifier::new(
            obj,
            Prop::ArmorMultiplier,
            ModifierOp::Multiply,
            fixed(1.30),
            -1,
            0,
            GRP_G23_ARMOR,
        );
    }

    // G24: Superweapon buildings +40% armor.
    if is_building && has(mask, id::G24_SUPERWEAPON_OVERLOAD) && is_superweapon_building(obj) {
        let _ = Modifier::new(
            obj,
            Prop::ArmorMultiplier,
            ModifierOp::Multiply,
            fixed(1.40),
            -1,
            0,
            GRP_G24_SW_ARMOR,
        );
    }

    // G25: Elite anti-infantry sharpshooters (`SNIPE`/`TANY`/`GHOST`) +1 cell (+256) range.
    if cat == Category::Infantry
        && has(mask, id::G25_SHARPSHOOTER)
        && matches_any_type(obj, G25_RANGE_UNITS)
    {
        let _ = Modifier::new(
            obj,
            Prop::WeaponRangeExtra,
            ModifierOp::Add,
            256,
            -1,
            0,
            GRP_G25_SNIPE_RANGE,
        );
    }

    // G26: Base defense buildings +30% armor.
    if is_building && has(mask, id::G26_FORTRESS_WORKS) && is_defense_building(obj) {
        let _ = Modifier::new(
            obj,
            Prop::ArmorMultiplier,
            ModifierOp::Multiply,
            fixed(1.30),
            -1,
            0,
            GRP_G26_DEF_ARMOR,
        );
    }

    // P26: Completed Legend Legion gives all 3-star (Rank == 2) units +20% firepower & +20% armor.
    if is_mobile
        && has(mask, id::P26_QUEST_LEGEND_LEGION)
        && slot.p26_done.load(Relaxed) != 0
        && get(obj, Prop::Rank) == Ok(2)
    {
        apply_p26_elite_buff(obj);
    }

    // P28: Compound Vault — cash firepower tier (+3% per $2000 held, cap +24%).
    if is_mobile && has(mask, id::P28_COMPOUND_VAULT) {
        let tier = slot.p28_fire_tier.load(Relaxed).min(8);
        if tier > 0 {
            let mult = 1.0 + 0.03 * (tier as f64);
            let _ = Modifier::new(
                obj,
                Prop::FirepowerMultiplier,
                ModifierOp::Multiply,
                fixed(mult),
                -1,
                0,
                GRP_P28_VAULT_FIRE,
            );
        }
    }
}

pub fn apply_p26_elite_buff(obj: Techno) {
    let _ = Modifier::new(
        obj,
        Prop::FirepowerMultiplier,
        ModifierOp::Multiply,
        fixed(1.20),
        -1,
        0,
        GRP_P26_ELITE_FIRE,
    );
    let _ = Modifier::new(
        obj,
        Prop::ArmorMultiplier,
        ModifierOp::Multiply,
        fixed(1.20),
        -1,
        0,
        GRP_P26_ELITE_ARMOR,
    );
}

// ------------------------------------------------------------ Birth hooks

/// Called from `on_object_entered_map` for `S23`, `G26`, and completed `P26`.
pub fn on_object_entered_map_b3(
    obj: Techno,
    cat: Category,
    slot: &HouseSlot,
    mask: AugmentMask,
    producer: Techno,
    from_limbo: bool,
) {
    let house = slot.house();

    // G26: If a defense building entered map already finished (`UnderConstruction == 0`), refund 25%.
    if cat == Category::Building && has(mask, id::G26_FORTRESS_WORKS) {
        if is_defense_building(obj)
            && !is_wall_building(obj)
            && !is_free_unit(obj)
            && get(obj, Prop::UnderConstruction).unwrap_or(1) == 0
        {
            try_pay_g26_completion(house, obj);
        }
        return;
    }

    let is_paid_production = is_paid_factory_birth(producer, cat, from_limbo)
        && matches!(cat, Category::Infantry | Category::Vehicle | Category::Aircraft)
        && !is_free_unit(obj)
        && !is_free_slave_unit(obj)
        && !has_deploys_into(obj)
        && !(cat == Category::Vehicle && is_non_combat_utility_vehicle(obj));
    if !is_paid_production {
        return;
    }

    // S23: Soviet People's Mobilization — 15% refund for E2/FLAKT, and every 5 paid infantry
    // spawns 1 free Veteran E2 next to the barracks.
    if cat == Category::Infantry && has(mask, id::S23_PEOPLES_MOBILIZATION) {
        if matches_any_type(obj, &["E2", "FLAKT"]) {
            if let Ok(ty) = obj.type_ref() {
                let cost = get(ty, Prop::Cost).unwrap_or(0).max(0) as i32;
                let refund = (cost * 15) / 100;
                if refund > 0 {
                    let _ = Action::add_money(house, refund);
                }
            }
        }
        if !has_build_limit(obj) {
            let next = slot.s23_inf_count.load(Relaxed) + 1;
            if next >= 5 {
                slot.s23_inf_count.store(0, Relaxed);
                if let Ok(e2_ty) = TypeRef::techno_type("E2") {
                    let anchor = get(producer, Prop::Cell)
                        .ok()
                        .map(Cell)
                        .filter(|c| c.x() > 0 && c.y() > 0)
                        .or_else(|| {
                            get(obj, Prop::Cell)
                                .ok()
                                .map(Cell)
                                .filter(|c| c.x() > 0 && c.y() > 0)
                        });
                    let spawned = anchor
                        .and_then(|c| spawn_near_compact(c, e2_ty, house, 6))
                        .or_else(|| spawn_unit_for_house(house, e2_ty, false).map(|(u, _)| u));
                    if let Some(bonus) = spawned {
                        mark_free_unit(bonus);
                        let _ = set(bonus, Prop::Rank, 1);
                        apply_passive_modifiers(bonus, Category::Infantry, mask);
                    }
                }
            } else {
                slot.s23_inf_count.store(next, Relaxed);
            }
        }
    }

    // P26: Completed Legend Legion — newly built non-hero combat units spawn Veteran (Rank 1)
    // with 35% chance to spawn Elite (Rank 2) directly.
    if has(mask, id::P26_QUEST_LEGEND_LEGION)
        && slot.p26_done.load(Relaxed) != 0
        && !has_build_limit(obj)
        && is_trainable(obj)
    {
        let target_rank = if random(0, 99) < 35 { 2 } else { 1 };
        let cur_rank = get(obj, Prop::Rank).unwrap_or(0);
        if cur_rank < target_rank {
            let _ = set(obj, Prop::Rank, target_rank);
        }
        if target_rank >= 2 {
            apply_p26_elite_buff(obj);
        }
    }
}

// ------------------------------------------------------------ Sync damage & decision helpers

/// Returns `true` when `victim` currently holds an active `P27_IRON_PULSE` damage-immunity shield.
pub fn is_p27_shielded(victim: Techno, now: i32) -> bool {
    let until = IRON_PULSE_UNTIL.get(victim).unwrap_or(0) as i32;
    until > 0 && now < until
}

/// Returns `true` if `wh` is any dedicated Hextech warhead exempt from procs/crits/leech/plunder.
pub fn is_exempt_hex_warhead(wh: i32) -> bool {
    if crate::effects_b4::is_b4_warhead(wh) {
        return true;
    }
    for name in [
        HEX_CHAIN_WH,
        HEX_BURST_WH,
        HEX_REFLECT_WH,
        HEX_RAD_DEATH_WH,
        HEX_ORBITAL_WH,
    ] {
        if lookup(NameKind::Warhead, name).ok() == Some(wh) {
            return true;
        }
    }
    false
}

/// Attacker-side Batch 3 damage transforms inside synchronous `decide_take_damage`:
/// - `S20_FLAK_NETWORK`: +35% vs Aircraft / Jumpjet / SiegeChopper / FloatingDisc
/// - `G25_SHARPSHOOTER`: +50% infantry vs infantry, plus 20% execute (<50% HP non-hero, 15f CD)
/// - `G27_QUEST_DEMOLITION` (completed): +35% vs buildings
static G25_EXECUTED: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);

pub fn take_g25_execute() -> bool {
    G25_EXECUTED.swap(0, Relaxed) != 0
}

pub fn apply_attacker_damage_b3(
    mut dmg: i64,
    attacker: Techno,
    att_mask: AugmentMask,
    att_slot: Option<&HouseSlot>,
    victim: Techno,
    victim_cat: Option<Category>,
    victim_hp: i64,
    victim_strength: i64,
    wh: i32,
    sw_active: bool,
    now: i32,
) -> i64 {
    // S20: +35% damage vs all aerial targets.
    if has(att_mask, id::S20_FLAK_NETWORK)
        && (victim_cat == Some(Category::Aircraft) || matches_any_type(victim, AERIAL_TARGETS))
    {
        dmg = (dmg * 135 + 50) / 100;
    }

    // G27 (completed): +35% damage vs buildings.
    if victim_cat == Some(Category::Building)
        && has(att_mask, id::G27_QUEST_DEMOLITION)
        && att_slot.is_some_and(|s| s.g27_done.load(Relaxed) != 0)
    {
        dmg = (dmg * 135 + 50) / 100;
    }

    // G25: Infantry vs Infantry +50%, and 20% execute on <50% HP non-hero infantry (15f CD).
    if victim_cat == Some(Category::Infantry)
        && has(att_mask, id::G25_SHARPSHOOTER)
        && object_category(attacker) == Some(Category::Infantry)
    {
        dmg = (dmg * 150 + 50) / 100;

        if victim_strength > 0
            && victim_hp > 0
            && victim_hp * 2 < victim_strength
            && !sw_active
            && get(victim, Prop::Unkillable).unwrap_or(0) == 0
            && !has_build_limit(victim)
            && !matches_any_type(victim, HERO_TYPES)
            && !is_rad_or_dot_warhead(wh)
            && state::allow_g25_execute(attacker, now, 15)
            && random(0, 99) < 20
        {
            dmg = dmg.max(victim_hp + 10);
            G25_EXECUTED.store(1, Relaxed);
        }
    }

    dmg
}

/// `S24_ALLIED_COALITION` synchronous `PRODUCTION_ALLOWED` decider:
/// returns `2` ONLY when the Allied house owns `S24` AND satisfies the unit's cached prerequisites.
pub fn decide_production_allowed(mut d: ProductionAllowedDecision) {
    // Respect another module's explicit veto on a natively buildable unit,
    // but DO proceed when `native() == 0` (country restriction we want to lift with `2`).
    if d.native() != 0 && d.previous() == 0 {
        return;
    }
    let house = d.house();
    let Some(slot) = state::slot_of(house) else {
        return;
    };
    if !has(slot.mask(), id::S24_ALLIED_COALITION) {
        return;
    }
    let ty = d.techno_type();
    let mut name_buf = [0u8; 32];
    let Ok(name) = vera20k_sdk::name_of(NameKind::TechnoType, ty.id(), &mut name_buf) else {
        return;
    };
    let prereq = slot.s24_prereq_mask.load(Relaxed);
    let ok = if state::eq_ignore_ascii_case(name, "BEAG") {
        (prereq & PREREQ_AIR_RADAR) != 0
    } else if state::eq_ignore_ascii_case(name, "TNKD") {
        (prereq & (PREREQ_WEAP | PREREQ_AIR_RADAR)) == (PREREQ_WEAP | PREREQ_AIR_RADAR)
    } else if state::eq_ignore_ascii_case(name, "SNIPE") {
        (prereq & (PREREQ_PILE | PREREQ_AIR_RADAR)) == (PREREQ_PILE | PREREQ_AIR_RADAR)
    } else if state::eq_ignore_ascii_case(name, "GTGCAN") {
        (prereq & (PREREQ_CNST | PREREQ_TECH)) == (PREREQ_CNST | PREREQ_TECH)
    } else {
        false
    };
    if ok {
        d.set_result(2);
    }
}

/// Called from `effects_b2::decide_fatal_building` BEFORE `S14` early return, while the dying
/// building is still alive so `G27`, `P28`, and `S25` (`YAREFN`) can sample cost/owner/killer.
pub fn on_fatal_building_b3(
    victim: Techno,
    victim_house: House,
    killer: Techno,
    cost: i32,
) {
    let is_slave_miner = matches_any_type(victim, &["YAREFN"]);
    let killer_house = if !killer.is_none() {
        killer.owner().unwrap_or(House(NO_HANDLE))
    } else {
        House(NO_HANDLE)
    };
    // Ignore self-destruction for both S25 refund and G27/P28 enemy-building rewards.
    if killer_house == victim_house {
        return;
    }
    let v_wants = is_slave_miner && has(state::house_mask(victim_house), id::S25_SLAVE_CONTRACT);
    let k_mask = if !killer_house.is_none() {
        state::house_mask(killer_house)
    } else {
        AugmentMask::EMPTY
    };
    let k_wants = cost > 150
        && !is_wall_building(victim)
        && has(k_mask, id::G27_QUEST_DEMOLITION);

    if v_wants || k_wants {
        state::queue_b3_bldg_fatal(victim_house, killer_house, cost, is_slave_miner);
    }
}

/// Synchronous `FatalDamageDecision` for mobile units (Infantry/Vehicle/Aircraft):
/// samples live `(TypeRef, Rank, Cost, Strength, Free, Layer)` before `uninit` makes the
/// handle `Status::Gone`, feeding `S25` (`SMIN`), `G28`, `P23`, and `P24`.
pub fn decide_fatal_unit(mut d: FatalDamageDecision) {
    d.set_result(d.previous());
    let victim = d.victim();
    if victim.is_none() {
        return;
    }
    let Ok(victim_house) = victim.owner() else {
        return;
    };
    let v_mask = state::house_mask(victim_house);
    let killer = d.killer();
    let killer_house = if !killer.is_none() {
        killer.owner().unwrap_or(House(NO_HANDLE))
    } else {
        House(NO_HANDLE)
    };
    let k_mask = if !killer_house.is_none() && killer_house != victim_house {
        state::house_mask(killer_house)
    } else {
        AugmentMask::EMPTY
    };

    let need_victim = has(v_mask, id::S25_SLAVE_CONTRACT)
        || has(v_mask, id::G28_BLOOD_VENGEANCE)
        || has(v_mask, id::P23_TIME_REWIND);
    let need_killer = has(k_mask, id::P24_CHAIN_DETONATION);
    // Both batches run in the same 20k decision. Sample disappearing data
    // once and leave type classification and rewards to the frame callback.
    crate::effects_b4::forget_unit(victim, victim_house, v_mask);
    let need_b3 = need_victim || need_killer;
    let mobilize = has(v_mask, id::G33_MOBILIZATION);
    let need_b4 = !killer_house.is_none() && killer_house != victim_house
        && (mobilize || has(k_mask, id::G32_SHARED_GLORY)
            || has(k_mask, id::G34_AMMO_RECOVERY) || has(k_mask, id::P34_DELAYED_DAMAGE));
    let need_cost = has(v_mask, id::S08_FIELD_SALVAGE)
        || has(k_mask, id::G01_BLOOD_BOUNTY)
        || has(k_mask, id::G11_VETERAN_CRADLE);
    if !need_b3 && !need_b4 && !need_cost {
        return;
    }

    let Ok(ty) = victim.type_ref() else {
        return;
    };
    let cost = get(ty, Prop::Cost).unwrap_or(0).max(0) as u32;
    if need_cost {
        state::record_fatal_unit_cost(victim, cost as i32);
    }
    if !need_b3 && !need_b4 {
        return;
    }
    let free = (need_b3 || mobilize) && (is_free_unit(victim) || is_free_slave_unit(victim));
    if need_b4 {
        crate::effects_b4::queue_death(ty, victim_house, killer, killer_house, cost as i32, free);
    }
    if !need_b3 {
        return;
    }
    let cat = object_category(victim);
    let rank = get(victim, Prop::Rank).unwrap_or(0).clamp(0, 2) as u32;
    let strength = get(victim, Prop::Strength).unwrap_or(0).max(0) as i32;
    let mut flags = 0u32;
    if free {
        flags |= UF_FREE;
    }
    let is_air = cat == Some(Category::Aircraft)
        || matches!(
            get(victim, Prop::Layer),
            Ok(x) if x == Layer::Air as i64 || x == Layer::Top as i64
        );
    if is_air {
        flags |= UF_AIR;
    }
    if matches_any_type(victim, &["SMIN"]) {
        flags |= UF_SLAVE_MINER;
    }
    if cat == Some(Category::Vehicle) && is_non_combat_utility_vehicle(victim) {
        flags |= UF_NON_COMBAT_UTIL;
    }
    let burst_id = lookup(NameKind::Warhead, HEX_BURST_WH).unwrap_or(-9);
    if d.warhead() == burst_id {
        flags |= UF_BURST_WH;
    }

    let pos = d.position();
    let cell = Cell::at(
        (pos[0] / 256).clamp(1, 511) as u16,
        (pos[1] / 256).clamp(1, 511) as u16,
    );
    state::queue_unit_fatal(UnitFatalSample {
        victim_handle: victim.0,
        victim_house,
        killer_house,
        killer_unit: killer,
        ty,
        rank,
        cost,
        strength,
        flags,
        cell,
        pos_x: pos[0],
        pos_y: pos[1],
    });
}

// ------------------------------------------------------------ Delivered event handlers

/// `S18_INFILTRATION_EXPERT` + `S19_OIL_TYCOON`: building captured by Engineer
/// (`HOUSE_TRANSFERRED` with `mind_control == 0`).
pub fn on_building_house_transferred(event: HouseTransferredEvent) {
    if event.mind_control() != 0 {
        return;
    }
    let bldg = event.object();
    if bldg.is_none() || object_category(bldg) != Some(Category::Building) {
        return;
    }
    let Ok(new_house) = bldg.owner() else {
        return;
    };
    if new_house == event.old_house() {
        return;
    }
    let Some(slot) = state::slot_of(new_house) else {
        return;
    };
    let mask = slot.mask();
    if mask.is_empty() {
        return;
    }

    // Re-apply passive modifiers for the new owner (e.g. S04, S19 tech armor, G26).
    apply_passive_modifiers(bldg, Category::Building, mask);

    // S18: Full heal + 15s +50% armor on captured building; +$500 if tech building (1x per building).
    if has(mask, id::S18_INFILTRATION_EXPERT) {
        if let Ok(strength) = get(bldg, Prop::Strength) {
            if strength > 0 {
                let _ = set(bldg, Prop::Health, strength);
            }
        }
        let _ = Modifier::new(
            bldg,
            Prop::ArmorMultiplier,
            ModifierOp::Multiply,
            fixed(1.50),
            S18_CAP_ARMOR_FRAMES,
            0,
            GRP_S18_CAP_ARMOR,
        );
        if is_tech_building(bldg) && CAP_PAID.get(bldg).unwrap_or(0) == 0 {
            let _ = CAP_PAID.set(bldg, 1);
            let _ = Action::add_money(new_house, state::scale_cash(500));
        }
    }

    // S19: scaled bonus on first capture of each tech building (1x per building).
    if has(mask, id::S19_OIL_TYCOON)
        && is_tech_building(bldg)
        && OIL_PAID.get(bldg).unwrap_or(0) == 0
    {
        let _ = OIL_PAID.set(bldg, 1);
        let _ = Action::add_money(new_house, state::scale_cash(750));
    }
}

/// `S18_INFILTRATION_EXPERT`: Spy infiltrated an enemy building (`Event::SPIED_BY`).
/// Engine emits `subject = building`, `other = spy` (before the spy is removed).
pub fn on_building_spied(event: StockEvent) {
    let bldg = event.subject();
    let spy = event.other();
    if bldg.is_none() || spy.is_none() {
        return;
    }
    let Ok(spy_house) = spy.owner() else {
        return;
    };
    if !has(state::house_mask(spy_house), id::S18_INFILTRATION_EXPERT) {
        return;
    }
    // 1x per building bounty prevents zero-cost infinite spy cycling into cheap structures.
    if SPY_PAID.get(bldg).unwrap_or(0) == 0 {
        let _ = SPY_PAID.set(bldg, 1);
        let _ = Action::add_money(spy_house, state::scale_cash(500));
    }
}

/// `G23_MOBILE_ASSAULT`: passenger exited a non-garrison transport (`garrison == 0`).
pub fn on_transport_exited(event: TransportExitedEvent) {
    crate::effects_b4::on_transport_exit(event.passenger());
    if event.garrison() != 0 {
        return;
    }
    let passenger = event.passenger();
    let transport = event.transport();
    if passenger.is_none() || (!transport.is_none() && matches_any_type(transport, PARADROP_PLANES)) {
        return;
    }
    let Ok(house) = passenger.owner() else {
        return;
    };
    if !has(state::house_mask(house), id::G23_MOBILE_ASSAULT) {
        return;
    }
    let now = frame();
    let cd_until = G23_EXIT_CD.get(passenger).unwrap_or(0) as i32;
    if now < cd_until {
        return;
    }
    let _ = G23_EXIT_CD.set(passenger, i64::from(now + G23_EXIT_CD_FRAMES));
    let _ = Modifier::new(
        passenger,
        Prop::FirepowerMultiplier,
        ModifierOp::Multiply,
        fixed(1.30),
        G23_EXIT_BUFF_FRAMES,
        0,
        GRP_G23_EXIT_FIRE,
    );
}

/// `G24_SUPERWEAPON_OVERLOAD`: +$800 on every superweapon launch & reset cycle boost bit
/// so the next recharge cycle receives the 26% starting charge jump.
pub fn on_superweapon_launched(event: SuperWeaponLaunchedEvent) {
    let house = event.house();
    let Some(slot) = state::slot_of(house) else {
        return;
    };
    if !has(slot.mask(), id::G24_SUPERWEAPON_OVERLOAD) {
        return;
    }
    let _ = Action::add_money(house, state::scale_cash(800));

    // Clear the boosted bit for the launched superweapon so the new recharge cycle gets 26%.
    let sw_id = event.super_weapon();
    let mut mask = slot.g24_boosted_mask.load(Relaxed);
    for (idx, &(_, sw_name)) in SUPERWEAPON_BUILDINGS.iter().enumerate() {
        if lookup(NameKind::SuperWeapon, sw_name).ok() == Some(sw_id) {
            mask &= !(1u32 << idx);
            slot.g24_boosted_mask.store(mask, Relaxed);
            // Immediately jump-start the newly resetting recharge cycle if still active.
            if let Ok(sw_ty) = TypeRef::super_weapon(sw_name) {
                let _ = Action::super_weapon_set_charge(house, sw_ty, 26);
                slot.g24_boosted_mask.store(mask | (1u32 << idx), Relaxed);
            }
            break;
        }
    }
}

/// Called from `effects_b2::on_hit_damage` for `P25_LIFE_LEECH`.
/// Exempt Hextech warheads have already been filtered out by the caller.
pub fn on_hit_damage_b3(
    _event: &TakeDamageEvent,
    attacker: Techno,
    _att_house: House,
    att_mask: AugmentMask,
    victim: Techno,
    dmg: i64,
    now: i32,
) {
    // P25: Life Leech — 15% of final landed damage healed (25% infantry), halved vs buildings,
    // capped at 10% attacker max HP per trigger, with 8-frame per-attacker throttle.
    if has(att_mask, id::P25_LIFE_LEECH) {
        if let Some(att_cat) = object_category(attacker) {
            if matches!(att_cat, Category::Infantry | Category::Vehicle | Category::Aircraft) {
                let cd_until = LEECH_CD.get(attacker).unwrap_or(0) as i32;
                if now >= cd_until {
                    let _ = LEECH_CD.set(attacker, i64::from(now + P25_LEECH_CD_FRAMES));
                    let pct = if att_cat == Category::Infantry { 25 } else { 15 };
                    let mut heal = (dmg * pct + 50) / 100;
                    if object_category(victim) == Some(Category::Building) {
                        heal /= 2;
                    }
                    if let (Ok(cur_hp), Ok(max_hp)) =
                        (get(attacker, Prop::Health), get(attacker, Prop::Strength))
                    {
                        if cur_hp > 0 && cur_hp < max_hp && max_hp > 0 {
                            let cap = ((max_hp * 10) / 100).max(5);
                            let amount = heal.min(cap).max(0);
                            if amount > 0 {
                                let _ = set(attacker, Prop::Health, (cur_hp + amount).min(max_hp));
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Called from `effects_b2::tick_miner_unloads` when a Yuri `SLAV` unloads `delta` bales.
pub fn on_slave_unloaded(slot: &HouseSlot, delta: i32) {
    if delta > 0 && has(slot.mask(), id::S25_SLAVE_CONTRACT) {
        let _ = Action::add_money(slot.house(), delta * 5);
    }
}

/// Called from `effects::on_promoted` so newly promoted 3-star units count cumulatively
/// toward `P26_QUEST_LEGEND_LEGION` (excluding born-3-star airdrop units `HexBornElite == 1`
/// and slaves, but INCLUDING combat-promoted hive/clone units!) and immediately receive
/// completed `P26` +20%/+20% buffs.
pub fn on_unit_promoted_b3(unit: Techno, slot: &HouseSlot, mask: AugmentMask) {
    if !has(mask, id::P26_QUEST_LEGEND_LEGION) || get(unit, Prop::Rank) != Ok(2) {
        return;
    }
    if slot.p26_done.load(Relaxed) != 0 {
        apply_p26_elite_buff(unit);
        return;
    }
    if !matches!(
        object_category(unit),
        Some(Category::Infantry | Category::Vehicle | Category::Aircraft)
    ) {
        return;
    }
    if BORN_ELITE.get(unit).unwrap_or(0) & crate::effects::BORN_ELITE_FLAG != 0
        || is_free_slave_unit(unit)
        || P26_COUNTED.get(unit) == Ok(1)
    {
        return;
    }
    let _ = P26_COUNTED.set(unit, 1);
    let next = (slot.p26_peak.load(Relaxed) + 1).min(u32::from(P26_QUEST_TARGET));
    slot.p26_peak.store(next, Relaxed);
    if next >= u32::from(P26_QUEST_TARGET) {
        complete_p26_legend_legion(slot);
    } else {
        sync_quest_var(slot);
    }
}

// ------------------------------------------------------------ Same-frame flush

pub fn flush_same_frame_b3(now: i32) {
    // 0. Drain P30 Force Requisition captures (spared enemy vehicles defect at 50% HP!).
    state::drain_p30_requisitions(|victim, new_owner| {
        if get(victim, Prop::OnMap) != Ok(1) || P30_CAPTURED.get(victim) == Ok(1) {
            return;
        }
        let Some(nslot) = state::slot_of(new_owner) else {
            return;
        };
        let _ = P30_CAPTURED.set(victim, 1);
        mark_free_unit(victim);
        let _ = set(victim, Prop::Owner, new_owner.0);
        if let Ok(strength) = get(victim, Prop::Strength) {
            if strength > 0 {
                let _ = set(victim, Prop::Health, (strength / 2).max(1));
            }
        }
        let _ = set(victim, Prop::Mission, Mission::Guard as i64);
        if crate::effects_b4::any_active() {
            crate::effects_b4::transfer_unit(victim, new_owner);
        }
        apply_passive_modifiers(victim, Category::Vehicle, nslot.mask());
        let _ = Modifier::new(
            victim,
            Prop::TintColor,
            ModifierOp::Override,
            0x40F8FF,
            60,
            0,
            GRP_PICK_FLASH,
        );
        if let Some(anim) = first_anim(&["CHRONOTG", "WARPAWAY", "TWLT036"]) {
            let _ = Action::spawn_anim(victim, anim);
        }
    });

    // 1. Drain building fatalities (`S25 YAREFN` refund, `G27` quest + bounty).
    state::drain_b3_bldg_fatals(|victim_house, killer_house, cost, is_slave_miner| {
        if is_slave_miner && has(state::house_mask(victim_house), id::S25_SLAVE_CONTRACT) {
            let refund = (cost / 2).max(250);
            let _ = Action::add_money(victim_house, refund);
        }

        if killer_house.is_none() || killer_house == victim_house || cost <= 150 {
            return;
        }
        let Some(kslot) = state::slot_of(killer_house) else {
            return;
        };
        let kmask = kslot.mask();

        if has(kmask, id::G27_QUEST_DEMOLITION) {
            if kslot.g27_done.load(Relaxed) == 0 {
                let next = (kslot.g27_bldg_kills.load(Relaxed) + 1).min(u32::from(G27_QUEST_TARGET));
                kslot.g27_bldg_kills.store(next, Relaxed);
                if next >= u32::from(G27_QUEST_TARGET) {
                    kslot.g27_done.store(1, Relaxed);
                    sync_quest_var(kslot);
                    broadcast_quest_done(kslot, id::G27_QUEST_DEMOLITION);
                } else {
                    sync_quest_var(kslot);
                }
            } else {
                let payout = ((cost * 25) / 100).clamp(50, 1000);
                if payout > 0 {
                    let _ = Action::add_money(killer_house, payout);
                }
            }
        }
    });

    // 2. Drain mobile unit fatalities (`S25 SMIN`, `G28`, `P23`, `P24`).
    // Deduplicate G28 avenge sweeps per (house, cell) within a single frame.
    let mut g28_swept_house = [NO_HANDLE; 8];
    let mut g28_swept_cell = [NO_HANDLE; 8];
    let mut g28_swept_len = 0usize;

    state::drain_unit_fatals(|s| {
        let is_free = (s.flags & UF_FREE) != 0;
        let is_air = (s.flags & UF_AIR) != 0;
        let is_slave_miner = (s.flags & UF_SLAVE_MINER) != 0;
        let is_non_combat_util = (s.flags & UF_NON_COMBAT_UTIL) != 0;
        let is_burst_wh = (s.flags & UF_BURST_WH) != 0;

        if let Some(vslot) = state::slot_of(s.victim_house) {
            let vmask = vslot.mask();

            // S25: Mobile Slave Miner (`SMIN`) destroyed by enemy -> 50% cost refund.
            if is_slave_miner
                && has(vmask, id::S25_SLAVE_CONTRACT)
                && s.killer_house != s.victim_house
            {
                let refund = ((s.cost as i32) / 2).max(250);
                let _ = Action::add_money(s.victim_house, refund);
            }

            // G28: Blood Vengeance — non-free combat unit death buffs up to 8 nearest mobile allies
            // within 4 cells (1024 leptons) by +7% firepower & +4% ROF per stack (max 3, 6s).
            if has(vmask, id::G28_BLOOD_VENGEANCE)
                && !is_free
                && s.cost > 0
                && !is_non_combat_util
                && !s.cell.is_none()
            {
                let mut dup = false;
                for i in 0..g28_swept_len {
                    if g28_swept_house[i] == s.victim_house.0 && g28_swept_cell[i] == s.cell.0 {
                        dup = true;
                        break;
                    }
                }
                if !dup {
                    if g28_swept_len < g28_swept_house.len() {
                        g28_swept_house[g28_swept_len] = s.victim_house.0;
                        g28_swept_cell[g28_swept_len] = s.cell.0;
                        g28_swept_len += 1;
                    }
                    apply_g28_vengeance_pulse(s.victim_house, s.cell, s.pos_x, s.pos_y, s.victim_handle);
                }
            }

            // P23: Time Rewind — record non-free combat units into deterministic 16-slot table.
            if has(vmask, id::P23_TIME_REWIND)
                && !is_free
                && s.cost > 0
                && !is_non_combat_util
                && !is_slave_miner
                && !s.ty.is_none()
            {
                insert_p23_dead_unit(vslot, s.ty, s.rank, s.cost, now, s.victim_handle);
            }
        }

        // P24: Chain Detonation — enemy non-zero-cost unit killed explodes for 30% max HP
        // (clamp 25..=300) to same-layer enemies within 2 cells (512 leptons); chain depth cap 1.
        if !s.killer_house.is_none()
            && s.killer_house != s.victim_house
            && !is_burst_wh
            && s.cost > 0
            && s.strength > 0
            && !s.cell.is_none()
            && has(state::house_mask(s.killer_house), id::P24_CHAIN_DETONATION)
            && is_enemy_house(s.killer_house, s.victim_house)
        {
            trigger_p24_detonation(
                s.killer_house,
                s.victim_house,
                s.killer_unit,
                s.cell,
                s.strength,
                is_air,
                s.victim_handle,
            );
        }
    });
}

fn apply_g28_vengeance_pulse(
    house: House,
    cell: Cell,
    origin_x: i32,
    origin_y: i32,
    dead_handle: i64,
) {
    let mut near_buf = [0i64; 32];
    let Ok((n, _)) = Find::objects()
        .owned_by(house)
        .near(cell, 1024)
        .where_prop(Prop::OnMap, Op::Eq, 1)
        .page(&mut near_buf, 0)
    else {
        return;
    };
    // Collect nearest up to 8 mobile combat allies.
    let mut best: [(Techno, i64); 8] = [(Techno(NO_HANDLE), i64::MAX); 8];
    for &raw in &near_buf[..n] {
        if raw == dead_handle {
            continue;
        }
        let u = Techno(raw);
        let Some(cat) = object_category(u) else {
            continue;
        };
        if !matches!(cat, Category::Infantry | Category::Vehicle | Category::Aircraft) {
            continue;
        }
        let (Ok(ux), Ok(uy)) = (get(u, Prop::X), get(u, Prop::Y)) else {
            continue;
        };
        let dx = ux - i64::from(origin_x);
        let dy = uy - i64::from(origin_y);
        let d2 = dx * dx + dy * dy;
        let mut worst_idx = 0usize;
        let mut worst_d2 = best[0].1;
        for (i, entry) in best.iter().enumerate().skip(1) {
            if entry.1 > worst_d2 {
                worst_d2 = entry.1;
                worst_idx = i;
            }
        }
        if d2 < worst_d2 {
            best[worst_idx] = (u, d2);
        }
    }

    const FIRE_STACKS: [f64; 4] = [1.0, 1.07, 1.1449, 1.225];
    const ROF_STACKS: [f64; 4] = [1.0, 0.96, 0.9216, 0.8847];
    let now = frame();
    for &(u, _) in &best {
        if u.is_none() {
            continue;
        }
        // Pack `(expire_frame << 4) | stacks` in `VENGE_STACKS` ObjectVar.
        let raw = VENGE_STACKS.get(u).unwrap_or(0);
        let prev_exp = (raw >> 4) as i32;
        let prev_stacks = if now < prev_exp { (raw & 0xF) as usize } else { 0 };
        let stacks = (prev_stacks + 1).min(3);
        let next_exp = now + G28_VENGE_FRAMES;
        let _ = VENGE_STACKS.set(u, (i64::from(next_exp) << 4) | (stacks as i64));
        let _ = Modifier::new(
            u,
            Prop::FirepowerMultiplier,
            ModifierOp::Multiply,
            fixed(FIRE_STACKS[stacks]),
            G28_VENGE_FRAMES,
            0,
            GRP_G28_VENGE_FIRE,
        );
        let _ = Modifier::new(
            u,
            Prop::ROFMultiplier,
            ModifierOp::Multiply,
            fixed(ROF_STACKS[stacks]),
            G28_VENGE_FRAMES,
            0,
            GRP_G28_VENGE_ROF,
        );
    }
}

fn trigger_p24_detonation(
    killer_house: House,
    victim_house: House,
    killer_unit: Techno,
    cell: Cell,
    victim_strength: i32,
    victim_is_air: bool,
    victim_handle: i64,
) {
    if let Some(anim) = first_anim(&["S_BANG48", "TWLT070", "EXPLOLB"]) {
        let _ = Action::spawn_anim(cell, anim);
    }
    if budget_left() < 120_000 {
        return;
    }
    let Some(burst_wh) = first_warhead(&[HEX_BURST_WH, "AP"]) else {
        return;
    };
    let dmg = ((victim_strength * 30) / 100).clamp(25, 300);

    // Query `victim_house` first (indexed `owned_by`), then other living enemies while budget allows.
    let mut enemies = [House(NO_HANDLE); hextech_data::MAX_HOUSES];
    let ecount = collect_living_related_houses(killer_house, Relation::Enemy, &mut enemies);
    if let Some(pos) = enemies[..ecount].iter().position(|&h| h == victim_house) {
        enemies.swap(0, pos);
    }
    let mut near_buf = [0i64; 32];
    let mut hit_count = 0usize;
    for (idx, &eh) in enemies[..ecount].iter().enumerate() {
        if hit_count >= 32 || budget_left() < if idx == 0 { 100_000 } else { 140_000 } {
            break;
        }
        let Ok((n, _)) = Find::objects()
            .owned_by(eh)
            .near(cell, 512)
            .where_prop(Prop::OnMap, Op::Eq, 1)
            .page(&mut near_buf, 0)
        else {
            continue;
        };
        for &raw in &near_buf[..n] {
            if hit_count >= 32 {
                break;
            }
            if raw == victim_handle {
                continue;
            }
            let target = Techno(raw);
            let tcat = object_category(target);
            let target_is_air = tcat == Some(Category::Aircraft)
                || matches!(
                    get(target, Prop::Layer),
                    Ok(x) if x == Layer::Air as i64 || x == Layer::Top as i64
                );
            if target_is_air != victim_is_air {
                continue;
            }
            deal_mod_damage(
                target,
                dmg,
                burst_wh,
                killer_unit,
                killer_house,
                ModDmgKind::Normal,
            );
            hit_count += 1;
        }
    }
}

// ------------------------------------------------------------ Periodic ticks

/// Each house runs once per game second, offset from batches 1 and 2.
pub fn tick_periodic_b3(now: i32) {
    for slot in state::periodic_slots(now, 8) {
        if budget_left() < 120_000 {
            break;
        }
        let house = slot.house();
        let mask = slot.mask();
        if mask.is_empty() || get(house, Prop::IsDefeated) == Ok(1) {
            continue;
        }

        // S19: Poll owned oil derricks and pay +100% bonus on their ProduceCashDelay cadence.
        if has(mask, id::S19_OIL_TYCOON) {
            tick_s19_oil_derricks(house, now);
        }

        // S21: Field Medic — heal damaged infantry every 8 game sec (2x inside transport/garrison).
        if has(mask, id::S21_FIELD_MEDIC)
            && now - slot.s21_last_inf_heal.load(Relaxed) >= S21_HEAL_INTERVAL_FRAMES
        {
            slot.s21_last_inf_heal.store(now, Relaxed);
            heal_infantry_s21(house);
        }

        // S22: War Loan repayment schedule & auto-garnish of unpaid debt.
        if has(mask, id::S22_WAR_LOAN) {
            tick_s22_war_loan(slot, now);
        }

        // S24: Refresh cached prerequisite building bitmask for O(1) PRODUCTION_ALLOWED checks.
        if has(mask, id::S24_ALLIED_COALITION) {
            refresh_s24_prereqs(slot);
        }

        // G23: Heal passengers inside mobile transports 10% every 4 game sec.
        if has(mask, id::G23_MOBILE_ASSAULT)
            && now - slot.g23_last_cargo_heal.load(Relaxed) >= G23_CARGO_HEAL_FRAMES
        {
            slot.g23_last_cargo_heal.store(now, Relaxed);
            heal_transport_passengers_g23(house);
        }

        // G24: Ensure newly built or newly cycling superweapons start at 26% charge.
        if has(mask, id::G24_SUPERWEAPON_OVERLOAD) {
            tick_g24_superweapon_boost(slot);
        }

        // G26: Heal defense buildings 4% every 6 game sec + pay 25% on newly completed defenses.
        if has(mask, id::G26_FORTRESS_WORKS) {
            if now - slot.g26_last_def_heal.load(Relaxed) >= G26_DEF_HEAL_FRAMES {
                slot.g26_last_def_heal.store(now, Relaxed);
                tick_g26_defenses(house, true);
            } else {
                tick_g26_defenses(house, false);
            }
        }

        // P23: Time Rewind — pop & revive up to 2 most expensive dead units every 3.5 min.
        if has(mask, id::P23_TIME_REWIND)
            && now - slot.p23_last_rewind.load(Relaxed) >= P23_REWIND_INTERVAL_FRAMES
        {
            slot.p23_last_rewind.store(now, Relaxed);
            run_p23_time_rewind(slot);
        }

        // P26: Lightweight 30-frame catch-up for any uncounted 3-star unit (complements instant
        // `on_unit_promoted_b3` on `Event::PROMOTED`, deduplicated via `HexP26Cnt`).
        if has(mask, id::P26_QUEST_LEGEND_LEGION)
            && slot.p26_done.load(Relaxed) == 0
            && (now / 15) % 2 == 0
        {
            seed_p26_existing_elites(slot);
        }

        // P27: Iron Pulse — 14s damage immunity on 6 lowest-HP% mobile combat units every 60s.
        if has(mask, id::P27_IRON_PULSE) {
            let next = slot.p27_next_pulse.load(Relaxed);
            if next > 0 && now >= next {
                if run_p27_iron_pulse(slot, now) {
                    slot.p27_next_pulse.store(now + P27_PULSE_INTERVAL_FRAMES, Relaxed);
                } else {
                    slot.p27_next_pulse.store(now + P27_PULSE_RETRY_FRAMES, Relaxed);
                }
            }
        }

        // P28: Compound Vault — 10% interest (cap $3000) every 45s + cash firepower tier every 4s.
        if has(mask, id::P28_COMPOUND_VAULT) {
            let mut paid_interest = false;
            if now - slot.p28_last_interest.load(Relaxed) >= P28_INTEREST_FRAMES {
                slot.p28_last_interest.store(now, Relaxed);
                let cash = get(house, Prop::Money).unwrap_or(0).max(0) as i32;
                let interest = (cash / 10).min(3000);
                if interest > 0 {
                    let _ = Action::add_money(house, interest);
                    paid_interest = true;
                }
            }
            if paid_interest || now - slot.p28_last_fire_poll.load(Relaxed) >= P28_FIRE_POLL_FRAMES {
                slot.p28_last_fire_poll.store(now, Relaxed);
                refresh_p28_vault_fire(slot, false);
            }
        }

        // P31: Orbital Supply — classic RA2 crate drop every 60 game sec.
        if has(mask, id::P31_ORBITAL_SUPPLY) {
            let next = slot.p31_next_supply.load(Relaxed);
            if next > 0 && now >= next {
                run_p31_orbital_supply(slot);
                let following = now + P31_SUPPLY_INTERVAL_FRAMES;
                slot.p31_next_supply.store(following, Relaxed);
                let _ = SUPPLY_NEXT.set(house, i64::from(following));
            }
        }
    }

    // G29: Staggered Brothers in Arms aura scan (1 holding house per 15-frame tick, max 64 units).
    if state::periodic_phase(now, 14) && budget_left() >= 150_000 {
        tick_g29_ally_aura_staggered();
    }
}

// ------------------------------------------------------------ S19 Oil Tycoon

fn tick_s19_oil_derricks(house: House, now: i32) {
    let mut buf = [0i64; 16];
    let mut after = 0;
    for _ in 0..16 {
        if budget_left() < 100_000 {
            break;
        }
        let Ok((n, next)) = Find::objects()
            .owned_by(house)
            .where_prop(Prop::Category, Op::Eq, Category::Building as i64)
            .where_prop(Prop::OnMap, Op::Eq, 1)
            .page(&mut buf, after)
        else {
            break;
        };
        for &raw in &buf[..n] {
            let bldg = Techno(raw);
            let amt = produce_cash_amount(bldg);
            if amt > 0 {
                let delay = produce_cash_delay(bldg);
                if state::poll_oil_derrick_due(bldg, now, delay) {
                    let _ = Action::add_money(house, amt);
                }
            }
        }
        if next == 0 {
            break;
        }
        after = next;
    }
}

// ------------------------------------------------------------ S21 Field Medic

fn heal_infantry_s21(house: House) {
    let mut buf = [0i64; 64];
    let mut after = 0;
    let mut healed_count = 0usize;
    for _ in 0..4 {
        if healed_count >= 256 || budget_left() < 100_000 {
            break;
        }
        // Intentionally omit `OnMap == 1` so in-limbo garrison/transport infantry are included!
        let Ok((n, next)) = Find::objects()
            .owned_by(house)
            .where_prop(Prop::Category, Op::Eq, Category::Infantry as i64)
            .page(&mut buf, after)
        else {
            break;
        };
        for &raw in &buf[..n] {
            if healed_count >= 256 {
                break;
            }
            let inf = Techno(raw);
            let (Ok(hp), Ok(max_hp)) = (get(inf, Prop::Health), get(inf, Prop::Strength)) else {
                continue;
            };
            if hp <= 0 || hp >= max_hp || max_hp <= 0 {
                continue;
            }
            let in_carrier = get(inf, Prop::Transport).unwrap_or(0) != 0;
            let pct = if in_carrier { 10 } else { 5 };
            let delta = ((max_hp * pct) / 100).max(5);
            let _ = set(inf, Prop::Health, (hp + delta).min(max_hp));
            healed_count += 1;
        }
        if next == 0 {
            break;
        }
        after = next;
    }
}

// ------------------------------------------------------------ S22 War Loan

fn tick_s22_war_loan(slot: &HouseSlot, now: i32) {
    let house = slot.house();
    let installment = state::scale_cash(500).max(50);
    let mut billed = slot.s22_billed.load(Relaxed);
    let mut debt = slot.s22_debt.load(Relaxed);

    if billed < u32::from(S22_LOAN_TARGET) {
        let due = slot.s22_next_due.load(Relaxed);
        if due > 0 && now >= due {
            billed += 1;
            slot.s22_billed.store(billed, Relaxed);
            slot.s22_next_due.store(now + S22_INSTALLMENT_FRAMES, Relaxed);
            debt += installment;
        }
    }

    if debt > 0 {
        let cash = get(house, Prop::Money).unwrap_or(0).max(0) as i32;
        let pay = cash.min(debt);
        if pay > 0 {
            let _ = Action::add_money(house, -pay);
            debt -= pay;
        }
        slot.s22_debt.store(debt, Relaxed);
    }

    let unpaid_installments = (debt + installment - 1) / installment;
    let paid_count = billed.saturating_sub(unpaid_installments.max(0) as u32);
    if paid_count != slot.s22_paid_count.load(Relaxed) {
        slot.s22_paid_count.store(paid_count, Relaxed);
        sync_quest_var(slot);
    }

    // Apply/clear +35% build time penalty while debt remains unpaid.
    let want_penalty = debt > 0;
    let has_penalty = slot.s22_penalty_on.load(Relaxed) != 0;
    if want_penalty && !has_penalty {
        slot.s22_penalty_on.store(1, Relaxed);
        let _ = Modifier::new(
            house,
            Prop::BuildTimeMultiplier,
            ModifierOp::Multiply,
            fixed(1.35),
            -1,
            0,
            GRP_S22_DEBT_BUILD,
        );
    } else if !want_penalty && has_penalty {
        slot.s22_penalty_on.store(0, Relaxed);
        let _ = Action::remove_modifiers(house, GRP_S22_DEBT_BUILD, None);
    }
}

// ------------------------------------------------------------ S24 Allied Coalition

fn refresh_s24_prereqs(slot: &HouseSlot) {
    let house = slot.house();
    let mut mask = 0u32;
    let mut buf = [NO_HANDLE; 32];

    for name in ["GAAIRC", "AMRADR"] {
        if let Ok(ty) = TypeRef::techno_type(name) {
            if has_completed_building(house, ty, &mut buf) {
                mask |= PREREQ_AIR_RADAR;
                break;
            }
        }
    }
    if let Ok(ty) = TypeRef::techno_type("GAWEAP") {
        if has_completed_building(house, ty, &mut buf) {
            mask |= PREREQ_WEAP;
        }
    }
    if let Ok(ty) = TypeRef::techno_type("GAPILE") {
        if has_completed_building(house, ty, &mut buf) {
            mask |= PREREQ_PILE;
        }
    }
    if let Ok(ty) = TypeRef::techno_type("GACNST") {
        if has_completed_building(house, ty, &mut buf) {
            mask |= PREREQ_CNST;
        }
    }
    if let Ok(ty) = TypeRef::techno_type("GATECH") {
        if has_completed_building(house, ty, &mut buf) {
            mask |= PREREQ_TECH;
        }
    }
    slot.s24_prereq_mask.store(mask, Relaxed);
}

fn has_completed_building(house: House, ty: TypeRef, buf: &mut [i64; 32]) -> bool {
    let n = collect_owned_of_type(house, ty, buf);
    for &raw in &buf[..n] {
        let b = Techno(raw);
        if get(b, Prop::OnMap) == Ok(1) && get(b, Prop::UnderConstruction).unwrap_or(0) == 0 {
            return true;
        }
    }
    false
}

// ------------------------------------------------------------ G23 Mobile Assault cargo heal

fn heal_transport_passengers_g23(house: House) {
    let mut buf = [0i64; 64];
    let mut after = 0;
    for _ in 0..4 {
        if budget_left() < 100_000 {
            break;
        }
        let Ok((n, next)) = Find::objects()
            .owned_by(house)
            .where_prop(Prop::OnMap, Op::Eq, 0)
            .page(&mut buf, after)
        else {
            break;
        };
        for &raw in &buf[..n] {
            let unit = Techno(raw);
            let carrier_raw = get(unit, Prop::Transport).unwrap_or(0);
            if carrier_raw == 0 {
                continue;
            }
            let carrier = Techno(carrier_raw);
            if object_category(carrier) == Some(Category::Building) {
                continue; // Garrisoned buildings belong to S21, not G23 mobile transports.
            }
            let (Ok(hp), Ok(max_hp)) = (get(unit, Prop::Health), get(unit, Prop::Strength)) else {
                continue;
            };
            if hp > 0 && hp < max_hp && max_hp > 0 {
                let delta = ((max_hp * 10) / 100).max(8);
                let _ = set(unit, Prop::Health, (hp + delta).min(max_hp));
            }
        }
        if next == 0 {
            break;
        }
        after = next;
    }
}

// ------------------------------------------------------------ G24 Superweapon Overload

fn tick_g24_superweapon_boost(slot: &HouseSlot) {
    let house = slot.house();
    let mut boosted = slot.g24_boosted_mask.load(Relaxed);
    let mut changed = false;

    for (idx, &(_, sw_name)) in SUPERWEAPON_BUILDINGS.iter().enumerate() {
        let Ok(sw_ty) = TypeRef::super_weapon(sw_name) else {
            continue;
        };
        let mut sw_buf = [NO_HANDLE; 2];
        let Ok((n, _)) = Find::super_weapons()
            .owned_by(house)
            .of_type(sw_ty)
            .page(&mut sw_buf, 0)
        else {
            continue;
        };
        let bit = 1u32 << idx;
        if n == 0 {
            // Superweapon inactive (building lost/sold): clear bit only if it wasn't just rebuilt
            // — keep bit cleared so a future genuinely built SW gets its initial 26% once.
            if (boosted & bit) != 0 {
                boosted &= !bit;
                changed = true;
            }
            continue;
        }
        let sw_handle = SwRef(sw_buf[0]);
        let ready = get(sw_handle, Prop::Ready).unwrap_or(0) != 0;
        let pct = get(sw_handle, Prop::ChargePercent).unwrap_or(100);
        if ready {
            // Ready to fire; wait for launch event to reset bit.
            continue;
        }
        if (boosted & bit) == 0 && pct < 26 {
            let _ = Action::super_weapon_set_charge(house, sw_ty, 26);
            boosted |= bit;
            changed = true;
        }
    }

    if changed {
        slot.g24_boosted_mask.store(boosted, Relaxed);
    }
}

// ------------------------------------------------------------ G26 Fortress Works

fn mark_existing_defenses_paid(house: House) {
    let mut buf = [0i64; 64];
    let mut after = 0;
    for _ in 0..4 {
        let Ok((n, next)) = Find::objects()
            .owned_by(house)
            .where_prop(Prop::Category, Op::Eq, Category::Building as i64)
            .where_prop(Prop::OnMap, Op::Eq, 1)
            .page(&mut buf, after)
        else {
            break;
        };
        for &raw in &buf[..n] {
            let b = Techno(raw);
            if is_defense_building(b) && get(b, Prop::UnderConstruction).unwrap_or(0) == 0 {
                let _ = G26_PAID.set(b, 1);
            }
        }
        if next == 0 {
            break;
        }
        after = next;
    }
}

fn try_pay_g26_completion(house: House, bldg: Techno) {
    if G26_PAID.get(bldg).unwrap_or(0) != 0 {
        return;
    }
    let _ = G26_PAID.set(bldg, 1);
    if let Ok(ty) = bldg.type_ref() {
        let cost = get(ty, Prop::Cost).unwrap_or(0).max(0) as i32;
        let refund = (cost * 25) / 100;
        if refund > 0 {
            let _ = Action::add_money(house, refund);
        }
    }
}

fn tick_g26_defenses(house: House, do_heal: bool) {
    let mut buf = [0i64; 16];
    let mut after = 0;
    for _ in 0..16 {
        if budget_left() < 100_000 {
            break;
        }
        let Ok((n, next)) = Find::objects()
            .owned_by(house)
            .where_prop(Prop::Category, Op::Eq, Category::Building as i64)
            .where_prop(Prop::OnMap, Op::Eq, 1)
            .page(&mut buf, after)
        else {
            break;
        };
        for &raw in &buf[..n] {
            let b = Techno(raw);
            if !is_defense_building(b) || is_wall_building(b) {
                continue;
            }
            if get(b, Prop::UnderConstruction).unwrap_or(0) == 0 && !is_free_unit(b) {
                try_pay_g26_completion(house, b);
            }
            if do_heal {
                if let (Ok(hp), Ok(max_hp)) = (get(b, Prop::Health), get(b, Prop::Strength)) {
                    if hp > 0 && hp < max_hp && max_hp > 0 {
                        let delta = ((max_hp * 4) / 100).max(15);
                        let _ = set(b, Prop::Health, (hp + delta).min(max_hp));
                    }
                }
            }
        }
        if next == 0 {
            break;
        }
        after = next;
    }
}

// ------------------------------------------------------------ G29 Brothers in Arms

fn distribute_g29_ally_funds(house: House) {
    let mut allies = [House(NO_HANDLE); hextech_data::MAX_HOUSES];
    let mut count = 0usize;
    let mut buf = [NO_HANDLE; hextech_data::MAX_HOUSES];
    if let Ok((n, _)) = Find::houses()
        .seen_by(house)
        .where_prop(Prop::Relation, Op::Eq, Relation::Ally as i64)
        .page(&mut buf, 0)
    {
        for &raw in &buf[..n] {
            let ah = House(raw);
            if ah != house && state::slot_of(ah).is_some() && get(ah, Prop::IsDefeated) != Ok(1) {
                allies[count] = ah;
                count += 1;
            }
        }
    }
    if count == 0 {
        return;
    }
    let pool = state::scale_cash(1500);
    let cap = state::scale_cash(1000);
    let each = (pool / (count as i32)).min(cap);
    for &ah in &allies[..count] {
        let _ = Action::add_money(ah, each);
    }
}

/// Staggered `G29_BROTHERS_IN_ARMS` ally aura: caches up to 64 own mobile units' coords + AABB,
/// then scans each living ally house's mobile units via indexed `owned_by(ally_house)` + batched
/// `get_many` (zero un-owned full-map scans!).
fn tick_g29_ally_aura_staggered() {
    let slots = state::active_slots();
    if slots.is_empty() {
        return;
    }
    let now = frame();
    let start = (state::G29_HOUSE_IDX.fetch_add(1, Relaxed) as usize) % slots.len();
    for offset in 0..slots.len() {
        let slot = &slots[(start + offset) % slots.len()];
        let house = slot.house();
        if !has(slot.mask(), id::G29_BROTHERS_IN_ARMS) || get(house, Prop::IsDefeated) == Ok(1) {
            continue;
        }
        let mut allies = [House(NO_HANDLE); hextech_data::MAX_HOUSES];
        let ally_count = collect_living_related_houses(house, Relation::Ally, &mut allies);
        if ally_count == 0 {
            continue;
        }

        let cursor = slot.g29_cursor.load(Relaxed);
        let mut own_buf = [0i64; 64];
        let Ok((n, next)) = Find::objects()
            .owned_by(house)
            .where_prop(Prop::Category, Op::Ne, Category::Building as i64)
            .where_prop(Prop::OnMap, Op::Eq, 1)
            .page(&mut own_buf, cursor)
        else {
            slot.g29_cursor.store(0, Relaxed);
            return;
        };
        slot.g29_cursor.store(next, Relaxed);
        if n == 0 {
            return;
        }

        let dur = if cursor != 0 || next != 0 {
            90
        } else {
            G29_AURA_FRAMES
        };
        let xy_props = [Prop::X.0, Prop::Y.0];
        let mut own_xy = [0i64; 128];
        let own_batch_ok = vera20k_sdk::get_many(&own_buf[..n], &xy_props, &mut own_xy).is_ok();

        let mut own_units = [Techno(NO_HANDLE); 64];
        let mut own_coords = [(0i64, 0i64); 64];
        // One bit per unit on this page. The coarse 5-cell strips discard
        // distant pairs; wrapped strip indices can only add false positives,
        // which the exact squared-distance check removes.
        const RADIUS: i64 = 1280;
        const RADIUS_SQ: i64 = RADIUS * RADIUS;
        let strip = |v: i64| (v / RADIUS) as usize & 63;
        let mut xs = [0u64; 64];
        let mut ys = [0u64; 64];
        let mut own_buffed = [false; 64];
        let mut own_len = 0usize;
        let mut min_x = i64::MAX;
        let mut max_x = i64::MIN;
        let mut min_y = i64::MAX;
        let mut max_y = i64::MIN;

        for i in 0..n {
            let u = Techno(own_buf[i]);
            let (ux, uy) = if own_batch_ok {
                (own_xy[i * 2], own_xy[i * 2 + 1])
            } else {
                let (Ok(x), Ok(y)) = (get(u, Prop::X), get(u, Prop::Y)) else {
                    continue;
                };
                (x, y)
            };
            own_units[own_len] = u;
            own_coords[own_len] = (ux, uy);
            let bit = 1u64 << own_len;
            for delta in [-RADIUS, 0, RADIUS] {
                xs[strip(ux + delta)] |= bit;
                ys[strip(uy + delta)] |= bit;
            }
            own_len += 1;
            if ux < min_x {
                min_x = ux;
            }
            if ux > max_x {
                max_x = ux;
            }
            if uy < min_y {
                min_y = uy;
            }
            if uy > max_y {
                max_y = uy;
            }
        }
        if own_len == 0 {
            return;
        }

        let pad_min_x = min_x - RADIUS;
        let pad_max_x = max_x + RADIUS;
        let pad_min_y = min_y - RADIUS;
        let pad_max_y = max_y + RADIUS;

        let ally_start = ((now / 15).max(0) as usize) % ally_count;
        let mut ally_buf = [0i64; 64];
        let mut ally_xy = [0i64; 128];

        for aoff in 0..ally_count {
            if budget_left() < 120_000 {
                break;
            }
            let ah = allies[(ally_start + aoff) % ally_count];
            let mut aafter = 0;
            for _ in 0..2 {
                if budget_left() < 110_000 {
                    break;
                }
                let Ok((m, anext)) = Find::objects()
                    .owned_by(ah)
                    .where_prop(Prop::Category, Op::Ne, Category::Building as i64)
                    .where_prop(Prop::OnMap, Op::Eq, 1)
                    .page(&mut ally_buf, aafter)
                else {
                    break;
                };
                if m == 0 {
                    break;
                }
                let ally_batch_ok =
                    vera20k_sdk::get_many(&ally_buf[..m], &xy_props, &mut ally_xy).is_ok();
                for j in 0..m {
                    // A miss used to bypass the only budget check inside
                    // this page, so 64 distant allies could cost 64x64 tests.
                    if budget_left() < 105_000 {
                        break;
                    }
                    let ally_u = Techno(ally_buf[j]);
                    let (ax, ay) = if ally_batch_ok {
                        (ally_xy[j * 2], ally_xy[j * 2 + 1])
                    } else {
                        let (Ok(x), Ok(y)) = (get(ally_u, Prop::X), get(ally_u, Prop::Y)) else {
                            continue;
                        };
                        (x, y)
                    };
                    if ax < pad_min_x || ax > pad_max_x || ay < pad_min_y || ay > pad_max_y {
                        continue;
                    }
                    let mut matched = false;
                    let mut candidates = xs[strip(ax)] & ys[strip(ay)];
                    while candidates != 0 {
                        let i = candidates.trailing_zeros() as usize;
                        candidates &= candidates - 1;
                        let dx = own_coords[i].0 - ax;
                        let dy = own_coords[i].1 - ay;
                        if dx * dx + dy * dy <= RADIUS_SQ {
                            own_buffed[i] = true;
                            matched = true;
                        }
                    }
                    if matched {
                        if budget_left() < 95_000 {
                            break;
                        }
                        let _ = Modifier::new(
                            ally_u,
                            Prop::FirepowerMultiplier,
                            ModifierOp::Multiply,
                            fixed(1.18),
                            dur,
                            0,
                            GRP_G29_ALLY_FIRE,
                        );
                    }
                }
                if anext == 0 {
                    break;
                }
                aafter = anext;
            }
        }

        for i in 0..own_len {
            if !own_buffed[i] {
                continue;
            }
            if budget_left() < 90_000 {
                break;
            }
            let _ = Modifier::new(
                own_units[i],
                Prop::FirepowerMultiplier,
                ModifierOp::Multiply,
                fixed(1.18),
                dur,
                0,
                GRP_G29_ALLY_FIRE,
            );
        }
        return;
    }
}

// ------------------------------------------------------------ P23 Time Rewind

fn insert_p23_dead_unit(
    slot: &HouseSlot,
    ty: TypeRef,
    rank: u32,
    cost: u32,
    now: i32,
    handle: i64,
) {
    // Deterministic comparator: higher cost wins; tie -> earlier death frame, then smaller handle.
    let better = |c1: u32, f1: i32, h1: i64, c2: u32, f2: i32, h2: i64| -> bool {
        if c1 != c2 {
            c1 > c2
        } else if f1 != f2 {
            f1 < f2
        } else {
            h1 < h2
        }
    };

    // Find insertion index in descending-sorted 16-slot array.
    let mut pos = 16usize;
    for i in 0..16 {
        let cur_ty = slot.p23_ty[i].load(Relaxed);
        if cur_ty == NO_HANDLE {
            pos = i;
            break;
        }
        let cur_c = slot.p23_cost[i].load(Relaxed);
        let cur_f = slot.p23_frame[i].load(Relaxed);
        let cur_h = slot.p23_handle[i].load(Relaxed);
        if better(cost, now, handle, cur_c, cur_f, cur_h) {
            pos = i;
            break;
        }
    }
    if pos >= 16 {
        return;
    }
    // Shift tail right by 1, dropping index 15 if full.
    for i in (pos + 1..16).rev() {
        slot.p23_ty[i].store(slot.p23_ty[i - 1].load(Relaxed), Relaxed);
        slot.p23_rank[i].store(slot.p23_rank[i - 1].load(Relaxed), Relaxed);
        slot.p23_cost[i].store(slot.p23_cost[i - 1].load(Relaxed), Relaxed);
        slot.p23_frame[i].store(slot.p23_frame[i - 1].load(Relaxed), Relaxed);
        slot.p23_handle[i].store(slot.p23_handle[i - 1].load(Relaxed), Relaxed);
    }
    slot.p23_ty[pos].store(ty.0, Relaxed);
    slot.p23_rank[pos].store(rank, Relaxed);
    slot.p23_cost[pos].store(cost, Relaxed);
    slot.p23_frame[pos].store(now, Relaxed);
    slot.p23_handle[pos].store(handle, Relaxed);
}

fn remove_p23_slot(slot: &HouseSlot, idx: usize) {
    for i in idx..15 {
        slot.p23_ty[i].store(slot.p23_ty[i + 1].load(Relaxed), Relaxed);
        slot.p23_rank[i].store(slot.p23_rank[i + 1].load(Relaxed), Relaxed);
        slot.p23_cost[i].store(slot.p23_cost[i + 1].load(Relaxed), Relaxed);
        slot.p23_frame[i].store(slot.p23_frame[i + 1].load(Relaxed), Relaxed);
        slot.p23_handle[i].store(slot.p23_handle[i + 1].load(Relaxed), Relaxed);
    }
    slot.p23_ty[15].store(NO_HANDLE, Relaxed);
    slot.p23_rank[15].store(0, Relaxed);
    slot.p23_cost[15].store(0, Relaxed);
    slot.p23_frame[15].store(0, Relaxed);
    slot.p23_handle[15].store(NO_HANDLE, Relaxed);
}

fn run_p23_time_rewind(slot: &HouseSlot) {
    let house = slot.house();
    let mask = slot.mask();
    let mut revived = 0u8;
    let mut last_cell = Cell(NO_HANDLE);
    let mut idx = 0usize;

    while revived < 2 && idx < 16 {
        let raw_ty = slot.p23_ty[idx].load(Relaxed);
        if raw_ty == NO_HANDLE {
            break;
        }
        let ty = TypeRef(raw_ty);
        let rank = slot.p23_rank[idx].load(Relaxed).min(1); // Cap revived rank at Veteran (1).

        if !can_revive_type(house, ty) {
            idx += 1;
            continue;
        }

        let is_naval = type_is_naval(ty);
        let spawned = if is_naval {
            spawn_naval_for_house(house, ty)
        } else {
            spawn_unit_for_house(house, ty, false)
        };

        if let Some((unit, cell)) = spawned {
            // Pop consumed entry so the same death can never be revived twice!
            remove_p23_slot(slot, idx);
            mark_free_unit(unit);
            if rank > 0 {
                let _ = set(unit, Prop::Rank, i64::from(rank));
            }
            if let Some(cat) = object_category(unit) {
                apply_passive_modifiers(unit, cat, mask);
            }
            let _ = Modifier::new(
                unit,
                Prop::TintColor,
                ModifierOp::Override,
                0x80F0FF,
                60,
                0,
                GRP_PICK_FLASH,
            );
            revived += 1;
            last_cell = cell;
        } else {
            idx += 1;
        }
    }

    if revived > 0 {
        notify_spawn(slot, id::P23_TIME_REWIND, revived, last_cell);
    }
}

fn can_revive_type(house: House, ty: TypeRef) -> bool {
    let mut name_buf = [0u8; 48];
    let Ok(name) = vera20k_sdk::name_of(NameKind::TechnoType, ty.id(), &mut name_buf) else {
        return false;
    };
    // Skip pad-bound fixed-wing aircraft (`ORCA`/`BEAG`).
    for &fw in FIXED_WING_AIR {
        if state::eq_ignore_ascii_case(name, fw) {
            return false;
        }
    }
    // Respect BuildLimit (e.g., Tanya/Boris/Yuri Prime).
    let mut val_buf = [0u8; 32];
    if let Ok(bl_str) = Rules::get(name, "BuildLimit", &mut val_buf) {
        if let Some(limit) = ini::int(bl_str) {
            if limit > 0 {
                let mut live_buf = [NO_HANDLE; 32];
                let live = collect_owned_of_type(house, ty, &mut live_buf);
                if (live as i64) >= limit {
                    return false;
                }
            }
        }
    }
    true
}

fn type_is_naval(ty: TypeRef) -> bool {
    let mut name_buf = [0u8; 48];
    let Ok(name) = vera20k_sdk::name_of(NameKind::TechnoType, ty.id(), &mut name_buf) else {
        return false;
    };
    let mut val_buf = [0u8; 16];
    Rules::get(name, "Naval", &mut val_buf)
        .ok()
        .is_some_and(|v| matches!(state::trim_ascii(v).as_bytes().first(), Some(b'y' | b'Y' | b'1')))
}

// ------------------------------------------------------------ P26 Quest: Legend Legion

/// Credits any existing combat-earned 3-star mobile units when `P26` is picked,
/// excluding born-3-star airdrop units (`HexBornElite == 1`) and slaves.
fn seed_p26_existing_elites(slot: &HouseSlot) {
    let house = slot.house();
    let mut added = 0u32;
    let mut buf = [0i64; 16];
    let mut after = 0;
    for _ in 0..32 {
        if budget_left() < 100_000 {
            break;
        }
        let Ok((n, next)) = Find::objects()
            .owned_by(house)
            .where_prop(Prop::Rank, Op::Eq, 2)
            .page(&mut buf, after)
        else {
            break;
        };
        for &raw in &buf[..n] {
            let u = Techno(raw);
            let Some(cat) = object_category(u) else {
                continue;
            };
            if matches!(cat, Category::Infantry | Category::Vehicle | Category::Aircraft)
                && BORN_ELITE.get(u).unwrap_or(0) & crate::effects::BORN_ELITE_FLAG == 0
                && !is_free_slave_unit(u)
                && P26_COUNTED.get(u) != Ok(1)
            {
                let _ = P26_COUNTED.set(u, 1);
                added += 1;
            }
        }
        if next == 0 {
            break;
        }
        after = next;
    }

    let next_count = (slot.p26_peak.load(Relaxed) + added).min(u32::from(P26_QUEST_TARGET));
    slot.p26_peak.store(next_count, Relaxed);
    if next_count >= u32::from(P26_QUEST_TARGET) {
        complete_p26_legend_legion(slot);
    } else {
        sync_quest_var(slot);
    }
}

// ------------------------------------------------------------ P28 Compound Vault

fn refresh_p28_vault_fire(slot: &HouseSlot, force: bool) {
    let house = slot.house();
    let cash = get(house, Prop::Money).unwrap_or(0).max(0) as i32;
    let tier = ((cash / 2000).clamp(0, 8)) as u32;
    let prev = slot.p28_fire_tier.load(Relaxed);
    if !force && tier == prev {
        return;
    }
    slot.p28_fire_tier.store(tier, Relaxed);

    let mult = 1.0 + 0.03 * (tier as f64);
    let mut buf = [0i64; 64];
    let mut after = 0;
    for _ in 0..8 {
        if budget_left() < 100_000 {
            break;
        }
        let Ok((n, next)) = Find::objects().owned_by(house).page(&mut buf, after) else {
            break;
        };
        for &raw in &buf[..n] {
            let u = Techno(raw);
            if !matches!(
                object_category(u),
                Some(Category::Infantry | Category::Vehicle | Category::Aircraft)
            ) {
                continue;
            }
            if tier == 0 {
                let _ = Action::remove_modifiers(u, GRP_P28_VAULT_FIRE, None);
            } else {
                let _ = Modifier::new(
                    u,
                    Prop::FirepowerMultiplier,
                    ModifierOp::Multiply,
                    fixed(mult),
                    -1,
                    0,
                    GRP_P28_VAULT_FIRE,
                );
            }
        }
        if next == 0 {
            break;
        }
        after = next;
    }
}

// ------------------------------------------------------------ P31 Orbital Supply

/// Drops 1 classic RA2-flavored orbital supply crate every 60 game sec:
/// - Outcome 0 (Veteran crate): up to 3 nearby combat units +1 rank directly (0->1 or 1->2)
/// - Outcome 1 (Permanent Armor/Firepower + Heal crate): up to 6 combat units full heal +
///   permanent non-stacking +25% Firepower & +25% Armor
/// - Outcome 2 (Retail Money crate): $2000..=$2900 credits (unscaled, matching retail YR)
fn run_p31_orbital_supply(slot: &HouseSlot) {
    let house = slot.house();
    let mut mobile = [Techno(NO_HANDLE); 64];
    let mut mcount = 0usize;
    let mut buf = [0i64; 64];
    let mut after = 0;
    for _ in 0..4 {
        if mcount >= 64 || budget_left() < 100_000 {
            break;
        }
        let Ok((n, next)) = Find::objects()
            .owned_by(house)
            .where_prop(Prop::OnMap, Op::Eq, 1)
            .page(&mut buf, after)
        else {
            break;
        };
        for &raw in &buf[..n] {
            if mcount >= 64 || budget_left() < 95_000 {
                break;
            }
            let u = Techno(raw);
            let Some(cat) = object_category(u) else {
                continue;
            };
            if matches!(cat, Category::Infantry | Category::Vehicle | Category::Aircraft)
                && !is_non_combat_utility_vehicle(u)
                && !is_free_slave_unit(u)
            {
                mobile[mcount] = u;
                mcount += 1;
            }
        }
        if next == 0 {
            break;
        }
        after = next;
    }

    let roll = if mcount == 0 { 2 } else { random(0, 2) };

    if roll == 0 {
        // Veteran crate: up to 3 trainable units with Rank < 2 directly gain +1 rank.
        let mut promoted = 0u8;
        let mut last_cell = Cell(NO_HANDLE);
        for &u in &mobile[..mcount] {
            if promoted >= 3 || budget_left() < 60_000 {
                break;
            }
            if !is_trainable(u) {
                continue;
            }
            let cur_rank = get(u, Prop::Rank).unwrap_or(2);
            if cur_rank >= 2 {
                continue;
            }
            let _ = set(u, Prop::Rank, cur_rank + 1);
            let _ = Modifier::new(
                u,
                Prop::TintColor,
                ModifierOp::Override,
                0xFFD840,
                60,
                0,
                GRP_PICK_FLASH,
            );
            if let Some(anim) = first_anim(&["LEVELUP", "TWLT036"]) {
                let _ = Action::spawn_anim(u, anim);
            }
            if let Ok(c) = get(u, Prop::Cell) {
                last_cell = Cell(c);
            }
            promoted += 1;
        }
        if promoted > 0 {
            notify_spawn(slot, id::P31_ORBITAL_SUPPLY, 1, last_cell);
            return;
        }
    } else if roll == 1 {
        // Permanent Armor/Firepower + Full Heal crate: up to 6 units (prioritizing unbuffed).
        let mut affected = 0u8;
        let mut last_cell = Cell(NO_HANDLE);
        for pass in 0..2 {
            for &u in &mobile[..mcount] {
                if affected >= 6 {
                    break;
                }
                let already = P31_BUFFED.get(u) == Ok(1);
                if (pass == 0 && already) || (pass == 1 && !already) {
                    continue;
                }
                if let Ok(strength) = get(u, Prop::Strength) {
                    if strength > 0 {
                        let _ = set(u, Prop::Health, strength);
                    }
                }
                if !already {
                    let _ = P31_BUFFED.set(u, 1);
                    let _ = Modifier::new(
                        u,
                        Prop::FirepowerMultiplier,
                        ModifierOp::Multiply,
                        fixed(1.25),
                        -1,
                        0,
                        GRP_P31_SUPPLY_FIRE,
                    );
                    let _ = Modifier::new(
                        u,
                        Prop::ArmorMultiplier,
                        ModifierOp::Multiply,
                        fixed(1.25),
                        -1,
                        0,
                        GRP_P31_SUPPLY_ARMOR,
                    );
                }
                let _ = Modifier::new(
                    u,
                    Prop::TintColor,
                    ModifierOp::Override,
                    0x60FF90,
                    60,
                    0,
                    GRP_PICK_FLASH,
                );
                if let Some(anim) = first_anim(&["ARMOR", "FIREPOWR", "TWLT036"]) {
                    let _ = Action::spawn_anim(u, anim);
                }
                if let Ok(c) = get(u, Prop::Cell) {
                    last_cell = Cell(c);
                }
                affected += 1;
            }
        }
        if affected > 0 {
            notify_spawn(slot, id::P31_ORBITAL_SUPPLY, 2, last_cell);
            return;
        }
    }

    // Retail Money crate ($2000..=$2900, unscaled) — also used as fallback when no unit eligible.
    let amount = random(2000, 2900);
    let _ = Action::add_money(house, amount);
    if mcount > 0 {
        if let Some(anim) = first_anim(&["MONEY", "TWLT036"]) {
            let _ = Action::spawn_anim(mobile[0], anim);
        }
    }
    // Encode money amount in the cell_x u16 slot of HEX_SPAWN when count == 3.
    if slot.is_human() {
        let amt = (amount.clamp(0, u16::MAX as i32) as u16).to_le_bytes();
        let payload = [id::P31_ORBITAL_SUPPLY, 3, amt[0], amt[1], 0, 0];
        let _ = crate::HEX_SPAWN.send(house, &payload);
    }
}

fn complete_p26_legend_legion(slot: &HouseSlot) {
    slot.p26_done.store(1, Relaxed);
    sync_quest_var(slot);
    broadcast_quest_done(slot, id::P26_QUEST_LEGEND_LEGION);

    // Retro-apply +20%/+20% to all existing 3-star mobile units.
    let house = slot.house();
    let mut buf = [0i64; 64];
    let mut after = 0;
    for _ in 0..8 {
        if budget_left() < 100_000 {
            break;
        }
        let Ok((n, next)) = Find::objects()
            .owned_by(house)
            .where_prop(Prop::Rank, Op::Eq, 2)
            .page(&mut buf, after)
        else {
            break;
        };
        for &raw in &buf[..n] {
            let u = Techno(raw);
            if matches!(
                object_category(u),
                Some(Category::Infantry | Category::Vehicle | Category::Aircraft)
            ) {
                apply_p26_elite_buff(u);
            }
        }
        if next == 0 {
            break;
        }
        after = next;
    }
}

// ------------------------------------------------------------ P27 Iron Pulse

fn run_p27_iron_pulse(slot: &HouseSlot, now: i32) -> bool {
    let house = slot.house();
    // Tuple: `(unit, hp_pct, tie_cost)`. Smaller `hp_pct` wins first (wounded < full-HP);
    // on ties (e.g. full-HP units), higher `tie_cost` wins so expensive combat units are shielded first.
    let mut best: [(Techno, i64, i64); 6] = [(Techno(NO_HANDLE), i64::MAX, -1); 6];
    let mut buf = [0i64; 16];
    let mut after = 0;

    let is_better = |pct_a: i64, cost_a: i64, pct_b: i64, cost_b: i64| -> bool {
        if pct_a != pct_b {
            pct_a < pct_b
        } else {
            cost_a > cost_b
        }
    };

    for _ in 0..32 {
        if budget_left() < 100_000 {
            break;
        }
        let Ok((n, next)) = Find::objects()
            .owned_by(house)
            .where_prop(Prop::OnMap, Op::Eq, 1)
            .page(&mut buf, after)
        else {
            break;
        };
        for &raw in &buf[..n] {
            let u = Techno(raw);
            let Some(cat) = object_category(u) else {
                continue;
            };
            if !matches!(cat, Category::Infantry | Category::Vehicle | Category::Aircraft) {
                continue;
            }
            if matches_any_type(u, P27_EXCLUDED_UNITS) || is_free_slave_unit(u) {
                continue;
            }
            let Ok(pct) = get(u, Prop::HealthPercent) else {
                continue;
            };
            if pct <= 0 {
                continue;
            }
            let pct = pct.min(100);
            let cost = if pct >= 100 && is_non_combat_utility_vehicle(u) {
                0
            } else {
                u.type_ref()
                    .and_then(|ty| get(ty, Prop::Cost))
                    .unwrap_or(0)
                    .max(0)
            };
            // Find the currently worst slot in `best` (largest hp_pct, then smallest cost).
            let mut worst_idx = 0usize;
            for i in 1..6 {
                if is_better(
                    best[worst_idx].1,
                    best[worst_idx].2,
                    best[i].1,
                    best[i].2,
                ) {
                    worst_idx = i;
                }
            }
            if is_better(pct, cost, best[worst_idx].1, best[worst_idx].2) {
                best[worst_idx] = (u, pct, cost);
            }
        }
        if next == 0 {
            break;
        }
        after = next;
    }

    let expire = now + P27_PULSE_DURATION_FRAMES;
    let mut applied = 0usize;
    for &(u, _, _) in &best {
        if u.is_none() {
            continue;
        }
        let _ = IRON_PULSE_UNTIL.set(u, i64::from(expire));
        let _ = Modifier::new(
            u,
            Prop::TintColor,
            ModifierOp::Override,
            0x18E898,
            P27_PULSE_DURATION_FRAMES,
            0,
            GRP_P27_PULSE_TINT,
        );
        if let Some(anim) = first_anim(&["IRONFX", "TWLT036"]) {
            let _ = Action::spawn_anim(u, anim);
        }
        applied += 1;
    }
    applied > 0
}

// ------------------------------------------------------------ Small rule helpers

fn is_tech_building(obj: Techno) -> bool {
    if produce_cash_amount(obj) > 0 {
        return true;
    }
    rule_truthy(obj, "NeedsEngineer") && rule_truthy(obj, "Capturable")
}

fn produce_cash_amount(obj: Techno) -> i32 {
    let Ok(ty) = obj.type_ref() else {
        return 0;
    };
    let mut name_buf = [0u8; 48];
    let Ok(name) = vera20k_sdk::name_of(NameKind::TechnoType, ty.id(), &mut name_buf) else {
        return 0;
    };
    let mut val_buf = [0u8; 32];
    Rules::get(name, "ProduceCashAmount", &mut val_buf)
        .ok()
        .and_then(ini::int)
        .unwrap_or(0)
        .max(0) as i32
}

fn produce_cash_delay(obj: Techno) -> i32 {
    let Ok(ty) = obj.type_ref() else {
        return 150;
    };
    let mut name_buf = [0u8; 48];
    let Ok(name) = vera20k_sdk::name_of(NameKind::TechnoType, ty.id(), &mut name_buf) else {
        return 150;
    };
    let mut val_buf = [0u8; 32];
    Rules::get(name, "ProduceCashDelay", &mut val_buf)
        .ok()
        .and_then(ini::int)
        .unwrap_or(150)
        .max(15) as i32
}

fn is_transport_unit(obj: Techno) -> bool {
    obj.type_ref()
        .and_then(|ty| get(ty, Prop::Passengers))
        .unwrap_or(0)
        > 0
}

fn is_superweapon_building(obj: Techno) -> bool {
    let mut names = [""; 6];
    for (i, &(b, _)) in SUPERWEAPON_BUILDINGS.iter().enumerate() {
        names[i] = b;
    }
    matches_any_type(obj, &names)
}

fn is_rad_or_dot_warhead(wh: i32) -> bool {
    for name in ["RadSiteWarhead", "RadBeamWarhead", "RadEruptionWarhead", "VirusCloudWH"] {
        if lookup(NameKind::Warhead, name).ok() == Some(wh) {
            return true;
        }
    }
    false
}
