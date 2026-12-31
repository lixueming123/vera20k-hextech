//! Batch 2 Hextech Augment implementations (`S12`–`S17`, `G13`–`G22`, `P16`–`P22`).

use core::sync::atomic::Ordering::Relaxed;

use hextech_data::{
    AugmentMask, G18_QUEST_TARGET, Line, S17_QUEST_TARGET, id, pack_quest_prog_full,
};
use vera20k_sdk::prelude::*;
use vera20k_sdk::{
    CrushedEvent, DeployedEvent, FatalDamageEvent, HouseTransferredEvent, NO_HANDLE, get, lookup,
    set,
};

use crate::effects::{
    GRP_PICK_FLASH, ModDmgKind, SpawnErr, apply_passive_modifiers,
    collect_living_related_houses, collect_owned_of_type, deal_mod_damage, first_anim,
    first_techno, first_warhead, has_deploys_into, is_free_slave_unit, is_free_unit,
    is_naval_vehicle, is_non_combat_utility_vehicle, is_trainable, mark_free_unit,
    matches_any_type, notify_spawn, object_category, preserve_unit_state, spawn_near_compact,
    spawn_near_compact_try, spawn_unit_for_house,
};
use crate::rules_patch::{
    GAPOWR2_TYPE, HEX_BURST_WH, HEX_CHAIN_WH, HEX_ORBITAL_WH, HEX_RAD_DEATH_WH, HEX_REFLECT_WH,
    NANRCT2_TYPE, NAPOWR2_TYPE, YAPOWR2_TYPE, YURIPR2_TYPE,
};
use crate::state::{self, HouseSlot, Side};
use crate::{EMP_CD, G36_RAMP, HEX_MISS, HEX_QUEST_DONE, LAST_STAND_ON, QUEST_PROG, effects_b3};

// Distinct Batch 2 modifier groups (never collide with Batch 1 groups 102..400).
pub const GRP_S12_ARMOR: i32 = 512;
pub const GRP_S13_ROF: i32 = 513;
pub const GRP_S15_DEF_ARMOR: i32 = 515;
pub const GRP_S15_DEP_FIRE: i32 = 516;
pub const GRP_S15_DEP_ARMOR: i32 = 517;
pub const GRP_S15_GARR_ARMOR: i32 = 518;
pub const GRP_S17_BUILD: i32 = 519;
pub const GRP_G13_FIRE: i32 = 520;
pub const GRP_G15_SPEED: i32 = 521;
pub const GRP_G15_SURGE_SPD: i32 = 522;
pub const GRP_G15_SURGE_ARM: i32 = 523;
pub const GRP_G16_BUILD: i32 = 524;
pub const GRP_G16_FIRE: i32 = 525;
pub const GRP_G18_FIRE: i32 = 526;
pub const GRP_G18_ROF: i32 = 527;
pub const GRP_G19_SPEED: i32 = 528;
pub const GRP_G19_ARMOR: i32 = 529;
pub const GRP_G19_RANGE: i32 = 530;
pub const GRP_G20_FIRE: i32 = 531;
pub const GRP_G20_DISABLE: i32 = 532;
pub const GRP_G20_STUN: i32 = 533;
pub const GRP_G20_TINT: i32 = 534;
pub const GRP_G21_FIRE: i32 = 535;
pub const GRP_G21_ARMOR: i32 = 536;
pub const GRP_G22_SPEED: i32 = 537;
pub const GRP_G22_ARMOR: i32 = 538;
pub const GRP_P17_ARMOR: i32 = 540;
pub const GRP_P17_FIRE: i32 = 541;
pub const GRP_P17_SPEED: i32 = 542;
pub const GRP_P17_INTENSITY: i32 = 543;
pub const GRP_P18_SPEED: i32 = 544;
pub const GRP_P18_FIRE: i32 = 545;
pub const GRP_P21_SPEED: i32 = 546;
pub const GRP_P21_ROF: i32 = 547;
pub const GRP_P21_TINT: i32 = 548;
pub const GRP_P22_BUILD: i32 = 549;
pub const GRP_P22_FIRE: i32 = 550;
pub const GRP_P22_ARMOR: i32 = 551;
pub const GRP_G36_RANGE: i32 = 552;
pub const GRP_G36_FIRE: i32 = 553;
pub const GRP_G36_ARMOR: i32 = 554;
pub const GRP_G36_RAMP_ROF: i32 = 555;
pub const GRP_G36_RAMP_FIRE: i32 = 556;

const POWER_POLL_INTERVAL_FRAMES: i32 = 60;       // S13: 4 game sec
const TYCOON_SUBSIDY_FRAMES: i32 = 900;           // S17: 60 game sec
const LAST_STAND_EVAL_FRAMES: i32 = 150;          // G16: 10 game sec
const LAST_STAND_SUBSIDY_FRAMES: i32 = 450;       // G16: 30 game sec
const TESLA_STUN_FRAMES: i32 = 45;                // G20: 3 game sec
const TESLA_IMMUNE_FRAMES: i32 = 180;             // G20: 12 game sec
const IRON_HIVE_INTERVAL_FRAMES: i32 = 1350;      // P20: 90 game sec
const MC_BREAK_FREE_FRAMES: i32 = 300;            // G14: 20 game sec (5s @ 60 TPS)
const MISS_POPUP_CD_FRAMES: i32 = 15;             // P18: per-unit 1 game sec throttle
const CHAIN_CD_FRAMES: i32 = 5;                   // P19: per-attacker 5-frame throttle

const POWER_CLONE_PAIRS: [(&str, &str); 4] = [
    ("GAPOWR", GAPOWR2_TYPE),
    ("NAPOWR", NAPOWR2_TYPE),
    ("NANRCT", NANRCT2_TYPE),
    ("YAPOWR", YAPOWR2_TYPE),
];

const TESLA_UNITS: &[&str] = &["TESLA", "SHK", "TTNK"];
const GATTLING_UNITS: &[&str] = &["YTNK", "YAGGUN"];
const G36_MAX_STACKS: i32 = 6;
const G36_DECAY_FRAMES: i32 = 45; // 3.0 game sec without firing resets ramp-up
const CONYARDS: &[&str] = &["GACNST", "NACNST", "YACNST"];
const MCVS: &[&str] = &["AMCV", "SMCV", "PCV"];
const SHIPYARDS: &[&str] = &["GAYARD", "NAYARD", "YAYARD"];
const WAR_FACTORIES: &[&str] = &["GAWEAP", "NAWEAP", "YAWEAP"];
pub(crate) const HERO_TYPES: &[&str] = &[
    "TANY",
    "BORIS",
    "YURIPR",
    YURIPR2_TYPE,
    "CCOMAND",
    "PTROOP",
    "CIVAN",
];
pub(crate) const SUPERWEAPON_BUILDINGS: [(&str, &str); 6] = [
    ("NAMISL", "NukeSpecial"),
    ("GAWEAT", "LightningStormSpecial"),
    ("YAPPET", "PsychicDominatorSpecial"),
    ("NAIRON", "IronCurtainSpecial"),
    ("GACSPH", "ChronoSphereSpecial"),
    ("YAGNTC", "GeneticConverterSpecial"),
];

fn has(mask: AugmentMask, aug_id: u8) -> bool {
    mask.has(aug_id)
}

// ------------------------------------------------------------ Pick handlers

pub fn on_augment_picked_b2(slot: &HouseSlot, aug_id: u8, now: i32) {
    let house = slot.house();
    let mask = slot.mask();
    match aug_id {
        id::S13_OVERLOAD_GRID => {
            upgrade_existing_power_plants(house, mask);
            slot.last_power_poll.store(now - POWER_POLL_INTERVAL_FRAMES, Relaxed);
            refresh_s13_power_bonus(slot, true);
        }
        id::S15_FORTIFY_POSITION => {
            retro_apply_s15_deployed_and_garrison(house);
        }
        id::S17_QUEST_TYCOON | id::G18_QUEST_SLAYER => {
            sync_quest_var(slot);
        }
        id::G16_LAST_STAND => {
            evaluate_all_last_stand(now);
        }
        id::G19_NAVAL_SUPREMACY => {
            spawn_naval_supremacy(slot);
        }
        id::G21_IFV_ARMOR => {
            spawn_ifv_reinforcements(slot);
            retro_sync_ifvs(house);
        }
        id::G36_GATTLING_OVERDRIVE => {
            spawn_gattling_reinforcements(slot);
        }
        id::P20_IRON_HIVE => {
            slot.p20_last_spawn.store(now, Relaxed);
            spawn_iron_hive_wave(slot);
        }
        id::P22_BACK_TO_BASICS => {
            apply_back_to_basics(slot);
        }
        _ => {
            effects_b3::on_augment_picked_b3(slot, aug_id, now);
        }
    }
}

/// Applies all Batch 2 passive modifiers implied by `mask` (and live house flags)
/// onto `obj`. Idempotent via per-augment modifier groups.
pub fn apply_passive_modifiers_b2(obj: Techno, cat: Category, slot: &HouseSlot, mask: AugmentMask) {
    let is_building = cat == Category::Building;
    let is_mobile = matches!(cat, Category::Infantry | Category::Vehicle | Category::Aircraft);
    let is_ground_or_naval =
        matches!(cat, Category::Infantry | Category::Vehicle) && !matches_any_type(obj, &["JUMPJET", "SCHP", "DISK"]);

    // S12: Harvester + Slave Miner (both mobile `SMIN` and deployed `YAREFN`) armor +30%.
    if has(mask, id::S12_VEIN_RESONANCE) && is_harvester_or_slave_miner(obj) {
        let _ = Modifier::new(
            obj,
            Prop::ArmorMultiplier,
            ModifierOp::Multiply,
            fixed(1.30),
            -1,
            0,
            GRP_S12_ARMOR,
        );
    }

    // S13: Apply current power-surplus ROF tier (0 = no modifier to save 4096 quota).
    if has(mask, id::S13_OVERLOAD_GRID) {
        let tier = slot.s13_power_tier.load(Relaxed);
        if tier > 0 && (is_mobile || is_defense_building(obj)) {
            let rof = s13_rof_for_tier(tier);
            let _ = Modifier::new(
                obj,
                Prop::ROFMultiplier,
                ModifierOp::Multiply,
                fixed(rof),
                -1,
                0,
                GRP_S13_ROF,
            );
        }
    }

    // S15: Defense buildings +20% armor; already-deployed combat units +30%/+30%.
    if has(mask, id::S15_FORTIFY_POSITION) {
        if is_building && is_defense_building(obj) {
            let _ = Modifier::new(
                obj,
                Prop::ArmorMultiplier,
                ModifierOp::Multiply,
                fixed(1.20),
                -1,
                0,
                GRP_S15_DEF_ARMOR,
            );
        } else if matches!(cat, Category::Infantry | Category::Vehicle)
            && !has_deploys_into(obj)
            && get(obj, Prop::Deployed) == Ok(1)
        {
            apply_s15_deployed_buff(obj);
        }
    }

    // G15: Native crusher vehicles gain +15% move speed.
    if cat == Category::Vehicle && has(mask, id::G15_IRON_CHARGE) && is_crusher_vehicle(obj) {
        let _ = Modifier::new(
            obj,
            Prop::SpeedMultiplier,
            ModifierOp::Multiply,
            fixed(1.15),
            -1,
            0,
            GRP_G15_SPEED,
        );
    }

    // G16: While Last Stand is active, combat units get +35% firepower.
    if has(mask, id::G16_LAST_STAND) && slot.g16_active.load(Relaxed) != 0 && (is_mobile || is_defense_building(obj)) {
        let _ = Modifier::new(
            obj,
            Prop::FirepowerMultiplier,
            ModifierOp::Multiply,
            fixed(1.35),
            -1,
            0,
            GRP_G16_FIRE,
        );
    }

    // G18: Completed Slayer quest gives permanent +25% firepower and +15% ROF.
    if has(mask, id::G18_QUEST_SLAYER) && slot.g18_done.load(Relaxed) != 0 && (is_mobile || is_defense_building(obj)) {
        let _ = Modifier::new(
            obj,
            Prop::FirepowerMultiplier,
            ModifierOp::Multiply,
            fixed(1.25),
            -1,
            0,
            GRP_G18_FIRE,
        );
        let _ = Modifier::new(
            obj,
            Prop::ROFMultiplier,
            ModifierOp::Multiply,
            fixed(0.87),
            -1,
            0,
            GRP_G18_ROF,
        );
    }

    // G19: Naval units gain +25% speed, +30% armor, +1 cell (+256 leptons) range.
    if cat == Category::Vehicle && has(mask, id::G19_NAVAL_SUPREMACY) && is_naval_vehicle(obj) {
        let _ = Modifier::new(
            obj,
            Prop::SpeedMultiplier,
            ModifierOp::Multiply,
            fixed(1.25),
            -1,
            0,
            GRP_G19_SPEED,
        );
        let _ = Modifier::new(
            obj,
            Prop::ArmorMultiplier,
            ModifierOp::Multiply,
            fixed(1.30),
            -1,
            0,
            GRP_G19_ARMOR,
        );
        let _ = Modifier::new(
            obj,
            Prop::WeaponRangeExtra,
            ModifierOp::Add,
            256,
            -1,
            0,
            GRP_G19_RANGE,
        );
    }

    // G20: Soviet Tesla Coil, Tesla Trooper, Tesla Tank firepower +30%.
    if has(mask, id::G20_TESLA_PARALYSIS) && matches_any_type(obj, TESLA_UNITS) {
        let _ = Modifier::new(
            obj,
            Prop::FirepowerMultiplier,
            ModifierOp::Multiply,
            fixed(1.30),
            -1,
            0,
            GRP_G20_FIRE,
        );
    }

    // G21: Loaded IFV gets +40% firepower, +30% armor.
    if cat == Category::Vehicle && has(mask, id::G21_IFV_ARMOR) && matches_any_type(obj, &["FV"]) {
        sync_ifv_armor(obj);
    }

    // G22: Yuri Brutes gain +25% speed and +25% armor.
    if cat == Category::Infantry && has(mask, id::G22_BONE_FORGE) && matches_any_type(obj, &["BRUTE"]) {
        let _ = Modifier::new(
            obj,
            Prop::SpeedMultiplier,
            ModifierOp::Multiply,
            fixed(1.25),
            -1,
            0,
            GRP_G22_SPEED,
        );
        let _ = Modifier::new(
            obj,
            Prop::ArmorMultiplier,
            ModifierOp::Multiply,
            fixed(1.25),
            -1,
            0,
            GRP_G22_ARMOR,
        );
    }

    // G36: Yuri Gattling Overdrive — Gattling Tank & Gattling Cannon gain +2 range,
    // +30% firepower, and +30% armor (plus sustained-fire ramp-up in `on_gattling_fire`).
    if has(mask, id::G36_GATTLING_OVERDRIVE) && matches_any_type(obj, GATTLING_UNITS) {
        let _ = Modifier::new(
            obj,
            Prop::WeaponRangeExtra,
            ModifierOp::Add,
            512,
            -1,
            0,
            GRP_G36_RANGE,
        );
        let _ = Modifier::new(
            obj,
            Prop::FirepowerMultiplier,
            ModifierOp::Multiply,
            fixed(1.30),
            -1,
            0,
            GRP_G36_FIRE,
        );
        let _ = Modifier::new(
            obj,
            Prop::ArmorMultiplier,
            ModifierOp::Multiply,
            fixed(1.30),
            -1,
            0,
            GRP_G36_ARMOR,
        );
    }

    // P17: Colossus Frame — mobile units +45% armor, +15% firepower, -15% speed,
    // heavy darkened-armor shading via pure TintIntensity (no TintColor, because RA2's
    // RGB565 colour_word is bitwise-OR'd onto every pixel and lifts black outlines,
    // which makes permanent tints look washed-out / translucent).
    if is_mobile && has(mask, id::P17_COLOSSUS_FRAME) {
        let _ = Modifier::new(
            obj,
            Prop::ArmorMultiplier,
            ModifierOp::Multiply,
            fixed(1.45),
            -1,
            0,
            GRP_P17_ARMOR,
        );
        let _ = Modifier::new(
            obj,
            Prop::FirepowerMultiplier,
            ModifierOp::Multiply,
            fixed(1.15),
            -1,
            0,
            GRP_P17_FIRE,
        );
        let _ = Modifier::new(
            obj,
            Prop::SpeedMultiplier,
            ModifierOp::Multiply,
            fixed(0.85),
            -1,
            0,
            GRP_P17_SPEED,
        );
        let _ = Modifier::new(
            obj,
            Prop::TintIntensity,
            ModifierOp::Add,
            fixed(-0.32),
            -1,
            0,
            GRP_P17_INTENSITY,
        );
    }

    // P18: Micro Dodge — mobile units +30% speed, -10% firepower (25% dodge in decide_take_damage).
    if is_mobile && has(mask, id::P18_MICRO_DODGE) {
        let _ = Modifier::new(
            obj,
            Prop::SpeedMultiplier,
            ModifierOp::Multiply,
            fixed(1.30),
            -1,
            0,
            GRP_P18_SPEED,
        );
        let _ = Modifier::new(
            obj,
            Prop::FirepowerMultiplier,
            ModifierOp::Multiply,
            fixed(0.90),
            -1,
            0,
            GRP_P18_FIRE,
        );
    }

    // P22: Back to Basics — ground & naval units +25% firepower, +25% armor.
    if is_ground_or_naval && has(mask, id::P22_BACK_TO_BASICS) {
        let _ = Modifier::new(
            obj,
            Prop::FirepowerMultiplier,
            ModifierOp::Multiply,
            fixed(1.25),
            -1,
            0,
            GRP_P22_FIRE,
        );
        let _ = Modifier::new(
            obj,
            Prop::ArmorMultiplier,
            ModifierOp::Multiply,
            fixed(1.25),
            -1,
            0,
            GRP_P22_ARMOR,
        );
    }
}

// ------------------------------------------------------------ Birth hooks

/// Called from `on_object_entered_map` for `S13`, `S16`, and `P16`.
pub fn on_object_entered_map_b2(
    obj: Techno,
    cat: Category,
    slot: &HouseSlot,
    mask: AugmentMask,
    producer: Techno,
    from_limbo: bool,
) {
    let house = slot.house();

    // S13: Upgrade newly finished power plants to 1.5x clones.
    if cat == Category::Building && has(mask, id::S13_OVERLOAD_GRID) {
        let _ = try_upgrade_power_plant(obj, house, mask);
        return;
    }

    // S16 & P16 only count genuine paid factory-built combat units:
    // - standard (`PerFactoryQueues=no`) VERA20k delivery (`release_delivered_mobile`)
    //   emits `Event::BIRTH(product, None)` after `exit_produced_object` already placed
    //   the unit on the map (`producer.is_none()`, excluding mod-created units via
    //   `is_free_unit` or `BIRTH_DONE` set on in-place replacements),
    // - `PerFactoryQueues=yes` / AI building factories emit `producer == Some(factory)`
    //   (`is_production_factory_for`, excluding `Cloning=yes` and dead/selling buildings),
    // - or limbo-to-map transitions (`from_limbo == true`).
    // This cleanly excludes mod-spawned free units, Cloning Vat clones, paradrops,
    // building/vehicle crew survivors, MCV/Slave Miner deploys, harvesters, and heroes.
    if !is_paid_factory_birth(producer, cat, from_limbo)
        || !matches!(cat, Category::Infantry | Category::Vehicle | Category::Aircraft)
        || is_free_unit(obj)
        || is_free_slave_unit(obj)
        || has_deploys_into(obj)
        || (cat == Category::Vehicle && is_non_combat_utility_vehicle(obj))
        || has_build_limit(obj)
    {
        return;
    }

    let Ok(ty) = obj.type_ref() else {
        return;
    };
    let cost = get(ty, Prop::Cost).unwrap_or(0).max(0) as u32;
    if cost == 0 {
        return;
    }

    // S16: Bulk Order — every 6 paid combat units refunds 20% of that batch's total cost.
    if has(mask, id::S16_BULK_ORDER) {
        let next_count = slot.s16_count.load(Relaxed) + 1;
        let next_sum = slot.s16_cost_sum.load(Relaxed).saturating_add(cost);
        if next_count >= 6 {
            let refund = ((next_sum * 20) / 100).max(20) as i32;
            slot.s16_count.store(0, Relaxed);
            slot.s16_cost_sum.store(0, Relaxed);
            let _ = Action::add_money(house, refund);
        } else {
            slot.s16_count.store(next_count, Relaxed);
            slot.s16_cost_sum.store(next_sum, Relaxed);
        }
    }

    // P16: Quantum Clone — 33% chance to spawn a free clone inheriting starting rank.
    // Excludes pad-bound fixed-wing aircraft (`ORCA`/`BEAG`) that would strand without free pads.
    if has(mask, id::P16_QUANTUM_CLONE)
        && !matches_any_type(obj, &["ORCA", "BEAG"])
        && random(0, 99) < 33
    {
        let spawned = if cat == Category::Vehicle && is_naval_vehicle(obj) {
            spawn_naval_for_house(house, ty).map(|(u, _)| u)
        } else {
            let anchor = get(obj, Prop::Cell).ok().map(Cell).filter(|c| c.x() > 0 && c.y() > 0);
            anchor
                .and_then(|c| spawn_near_compact(c, ty, house, 6))
                .or_else(|| spawn_unit_for_house(house, ty, false).map(|(u, _)| u))
        };
        if let Some(clone) = spawned {
            mark_free_unit(clone);
            let rank = get(obj, Prop::Rank).unwrap_or(0);
            if rank > 0 {
                let _ = set(clone, Prop::Rank, rank);
            }
            apply_passive_modifiers(clone, cat, mask);
        }
    }
}

// ------------------------------------------------------------ Event hooks

/// S14 War Insurance — synchronous `FatalDamageDecision` on buildings (never fires on
/// player Sell!). Runs BEFORE `uninit` while the building is still alive so `Prop::Cost`,
/// `Wall`, `HexFreeUnit`, and ConYard checks are 100% accurate. Never alters the death plan.
pub fn decide_fatal_building(mut d: FatalDamageDecision) {
    d.set_result(d.previous());
    let victim = d.victim();
    if victim.is_none() {
        return;
    }
    let Ok(victim_house) = victim.owner() else {
        return;
    };
    let Some(slot) = state::slot_of(victim_house) else {
        return;
    };
    let killer = d.killer();
    let cost = victim
        .type_ref()
        .and_then(|ty| get(ty, Prop::Cost))
        .unwrap_or(0)
        .max(0) as i32;

    // Batch 3 building death hooks (`S25 YAREFN`, `G27`, `P28`) run even if victim lacks `S14`.
    effects_b3::on_fatal_building_b3(victim, victim_house, killer, cost);

    if !has(slot.mask(), id::S14_WAR_INSURANCE) {
        return;
    }

    // Ignore self-destruction (force-firing own buildings) and free/wall structures.
    if !killer.is_none() && killer.owner() == Ok(victim_house) {
        return;
    }
    if is_free_unit(victim) || is_wall_building(victim) {
        return;
    }
    let refund = if cost > 150 {
        ((cost * 30) / 100).clamp(50, 1500)
    } else {
        0
    };

    let mut conyard_cell = Cell(NO_HANDLE);
    if slot.s14_mcv_used.load(Relaxed) == 0 && matches_any_type(victim, CONYARDS) {
        let pos = d.position();
        conyard_cell = Cell::at(
            (pos[0] / 256).clamp(2, 509) as u16,
            (pos[1] / 256).clamp(2, 509) as u16,
        );
        slot.s14_pending_mcv_cell.store(conyard_cell.0, Relaxed);
    }

    if refund > 0 || !conyard_cell.is_none() {
        state::queue_s14_bldg_loss(victim, victim_house, refund, conyard_cell);
    }
}

/// S14 fallback for non-damage ConYard erases (e.g. Chrono Legionnaire), which bypass
/// `death_plan` and only emit queued `Event::FATAL_DAMAGE`. Bound exclusively to ConYards.
pub fn on_conyard_fatal_fallback(event: FatalDamageEvent) {
    let victim = event.victim();
    if victim.is_none() || state::s14_already_seen(victim) {
        return;
    }
    let victim_house = match victim.owner() {
        Ok(h) => h,
        Err(_) => event.0.house(),
    };
    if victim_house.is_none() {
        return;
    }
    let Some(slot) = state::slot_of(victim_house) else {
        return;
    };
    if !has(slot.mask(), id::S14_WAR_INSURANCE) {
        return;
    }
    let attacker = event.attacker();
    if !attacker.is_none() && attacker.owner() == Ok(victim_house) {
        return;
    }
    // ConYard cost is 3000 -> 30% = 900.
    let _ = Action::add_money(victim_house, 900);
    if slot.s14_mcv_used.load(Relaxed) == 0 {
        let has_other_conyard = has_any_type_excluding(victim_house, CONYARDS, victim);
        let has_mcv = has_any_type_excluding(victim_house, MCVS, Techno(NO_HANDLE));
        if !has_other_conyard && !has_mcv {
            let pos = event.position();
            let cell = Cell::at(
                (pos[0] / 256).clamp(2, 509) as u16,
                (pos[1] / 256).clamp(2, 509) as u16,
            );
            slot.s14_pending_mcv_cell.store(cell.0, Relaxed);
            try_spawn_s14_emergency_mcv(slot, cell);
        }
    }
}

/// Defeat gate decision:
/// - `S14_WAR_INSURANCE`: vetoes defeat for 1 frame ONLY when a Construction Yard fatal loss
///   just queued an emergency MCV spawn for this frame's `flush_same_frame_b2`.
/// - Otherwise (defeat approved): records `defeat_blowup_frame = now` so the immediately
///   following `Blowup_All` destroys all remaining units without being blocked by `P03`,
///   `P18`, `P27`, `G31`, `P32`, `P34`, or `S26`.
pub fn decide_defeat(mut d: DefeatDecision) {
    if d.previous() == 0 {
        return;
    }
    let house = d.house();
    let Some(slot) = state::slot_of(house) else {
        return;
    };
    if has(slot.mask(), id::S14_WAR_INSURANCE)
        && slot.s14_pending_mcv_cell.load(Relaxed) != NO_HANDLE
    {
        d.set_result(0);
        return;
    }
    slot.defeat_blowup_frame.store(frame(), Relaxed);
}

fn try_spawn_s14_emergency_mcv(slot: &HouseSlot, fallback_cell: Cell) {
    slot.s14_pending_mcv_cell.store(NO_HANDLE, Relaxed);
    if slot.s14_mcv_used.load(Relaxed) != 0 {
        return;
    }
    let house = slot.house();
    // Only drop the emergency MCV if the house now truly has 0 ConYards and 0 MCVs.
    if has_any_type_excluding(house, CONYARDS, Techno(NO_HANDLE))
        || has_any_type_excluding(house, MCVS, Techno(NO_HANDLE))
    {
        return;
    }
    if slot.s14_mcv_used.swap(1, Relaxed) != 0 {
        return;
    }
    let mcv_name = match slot.side() {
        Side::Allied => "AMCV",
        Side::Soviet => "SMCV",
        Side::Yuri => "PCV",
    };
    let Ok(mcv_ty) = TypeRef::techno_type(mcv_name) else {
        return;
    };
    // Prefer spawning beside a surviving building; otherwise fall back to the ConYard's last cell.
    let spawned = spawn_unit_for_house(house, mcv_ty, false).or_else(|| {
        if fallback_cell.0 > 1 && !fallback_cell.is_none() {
            spawn_near_compact(fallback_cell, mcv_ty, house, 10).map(|u| (u, fallback_cell))
        } else {
            None
        }
    });
    if let Some((mcv, cell)) = spawned {
        mark_free_unit(mcv);
        apply_passive_modifiers(mcv, Category::Vehicle, slot.mask());
        if let Some(anim) = first_anim(&["CHRONOTG", "WARPAWAY", "TWLT070"]) {
            let _ = Action::spawn_anim(mcv, anim);
        }
        notify_spawn(slot, id::S14_WAR_INSURANCE, 1, cell);
    }
}

/// S15 Fortify Position — combat unit deploy / undeploy handler.
pub fn on_deployed(event: DeployedEvent) {
    let obj = event.object();
    if obj.is_none() {
        return;
    }
    let Ok(house) = obj.owner() else {
        return;
    };
    if !has(state::house_mask(house), id::S15_FORTIFY_POSITION) {
        return;
    }
    if !event.became().is_none() || has_deploys_into(obj) {
        return;
    }
    if event.deployed() != 0 {
        apply_s15_deployed_buff(obj);
    } else {
        let _ = Action::remove_modifiers(obj, GRP_S15_DEP_FIRE, None);
        let _ = Action::remove_modifiers(obj, GRP_S15_DEP_ARMOR, None);
    }
}

fn apply_s15_deployed_buff(obj: Techno) {
    let _ = Modifier::new(
        obj,
        Prop::FirepowerMultiplier,
        ModifierOp::Multiply,
        fixed(1.30),
        -1,
        0,
        GRP_S15_DEP_FIRE,
    );
    let _ = Modifier::new(
        obj,
        Prop::ArmorMultiplier,
        ModifierOp::Multiply,
        fixed(1.30),
        -1,
        0,
        GRP_S15_DEP_ARMOR,
    );
}

/// S15 Fortify Position — civilian building garrison added (`garrison == 1`).
pub fn on_garrison_added(event: PassengerAddedEvent) {
    if event.garrison() == 0 {
        return;
    }
    let bldg = event.transport();
    let occ = event.passenger();
    let owner = occ.owner().or_else(|_| bldg.owner());
    let Ok(house) = owner else {
        return;
    };
    if has(state::house_mask(house), id::S15_FORTIFY_POSITION) {
        let _ = Modifier::new(
            bldg,
            Prop::ArmorMultiplier,
            ModifierOp::Multiply,
            fixed(1.50),
            -1,
            0,
            GRP_S15_GARR_ARMOR,
        );
    } else {
        let _ = Action::remove_modifiers(bldg, GRP_S15_GARR_ARMOR, None);
    }
}

/// S15 Fortify Position — civilian building garrison removed (`garrison == 1`).
pub fn on_garrison_removed(event: PassengerRemovedEvent) {
    if event.garrison() == 0 {
        return;
    }
    let bldg = event.transport();
    let remaining = get(bldg, Prop::PassengerCount).unwrap_or(0);
    let still_buffed = remaining > 0
        && bldg
            .owner()
            .ok()
            .is_some_and(|h| has(state::house_mask(h), id::S15_FORTIFY_POSITION));
    if !still_buffed {
        let _ = Action::remove_modifiers(bldg, GRP_S15_GARR_ARMOR, None);
    }
}

fn retro_apply_s15_deployed_and_garrison(house: House) {
    let mut buf = [0i64; 64];
    let mut after = 0;
    for _ in 0..8 {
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
            let obj = Techno(raw);
            let Some(cat) = object_category(obj) else {
                continue;
            };
            if cat == Category::Building {
                if get(obj, Prop::PassengerCount).unwrap_or(0) > 0 && is_garrisonable_building(obj) {
                    let _ = Modifier::new(
                        obj,
                        Prop::ArmorMultiplier,
                        ModifierOp::Multiply,
                        fixed(1.50),
                        -1,
                        0,
                        GRP_S15_GARR_ARMOR,
                    );
                }
            } else if matches!(cat, Category::Infantry | Category::Vehicle)
                && !has_deploys_into(obj)
                && get(obj, Prop::Deployed) == Ok(1)
            {
                apply_s15_deployed_buff(obj);
            }
        }
        if next == 0 {
            break;
        }
        after = next;
    }
}

/// G21 IFV Armor — passenger boarded `FV`.
pub fn on_ifv_passenger_changed(event: PassengerAddedEvent) {
    sync_ifv_armor(event.transport());
}

/// G21 IFV Armor — passenger exited `FV`.
pub fn on_ifv_passenger_removed(event: PassengerRemovedEvent) {
    sync_ifv_armor(event.transport());
}

fn sync_ifv_armor(ifv: Techno) {
    if ifv.is_none() {
        return;
    }
    let Ok(house) = ifv.owner() else {
        return;
    };
    let active = has(state::house_mask(house), id::G21_IFV_ARMOR)
        && get(ifv, Prop::PassengerCount).unwrap_or(0) > 0;
    if active {
        let _ = Modifier::new(
            ifv,
            Prop::FirepowerMultiplier,
            ModifierOp::Multiply,
            fixed(1.40),
            -1,
            0,
            GRP_G21_FIRE,
        );
        let _ = Modifier::new(
            ifv,
            Prop::ArmorMultiplier,
            ModifierOp::Multiply,
            fixed(1.30),
            -1,
            0,
            GRP_G21_ARMOR,
        );
    } else {
        let _ = Action::remove_modifiers(ifv, GRP_G21_FIRE, None);
        let _ = Action::remove_modifiers(ifv, GRP_G21_ARMOR, None);
    }
}

fn retro_sync_ifvs(house: House) {
    let Ok(fv_ty) = TypeRef::techno_type("FV") else {
        return;
    };
    let mut buf = [NO_HANDLE; 32];
    let n = collect_owned_of_type(house, fv_ty, &mut buf);
    for &raw in &buf[..n] {
        sync_ifv_armor(Techno(raw));
    }
}

fn spawn_ifv_reinforcements(slot: &HouseSlot) {
    let house = slot.house();
    let mask = slot.mask();
    let Ok(fv_ty) = TypeRef::techno_type("FV") else {
        return;
    };
    let mut spawned = 0u8;
    let mut last_cell = Cell(NO_HANDLE);
    for _ in 0..2 {
        if let Some((unit, cell)) = spawn_unit_for_house(house, fv_ty, false) {
            mark_free_unit(unit);
            let _ = set(unit, Prop::Rank, 1);
            apply_passive_modifiers(unit, Category::Vehicle, mask);
            spawned += 1;
            last_cell = cell;
        }
    }
    if spawned > 0 {
        notify_spawn(slot, id::G21_IFV_ARMOR, spawned, last_cell);
    }
}

fn spawn_gattling_reinforcements(slot: &HouseSlot) {
    let house = slot.house();
    let mask = slot.mask();
    let Ok(ytnk_ty) = TypeRef::techno_type("YTNK") else {
        return;
    };
    let mut spawned = 0u8;
    let mut last_cell = Cell(NO_HANDLE);
    for _ in 0..2 {
        if let Some((unit, cell)) = spawn_unit_for_house(house, ytnk_ty, false) {
            mark_free_unit(unit);
            let _ = set(unit, Prop::Rank, 1);
            apply_passive_modifiers(unit, Category::Vehicle, mask);
            let _ = Modifier::new(
                unit,
                Prop::TintColor,
                ModifierOp::Override,
                0xC850FF,
                60,
                0,
                GRP_PICK_FLASH,
            );
            spawned += 1;
            last_cell = cell;
        }
    }
    if spawned > 0 {
        notify_spawn(slot, id::G36_GATTLING_OVERDRIVE, spawned, last_cell);
    }
}

/// G36 Gattling Overdrive — sustained fire ramps up to +35% fire rate (ROF x0.741)
/// and +30% extra firepower over 6 shots; decays cleanly after 3s without firing.
pub fn on_gattling_fire(event: FireEvent) {
    if budget_left() < 80_000 {
        return;
    }
    let shooter = event.shooter();
    if shooter.is_none() || !matches_any_type(shooter, GATTLING_UNITS) {
        return;
    }
    let Ok(house) = shooter.owner() else {
        return;
    };
    if !has(state::house_mask(house), id::G36_GATTLING_OVERDRIVE) {
        return;
    }
    let now = frame();
    let packed = G36_RAMP.get(shooter).unwrap_or(0);
    let last_frame = (packed >> 8) as i32;
    let prev_stacks = (packed & 0xFF) as i32;
    let stacks = if prev_stacks > 0 && now - last_frame <= G36_DECAY_FRAMES {
        (prev_stacks + 1).min(G36_MAX_STACKS)
    } else {
        1
    };
    let _ = G36_RAMP.set(shooter, (i64::from(now) << 8) | i64::from(stacks));

    // Stacks 1..=6 -> +5%..+30% firepower, +5.8%..+35% fire rate (ROF x0.945..x0.741).
    const RAMP_ROF: [f64; 6] = [0.945, 0.896, 0.851, 0.811, 0.774, 0.741];
    const RAMP_FIRE: [f64; 6] = [1.05, 1.10, 1.15, 1.20, 1.25, 1.30];
    let idx = (stacks - 1) as usize;
    let _ = Modifier::new(
        shooter,
        Prop::ROFMultiplier,
        ModifierOp::Multiply,
        fixed(RAMP_ROF[idx]),
        G36_DECAY_FRAMES,
        0,
        GRP_G36_RAMP_ROF,
    );
    let _ = Modifier::new(
        shooter,
        Prop::FirepowerMultiplier,
        ModifierOp::Multiply,
        fixed(RAMP_FIRE[idx]),
        G36_DECAY_FRAMES,
        0,
        GRP_G36_RAMP_FIRE,
    );
}

/// G15 Iron Charge — crushing an enemy heals 20% max HP and grants 4s surge (+25% speed/armor).
pub fn on_crushed(event: CrushedEvent) {
    let crusher = event.crusher();
    if crusher.is_none() {
        return;
    }
    let Ok(house) = crusher.owner() else {
        return;
    };
    if !has(state::house_mask(house), id::G15_IRON_CHARGE) {
        return;
    }
    if let Ok(strength) = get(crusher, Prop::Strength) {
        let heal_amt = ((strength * 20) / 100).max(20) as i32;
        let _ = Action::heal(crusher, heal_amt);
    }
    let _ = Modifier::new(
        crusher,
        Prop::SpeedMultiplier,
        ModifierOp::Multiply,
        fixed(1.25),
        60,
        0,
        GRP_G15_SURGE_SPD,
    );
    let _ = Modifier::new(
        crusher,
        Prop::ArmorMultiplier,
        ModifierOp::Multiply,
        fixed(1.25),
        60,
        0,
        GRP_G15_SURGE_ARM,
    );
}

/// G14 Counter Protocol — light/medium units mind-controlled from a G14 house break free after 20s (300 frames / 5s @ 60 TPS).
pub fn on_mind_transfer(event: HouseTransferredEvent) {
    crate::effects_b4::on_transfer(event);
    if event.mind_control() == 0 {
        return;
    }
    let unit = event.object();
    let old_house = event.old_house();
    if unit.is_none() || old_house.is_none() {
        return;
    }
    if has(state::house_mask(old_house), id::G14_COUNTER_PROTOCOL) {
        state::schedule_mc_release(unit, frame() + MC_BREAK_FREE_FRAMES);
    }
}

/// Delivered `Event::TAKE_DAMAGE` handler for `G20_TESLA_PARALYSIS` and `P19_CHAIN_LIGHTNING`.
/// Skipped automatically when `P18` dodges (`decide_take_damage` returned 0).
pub fn on_hit_damage(event: TakeDamageEvent) {
    let dmg = event.damage();
    if dmg <= 0 {
        return;
    }
    let attacker = event.attacker();
    let victim = event.victim();
    if attacker.is_none() || victim.is_none() {
        return;
    }
    let Ok(att_house) = attacker.owner() else {
        return;
    };
    let victim_house = match victim.owner() {
        Ok(h) => h,
        Err(_) => event.0.house(),
    };
    if victim_house.is_none() || att_house == victim_house {
        return;
    }
    let att_mask = state::house_mask(att_house);
    if !has(att_mask, id::G20_TESLA_PARALYSIS)
        && !has(att_mask, id::P19_CHAIN_LIGHTNING)
        && !has(att_mask, id::P25_LIFE_LEECH)
    {
        return;
    }

    // Never re-trigger off chain, burst, reflect, orbital, or radiation-martyrdom warheads.
    let wh = event.warhead();
    if crate::effects_b4::is_b4_warhead(wh)
        || crate::effects_b4::consume_secondary(attacker, victim)
        || crate::effects_b4::consume_splash_hit(attacker, victim, 1)
    {
        return;
    }
    let chain_id = lookup(NameKind::Warhead, HEX_CHAIN_WH).unwrap_or(-2);
    let reflect_id = lookup(NameKind::Warhead, HEX_REFLECT_WH).unwrap_or(-3);
    let rad_id = lookup(NameKind::Warhead, HEX_RAD_DEATH_WH).unwrap_or(-4);
    let burst_id = lookup(NameKind::Warhead, HEX_BURST_WH).unwrap_or(-5);
    let orbital_id = lookup(NameKind::Warhead, HEX_ORBITAL_WH).unwrap_or(-6);
    if wh == chain_id || wh == reflect_id || wh == rad_id || wh == burst_id || wh == orbital_id {
        return;
    }

    // Skip friendly/allied fire.
    if !is_enemy_house(att_house, victim_house) {
        return;
    }

    let now = frame();
    effects_b3::on_hit_damage_b3(&event, attacker, att_house, att_mask, victim, dmg, now);

    // G20: Soviet Tesla Coil / Trooper / Tank paralyzes enemy ground vehicles for 3s (12s immunity).
    if has(att_mask, id::G20_TESLA_PARALYSIS)
        && matches_any_type(attacker, TESLA_UNITS)
        && object_category(victim) == Some(Category::Vehicle)
        && !matches!(
            get(victim, Prop::Layer),
            Ok(x) if x == Layer::Air as i64 || x == Layer::Top as i64
        )
    {
        let immune_until = EMP_CD.get(victim).unwrap_or(0) as i32;
        if now >= immune_until {
            let _ = EMP_CD.set(victim, i64::from(now + TESLA_IMMUNE_FRAMES));
            let _ = Modifier::new(
                victim,
                Prop::DisableWeapons,
                ModifierOp::Override,
                1,
                TESLA_STUN_FRAMES,
                0,
                GRP_G20_DISABLE,
            );
            let _ = Modifier::new(
                victim,
                Prop::SpeedMultiplier,
                ModifierOp::Multiply,
                fixed(0.0),
                TESLA_STUN_FRAMES,
                0,
                GRP_G20_STUN,
            );
            let _ = Modifier::new(
                victim,
                Prop::TintColor,
                ModifierOp::Override,
                0x60D8FF,
                TESLA_STUN_FRAMES,
                0,
                GRP_G20_TINT,
            );
            if let Some(anim) = first_anim(&["IRONFX", "TWLT036", "S_BANG16"]) {
                let _ = Action::spawn_anim(victim, anim);
            }
        }
    }

    // P19: Chain Lightning — 35% chance (5-frame per-attacker CD) to arc to up to 3 enemies
    // within 4 cells (1024 leptons) for 60% / 40% / 25% damage.
    // Scans victim's house first via indexed `owned_by` to avoid full-map scans on 32p maps.
    if has(att_mask, id::P19_CHAIN_LIGHTNING)
        && budget_left() >= 120_000
        && state::allow_chain_lightning(attacker, now, CHAIN_CD_FRAMES)
        && random(0, 99) < 35
    {
        let pos = event.position();
        let vcell = Cell::at(
            (pos[0] / 256).clamp(1, 511) as u16,
            (pos[1] / 256).clamp(1, 511) as u16,
        );
        if let Some(chain_wh) = first_warhead(&[HEX_CHAIN_WH, "AP"]) {
            let mut enemies = [House(NO_HANDLE); hextech_data::MAX_HOUSES];
            let ecount = collect_living_related_houses(att_house, Relation::Enemy, &mut enemies);
            if let Ok(vh) = victim.owner() {
                if let Some(p) = enemies[..ecount].iter().position(|&h| h == vh) {
                    enemies.swap(0, p);
                }
            }
            let mut best1 = (Techno(NO_HANDLE), i64::MAX);
            let mut best2 = (Techno(NO_HANDLE), i64::MAX);
            let mut best3 = (Techno(NO_HANDLE), i64::MAX);
            let mut near_buf = [0i64; 24];
            let mut xy_buf = [0i64; 48];
            let xy_props = [Prop::X.0, Prop::Y.0];

            for (idx, &eh) in enemies[..ecount].iter().enumerate() {
                if idx > 0 && (!best3.0.is_none() || budget_left() < 130_000) {
                    break;
                }
                if budget_left() < 100_000 {
                    break;
                }
                let Ok((n, _)) = Find::objects()
                    .owned_by(eh)
                    .near(vcell, 1024)
                    .where_prop(Prop::OnMap, Op::Eq, 1)
                    .page(&mut near_buf, 0)
                else {
                    continue;
                };
                if n == 0 {
                    continue;
                }
                let batch_ok = vera20k_sdk::get_many(&near_buf[..n], &xy_props, &mut xy_buf).is_ok();
                for i in 0..n {
                    let cand = Techno(near_buf[i]);
                    if cand == victim {
                        continue;
                    }
                    let (cx, cy) = if batch_ok {
                        (xy_buf[i * 2], xy_buf[i * 2 + 1])
                    } else {
                        let (Ok(x), Ok(y)) = (get(cand, Prop::X), get(cand, Prop::Y)) else {
                            continue;
                        };
                        (x, y)
                    };
                    let dx = cx - i64::from(pos[0]);
                    let dy = cy - i64::from(pos[1]);
                    let d2 = dx * dx + dy * dy;
                    if d2 < best1.1 {
                        best3 = best2;
                        best2 = best1;
                        best1 = (cand, d2);
                    } else if d2 < best2.1 {
                        best3 = best2;
                        best2 = (cand, d2);
                    } else if d2 < best3.1 {
                        best3 = (cand, d2);
                    }
                }
            }
            let spark = first_anim(&["TWLT036", "IRONFX", "S_BANG16"]);
            for (target, pct) in [(best1.0, 60i64), (best2.0, 40), (best3.0, 25)] {
                if !target.is_none() {
                    let cd = ((dmg * pct + 50) / 100).max(1) as i32;
                    deal_mod_damage(target, cd, chain_wh, attacker, att_house, ModDmgKind::Normal);
                    if let Some(a) = spark {
                        let _ = Action::spawn_anim(target, a);
                    }
                }
            }
        }
    }
}

/// Called from `handle_killed` for `G22_BONE_FORGE` (victim side) and `G18_QUEST_SLAYER` (killer side).
pub fn on_killed_b2(
    victim_is_paid_infantry: bool,
    victim_is_brute: bool,
    victim_house: House,
    victim_mask: AugmentMask,
    _victim_is_free: bool,
    victim_is_slave: bool,
    victim_cost: i32,
    cell: Cell,
    killer_house: Option<House>,
) {
    // G22: Bone Forge — 25% chance for slain non-slave, non-Brute combat infantry (including
    // free bonus/summoned infantry such as G05/G08/P16) to rise as a free Brute.
    // Classification comes from the bound `EV_KILL_INF_PAID` / `EV_KILL_INF_BRUTE` triggers so
    // dead `Status::Gone` handles never fail `victim.type_ref()`. `Event::KILLED` already covers
    // crushed infantry too. Spawning is deferred to `on_frame` (`flush_same_frame_b2`) with a
    // fresh 500k budget so heavy `on_events` batches never silently drop procs.
    if victim_is_paid_infantry
        && !victim_is_brute
        && has(victim_mask, id::G22_BONE_FORGE)
        && !victim_is_slave
        && victim_cost > 0
        && random(0, 99) < 25
    {
        let _ = state::queue_g22_spawn(victim_house, cell);
    }

    // G18: Quest: Slayer — count enemy combat kills (exclude civilians, walls, free slaves).
    if let Some(kh) = killer_house {
        if let Some(kslot) = state::slot_of(kh) {
            if has(kslot.mask(), id::G18_QUEST_SLAYER)
                && kslot.g18_done.load(Relaxed) == 0
                && !victim_is_slave
                && victim_cost > 0
                && is_enemy_house(kh, victim_house)
            {
                let next = (kslot.g18_kills.load(Relaxed) + 1).min(u32::from(G18_QUEST_TARGET));
                kslot.g18_kills.store(next, Relaxed);
                if next >= u32::from(G18_QUEST_TARGET) {
                    complete_g18_slayer(kslot);
                } else {
                    sync_quest_var(kslot);
                }
            }
        }
    }
}

// ------------------------------------------------------------ Same-frame flush

pub fn flush_same_frame_b2(now: i32) {
    // 0. G22: Drain deferred Bone Forge spawns on a fresh on_frame budget.
    state::drain_g22_spawns(|victim_house, cell, retries| {
        if get(victim_house, Prop::IsDefeated) == Ok(1) {
            return false;
        }
        let victim_mask = state::house_mask(victim_house);
        if !has(victim_mask, id::G22_BONE_FORGE) {
            return false;
        }
        if budget_left() < 140_000 {
            return retries < 4;
        }
        let Ok(brute_ty) = TypeRef::techno_type("BRUTE") else {
            return false;
        };
        match spawn_near_compact_try(cell, brute_ty, victim_house, 6) {
            Ok(brute) => {
                mark_free_unit(brute);
                apply_passive_modifiers(brute, Category::Infantry, victim_mask);
                let _ = Modifier::new(
                    brute,
                    Prop::TintColor,
                    ModifierOp::Override,
                    0xC850FF,
                    30,
                    0,
                    GRP_PICK_FLASH,
                );
                false
            }
            Err(SpawnErr::BudgetStop) => retries < 4,
            Err(SpawnErr::NoCell) => false,
        }
    });

    // 0b. G18: Progress paginated Quest Slayer buffs on on_frame so completion never traps on_events.
    for slot in state::active_slots() {
        if slot.g18_buff_pending.load(Relaxed) != 0 {
            if !pump_g18_slayer_buffs(slot) {
                break;
            }
        }
    }

    // 1. G14: Release any mind-controlled light/medium units whose 4s timer expired.
    state::drain_due_mc_releases(now, |unit| {
        let _ = Action::clear_mind_control(unit);
    });

    // 2. S14: Execute queued building-loss refunds & emergency MCV spawns (incl. defeat veto).
    state::drain_s14_bldg_losses(|house, refund, conyard_cell| {
        if refund > 0 {
            let _ = Action::add_money(house, refund);
        }
        if !conyard_cell.is_none() {
            if let Some(slot) = state::slot_of(house) {
                try_spawn_s14_emergency_mcv(slot, conyard_cell);
            }
        }
    });
    for slot in state::active_slots() {
        let pending = slot.s14_pending_mcv_cell.load(Relaxed);
        if pending != NO_HANDLE {
            let cell = if pending > 1 {
                Cell(pending)
            } else {
                Cell(NO_HANDLE)
            };
            try_spawn_s14_emergency_mcv(slot, cell);
        }
    }

    // 3. P18: Batch dodged unit handles into at most 1 `HEX_MISS` notify per human viewer.
    let mut batches: [(House, [u8; 1 + 16 * 8], usize); 8] =
        [(House(NO_HANDLE), [0u8; 1 + 16 * 8], 0); 8];
    let mut bcount = 0usize;
    let push_to = |target: House,
                   unit: Techno,
                   batches: &mut [(House, [u8; 1 + 16 * 8], usize); 8],
                   bcount: &mut usize| {
        if target.is_none() {
            return;
        }
        if !state::slot_of(target).is_some_and(|s| s.is_human()) {
            return;
        }
        let pos = match batches[..*bcount].iter().position(|(h, _, _)| *h == target) {
            Some(i) => i,
            None => {
                if *bcount >= batches.len() {
                    return;
                }
                let i = *bcount;
                batches[i].0 = target;
                batches[i].2 = 0;
                *bcount += 1;
                i
            }
        };
        let n = batches[pos].2;
        if n < 16 {
            let off = 1 + n * 8;
            batches[pos].1[off..off + 8].copy_from_slice(&unit.0.to_le_bytes());
            batches[pos].2 = n + 1;
        }
    };

    state::drain_miss_dodges(|victim, vhouse, ahouse| {
        if !state::allow_miss_popup(victim, now, MISS_POPUP_CD_FRAMES) {
            return;
        }
        push_to(vhouse, victim, &mut batches, &mut bcount);
        if ahouse != vhouse {
            push_to(ahouse, victim, &mut batches, &mut bcount);
        }
    });
    for i in 0..bcount {
        let count = batches[i].2;
        if count > 0 {
            batches[i].1[0] = count as u8;
            let _ = HEX_MISS.send(batches[i].0, &batches[i].1[..1 + count * 8]);
        }
    }
}

// ------------------------------------------------------------ Periodic ticks

/// Runs once per second (`frame % 15 == 0`) from `effects::tick_periodic`.
pub fn tick_periodic_b2(now: i32) {
    for slot in state::periodic_slots(now, 4) {
        if budget_left() < 120_000 {
            break;
        }
        let house = slot.house();
        let mask = slot.mask();
        if mask.is_empty() || get(house, Prop::IsDefeated) == Ok(1) {
            continue;
        }

        // S12 / S17 / S25: Live harvester & slave storage unload tracking (15-frame cadence).
        if has(mask, id::S12_VEIN_RESONANCE)
            || has(mask, id::S25_SLAVE_CONTRACT)
            || (has(mask, id::S17_QUEST_TYCOON) && slot.s17_done.load(Relaxed) == 0)
        {
            tick_miner_unloads(slot, now);
        }

        // S17: Completed Tycoon quest grants scaled subsidy every 60 game sec (900 frames).
        if has(mask, id::S17_QUEST_TYCOON)
            && slot.s17_done.load(Relaxed) != 0
            && now - slot.last_tycoon_subsidy.load(Relaxed) >= TYCOON_SUBSIDY_FRAMES
        {
            slot.last_tycoon_subsidy.store(now, Relaxed);
            let _ = Action::add_money(house, state::scale_cash(450));
        }

        // S13: Catch up newly finished power plants + poll surplus ROF every 60 frames
        // (newly built plants are already upgraded immediately on Event::BIRTH).
        if has(mask, id::S13_OVERLOAD_GRID)
            && now - slot.last_power_poll.load(Relaxed) >= POWER_POLL_INTERVAL_FRAMES
        {
            slot.last_power_poll.store(now, Relaxed);
            upgrade_existing_power_plants(house, mask);
            refresh_s13_power_bonus(slot, false);
        }

        // G16: 30s scaled subsidy while Last Stand is active.
        if has(mask, id::G16_LAST_STAND)
            && slot.g16_active.load(Relaxed) != 0
            && now - slot.g16_last_subsidy.load(Relaxed) >= LAST_STAND_SUBSIDY_FRAMES
        {
            slot.g16_last_subsidy.store(now, Relaxed);
            let _ = Action::add_money(house, state::scale_cash(400));
        }

        // P20: Iron Hive — spawn up to 2 war factories' free MBTs every 90 game sec (cap 8).
        if has(mask, id::P20_IRON_HIVE)
            && now - slot.p20_last_spawn.load(Relaxed) >= IRON_HIVE_INTERVAL_FRAMES
        {
            slot.p20_last_spawn.store(now, Relaxed);
            spawn_iron_hive_wave(slot);
        }

        // P22: Keep all 6 ultimate superweapons permanently uncharged (poll every 60 frames).
        if has(mask, id::P22_BACK_TO_BASICS)
            && now - slot.last_p22_reset.load(Relaxed) >= 60
        {
            slot.last_p22_reset.store(now, Relaxed);
            reset_all_superweapons(house);
        }
    }

    if state::periodic_phase(now, 3) && budget_left() >= 100_000 {
        state::prune_stale_miners(now);
    }

    // G16: Evaluate assets if anyone holds G16 (incremental on >6 house maps so 32-player
    // games never spike budget; full immediate refresh on <=6 house matches every 150 frames).
    let slots = state::active_slots();
    if state::periodic_phase(now, 4) && budget_left() >= 160_000
        && slots.iter().any(|s| has(s.mask(), id::G16_LAST_STAND))
    {
        let interval = if slots.len() > 6 {
            15
        } else {
            LAST_STAND_EVAL_FRAMES
        };
        if now - state::G16_LAST_EVAL.load(Relaxed) >= interval {
            state::G16_LAST_EVAL.store(now, Relaxed);
            evaluate_all_last_stand(now);
        }
    }

    // G13: Staggered Wolf Pack scan (1 holding house per 15-frame tick, max 64 units/tick).
    if state::periodic_phase(now, 8) && budget_left() >= 150_000 {
        tick_wolf_pack_staggered();
    }

    // P21: Staggered Stasis Field scan (1 holding house per 15-frame tick, inverted building-cache check).
    if state::periodic_phase(now, 11) && budget_left() >= 150_000 {
        tick_stasis_field_staggered();
    }
}

// ------------------------------------------------------------ S12 & S17

fn tick_miner_unloads(slot: &HouseSlot, now: i32) {
    let house = slot.house();
    let mask = slot.mask();
    let has_s12 = has(mask, id::S12_VEIN_RESONANCE);
    let track_s17 = has(mask, id::S17_QUEST_TYCOON) && slot.s17_done.load(Relaxed) == 0;
    let mut total_unloaded = 0i32;
    let mut slave_unloaded = 0i32;

    for type_name in ["CMIN", "HARV", "SLAV"] {
        if budget_left() < 100_000 {
            break;
        }
        let Ok(ty) = TypeRef::techno_type(type_name) else {
            continue;
        };
        let mut buf = [NO_HANDLE; 32];
        let n = collect_owned_of_type(house, ty, &mut buf);
        let is_slav = type_name == "SLAV";
        for &raw in &buf[..n] {
            if budget_left() < 85_000 {
                break;
            }
            let unit = Techno(raw);
            if let Ok(cur) = get(unit, Prop::Storage) {
                let delta = state::update_miner_storage(unit, cur as i32, now);
                if delta > 0 {
                    total_unloaded += delta;
                    if is_slav {
                        slave_unloaded += delta;
                    }
                }
            }
        }
    }

    if slave_unloaded > 0 {
        effects_b3::on_slave_unloaded(slot, slave_unloaded);
    }
    if total_unloaded <= 0 {
        return;
    }

    if has_s12 {
        let _ = Action::add_money(house, total_unloaded * 7);
    }
    if track_s17 {
        let next = (slot.s17_bales.load(Relaxed) + total_unloaded as u32)
            .min(u32::from(S17_QUEST_TARGET));
        slot.s17_bales.store(next, Relaxed);
        if next >= u32::from(S17_QUEST_TARGET) {
            complete_s17_tycoon(slot, now);
        } else {
            sync_quest_var(slot);
        }
    }
}

fn complete_s17_tycoon(slot: &HouseSlot, now: i32) {
    slot.s17_done.store(1, Relaxed);
    slot.last_tycoon_subsidy.store(now, Relaxed);
    let house = slot.house();
    let _ = Modifier::new(
        house,
        Prop::BuildTimeMultiplier,
        ModifierOp::Multiply,
        fixed(0.80),
        -1,
        0,
        GRP_S17_BUILD,
    );
    sync_quest_var(slot);
    broadcast_quest_done(slot, id::S17_QUEST_TYCOON);
}

fn complete_g18_slayer(slot: &HouseSlot) {
    slot.g18_done.store(1, Relaxed);
    slot.g18_buff_cursor.store(0, Relaxed);
    slot.g18_buff_pages.store(0, Relaxed);
    slot.g18_buff_pending.store(1, Relaxed);
    sync_quest_var(slot);
    broadcast_quest_done(slot, id::G18_QUEST_SLAYER);
}

/// Applies G18 permanent buffs & +1 rank on `on_frame` with per-page and per-unit budget guards.
/// Returns `true` if remaining budget allows processing another house this frame.
fn pump_g18_slayer_buffs(slot: &HouseSlot) -> bool {
    let house = slot.house();
    if get(house, Prop::IsDefeated) == Ok(1) {
        slot.g18_buff_pending.store(0, Relaxed);
        return true;
    }
    let mut buf = [0i64; 64];
    let mut after = slot.g18_buff_cursor.load(Relaxed);
    let mut pages = slot.g18_buff_pages.load(Relaxed);
    while pages < 10 {
        if budget_left() < 250_000 {
            slot.g18_buff_cursor.store(after, Relaxed);
            slot.g18_buff_pages.store(pages, Relaxed);
            return false;
        }
        let Ok((n, next)) = Find::objects()
            .owned_by(house)
            .where_prop(Prop::OnMap, Op::Eq, 1)
            .page(&mut buf, after)
        else {
            slot.g18_buff_pending.store(0, Relaxed);
            return true;
        };
        for &raw in &buf[..n] {
            if budget_left() < 80_000 {
                break;
            }
            let obj = Techno(raw);
            let Some(cat) = object_category(obj) else {
                continue;
            };
            let is_combat_bldg = cat == Category::Building && is_defense_building(obj);
            if cat != Category::Building || is_combat_bldg {
                let _ = Modifier::new(
                    obj,
                    Prop::FirepowerMultiplier,
                    ModifierOp::Multiply,
                    fixed(1.25),
                    -1,
                    0,
                    GRP_G18_FIRE,
                );
                let _ = Modifier::new(
                    obj,
                    Prop::ROFMultiplier,
                    ModifierOp::Multiply,
                    fixed(0.87),
                    -1,
                    0,
                    GRP_G18_ROF,
                );
            }
            if cat != Category::Building
                && is_trainable(obj)
                && !is_free_slave_unit(obj)
                && !(cat == Category::Vehicle && is_non_combat_utility_vehicle(obj))
            {
                let rank = get(obj, Prop::Rank).unwrap_or(0);
                if rank < 2 {
                    let _ = set(obj, Prop::Rank, rank + 1);
                }
            }
        }
        pages += 1;
        if next == 0 {
            slot.g18_buff_pending.store(0, Relaxed);
            return true;
        }
        after = next;
    }
    slot.g18_buff_pending.store(0, Relaxed);
    true
}

pub(crate) fn sync_quest_var(slot: &HouseSlot) {
    let packed = pack_quest_prog_full(
        slot.s17_bales.load(Relaxed) as u16,
        slot.s17_done.load(Relaxed) != 0,
        slot.g18_kills.load(Relaxed) as u16,
        slot.g18_done.load(Relaxed) != 0,
        slot.s22_paid_count.load(Relaxed) as u8,
        slot.g27_bldg_kills.load(Relaxed) as u8,
        slot.g27_done.load(Relaxed) != 0,
        slot.p26_peak.load(Relaxed) as u8,
        slot.p26_done.load(Relaxed) != 0,
    );
    let _ = QUEST_PROG.set(slot.house(), packed);
}

pub(crate) fn broadcast_quest_done(slot: &HouseSlot, aug_id: u8) {
    let hidx = slot.house_index.load(Relaxed) as u8;
    let payload = [hidx, aug_id];
    for viewer in state::active_slots() {
        if viewer.is_human() {
            let _ = HEX_QUEST_DONE.send(viewer.house(), &payload);
        }
    }
    let mut line = Line::<160>::new();
    line.text("【海克斯任务完成】");
    if slot.is_human() {
        line.text("玩家#");
    } else {
        line.text("电脑#");
    }
    line.num(i64::from(hidx + 1));
    if aug_id == id::S17_QUEST_TYCOON {
        line.text(" 完成了【任务：资本家】！解锁建造速度 +25%、每 60 秒 +$")
            .num(i64::from(state::scale_cash(450)))
            .text("！");
    } else if aug_id == id::G27_QUEST_DEMOLITION {
        line.text(" 完成了【任务：拆迁大队】！对建筑伤害 +35%、拆建筑赏金 25%！");
    } else if aug_id == id::P26_QUEST_LEGEND_LEGION {
        line.text(" 完成了【任务：传奇军团】！新造单位老兵(35%三星)，三星攻防 +20%！");
    } else {
        line.text(" 完成了【任务：百人斩】！全军火力 +25%、射速 +15% 并晋升 1 级！");
    }
    log(line.as_str());
}

// ------------------------------------------------------------ S13 Power Plants

fn s13_rof_for_tier(tier: u32) -> f64 {
    match tier {
        1 => 0.97,
        2 => 0.94,
        3 => 0.91,
        4 => 0.88,
        5.. => 0.85,
        _ => 1.0,
    }
}

fn refresh_s13_power_bonus(slot: &HouseSlot, force: bool) {
    let house = slot.house();
    let out = get(house, Prop::PowerOutput).unwrap_or(0);
    let drain = get(house, Prop::PowerDrain).unwrap_or(0);
    let surplus = (out - drain).max(0);
    let tier = (surplus / 100).clamp(0, 5) as u32;
    let prev = slot.s13_power_tier.swap(tier, Relaxed);
    if !force && prev == tier {
        return;
    }

    let mut buf = [0i64; 64];
    let mut after = 0;
    for _ in 0..10 {
        if budget_left() < 90_000 {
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
            let obj = Techno(raw);
            let Some(cat) = object_category(obj) else {
                continue;
            };
            if cat == Category::Building && !is_defense_building(obj) {
                continue;
            }
            if tier == 0 {
                let _ = Action::remove_modifiers(obj, GRP_S13_ROF, None);
            } else {
                let _ = Modifier::new(
                    obj,
                    Prop::ROFMultiplier,
                    ModifierOp::Multiply,
                    fixed(s13_rof_for_tier(tier)),
                    -1,
                    0,
                    GRP_S13_ROF,
                );
            }
        }
        if next == 0 {
            break;
        }
        after = next;
    }
}

fn upgrade_existing_power_plants(house: House, mask: AugmentMask) {
    let mut buf = [NO_HANDLE; 32];
    for &(src, _) in &POWER_CLONE_PAIRS {
        if budget_left() < 100_000 {
            break;
        }
        if let Ok(ty) = TypeRef::techno_type(src) {
            let n = collect_owned_of_type(house, ty, &mut buf);
            for &raw in &buf[..n] {
                if budget_left() < 100_000 { return; }
                let _ = try_upgrade_power_plant(Techno(raw), house, mask);
            }
        }
    }
}

/// Replaces `GAPOWR/NAPOWR/NANRCT/YAPOWR` in-place with their 1.5x power clones.
/// Preserves HP, online status, and (for Yuri Bio-Reactors) re-boards absorbed infantry!
fn try_upgrade_power_plant(obj: Techno, house: House, mask: AugmentMask) -> bool {
    if get(obj, Prop::OnMap) != Ok(1) || get(obj, Prop::UnderConstruction).unwrap_or(0) != 0 {
        return false;
    }
    let Ok(ty) = obj.type_ref() else {
        return false;
    };
    let mut dst_name: Option<&str> = None;
    for &(src, dst) in &POWER_CLONE_PAIRS {
        if TypeRef::techno_type(src) == Ok(ty) {
            dst_name = Some(dst);
            break;
        }
    }
    let Some(dst_name) = dst_name else {
        return false;
    };
    let Ok(dst_ty) = TypeRef::techno_type(dst_name) else {
        return false;
    };
    let Ok(cell_raw) = get(obj, Prop::Cell) else {
        return false;
    };
    let cell = Cell(cell_raw);
    if cell.x() == 0 && cell.y() == 0 {
        return false;
    }

    // Save any infantry currently absorbed inside a Yuri Bio-Reactor (`YAPOWR`).
    let mut saved_inf: [(TypeRef, i64, Option<i64>, bool); 5] =
        [(TypeRef(NO_HANDLE), 0, None, false); 5];
    let mut saved_count = 0usize;
    if get(obj, Prop::PassengerCount).unwrap_or(0) > 0 {
        let mut pbuf = [NO_HANDLE; 8];
        if let Ok((pn, _)) = Find::objects()
            .owned_by(house)
            .where_prop(Prop::Transport, Op::Eq, obj.0)
            .page(&mut pbuf, 0)
        {
            for &praw in &pbuf[..pn.min(5)] {
                let inf = Techno(praw);
                if let Ok(ity) = inf.type_ref() {
                    let irank = get(inf, Prop::Rank).unwrap_or(0);
                    let ihp = get(inf, Prop::Health).ok();
                    let was_free = is_free_unit(inf);
                    saved_inf[saved_count] = (ity, irank, ihp, was_free);
                    saved_count += 1;
                }
            }
        }
    }

    let rank = get(obj, Prop::Rank).unwrap_or(0);
    let hp = get(obj, Prop::Health).ok();
    let online = get(obj, Prop::Online).unwrap_or(1) != 0;

    let _ = Action::remove(obj);
    if let Ok(new_bldg) = Action::create_object(cell, dst_ty, house) {
        preserve_unit_state(new_bldg, rank, hp, None);
        if !online {
            let _ = new_bldg.set_online(false);
        }
        apply_passive_modifiers(new_bldg, Category::Building, mask);
        // Re-spawn saved Bio-Reactor infantry beside the new reactor and order them inside.
        for &(ity, irank, ihp, was_free) in &saved_inf[..saved_count] {
            if let Some(inf) = spawn_near_compact(cell, ity, house, 4) {
                if was_free {
                    mark_free_unit(inf);
                }
                preserve_unit_state(inf, irank, ihp, None);
                apply_passive_modifiers(inf, Category::Infantry, mask);
                let _ = Action::set_mission_on(inf, Mission::Enter, new_bldg);
            }
        }
        return true;
    }

    // Safety fallback: restore original building if clone placement was refused.
    if let Ok(restored) = Action::create_object(cell, ty, house) {
        preserve_unit_state(restored, rank, hp, None);
        if !online {
            let _ = restored.set_online(false);
        }
        apply_passive_modifiers(restored, Category::Building, mask);
    }
    false
}

// ------------------------------------------------------------ G13 Wolf Pack

fn tick_wolf_pack_staggered() {
    let slots = state::active_slots();
    if slots.is_empty() {
        return;
    }
    let start = (state::G13_HOUSE_IDX.fetch_add(1, Relaxed) as usize) % slots.len();
    for offset in 0..slots.len() {
        let slot = &slots[(start + offset) % slots.len()];
        let house = slot.house();
        if !has(slot.mask(), id::G13_WOLF_PACK) || get(house, Prop::IsDefeated) == Ok(1) {
            continue;
        }
        run_wolf_pack_for_house(slot);
        break;
    }
}

fn run_wolf_pack_for_house(slot: &HouseSlot) {
    let house = slot.house();
    let cursor = slot.g13_cursor.load(Relaxed);
    let mut buf = [0i64; 64];
    let Ok((n, next)) = Find::objects()
        .owned_by(house)
        .where_prop(Prop::OnMap, Op::Eq, 1)
        .page(&mut buf, cursor)
    else {
        slot.g13_cursor.store(0, Relaxed);
        return;
    };
    slot.g13_cursor.store(next, Relaxed);
    // Keep buff alive through multi-page cycles when army > 64 objects.
    let dur = if cursor != 0 || next != 0 { 90 } else { 45 };

    let mut near_buf = [0i64; 8];
    for &raw in &buf[..n] {
        if budget_left() < 120_000 {
            break;
        }
        let obj = Techno(raw);
        let Some(cat) = object_category(obj) else {
            continue;
        };
        if cat == Category::Building {
            continue;
        }
        let Ok(ty) = obj.type_ref() else {
            continue;
        };
        let Ok(cell_raw) = get(obj, Prop::Cell) else {
            continue;
        };
        let cell = Cell(cell_raw);
        if let Ok((found, _)) = Find::objects()
            .owned_by(house)
            .of_type(ty)
            .near(cell, 1024)
            .where_prop(Prop::OnMap, Op::Eq, 1)
            .page(&mut near_buf, 0)
        {
            let allies = found.saturating_sub(1).min(6);
            if allies > 0 {
                let factor = 1.0 + 0.05 * (allies as f64);
                let _ = Modifier::new(
                    obj,
                    Prop::FirepowerMultiplier,
                    ModifierOp::Multiply,
                    fixed(factor),
                    dur,
                    0,
                    GRP_G13_FIRE,
                );
            }
        }
    }
}

// ------------------------------------------------------------ G16 Last Stand

fn compute_house_assets(house: House) -> i64 {
    let mut total = get(house, Prop::Money).unwrap_or(0).max(0);
    // A page includes a Slaved rules lookup per object. Bound the work
    // between budget checks without reducing the 512-object scan limit.
    let mut buf = [0i64; 16];
    let mut after = 0;
    for _ in 0..32 {
        if budget_left() < 90_000 {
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
            let obj = Techno(raw);
            if is_free_unit(obj) || is_free_slave_unit(obj) {
                continue;
            }
            if let Ok(ty) = obj.type_ref() {
                total += get(ty, Prop::Cost).unwrap_or(0).max(0);
            }
        }
        if next == 0 {
            break;
        }
        after = next;
    }
    total
}

/// Fast, zero-object-scan estimate for `draft.rs` AI weight on `G16_LAST_STAND`.
/// Uses cached `g16_assets` when populated, else cheap `Prop::Money` comparison so
/// rolling Gold offers on 32-player maps never runs O(N^2) army scans.
pub fn is_house_behind_fast(slot: &HouseSlot) -> bool {
    let house = slot.house();
    let slots = state::active_slots();
    let my_val = {
        let cached = slot.g16_assets.load(Relaxed);
        if cached > 0 {
            cached
        } else {
            get(house, Prop::Money).unwrap_or(0).max(0)
        }
    };
    let mut sum = 0i64;
    let mut cnt = 0i64;
    for other in slots {
        let oh = other.house();
        if oh == house || get(oh, Prop::IsDefeated) == Ok(1) {
            continue;
        }
        let v = {
            let cached = other.g16_assets.load(Relaxed);
            if cached > 0 {
                cached
            } else {
                get(oh, Prop::Money).unwrap_or(0).max(0)
            }
        };
        sum += v;
        cnt += 1;
    }
    if cnt == 0 {
        return false;
    }
    let avg = sum / cnt;
    avg > 0 && my_val * 100 < avg * 65
}

/// Computes a bitmask (indexed by `state::active_slots()` position) of all enemy houses
/// of `house` using a SINGLE `Find::houses()` call instead of O(N) individual lookups.
fn enemy_slot_mask(house: House) -> u64 {
    let mut mask = 0u64;
    let slots = state::active_slots();
    let mut buf = [NO_HANDLE; hextech_data::MAX_HOUSES];
    let mut after = 0;
    for _ in 0..2 {
        let Ok((n, next)) = Find::houses()
            .seen_by(house)
            .where_prop(Prop::Relation, Op::Eq, Relation::Enemy as i64)
            .page(&mut buf, after)
        else {
            break;
        };
        for &raw in &buf[..n] {
            let eh = House(raw);
            for (idx, s) in slots.iter().enumerate() {
                if idx < 64 && s.house() == eh {
                    mask |= 1u64 << idx;
                    break;
                }
            }
        }
        if next == 0 {
            break;
        }
        after = next;
    }
    mask
}

fn evaluate_all_last_stand(now: i32) {
    let slots = state::active_slots();
    if slots.is_empty() {
        return;
    }

    // 1. Snapshot total assets (cash + non-free units/buildings).
    // On <=6 house matches, refresh all houses at once; on >6 house matches (up to 32),
    // refresh at most 3 houses per call round-robin so we never exceed frame budget.
    let max_refresh = if slots.len() <= 6 { slots.len() } else { 3 };
    let cursor = (state::G16_ASSET_CURSOR.load(Relaxed) as usize) % slots.len();
    let mut refreshed = 0usize;
    for offset in 0..slots.len() {
        if refreshed >= max_refresh || budget_left() < 150_000 {
            break;
        }
        let idx = (cursor + offset) % slots.len();
        let slot = &slots[idx];
        let h = slot.house();
        if get(h, Prop::IsDefeated) == Ok(1) {
            slot.g16_assets.store(0, Relaxed);
        } else {
            slot.g16_assets.store(compute_house_assets(h), Relaxed);
            refreshed += 1;
        }
        state::G16_ASSET_CURSOR.store(((idx + 1) % slots.len()) as u32, Relaxed);
    }

    // 2. Apply <60% activate / >70% deactivate hysteresis vs average living enemy assets.
    for slot in slots {
        if budget_left() < 120_000 {
            break;
        }
        let house = slot.house();
        if !has(slot.mask(), id::G16_LAST_STAND) || get(house, Prop::IsDefeated) == Ok(1) {
            continue;
        }
        // Ensure the G16 holder itself has a fresh snapshot on pick.
        let mut my_assets = slot.g16_assets.load(Relaxed);
        if my_assets == 0 {
            my_assets = compute_house_assets(house);
            slot.g16_assets.store(my_assets, Relaxed);
        }
        let emask = enemy_slot_mask(house);
        let mut enemy_sum = 0i64;
        let mut enemy_cnt = 0i64;
        for (idx, other) in slots.iter().enumerate() {
            if idx >= 64 || (emask & (1u64 << idx)) == 0 {
                continue;
            }
            let oh = other.house();
            if get(oh, Prop::IsDefeated) == Ok(1) {
                continue;
            }
            let mut oa = other.g16_assets.load(Relaxed);
            if oa == 0 {
                oa = get(oh, Prop::Money).unwrap_or(0).max(0);
            }
            enemy_sum += oa;
            enemy_cnt += 1;
        }
        let was_active = slot.g16_active.load(Relaxed) != 0;
        let should_active = if enemy_cnt == 0 {
            false
        } else {
            let avg = enemy_sum / enemy_cnt;
            if avg <= 0 {
                false
            } else if was_active {
                my_assets * 100 <= avg * 70
            } else {
                my_assets * 100 < avg * 60
            }
        };

        if should_active != was_active {
            slot.g16_active.store(u32::from(should_active), Relaxed);
            let _ = LAST_STAND_ON.set(house, i64::from(should_active));
            if should_active {
                slot.g16_last_subsidy.store(now, Relaxed);
                let _ = Modifier::new(
                    house,
                    Prop::BuildTimeMultiplier,
                    ModifierOp::Multiply,
                    fixed(0.74),
                    -1,
                    0,
                    GRP_G16_BUILD,
                );
                set_house_g16_firepower(house, true);
            } else {
                let _ = Action::remove_modifiers(house, GRP_G16_BUILD, None);
                set_house_g16_firepower(house, false);
            }
        }
    }
}

fn set_house_g16_firepower(house: House, enable: bool) {
    let mut buf = [0i64; 64];
    let mut after = 0;
    for _ in 0..10 {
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
            let obj = Techno(raw);
            let Some(cat) = object_category(obj) else {
                continue;
            };
            if cat == Category::Building && !is_defense_building(obj) {
                continue;
            }
            if enable {
                let _ = Modifier::new(
                    obj,
                    Prop::FirepowerMultiplier,
                    ModifierOp::Multiply,
                    fixed(1.35),
                    -1,
                    0,
                    GRP_G16_FIRE,
                );
            } else {
                let _ = Action::remove_modifiers(obj, GRP_G16_FIRE, None);
            }
        }
        if next == 0 {
            break;
        }
        after = next;
    }
}

// ------------------------------------------------------------ G19 Naval Supremacy

pub fn house_owns_shipyard(house: House) -> bool {
    for name in SHIPYARDS {
        if let Ok(ty) = TypeRef::techno_type(name) {
            if Find::objects()
                .owned_by(house)
                .of_type(ty)
                .where_prop(Prop::OnMap, Op::Eq, 1)
                .where_prop(Prop::UnderConstruction, Op::Eq, 0)
                .first()
                != NO_HANDLE
            {
                return true;
            }
        }
    }
    false
}

fn spawn_naval_supremacy(slot: &HouseSlot) {
    let house = slot.house();
    let mask = slot.mask();
    let (ty_opt, count): (Option<TypeRef>, usize) = match slot.side() {
        Side::Allied => (first_techno(&["DEST", "AEGIS"]), 2),
        Side::Soviet => (first_techno(&["SUB", "HYD"]), 2),
        // Yuri Boomer costs $2000 (2x DEST/SUB) and carries cruise missiles -> 1 veteran ship.
        Side::Yuri => (first_techno(&["BSUB", "SUB"]), 1),
    };
    let Some(ship_ty) = ty_opt else {
        return;
    };
    let mut spawned = 0u8;
    let mut last_cell = Cell(NO_HANDLE);
    for _ in 0..count {
        if let Some((ship, cell)) = spawn_naval_for_house(house, ship_ty) {
            mark_free_unit(ship);
            let _ = set(ship, Prop::Rank, 1);
            apply_passive_modifiers(ship, Category::Vehicle, mask);
            spawned += 1;
            last_cell = cell;
        }
    }
    if spawned > 0 {
        notify_spawn(slot, id::G19_NAVAL_SUPREMACY, spawned, last_cell);
    }
}

/// Spawns a naval vessel on a water cell (`Passable_Float == 1`) around an owned Shipyard.
pub fn spawn_naval_for_house(house: House, kind: TypeRef) -> Option<(Techno, Cell)> {
    let mut anchors = [Cell(NO_HANDLE); 6];
    let mut acount = 0usize;
    for name in SHIPYARDS {
        if acount >= anchors.len() {
            break;
        }
        if let Ok(ty) = TypeRef::techno_type(name) {
            let mut buf = [NO_HANDLE; 4];
            if let Ok((n, _)) = Find::objects()
                .owned_by(house)
                .of_type(ty)
                .where_prop(Prop::OnMap, Op::Eq, 1)
                .page(&mut buf, 0)
            {
                for &raw in &buf[..n] {
                    if acount >= anchors.len() {
                        break;
                    }
                    if let Ok(c) = get(Techno(raw), Prop::Cell) {
                        anchors[acount] = Cell(c);
                        acount += 1;
                    }
                }
            }
        }
    }
    for &anchor in &anchors[..acount] {
        let cx = i32::from(anchor.x());
        let cy = i32::from(anchor.y());
        for r in 1..=14i32 {
            if budget_left() < 80_000 {
                return None;
            }
            for dx in -r..=r {
                for dy in [-r, r] {
                    let (nx, ny) = (cx + dx, cy + dy);
                    if !(2..=509).contains(&nx) || !(2..=509).contains(&ny) {
                        continue;
                    }
                    let cell = Cell::at(nx as u16, ny as u16);
                    if cell.passable(SpeedType::Float) == Ok(true) {
                        if let Ok(ship) = Action::create_object(cell, kind, house) {
                            return Some((ship, cell));
                        }
                    }
                }
            }
            for dy in -(r - 1)..=(r - 1) {
                for dx in [-r, r] {
                    let (nx, ny) = (cx + dx, cy + dy);
                    if !(2..=509).contains(&nx) || !(2..=509).contains(&ny) {
                        continue;
                    }
                    let cell = Cell::at(nx as u16, ny as u16);
                    if cell.passable(SpeedType::Float) == Ok(true) {
                        if let Ok(ship) = Action::create_object(cell, kind, house) {
                            return Some((ship, cell));
                        }
                    }
                }
            }
        }
    }
    None
}

// ------------------------------------------------------------ P20 Iron Hive

fn spawn_iron_hive_wave(slot: &HouseSlot) {
    let house = slot.house();
    let mask = slot.mask();

    // 1. Prune dead/captured/removed hive handles and count live tanks.
    let mut alive = 0usize;
    for hslot in &slot.p20_hive_units {
        let raw = hslot.load(Relaxed);
        if raw == NO_HANDLE {
            continue;
        }
        let unit = Techno(raw);
        if unit.owner() == Ok(house) && get(unit, Prop::OnMap) == Ok(1) {
            alive += 1;
        } else {
            hslot.store(NO_HANDLE, Relaxed);
        }
    }
    if alive >= 8 {
        return;
    }

    // 2. Collect up to 2 ready War Factories.
    let mut factory_cells = [Cell(NO_HANDLE); 2];
    let mut fcount = 0usize;
    for name in WAR_FACTORIES {
        if fcount >= 2 {
            break;
        }
        if let Ok(ty) = TypeRef::techno_type(name) {
            let mut buf = [NO_HANDLE; 4];
            if let Ok((n, _)) = Find::objects()
                .owned_by(house)
                .of_type(ty)
                .where_prop(Prop::OnMap, Op::Eq, 1)
                .where_prop(Prop::UnderConstruction, Op::Eq, 0)
                .page(&mut buf, 0)
            {
                for &raw in &buf[..n] {
                    if fcount >= 2 {
                        break;
                    }
                    if let Ok(c) = get(Techno(raw), Prop::Cell) {
                        factory_cells[fcount] = Cell(c);
                        fcount += 1;
                    }
                }
            }
        }
    }
    if fcount == 0 {
        return;
    }

    let (tank_ty_opt, start_rank): (Option<TypeRef>, i64) = match slot.side() {
        Side::Allied => (first_techno(&["MTNK"]), 1),
        Side::Soviet => (first_techno(&["HTNK"]), 0),
        Side::Yuri => (first_techno(&["LTNK"]), 1),
    };
    let Some(tank_ty) = tank_ty_opt else {
        return;
    };

    let mut spawned = 0u8;
    let mut last_cell = Cell(NO_HANDLE);
    for &fcell in &factory_cells[..fcount] {
        if alive >= 8 {
            break;
        }
        if let Some(tank) = spawn_near_compact(fcell, tank_ty, house, 7) {
            mark_free_unit(tank);
            if start_rank > 0 {
                let _ = set(tank, Prop::Rank, start_rank);
            }
            apply_passive_modifiers(tank, Category::Vehicle, mask);
            for hslot in &slot.p20_hive_units {
                if hslot.load(Relaxed) == NO_HANDLE {
                    hslot.store(tank.0, Relaxed);
                    break;
                }
            }
            alive += 1;
            spawned += 1;
            last_cell = fcell;
        }
    }
    if spawned > 0 {
        notify_spawn(slot, id::P20_IRON_HIVE, spawned, last_cell);
    }
}

// ------------------------------------------------------------ P21 Stasis Field

fn tick_stasis_field_staggered() {
    let slots = state::active_slots();
    if slots.is_empty() {
        return;
    }
    let start = (state::P21_HOUSE_IDX.fetch_add(1, Relaxed) as usize) % slots.len();
    for offset in 0..slots.len() {
        let slot = &slots[(start + offset) % slots.len()];
        let house = slot.house();
        if !has(slot.mask(), id::P21_STASIS_FIELD) || get(house, Prop::IsDefeated) == Ok(1) {
            continue;
        }
        run_stasis_field_for_house(house);
        break;
    }
}

/// Inverted stasis aura: caches up to 64 completed non-wall building coords + AABB,
/// then scans each living enemy house's mobile units via indexed `owned_by(eh)` +
/// batched `get_many` (zero un-owned full-map scans!).
fn run_stasis_field_for_house(house: House) {
    let mut bcoords = [(0i64, 0i64); 64];
    let mut bcount = 0usize;
    let mut bmin_x = i64::MAX;
    let mut bmax_x = i64::MIN;
    let mut bmin_y = i64::MAX;
    let mut bmax_y = i64::MIN;
    let mut buf = [0i64; 64];
    let mut after = 0;
    for _ in 0..4 {
        if bcount >= bcoords.len() || budget_left() < 120_000 {
            break;
        }
        let Ok((n, next)) = Find::objects()
            .owned_by(house)
            .where_prop(Prop::Category, Op::Eq, Category::Building as i64)
            .where_prop(Prop::OnMap, Op::Eq, 1)
            .where_prop(Prop::UnderConstruction, Op::Eq, 0)
            .page(&mut buf, after)
        else {
            break;
        };
        for &raw in &buf[..n] {
            if bcount >= bcoords.len() {
                break;
            }
            let b = Techno(raw);
            if is_wall_building(b) {
                continue;
            }
            if let (Ok(bx), Ok(by)) = (get(b, Prop::X), get(b, Prop::Y)) {
                bcoords[bcount] = (bx, by);
                bcount += 1;
                if bx < bmin_x {
                    bmin_x = bx;
                }
                if bx > bmax_x {
                    bmax_x = bx;
                }
                if by < bmin_y {
                    bmin_y = by;
                }
                if by > bmax_y {
                    bmax_y = by;
                }
            }
        }
        if next == 0 {
            break;
        }
        after = next;
    }
    if bcount == 0 {
        return;
    }

    let mut enemies = [House(NO_HANDLE); hextech_data::MAX_HOUSES];
    let ecount = collect_living_related_houses(house, Relation::Enemy, &mut enemies);
    if ecount == 0 {
        return;
    }

    // 7 cells = 1792 leptons.
    const RADIUS: i64 = 1792;
    const RADIUS_SQ: i64 = RADIUS * RADIUS;
    let pad_min_x = bmin_x - RADIUS;
    let pad_max_x = bmax_x + RADIUS;
    let pad_min_y = bmin_y - RADIUS;
    let pad_max_y = bmax_y + RADIUS;

    let start = ((frame() / 15).max(0) as usize) % ecount;
    let mut props_buf = [0i64; 64 * 4];
    let unit_props = [Prop::Category.0, Prop::Layer.0, Prop::X.0, Prop::Y.0];

    for offset in 0..ecount {
        if budget_left() < 120_000 {
            return;
        }
        let eh = enemies[(start + offset) % ecount];
        let mut eafter = 0;
        for _ in 0..2 {
            if budget_left() < 110_000 {
                return;
            }
            let Ok((n, next)) = Find::objects()
                .owned_by(eh)
                .where_prop(Prop::Category, Op::Ne, Category::Building as i64)
                .where_prop(Prop::OnMap, Op::Eq, 1)
                .page(&mut buf, eafter)
            else {
                break;
            };
            if n == 0 {
                break;
            }
            let batch_ok = vera20k_sdk::get_many(&buf[..n], &unit_props, &mut props_buf).is_ok();
            for i in 0..n {
                if budget_left() < 90_000 { return; }
                let u = Techno(buf[i]);
                let (cat, layer, ux, uy) = if batch_ok {
                    (
                        props_buf[i * 4],
                        props_buf[i * 4 + 1],
                        props_buf[i * 4 + 2],
                        props_buf[i * 4 + 3],
                    )
                } else {
                    let (Ok(c), Ok(l), Ok(x), Ok(y)) = (
                        get(u, Prop::Category),
                        get(u, Prop::Layer),
                        get(u, Prop::X),
                        get(u, Prop::Y),
                    ) else {
                        continue;
                    };
                    (c, l, x, y)
                };
                if cat == Category::Building as i64 || cat == Category::Aircraft as i64 {
                    continue;
                }
                if layer == Layer::Air as i64 || layer == Layer::Top as i64 {
                    continue;
                }
                if ux < pad_min_x || ux > pad_max_x || uy < pad_min_y || uy > pad_max_y {
                    continue;
                }
                let mut in_field = false;
                for &(bx, by) in &bcoords[..bcount] {
                    let dx = ux - bx;
                    let dy = uy - by;
                    if dx * dx + dy * dy <= RADIUS_SQ {
                        in_field = true;
                        break;
                    }
                }
                if in_field {
                    if budget_left() < 95_000 {
                        return;
                    }
                    let _ = Modifier::new(
                        u,
                        Prop::SpeedMultiplier,
                        ModifierOp::Multiply,
                        fixed(0.55),
                        45,
                        0,
                        GRP_P21_SPEED,
                    );
                    let _ = Modifier::new(
                        u,
                        Prop::ROFMultiplier,
                        ModifierOp::Multiply,
                        fixed(1.43),
                        45,
                        0,
                        GRP_P21_ROF,
                    );
                    let _ = Modifier::new(
                        u,
                        Prop::TintColor,
                        ModifierOp::Override,
                        0x40A0FF,
                        45,
                        0,
                        GRP_P21_TINT,
                    );
                }
            }
            if next == 0 {
                break;
            }
            eafter = next;
        }
    }
}

// ------------------------------------------------------------ P22 Back to Basics

fn apply_back_to_basics(slot: &HouseSlot) {
    let house = slot.house();
    let _ = Modifier::new(
        house,
        Prop::BuildTimeMultiplier,
        ModifierOp::Multiply,
        fixed(0.83),
        -1,
        0,
        GRP_P22_BUILD,
    );
    for &(bldg_name, _) in &SUPERWEAPON_BUILDINGS {
        if let Ok(ty) = TypeRef::techno_type(bldg_name) {
            let _ = Action::allow_type(house, ty, false);
        }
    }
    for &hero in HERO_TYPES {
        if let Ok(ty) = TypeRef::techno_type(hero) {
            let _ = Action::allow_type(house, ty, false);
        }
    }
    state::for_each_air_type(|ty| {
        let _ = Action::allow_type(house, ty, false);
    });
    reset_all_superweapons(house);
}

fn reset_all_superweapons(house: House) {
    for &(_, sw_name) in &SUPERWEAPON_BUILDINGS {
        if let Ok(sw) = TypeRef::super_weapon(sw_name) {
            let _ = Action::super_weapon_reset(house, sw);
        }
    }
}

// ------------------------------------------------------------ Rules helpers

pub(crate) fn is_enemy_house(viewpoint: House, other: House) -> bool {
    if viewpoint == other || other.is_none() {
        return false;
    }
    let Ok(idx) = get(other, Prop::Index) else {
        return false;
    };
    Find::houses()
        .seen_by(viewpoint)
        .where_prop(Prop::Relation, Op::Eq, Relation::Enemy as i64)
        .where_prop(Prop::Index, Op::Eq, idx)
        .first()
        != NO_HANDLE
}

fn has_any_type_excluding(house: House, names: &[&str], exclude: Techno) -> bool {
    for &name in names {
        if let Ok(ty) = TypeRef::techno_type(name) {
            let mut buf = [NO_HANDLE; 8];
            if let Ok((n, _)) = Find::objects()
                .owned_by(house)
                .of_type(ty)
                .where_prop(Prop::OnMap, Op::Eq, 1)
                .page(&mut buf, 0)
            {
                for &raw in &buf[..n] {
                    if raw != exclude.0 {
                        return true;
                    }
                }
            }
        }
    }
    false
}

pub(crate) fn rule_truthy(obj: Techno, key: &str) -> bool {
    let Ok(ty_raw) = get(obj, Prop::Type) else {
        return false;
    };
    let ty = TypeRef(ty_raw);
    let mut name_buf = [0u8; 64];
    let Ok(ty_name) = vera20k_sdk::name_of(NameKind::TechnoType, ty.id(), &mut name_buf) else {
        return false;
    };
    let mut val_buf = [0u8; 32];
    if let Ok(v) = Rules::get(ty_name, key, &mut val_buf) {
        return matches!(
            v.trim_ascii().as_bytes().first(),
            Some(b'y' | b'Y' | b't' | b'T' | b'1')
        );
    }
    false
}

fn is_harvester_or_slave_miner(obj: Techno) -> bool {
    matches_any_type(obj, &["CMIN", "HARV", "SMIN", "YAREFN"])
        || rule_truthy(obj, "Harvester")
        || rule_truthy(obj, "ResourceGatherer")
}

pub(crate) fn is_defense_building(obj: Techno) -> bool {
    rule_truthy(obj, "IsBaseDefense")
}

pub(crate) fn is_wall_building(obj: Techno) -> bool {
    rule_truthy(obj, "Wall")
}

fn is_crusher_vehicle(obj: Techno) -> bool {
    rule_truthy(obj, "Crusher")
}

fn is_garrisonable_building(obj: Techno) -> bool {
    let Ok(ty_raw) = get(obj, Prop::Type) else {
        return false;
    };
    let ty = TypeRef(ty_raw);
    let mut name_buf = [0u8; 64];
    let Ok(ty_name) = vera20k_sdk::name_of(NameKind::TechnoType, ty.id(), &mut name_buf) else {
        return false;
    };
    let mut val_buf = [0u8; 32];
    if let Ok(v) = Rules::get(ty_name, "MaxNumberOccupants", &mut val_buf) {
        if let Some(n) = vera20k_sdk::ini::int(v) {
            return n > 0;
        }
    }
    false
}

pub(crate) fn is_production_factory_for(producer: Techno, cat: Category) -> bool {
    if producer.is_none() || get(producer, Prop::OnMap) != Ok(1) {
        return false;
    }
    if get(producer, Prop::Health).unwrap_or(0) <= 0
        || get(producer, Prop::Mission) == Ok(Mission::Selling as i64)
    {
        return false;
    }
    if object_category(producer) != Some(Category::Building) {
        return false;
    }
    let Ok(ty_raw) = get(producer, Prop::Type) else {
        return false;
    };
    let ty = TypeRef(ty_raw);
    let mut name_buf = [0u8; 64];
    let Ok(ty_name) = vera20k_sdk::name_of(NameKind::TechnoType, ty.id(), &mut name_buf) else {
        return false;
    };
    let mut val_buf = [0u8; 32];
    if let Ok(cloning) = Rules::get(ty_name, "Cloning", &mut val_buf) {
        if matches!(
            cloning.trim_ascii().as_bytes().first(),
            Some(b'y' | b'Y' | b't' | b'T' | b'1')
        ) {
            return false;
        }
    }
    let Ok(factory) = Rules::get(ty_name, "Factory", &mut val_buf) else {
        return false;
    };
    let f = factory.trim_ascii();
    match cat {
        Category::Infantry => f.eq_ignore_ascii_case("InfantryType"),
        Category::Vehicle => f.eq_ignore_ascii_case("UnitType"),
        // Kirov/Siege Chopper/Floating Disc/NightHawk exit War Factories (`UnitType`);
        // Harrier/Black Eagle exit Airfields (`AircraftType`).
        Category::Aircraft => {
            f.eq_ignore_ascii_case("AircraftType") || f.eq_ignore_ascii_case("UnitType")
        }
        Category::Building | Category::Projectile => false,
    }
}

/// Returns `true` if a mobile unit's `Event::BIRTH` represents a genuine paid factory build:
/// - `from_limbo`: limbo-to-map factory exit
/// - `producer.is_none()`: standard VERA20k (`PerFactoryQueues=no`) mobile delivery
///   (`release_delivered_mobile` emits `Birth(product, None)` once already on-map);
///   mod-spawned units are excluded by `is_free_unit` or `BIRTH_DONE` set on replacements
/// - `is_production_factory_for(producer, cat)`: `PerFactoryQueues=yes` and AI building
///   factories, excluding `Cloning=yes`, dead/selling structures, and mismatched factory types.
pub(crate) fn is_paid_factory_birth(producer: Techno, cat: Category, from_limbo: bool) -> bool {
    from_limbo || producer.is_none() || is_production_factory_for(producer, cat)
}

pub(crate) fn has_build_limit(obj: Techno) -> bool {
    let Ok(ty_raw) = get(obj, Prop::Type) else {
        return false;
    };
    let ty = TypeRef(ty_raw);
    let mut name_buf = [0u8; 64];
    let Ok(ty_name) = vera20k_sdk::name_of(NameKind::TechnoType, ty.id(), &mut name_buf) else {
        return false;
    };
    let mut val_buf = [0u8; 32];
    if let Ok(v) = Rules::get(ty_name, "BuildLimit", &mut val_buf) {
        if let Some(n) = vera20k_sdk::ini::int(v) {
            return n > 0;
        }
    }
    false
}
