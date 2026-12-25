//! Implementations of all 24 Hextech Augments across:
//! - On-pick immediate effects & retro-applied modifiers
//! - `Birth` passive modifiers & bonus spawns
//! - `Killed` reactive effects (salvage, bounty/heal, rad martyrdom, drone infection)
//! - `TakeDamage` reactive effect (Berserker Blood)
//! - Synchronous `TakeDamage` decision (Second Wind) & `Fire` decision (Double Salvo)
//! - Periodic ticks (war bonds, building regen, iron curtain, paradrop, orbital strike)

use core::sync::atomic::Ordering::Relaxed;

use hextech_data::{Line, Tier, augment_bit, by_id, id};
use vera20k_sdk::prelude::*;
use vera20k_sdk::{NO_HANDLE, get, lookup, set};

use crate::rules_patch::{
    HEX_ORBITAL_WH, HEX_REFLECT_WH, MIND2_TYPE, YAPSYT2_TYPE, YURI2_TYPE, YURIPR2_TYPE,
};
use crate::state::{self, HouseSlot, Side};
use crate::{HEX_SPAWN, SECOND_WIND_USED};

// Distinct modifier groups so no two augments ever overwrite each other.
const GRP_S02_BUILD: i32 = 102;
const GRP_S04_ARMOR: i32 = 104;
const GRP_S06_SPEED: i32 = 106;
const GRP_S06_ROT: i32 = 107;
const GRP_S07_RANGE: i32 = 108;
const GRP_G03_CLOAK: i32 = 203;
/// Shared immunity override group (`P05` Chrono/EMP immunity).
const GRP_IMMUNITY: i32 = 204;
const GRP_G04_ARMOR: i32 = 205;
const GRP_G07_ROF: i32 = 207;
const GRP_G07_SPEED: i32 = 208;
const GRP_P01_FIRE: i32 = 301;
const GRP_P01_ROF: i32 = 302;
const GRP_P01_ARMOR: i32 = 303;
const GRP_P03_ARMOR: i32 = 304;
const GRP_P03_ROF: i32 = 305;
const GRP_P03_TINT: i32 = 306;
const GRP_P07_FIRE: i32 = 307;
const GRP_P07_ROF: i32 = 308;
const GRP_P07_SPEED: i32 = 309;
const GRP_P07_TINT: i32 = 310;
const GRP_P08_BUILD: i32 = 311;
const GRP_P10_SPEED: i32 = 312;
const GRP_P10_ARMOR: i32 = 313;
const GRP_P11_RANGE: i32 = 314;
const GRP_P11_ROF: i32 = 315;
const GRP_P11_FIRE: i32 = 316;
const GRP_PICK_FLASH: i32 = 400;

/// Bitmask for `ImmunityFlags` (appendix 7.2):
/// 4 chrono, 5 EMP.
const IMMUNE_P05: i64 = (1 << 4) | (1 << 5);

const SOVIET_HEAVY: &[&str] = &["HTNK", "APOC", "TTNK", "ZEP"];
const SOVIET_SALVO: &[&str] = &["APOC", "ZEP"];
const ALLIED_PRISM_CORE: &[&str] = &["SREF", "ATESLA", "MGTK", "CLEG"];
const ALLIED_PRISM_DOUBLE: &[&str] = &["SREF", "ATESLA"];

// ------------------------------------------------------------ Pick handler

pub fn on_augment_picked(slot: &HouseSlot, aug_id: u8) {
    let house = slot.house();
    let now = frame();
    let mask = slot.mask();
    let flash_color = match by_id(aug_id).map(|d| d.tier) {
        Some(Tier::Silver) => 0xC8D8E8,
        Some(Tier::Gold) => 0xFFD040,
        Some(Tier::Prismatic) => 0xD060FF,
        None => 0xFFFFFF,
    };

    // 1. Immediate / house-level effects.
    match aug_id {
        id::S01_WAR_BONDS => {
            let _ = Action::add_money(house, 2500);
            slot.last_subsidy.store(now, Relaxed);
        }
        id::S02_RAPID_ENGINEERING => {
            let _ = Modifier::new(
                house,
                Prop::BuildTimeMultiplier,
                ModifierOp::Multiply,
                fixed(0.77),
                -1,
                0,
                GRP_S02_BUILD,
            );
        }
        id::S03_ELITE_DRAFT => {
            promote_existing_units(house, 6);
        }
        id::S04_IRON_BASTION => {
            slot.last_building_heal.store(now, Relaxed);
        }
        id::S05_RECON_COMMAND => {
            let _ = Action::add_money(house, 800);
            grant_super_weapon_any(house, &["SpyPlaneSpecial", "PsychicRevealSpecial"]);
            if let Some(ty) = faction_scout(slot.side()) {
                let mut spawned = 0u8;
                let mut last_cell = Cell(NO_HANDLE);
                for _ in 0..2 {
                    if let Some((unit, cell)) = spawn_unit_for_house(house, ty, false) {
                        apply_passive_modifiers(unit, Category::Vehicle, mask);
                        spawned += 1;
                        last_cell = cell;
                    }
                }
                if spawned > 0 {
                    notify_spawn(slot, id::S05_RECON_COMMAND, spawned, last_cell);
                }
            }
        }
        id::G06_IRON_SUPPORT => {
            grant_super_weapon_any(house, &["IronCurtainSpecial", "ForceShieldSpecial"]);
            slot.last_iron.store(now, Relaxed);
        }
        id::G08_ELITE_PARADROP => {
            spawn_elite_paradrop(slot);
            slot.last_paradrop.store(now, Relaxed);
        }
        id::P04_ORBITAL_STRIKE => {
            if run_orbital_strike(house) {
                slot.last_orbital.store(now, Relaxed);
            } else {
                // No enemy mobile units currently in vision: retry in 10s instead of waiting 60s.
                slot.last_orbital.store(now - 750, Relaxed);
            }
        }
        id::P05_CHRONO_VANGUARD => {
            spawn_chrono_vanguard(slot);
        }
        id::P08_ARMS_RACE => {
            let _ = Action::add_money(house, 5000);
            let _ = Modifier::new(
                house,
                Prop::BuildTimeMultiplier,
                ModifierOp::Multiply,
                fixed(0.62),
                -1,
                0,
                GRP_P08_BUILD,
            );
            let sw_list = match slot.side() {
                Side::Allied => &["LightningStormSpecial", "NukeSpecial"][..],
                Side::Soviet => &["NukeSpecial", "LightningStormSpecial"][..],
                Side::Yuri => &["PsychicDominatorSpecial", "NukeSpecial"][..],
            };
            grant_super_weapon_any(house, sw_list);
        }
        id::P09_PSYCHIC_OVERCLOCK => {
            upgrade_existing_psychic_assets(house, mask);
            if let Ok(ty) = TypeRef::techno_type(YURI2_TYPE) {
                if let Some((unit, cell)) = spawn_unit_for_house(house, ty, false) {
                    let _ = set(unit, Prop::Rank, 1);
                    apply_passive_modifiers(unit, Category::Infantry, mask);
                    let _ = Modifier::new(
                        unit,
                        Prop::TintColor,
                        ModifierOp::Override,
                        0xC850FF,
                        90,
                        0,
                        GRP_PICK_FLASH,
                    );
                    notify_spawn(slot, id::P09_PSYCHIC_OVERCLOCK, 1, cell);
                }
            }
        }
        id::P10_IRON_TIDE => {
            slot.last_iron_tide_heal.store(now, Relaxed);
            if let Ok(ty) = TypeRef::techno_type("APOC") {
                if let Some((unit, cell)) = spawn_unit_for_house(house, ty, false) {
                    let _ = set(unit, Prop::Rank, 1);
                    apply_passive_modifiers(unit, Category::Vehicle, mask);
                    let _ = Modifier::new(
                        unit,
                        Prop::TintColor,
                        ModifierOp::Override,
                        0xFF4030,
                        90,
                        0,
                        GRP_PICK_FLASH,
                    );
                    notify_spawn(slot, id::P10_IRON_TIDE, 1, cell);
                }
            }
        }
        id::P11_PRISM_MATRIX => {
            if let Ok(ty) = TypeRef::techno_type("SREF") {
                if let Some((unit, cell)) = spawn_unit_for_house(house, ty, false) {
                    let _ = set(unit, Prop::Rank, 1);
                    apply_passive_modifiers(unit, Category::Vehicle, mask);
                    let _ = Modifier::new(
                        unit,
                        Prop::TintColor,
                        ModifierOp::Override,
                        0x60F0FF,
                        90,
                        0,
                        GRP_PICK_FLASH,
                    );
                    notify_spawn(slot, id::P11_PRISM_MATRIX, 1, cell);
                }
            }
        }
        _ => {}
    }

    // 2. Retro-apply passive modifiers + brief visual flash to all existing house objects.
    let mut page_buf = [0i64; 64];
    let mut after = 0;
    let mut pages = 0usize;
    while pages < 12 {
        let Ok((n, next)) = Find::objects().owned_by(house).page(&mut page_buf, after) else {
            break;
        };
        for &raw in &page_buf[..n] {
            let obj = Techno(raw);
            if let Some(cat) = object_category(obj) {
                apply_passive_modifiers(obj, cat, mask);
                if matches!(cat, Category::Infantry | Category::Vehicle | Category::Aircraft) {
                    let _ = Modifier::new(
                        obj,
                        Prop::TintColor,
                        ModifierOp::Override,
                        flash_color,
                        30,
                        0,
                        GRP_PICK_FLASH,
                    );
                }
            }
        }
        if next == 0 {
            break;
        }
        after = next;
        pages += 1;
    }
}

/// Applies all passive modifiers implied by `mask` to `obj` of `cat`.
/// Idempotent because every modifier uses its own exclusion group.
pub fn apply_passive_modifiers(obj: Techno, cat: Category, mask: u64) {
    if mask == 0 {
        return;
    }
    let is_building = cat == Category::Building;
    let is_ground = matches!(cat, Category::Infantry | Category::Vehicle);
    let is_mobile = matches!(cat, Category::Infantry | Category::Vehicle | Category::Aircraft);

    if is_building && has(mask, id::S04_IRON_BASTION) {
        let _ = Modifier::new(
            obj,
            Prop::ArmorMultiplier,
            ModifierOp::Multiply,
            fixed(1.35),
            -1,
            0,
            GRP_S04_ARMOR,
        );
    }

    if is_ground && has(mask, id::S06_BLITZ_MARCH) {
        let _ = Modifier::new(
            obj,
            Prop::SpeedMultiplier,
            ModifierOp::Multiply,
            fixed(1.25),
            -1,
            0,
            GRP_S06_SPEED,
        );
        let _ = Modifier::new(
            obj,
            Prop::ROTMultiplier,
            ModifierOp::Multiply,
            fixed(1.35),
            -1,
            0,
            GRP_S06_ROT,
        );
    }

    if has(mask, id::S07_LONG_BARRELS) {
        let _ = Modifier::new(
            obj,
            Prop::WeaponRangeExtra,
            ModifierOp::Add,
            384,
            -1,
            0,
            GRP_S07_RANGE,
        );
    }

    if cat == Category::Vehicle && has(mask, id::G03_GHOST_ARMOR) {
        let _ = Modifier::new(
            obj,
            Prop::Cloakable,
            ModifierOp::Override,
            1,
            -1,
            0,
            GRP_G03_CLOAK,
        );
    }

    if is_mobile {
        if has(mask, id::G04_REACTIVE_ARMOR) {
            let _ = Modifier::new(
                obj,
                Prop::ArmorMultiplier,
                ModifierOp::Multiply,
                fixed(1.20),
                -1,
                0,
                GRP_G04_ARMOR,
            );
        }
        if has(mask, id::P05_CHRONO_VANGUARD) {
            let _ = Modifier::new(
                obj,
                Prop::ImmunityFlags,
                ModifierOp::Override,
                IMMUNE_P05,
                -1,
                0,
                GRP_IMMUNITY,
            );
        }
    }

    if has(mask, id::G07_OVERCLOCK_LOADER) {
        let _ = Modifier::new(
            obj,
            Prop::ROFMultiplier,
            ModifierOp::Multiply,
            fixed(0.77),
            -1,
            0,
            GRP_G07_ROF,
        );
        if is_mobile {
            let _ = Modifier::new(
                obj,
                Prop::SpeedMultiplier,
                ModifierOp::Multiply,
                fixed(0.90),
                -1,
                0,
                GRP_G07_SPEED,
            );
        }
    }

    if has(mask, id::P01_GLASS_CANNON) {
        let _ = Modifier::new(
            obj,
            Prop::FirepowerMultiplier,
            ModifierOp::Multiply,
            fixed(1.75),
            -1,
            0,
            GRP_P01_FIRE,
        );
        let _ = Modifier::new(
            obj,
            Prop::ROFMultiplier,
            ModifierOp::Multiply,
            fixed(0.80),
            -1,
            0,
            GRP_P01_ROF,
        );
        let _ = Modifier::new(
            obj,
            Prop::ArmorMultiplier,
            ModifierOp::Multiply,
            fixed(0.69),
            -1,
            0,
            GRP_P01_ARMOR,
        );
    }

    if has(mask, id::P10_IRON_TIDE) && matches_any_type(obj, SOVIET_HEAVY) {
        let _ = Modifier::new(
            obj,
            Prop::SpeedMultiplier,
            ModifierOp::Multiply,
            fixed(1.30),
            -1,
            0,
            GRP_P10_SPEED,
        );
        let _ = Modifier::new(
            obj,
            Prop::ArmorMultiplier,
            ModifierOp::Multiply,
            fixed(1.35),
            -1,
            0,
            GRP_P10_ARMOR,
        );
    }

    if has(mask, id::P11_PRISM_MATRIX) && matches_any_type(obj, ALLIED_PRISM_CORE) {
        let _ = Modifier::new(
            obj,
            Prop::WeaponRangeExtra,
            ModifierOp::Add,
            512,
            -1,
            0,
            GRP_P11_RANGE,
        );
        let _ = Modifier::new(
            obj,
            Prop::ROFMultiplier,
            ModifierOp::Multiply,
            fixed(0.74),
            -1,
            0,
            GRP_P11_ROF,
        );
        let _ = Modifier::new(
            obj,
            Prop::FirepowerMultiplier,
            ModifierOp::Multiply,
            fixed(1.25),
            -1,
            0,
            GRP_P11_FIRE,
        );
    }
}

// ------------------------------------------------------------ Event hooks

pub fn on_birth(event: BirthEvent) {
    let obj = event.object();
    let Ok(house) = obj.owner() else {
        return;
    };
    let Some(slot) = state::slot_of(house) else {
        return;
    };
    let mask = slot.mask();
    if mask == 0 {
        return;
    }
    let Some(cat) = object_category(obj) else {
        return;
    };

    // P09: Upgrade newly trained/built Yuri mind-control units & towers into
    // overclocked variants (`YURI2`, `YURIPR2`, `MIND2`, `YAPSYT2`).
    if has(mask, id::P09_PSYCHIC_OVERCLOCK) {
        match cat {
            Category::Infantry => {
                if try_upgrade_yuri_unit(obj, house, mask) {
                    return;
                }
            }
            Category::Vehicle => {
                if matches_any_type(obj, &["MIND"]) {
                    // Run G05 once for factory-produced Masterminds before replacing.
                    if has(mask, id::G05_SWARM_DOCTRINE) && !event.producer().is_none() {
                        spawn_g05_bonus_infantry(obj, event.producer(), house, slot.side(), mask);
                    }
                    if try_upgrade_mastermind(obj, house, mask) {
                        return;
                    }
                }
            }
            Category::Building => {
                if try_upgrade_psychic_tower(obj, house, mask) {
                    return;
                }
            }
            _ => {}
        }
    }

    apply_passive_modifiers(obj, cat, mask);

    // S03: Newly trained infantry start as Veterans.
    if cat == Category::Infantry && has(mask, id::S03_ELITE_DRAFT) {
        if get(obj, Prop::Rank).unwrap_or(0) < 1 {
            let _ = set(obj, Prop::Rank, 1);
        }
    }

    // G05: Every newly built vehicle spawns 2 bonus basic infantry at the factory.
    // Skip `MIND2` because `MIND` already triggered G05 above before replacement.
    if cat == Category::Vehicle
        && has(mask, id::G05_SWARM_DOCTRINE)
        && !matches_any_type(obj, &[MIND2_TYPE])
    {
        spawn_g05_bonus_infantry(obj, event.producer(), house, slot.side(), mask);
    }
}

fn spawn_g05_bonus_infantry(
    obj: Techno,
    producer: Techno,
    house: House,
    side: Side,
    mask: u64,
) {
    let anchor = if !producer.is_none() {
        get(producer, Prop::Cell).ok().map(Cell)
    } else {
        get(obj, Prop::Cell).ok().map(Cell)
    };
    if let (Some(cell), Some(inf_ty)) = (anchor, faction_basic_infantry(side)) {
        for _ in 0..2 {
            if let Some(unit) = spawn_near(cell, inf_ty, house) {
                apply_passive_modifiers(unit, Category::Infantry, mask);
                if has(mask, id::S03_ELITE_DRAFT) {
                    let _ = set(unit, Prop::Rank, 1);
                }
            }
        }
    }
}

/// Tracks captures made by non-P09 stock `MIND` units so they keep normal
/// 4..5-captive overload damage while `[CombatDamage] OverloadCount` starts at 5.
pub fn on_stock_mind_fire(event: FireEvent) {
    if event.weapon_slot() != 0 {
        return;
    }
    let shooter = event.shooter();
    let target = event.target();
    if shooter.is_none() || target.is_none() {
        return;
    }
    let Ok(house) = shooter.owner() else {
        return;
    };
    if has(state::house_mask(house), id::P09_PSYCHIC_OVERCLOCK) {
        return;
    }
    // `on_events` runs after Inviso bullet detonation, so a successful capture
    // has already transferred `target` to `house`.
    if target.owner() == Ok(house) {
        state::record_stock_mind_captive(shooter, target);
    }
}

pub fn on_killed_vehicle(event: KilledEvent) {
    handle_killed(event, true);
}

pub fn on_killed_other(event: KilledEvent) {
    handle_killed(event, false);
}

fn handle_killed(event: KilledEvent, victim_is_vehicle: bool) {
    let rec = event.0;
    let victim = event.victim();
    let victim_house = rec.house();
    let killer = event.killer();
    let pos = event.position();
    let cell = Cell::at(
        (pos[0] / 256).clamp(1, 511) as u16,
        (pos[1] / 256).clamp(1, 511) as u16,
    );

    // Estimate victim cost: prefer live type cost, else fallback by category.
    let victim_cost = victim
        .type_ref()
        .ok()
        .and_then(|ty| get(ty, Prop::Cost).ok())
        .filter(|&c| c > 0)
        .unwrap_or(if victim_is_vehicle { 800 } else { 250 }) as i32;

    // Victim-side augments: S08 (Salvage) and G02 (Rad Martyrdom).
    let victim_mask = state::house_mask(victim_house);
    if has(victim_mask, id::S08_FIELD_SALVAGE) {
        let refund = (victim_cost / 4).clamp(50, 1000);
        let _ = Action::add_money(victim_house, refund);
    }
    if victim_is_vehicle && has(victim_mask, id::G02_RAD_MARTYRDOM) {
        if let Some(wh) = first_warhead(&["RadBeamWarhead", "NUKE", "HE"]) {
            let _ = Action::detonate_warhead(cell, wh, 180);
            if let Some(anim) = first_anim(&["RING1", "TWLT070", "S_BANG48"]) {
                let _ = Action::spawn_anim(cell, anim);
            }
        }
    }

    // Killer-side augments: G01 (Blood Bounty) and P06 (Terror Drone Infection).
    if killer.is_none() {
        return;
    }
    let Ok(killer_house) = killer.owner() else {
        return;
    };
    if killer_house == victim_house {
        return;
    }
    let killer_mask = state::house_mask(killer_house);
    if has(killer_mask, id::G01_BLOOD_BOUNTY) {
        let bounty = (victim_cost / 5).clamp(40, 800);
        let _ = Action::add_money(killer_house, bounty);
        if let Ok(strength) = get(killer, Prop::Strength) {
            let heal_amt = ((strength / 4).max(20)) as i32;
            let _ = Action::heal(killer, heal_amt);
        }
    }
    if victim_is_vehicle && has(killer_mask, id::P06_DRONE_INFECTION) && random(0, 1) == 1 {
        if let Ok(drone_ty) = TypeRef::techno_type("DRON") {
            if let Some(drone) = spawn_near(cell, drone_ty, killer_house) {
                apply_passive_modifiers(drone, Category::Vehicle, killer_mask);
            }
        }
    }
}

pub fn on_take_damage_berserk(event: TakeDamageEvent) {
    let unit = event.victim();
    let Ok(house) = unit.owner() else {
        return;
    };
    let mask = state::house_mask(house);
    if mask == 0 {
        return;
    }

    // G04: Reactive Armor — reflect 25% of damage received back to enemy attacker.
    if has(mask, id::G04_REACTIVE_ARMOR) {
        let attacker = event.attacker();
        let dmg = event.damage();
        if !attacker.is_none() && dmg >= 8 {
            if let Ok(att_house) = attacker.owner() {
                if att_house != house {
                    let reflect_id = lookup(NameKind::Warhead, HEX_REFLECT_WH).unwrap_or(-2);
                    if event.warhead() != reflect_id {
                        if let Ok(wh) = TypeRef::warhead(HEX_REFLECT_WH) {
                            let reflect = ((dmg / 4).clamp(4, 250)) as i32;
                            let _ = Action::damage(attacker, reflect, wh);
                        }
                    }
                }
            }
        }
    }

    // P07: Berserker Blood — empower unit below 50% HP.
    if !has(mask, id::P07_BERSERKER_BLOOD) {
        return;
    }
    let Ok(hp_pct) = get(unit, Prop::HealthPercent) else {
        return;
    };
    if hp_pct >= 50 || hp_pct <= 0 {
        return;
    }
    let _ = Modifier::new(
        unit,
        Prop::FirepowerMultiplier,
        ModifierOp::Multiply,
        fixed(1.60),
        -1,
        0,
        GRP_P07_FIRE,
    );
    let _ = Modifier::new(
        unit,
        Prop::ROFMultiplier,
        ModifierOp::Multiply,
        fixed(0.71),
        -1,
        0,
        GRP_P07_ROF,
    );
    let _ = Modifier::new(
        unit,
        Prop::SpeedMultiplier,
        ModifierOp::Multiply,
        fixed(1.30),
        -1,
        0,
        GRP_P07_SPEED,
    );
    let _ = Modifier::new(
        unit,
        Prop::TintColor,
        ModifierOp::Override,
        0xFF3333,
        -1,
        0,
        GRP_P07_TINT,
    );
    state::track_berserk(unit);
}

// ------------------------------------------------------- Synchronous decides

/// P03 (Second Wind) lethal-hit intercept.
pub fn decide_take_damage(mut d: TakeDamageDecision) {
    let dmg = d.previous();
    if dmg <= 0 {
        return;
    }
    let victim = d.victim();
    let Ok(house) = victim.owner() else {
        return;
    };
    let mask = state::house_mask(house);
    if !has(mask, id::P03_SECOND_WIND) {
        return;
    }
    let Ok(hp) = get(victim, Prop::Health) else {
        return;
    };
    if dmg < hp {
        return;
    }
    // Already queued this frame (multi-hit burst) or unused so far: clamp to 1 HP!
    if state::second_wind_contains(victim) {
        d.set_result((hp - 1).max(0));
        return;
    }
    if SECOND_WIND_USED.get(victim) == Ok(0) {
        d.set_result((hp - 1).max(0));
        state::queue_second_wind(victim);
    }
}

/// P02 (Double Salvo), P10 (Iron Tide: APOC/ZEP), and P11 (Prism Matrix: SREF/ATESLA)
/// duplicate primary projectiles cleanly; stacking two grants a 3-shot burst.
pub fn decide_fire(mut d: FireDecision) {
    if d.slot() != 0 {
        return;
    }
    let shooter = d.shooter();
    let Ok(house) = shooter.owner() else {
        return;
    };
    let mask = state::house_mask(house);
    if mask == 0 {
        return;
    }
    let mut extra = 0u8;
    if has(mask, id::P02_DOUBLE_SALVO) && object_category(shooter) == Some(Category::Vehicle) {
        extra += 1;
    }
    if has(mask, id::P10_IRON_TIDE) && matches_any_type(shooter, SOVIET_SALVO) {
        extra += 1;
    }
    if has(mask, id::P11_PRISM_MATRIX) && matches_any_type(shooter, ALLIED_PRISM_DOUBLE) {
        extra += 1;
    }
    if extra == 0 {
        return;
    }
    let Some(first) = d.previous_entry(0) else {
        return;
    };
    let mut second = first;
    second.origin[0] = second.origin[0].saturating_add(48);
    second.origin[2] = second.origin[2].saturating_add(24);
    if extra >= 2 {
        let mut third = first;
        third.origin[0] = third.origin[0].saturating_sub(48);
        third.origin[2] = third.origin[2].saturating_add(24);
        let _ = d.set_plan(&[first, second, third]);
    } else {
        let _ = d.set_plan(&[first, second]);
    }
}

/// Drains queued Second Wind activations right away (runs every frame when non-empty).
pub fn flush_second_wind() {
    state::drain_second_wind(|unit| {
        if SECOND_WIND_USED.get(unit) != Ok(0) {
            return;
        }
        if SECOND_WIND_USED.set(unit, 1).is_err() {
            return;
        }
        let _ = Modifier::new(
            unit,
            Prop::ArmorMultiplier,
            ModifierOp::Multiply,
            fixed(2.0),
            60,
            0,
            GRP_P03_ARMOR,
        );
        let _ = Modifier::new(
            unit,
            Prop::ROFMultiplier,
            ModifierOp::Multiply,
            fixed(0.67),
            60,
            0,
            GRP_P03_ROF,
        );
        let _ = Modifier::new(
            unit,
            Prop::TintColor,
            ModifierOp::Override,
            0xFFD700,
            60,
            0,
            GRP_P03_TINT,
        );
        if let Some(anim) = first_anim(&["IRONFX", "CHRONOAR", "TWLT036"]) {
            let _ = Action::spawn_anim(unit, anim);
        }
    });
}

// ------------------------------------------------------------ Periodic ticks

/// Runs once per second (`frame % 15 == 0`) for timed augment effects.
pub fn tick_periodic(now: i32) {
    // Strip P07 Berserker Blood modifiers from units healed back >= 50% HP.
    state::retain_berserk(|unit| match get(unit, Prop::HealthPercent) {
        Ok(pct) if pct > 0 && pct < 50 => true,
        Ok(_) => {
            let _ = Action::remove_modifiers(unit, GRP_P07_FIRE, None);
            let _ = Action::remove_modifiers(unit, GRP_P07_ROF, None);
            let _ = Action::remove_modifiers(unit, GRP_P07_SPEED, None);
            let _ = Action::remove_modifiers(unit, GRP_P07_TINT, None);
            false
        }
        Err(_) => false,
    });

    // Apply normal 4..5-captive overload damage to non-P09 stock `MIND` units.
    tick_stock_mind_overload(now);

    for slot in state::active_slots() {
        let house = slot.house();
        let mask = slot.mask();
        if mask == 0 || get(house, Prop::IsDefeated) == Ok(1) {
            continue;
        }

        // P09: Catch any straggler YURI / YURIPR / MIND / YAPSYT (e.g. Cloning Vat
        // clones or units just unloaded from transports / bridges) and keep YURIPR
        // BuildLimit=1 synced while `YURIPR2` is alive.
        if has(mask, id::P09_PSYCHIC_OVERCLOCK) {
            upgrade_existing_psychic_assets(house, mask);
        }

        // S01: +$300 every 30s (450 frames).
        if has(mask, id::S01_WAR_BONDS) && now - slot.last_subsidy.load(Relaxed) >= 450 {
            slot.last_subsidy.store(now, Relaxed);
            let _ = Action::add_money(house, 300);
        }

        // S04: Heal buildings 3% every 5s (75 frames).
        if has(mask, id::S04_IRON_BASTION) && now - slot.last_building_heal.load(Relaxed) >= 75 {
            slot.last_building_heal.store(now, Relaxed);
            heal_buildings(house);
        }

        // G06: Recharge free Iron Curtain every 3 min (2700 frames).
        if has(mask, id::G06_IRON_SUPPORT) && now - slot.last_iron.load(Relaxed) >= 2700 {
            slot.last_iron.store(now, Relaxed);
            grant_super_weapon_any(house, &["IronCurtainSpecial", "ForceShieldSpecial"]);
        }

        // G08: Elite 5-man infantry drop every 60s (900 frames).
        if has(mask, id::G08_ELITE_PARADROP) && now - slot.last_paradrop.load(Relaxed) >= 900 {
            slot.last_paradrop.store(now, Relaxed);
            spawn_elite_paradrop(slot);
        }

        // P04: Precision orbital strike on visible enemy mobile units every 60s (900 frames).
        if has(mask, id::P04_ORBITAL_STRIKE) && now - slot.last_orbital.load(Relaxed) >= 900 {
            if run_orbital_strike(house) {
                slot.last_orbital.store(now, Relaxed);
            } else {
                // Retry in 10s (150 frames) once enemy mobile units enter vision.
                slot.last_orbital.store(now - 750, Relaxed);
            }
        }

        // P10: Iron Tide — Soviet heavy armor regenerates 5% HP every 4s (60 frames).
        if has(mask, id::P10_IRON_TIDE) && now - slot.last_iron_tide_heal.load(Relaxed) >= 60 {
            slot.last_iron_tide_heal.store(now, Relaxed);
            heal_soviet_heavy(house);
        }
    }
}

// ------------------------------------------------------------ Helpers

fn has(mask: u64, aug_id: u8) -> bool {
    (mask & augment_bit(aug_id)) != 0
}

fn matches_any_type(obj: Techno, names: &[&str]) -> bool {
    let Ok(obj_ty) = obj.type_ref() else {
        return false;
    };
    for &name in names {
        if TypeRef::techno_type(name) == Ok(obj_ty) {
            return true;
        }
    }
    false
}

fn c4_warhead_type() -> Option<TypeRef> {
    let mut buf = [0u8; 48];
    if let Ok(name) = Rules::get("CombatDamage", "C4Warhead", &mut buf) {
        if let Ok(ty) = TypeRef::warhead(name.trim_ascii()) {
            return Some(ty);
        }
    }
    first_warhead(&["Super", "C4Warhead", "HE"])
}

fn tick_stock_mind_overload(now: i32) {
    let c4 = c4_warhead_type();
    state::tick_stock_minds(
        now,
        |mind| {
            let owner = mind.owner().ok()?;
            if has(state::house_mask(owner), id::P09_PSYCHIC_OVERCLOCK) {
                return None;
            }
            if !matches_any_type(mind, &["MIND"]) {
                return None;
            }
            Some(owner)
        },
        |owner, victim| victim.owner() == Ok(owner),
        |mind| {
            if let Some(wh) = c4 {
                let _ = Action::damage(mind, 50, wh);
            }
        },
    );
}

fn sync_yuripr_build_limit(house: House) {
    let (Ok(yuripr_ty), Ok(yuripr2_ty)) = (
        TypeRef::techno_type("YURIPR"),
        TypeRef::techno_type(YURIPR2_TYPE),
    ) else {
        return;
    };
    let owns_prime = house_owns_type(house, yuripr2_ty);
    let _ = Action::allow_type(house, yuripr_ty, !owns_prime);
}

fn preserve_unit_state(new_unit: Techno, rank: i64, hp: Option<i64>, facing: Option<i64>) {
    if rank > 0 {
        let _ = set(new_unit, Prop::Rank, rank);
    }
    if let Some(h) = hp {
        if h > 0 {
            let max_hp = get(new_unit, Prop::Strength).unwrap_or(h);
            let _ = new_unit.set_health(h.min(max_hp).max(1));
        }
    }
    if let Some(f) = facing {
        let _ = Action::set_facing(new_unit, (f & 0xFF) as u8);
    }
}

fn house_owns_type(house: House, target_ty: TypeRef) -> bool {
    Find::objects()
        .owned_by(house)
        .of_type(target_ty)
        .where_prop(Prop::OnMap, Op::Eq, 1)
        .first()
        != NO_HANDLE
}

/// Replaces `YURI` -> `YURI2` or `YURIPR` -> `YURIPR2` in-place.
/// Returns `true` if `obj` was consumed (replaced or refunded duplicate `YURIPR`).
fn try_upgrade_yuri_unit(obj: Techno, house: House, mask: u64) -> bool {
    // Never touch in-limbo objects (e.g. currently under production in a factory).
    if get(obj, Prop::OnMap) != Ok(1) {
        return false;
    }
    let Ok(ty) = obj.type_ref() else {
        return false;
    };
    let is_yuri = TypeRef::techno_type("YURI") == Ok(ty);
    let is_yuripr = !is_yuri && TypeRef::techno_type("YURIPR") == Ok(ty);
    if !is_yuri && !is_yuripr {
        return false;
    }
    // Wait until unloaded from transports and off bridges before replacing.
    if get(obj, Prop::Transport).unwrap_or(NO_HANDLE) != NO_HANDLE
        || get(obj, Prop::OnBridge).unwrap_or(0) != 0
    {
        return false;
    }
    let dst_name = if is_yuri { YURI2_TYPE } else { YURIPR2_TYPE };
    let Ok(dst_ty) = TypeRef::techno_type(dst_name) else {
        return false;
    };

    // Enforce BuildLimit=1 for Yuri Prime even across the YURIPR -> YURIPR2 rename.
    if is_yuripr && house_owns_type(house, dst_ty) {
        let refund = get(ty, Prop::Cost).unwrap_or(1500).max(500) as i32;
        let _ = Action::add_money(house, refund);
        let _ = Action::remove(obj);
        sync_yuripr_build_limit(house);
        return true;
    }

    let Ok(cell_raw) = get(obj, Prop::Cell) else {
        return false;
    };
    let cell = Cell(cell_raw);
    if cell.x() == 0 && cell.y() == 0 {
        return false;
    }
    let rank = get(obj, Prop::Rank).unwrap_or(0);
    let hp = get(obj, Prop::Health).ok();
    let facing = get(obj, Prop::Facing).ok();
    let upgraded = Action::create_object(cell, dst_ty, house)
        .ok()
        .or_else(|| spawn_near(cell, dst_ty, house));
    if let Some(new_unit) = upgraded {
        preserve_unit_state(new_unit, rank, hp, facing);
        apply_passive_modifiers(new_unit, Category::Infantry, mask);
        let _ = Modifier::new(
            new_unit,
            Prop::TintColor,
            ModifierOp::Override,
            0xC850FF,
            45,
            0,
            GRP_PICK_FLASH,
        );
        let _ = Action::remove(obj);
        if is_yuripr {
            sync_yuripr_build_limit(house);
        }
        return true;
    }
    false
}

/// Replaces stock `MIND` -> `MIND2` (5 safe pips, zero overload VFX at 1..5
/// captives, native overload at 6+).
fn try_upgrade_mastermind(obj: Techno, house: House, mask: u64) -> bool {
    // Never touch in-limbo factory products (removing them freezes sidebar production!).
    if get(obj, Prop::OnMap) != Ok(1) {
        return false;
    }
    let Ok(ty) = obj.type_ref() else {
        return false;
    };
    if TypeRef::techno_type("MIND") != Ok(ty) {
        return false;
    }
    if get(obj, Prop::Transport).unwrap_or(NO_HANDLE) != NO_HANDLE
        || get(obj, Prop::OnBridge).unwrap_or(0) != 0
    {
        return false;
    }
    let Ok(dst_ty) = TypeRef::techno_type(MIND2_TYPE) else {
        return false;
    };
    let Ok(cell_raw) = get(obj, Prop::Cell) else {
        return false;
    };
    let cell = Cell(cell_raw);
    if cell.x() == 0 && cell.y() == 0 {
        return false;
    }
    let rank = get(obj, Prop::Rank).unwrap_or(0);
    let hp = get(obj, Prop::Health).ok();
    let facing = get(obj, Prop::Facing).ok();

    // Remove first so `MIND2` spawns cleanly on the exact same cell.
    let _ = Action::remove(obj);
    let upgraded = Action::create_object(cell, dst_ty, house)
        .ok()
        .or_else(|| spawn_near(cell, dst_ty, house));
    if let Some(new_unit) = upgraded {
        preserve_unit_state(new_unit, rank, hp, facing);
        apply_passive_modifiers(new_unit, Category::Vehicle, mask);
        let _ = Modifier::new(
            new_unit,
            Prop::TintColor,
            ModifierOp::Override,
            0xC850FF,
            45,
            0,
            GRP_PICK_FLASH,
        );
        return true;
    }
    // Safety fallback: restore original `MIND` if `MIND2` could not be placed.
    if let Some(restored) = Action::create_object(cell, ty, house)
        .ok()
        .or_else(|| spawn_near(cell, ty, house))
    {
        preserve_unit_state(restored, rank, hp, facing);
        apply_passive_modifiers(restored, Category::Vehicle, mask);
    }
    false
}

/// Replaces stock Psychic Tower `YAPSYT` -> `YAPSYT2` (doubled 6-target control).
fn try_upgrade_psychic_tower(obj: Techno, house: House, mask: u64) -> bool {
    // Never touch in-limbo factory products or buildings still playing buildup.
    if get(obj, Prop::OnMap) != Ok(1) || get(obj, Prop::UnderConstruction).unwrap_or(0) != 0 {
        return false;
    }
    let Ok(ty) = obj.type_ref() else {
        return false;
    };
    if TypeRef::techno_type("YAPSYT") != Ok(ty) {
        return false;
    }
    let Ok(dst_ty) = TypeRef::techno_type(YAPSYT2_TYPE) else {
        return false;
    };
    let Ok(cell_raw) = get(obj, Prop::Cell) else {
        return false;
    };
    let cell = Cell(cell_raw);
    if cell.x() == 0 && cell.y() == 0 {
        return false;
    }
    let rank = get(obj, Prop::Rank).unwrap_or(0);
    let hp = get(obj, Prop::Health).ok();
    let online = get(obj, Prop::Online).unwrap_or(1) != 0;

    // Remove first to vacate the exact 2x2 foundation, then place `YAPSYT2` on it.
    let _ = Action::remove(obj);
    if let Ok(new_tower) = Action::create_object(cell, dst_ty, house) {
        preserve_unit_state(new_tower, rank, hp, None);
        if !online {
            let _ = new_tower.set_online(false);
        }
        apply_passive_modifiers(new_tower, Category::Building, mask);
        let _ = Modifier::new(
            new_tower,
            Prop::TintColor,
            ModifierOp::Override,
            0xC850FF,
            45,
            0,
            GRP_PICK_FLASH,
        );
        return true;
    }
    // Safety fallback: restore original `YAPSYT` at the exact same footprint.
    if let Ok(restored) = Action::create_object(cell, ty, house) {
        preserve_unit_state(restored, rank, hp, None);
        if !online {
            let _ = restored.set_online(false);
        }
        apply_passive_modifiers(restored, Category::Building, mask);
    }
    false
}

fn collect_owned_of_type(house: House, ty: TypeRef, out: &mut [i64; 32]) -> usize {
    let mut count = 0usize;
    let mut after = 0;
    for _ in 0..4 {
        let Ok((n, next)) = Find::objects()
            .owned_by(house)
            .of_type(ty)
            .where_prop(Prop::OnMap, Op::Eq, 1)
            .page(&mut out[count..], after)
        else {
            break;
        };
        count += n;
        if next == 0 || count >= out.len() {
            break;
        }
        after = next;
    }
    count
}

fn upgrade_existing_psychic_assets(house: House, mask: u64) {
    let mut buf = [NO_HANDLE; 32];
    for name in ["YURI", "YURIPR"] {
        if let Ok(ty) = TypeRef::techno_type(name) {
            let n = collect_owned_of_type(house, ty, &mut buf);
            for &raw in &buf[..n] {
                let _ = try_upgrade_yuri_unit(Techno(raw), house, mask);
            }
        }
    }
    if let Ok(ty) = TypeRef::techno_type("MIND") {
        let n = collect_owned_of_type(house, ty, &mut buf);
        for &raw in &buf[..n] {
            let _ = try_upgrade_mastermind(Techno(raw), house, mask);
        }
    }
    if let Ok(ty) = TypeRef::techno_type("YAPSYT") {
        let n = collect_owned_of_type(house, ty, &mut buf);
        for &raw in &buf[..n] {
            let _ = try_upgrade_psychic_tower(Techno(raw), house, mask);
        }
    }
    sync_yuripr_build_limit(house);
}

fn heal_soviet_heavy(house: House) {
    let mut buf = [0i64; 64];
    let mut after = 0;
    for _ in 0..6 {
        let Ok((n, next)) = Find::objects()
            .owned_by(house)
            .where_prop(Prop::HealthPercent, Op::Lt, 100)
            .page(&mut buf, after)
        else {
            break;
        };
        for &raw in &buf[..n] {
            let obj = Techno(raw);
            if matches_any_type(obj, SOVIET_HEAVY) {
                if let Ok(strength) = get(obj, Prop::Strength) {
                    let amount = ((strength * 5) / 100).max(15) as i32;
                    let _ = Action::heal(obj, amount);
                }
            }
        }
        if next == 0 {
            break;
        }
        after = next;
    }
}

fn object_category(obj: Techno) -> Option<Category> {
    match get(obj, Prop::Category).ok()? {
        0 => Some(Category::Infantry),
        1 => Some(Category::Vehicle),
        2 => Some(Category::Aircraft),
        3 => Some(Category::Building),
        _ => None,
    }
}

fn promote_existing_units(house: House, limit: usize) {
    let mut buf = [0i64; 64];
    let mut promoted = 0usize;
    let mut after = 0;
    while promoted < limit {
        let Ok((n, next)) = Find::objects().owned_by(house).page(&mut buf, after) else {
            break;
        };
        for &raw in &buf[..n] {
            if promoted >= limit {
                break;
            }
            let obj = Techno(raw);
            let Some(cat) = object_category(obj) else {
                continue;
            };
            if cat == Category::Building {
                continue;
            }
            let rank = get(obj, Prop::Rank).unwrap_or(0);
            if rank < 2 && set(obj, Prop::Rank, rank + 1).is_ok() {
                promoted += 1;
            }
        }
        if next == 0 {
            break;
        }
        after = next;
    }
}

fn heal_buildings(house: House) {
    let mut buf = [0i64; 64];
    let mut after = 0;
    for _ in 0..4 {
        let Ok((n, next)) = Find::objects()
            .owned_by(house)
            .where_prop(Prop::Category, Op::Eq, Category::Building as i64)
            .where_prop(Prop::HealthPercent, Op::Lt, 100)
            .page(&mut buf, after)
        else {
            break;
        };
        for &raw in &buf[..n] {
            let b = Techno(raw);
            if let Ok(strength) = get(b, Prop::Strength) {
                let amount = ((strength * 3) / 100).max(10) as i32;
                let _ = Action::heal(b, amount);
            }
        }
        if next == 0 {
            break;
        }
        after = next;
    }
}

fn spawn_elite_paradrop(slot: &HouseSlot) {
    let house = slot.house();
    let Some(inf_ty) = faction_elite_infantry(slot.side()) else {
        return;
    };
    let mask = slot.mask();
    let anim = first_anim(&["PARACH", "WARPOUT", "CHRONOAR", "TWLT036"]);
    let mut spawned = 0u8;
    let mut last_cell = Cell(NO_HANDLE);
    for _ in 0..5 {
        if let Some((unit, cell)) = spawn_unit_for_house(house, inf_ty, false) {
            let _ = set(unit, Prop::Rank, 2);
            apply_passive_modifiers(unit, Category::Infantry, mask);
            if let Some(a) = anim {
                let _ = Action::spawn_anim(unit, a);
            }
            spawned += 1;
            last_cell = cell;
        }
    }
    if spawned > 0 {
        notify_spawn(slot, id::G08_ELITE_PARADROP, spawned, last_cell);
    }
}

fn spawn_chrono_vanguard(slot: &HouseSlot) {
    let house = slot.house();
    let roster = faction_chrono_vanguard(slot.side());
    let mask = slot.mask();
    let anim = first_anim(&["WARPOUT", "CHRONOAR", "TWLT070"]);
    let mut spawned = 0u8;
    let mut last_cell = Cell(NO_HANDLE);
    for tank_opt in roster {
        let Some(tank_ty) = tank_opt else {
            continue;
        };
        if let Some((tank, cell)) = spawn_unit_for_house(house, tank_ty, true) {
            let _ = set(tank, Prop::Rank, 2);
            apply_passive_modifiers(tank, Category::Vehicle, mask);
            // Bright cyan chrono arrival highlight so the player spots them immediately.
            let _ = Modifier::new(
                tank,
                Prop::TintColor,
                ModifierOp::Override,
                0x40F0FF,
                90,
                0,
                GRP_PICK_FLASH,
            );
            if let Some(a) = anim {
                let _ = Action::spawn_anim(tank, a);
            }
            spawned += 1;
            last_cell = cell;
        }
    }

    if spawned > 0 {
        let mut msg = Line::<160>::new();
        msg.text("【海克斯】超时空奇袭：已召唤 ")
            .num(i64::from(spawned))
            .text(" 辆满星重装单位 @ (")
            .num(i64::from(last_cell.x()))
            .text(", ")
            .num(i64::from(last_cell.y()))
            .text(")");
        log(msg.as_str());
        notify_spawn(slot, id::P05_CHRONO_VANGUARD, spawned, last_cell);
    } else {
        // Emergency fallback if zero passable land cells exist anywhere around the player.
        let _ = Action::add_money(house, 3500);
        log("【海克斯】超时空奇袭：未找到可通行陆地格，已自动折算 $3500 应急资金。");
    }
}

fn notify_spawn(slot: &HouseSlot, aug_id: u8, count: u8, cell: Cell) {
    if !slot.is_human() || cell.is_none() {
        return;
    }
    let cx = cell.x();
    let cy = cell.y();
    let payload = [
        aug_id,
        count,
        (cx & 0xFF) as u8,
        (cx >> 8) as u8,
        (cy & 0xFF) as u8,
        (cy >> 8) as u8,
    ];
    let _ = HEX_SPAWN.send(slot.house(), &payload);
}

/// Precision anti-army orbital strike: locks onto up to 3 distinct visible enemy
/// mobile units (never targets buildings/ConYards, never double-stacks the same cell).
/// Returns `true` if at least 1 strike fired.
fn run_orbital_strike(house: House) -> bool {
    let Some(wh) = first_warhead(&[HEX_ORBITAL_WH, "AP", "SA"]) else {
        return false;
    };
    let anim = first_anim(&["TWLT036", "S_BANG48", "FIRE01"]);

    // Collect distinct, well-separated enemy mobile unit cells in vision.
    let mut targets = [Cell(NO_HANDLE); 24];
    let mut tcount = 0usize;
    let mut buf = [0i64; 64];
    let mut after = 0;
    for _ in 0..4 {
        let Ok((n, next)) = Find::objects()
            .seen_by(house)
            .where_prop(Prop::Relation, Op::Eq, Relation::Enemy as i64)
            .page(&mut buf, after)
        else {
            break;
        };
        for &raw in &buf[..n] {
            if tcount >= targets.len() {
                break;
            }
            let obj = Techno(raw);
            // Strictly skip buildings so orbital strikes can never snipe ConYards or bases.
            let Some(cat) = object_category(obj) else {
                continue;
            };
            if cat == Category::Building {
                continue;
            }
            let Ok(cell_raw) = get(obj, Prop::Cell) else {
                continue;
            };
            let cell = Cell(cell_raw);
            if cell.is_none() {
                continue;
            }
            // Enforce >= 2-cell spacing between candidate cells so blasts don't stack.
            let mut too_close = false;
            for &prev in &targets[..tcount] {
                let dx = (i32::from(prev.x()) - i32::from(cell.x())).abs();
                let dy = (i32::from(prev.y()) - i32::from(cell.y())).abs();
                if dx <= 2 && dy <= 2 {
                    too_close = true;
                    break;
                }
            }
            if !too_close {
                targets[tcount] = cell;
                tcount += 1;
            }
        }
        if next == 0 || tcount >= targets.len() {
            break;
        }
        after = next;
    }

    if tcount == 0 {
        return false;
    }

    // Strike up to 3 distinct targets without replacement.
    let strikes = tcount.min(3);
    for _ in 0..strikes {
        let idx = random(0, (tcount - 1) as i32) as usize;
        let pick = targets[idx];
        tcount -= 1;
        targets[idx] = targets[tcount];
        if let Some(a) = anim {
            let _ = Action::spawn_anim(pick, a);
        }
        let _ = Action::detonate_warhead(pick, wh, 150);
    }
    true
}

fn push_unique_anchor(anchors: &mut [Cell; 12], count: &mut usize, cell: Cell) {
    if *count >= anchors.len() || cell.is_none() {
        return;
    }
    let cx = cell.x();
    let cy = cell.y();
    if cx == 0 || cy == 0 {
        return;
    }
    for &existing in &anchors[..*count] {
        let dx = i32::from(existing.x()) - i32::from(cx);
        let dy = i32::from(existing.y()) - i32::from(cy);
        if dx.abs() <= 2 && dy.abs() <= 2 {
            return;
        }
    }
    anchors[*count] = cell;
    *count += 1;
}

fn is_land_combat_vehicle(obj: Techno) -> bool {
    let Ok(ty_raw) = get(obj, Prop::Type) else {
        return false;
    };
    let ty = TypeRef(ty_raw);
    let mut name_buf = [0u8; 64];
    let Ok(ty_name) = vera20k_sdk::name_of(NameKind::TechnoType, ty.id(), &mut name_buf) else {
        return false;
    };
    let mut val_buf = [0u8; 32];
    for key in ["Naval", "Harvester", "ResourceGatherer"] {
        if let Ok(v) = Rules::get(ty_name, key, &mut val_buf) {
            let b = v.trim_ascii().as_bytes();
            if matches!(b.first(), Some(b'y' | b'Y' | b't' | b'T' | b'1')) {
                return false;
            }
        }
    }
    true
}

fn collect_spawn_anchors(house: House, prefer_frontline: bool, out: &mut [Cell; 12]) -> usize {
    let mut count = 0usize;

    // 1. Land combat vehicles (frontline spearhead) when requested.
    if prefer_frontline {
        let mut buf = [0i64; 32];
        if let Ok((n, _)) = Find::objects()
            .owned_by(house)
            .where_prop(Prop::Category, Op::Eq, Category::Vehicle as i64)
            .page(&mut buf, 0)
        {
            for &raw in buf[..n].iter().rev() {
                if count >= 4 {
                    break;
                }
                let obj = Techno(raw);
                if is_land_combat_vehicle(obj) {
                    if let Ok(c) = get(obj, Prop::Cell) {
                        push_unique_anchor(out, &mut count, Cell(c));
                    }
                }
            }
        }
    }

    // 2. Production factories & Construction Yards (War Factory, Barracks, ConYard).
    const PRIORITY_BUILDINGS: [&str; 9] = [
        "GAWEAP", "NAWEAP", "YAWEAP",
        "GAPILE", "NAHAND", "YABRCK",
        "GACNST", "NACNST", "YACNST",
    ];
    for bname in PRIORITY_BUILDINGS {
        if count >= out.len() {
            break;
        }
        if let Ok(ty) = TypeRef::techno_type(bname) {
            let obj = Find::objects().owned_by(house).of_type(ty).first();
            if obj != NO_HANDLE {
                if let Ok(c) = get(Techno(obj), Prop::Cell) {
                    push_unique_anchor(out, &mut count, Cell(c));
                }
            }
        }
    }

    // 3. Any other owned buildings.
    let mut buf = [0i64; 32];
    if count < out.len() {
        if let Ok((n, _)) = Find::objects()
            .owned_by(house)
            .where_prop(Prop::Category, Op::Eq, Category::Building as i64)
            .page(&mut buf, 0)
        {
            for &raw in &buf[..n] {
                if count >= out.len() {
                    break;
                }
                if let Ok(c) = get(Techno(raw), Prop::Cell) {
                    push_unique_anchor(out, &mut count, Cell(c));
                }
            }
        }
    }

    // 4. Fallback: any owned object at all (e.g., undeployed MCV or infantry).
    if count < out.len() {
        if let Ok((n, _)) = Find::objects().owned_by(house).page(&mut buf, 0) {
            for &raw in &buf[..n] {
                if count >= out.len() {
                    break;
                }
                if let Ok(c) = get(Techno(raw), Prop::Cell) {
                    push_unique_anchor(out, &mut count, Cell(c));
                }
            }
        }
    }
    count
}

fn spawn_unit_for_house(
    house: House,
    kind: TypeRef,
    prefer_frontline: bool,
) -> Option<(Techno, Cell)> {
    let mut anchors = [Cell(NO_HANDLE); 12];
    let n = collect_spawn_anchors(house, prefer_frontline, &mut anchors);
    for &anchor in &anchors[..n] {
        if let Some(res) = spawn_near_wide(anchor, kind, house) {
            return Some(res);
        }
    }
    None
}

/// Searches concentric rings (`r = 1..=14`) around `center` so large 4x4/5x3
/// bases, cliffs, ore fields or tight alleys never block reinforcement drops.
fn spawn_near_wide(center: Cell, kind: TypeRef, house: House) -> Option<(Techno, Cell)> {
    let cx = i32::from(center.x());
    let cy = i32::from(center.y());

    for r in 1..=14i32 {
        if budget_left() < 80_000 {
            return None;
        }
        // Check perimeter of square ring at Chebyshev distance `r`.
        for dx in -r..=r {
            for dy in [-r, r] {
                let nx = cx + dx;
                let ny = cy + dy;
                if nx < 2 || ny < 2 || nx > 509 || ny > 509 {
                    continue;
                }
                let cell = Cell::at(nx as u16, ny as u16);
                if let Ok(unit) = Action::create_object(cell, kind, house) {
                    return Some((unit, cell));
                }
            }
        }
        for dy in -(r - 1)..=(r - 1) {
            for dx in [-r, r] {
                let nx = cx + dx;
                let ny = cy + dy;
                if nx < 2 || ny < 2 || nx > 509 || ny > 509 {
                    continue;
                }
                let cell = Cell::at(nx as u16, ny as u16);
                if let Ok(unit) = Action::create_object(cell, kind, house) {
                    return Some((unit, cell));
                }
            }
        }
    }
    None
}

/// Compact local spawn around a unit's cell (used by Swarm Doctrine / Drone Infection).
fn spawn_near(center: Cell, kind: TypeRef, house: House) -> Option<Techno> {
    spawn_near_wide(center, kind, house).map(|(u, _)| u)
}

fn grant_super_weapon_any(house: House, names: &[&str]) {
    for &name in names {
        if let Ok(sw) = TypeRef::super_weapon(name) {
            if Action::one_time_super_weapon(house, sw).is_ok() {
                let _ = Action::super_weapon_set_charge(house, sw, 100);
                return;
            }
        }
    }
}

fn first_warhead(names: &[&str]) -> Option<TypeRef> {
    for &name in names {
        if let Ok(wh) = TypeRef::warhead(name) {
            return Some(wh);
        }
    }
    None
}

fn first_anim(names: &[&str]) -> Option<i32> {
    for &name in names {
        if let Ok(id) = anim_id(name) {
            return Some(id);
        }
    }
    None
}

fn faction_basic_infantry(side: Side) -> Option<TypeRef> {
    let list = match side {
        Side::Allied => &["E1", "E2"][..],
        Side::Soviet => &["E2", "E1"][..],
        Side::Yuri => &["INIT", "E1"][..],
    };
    first_techno(list)
}

fn faction_elite_infantry(side: Side) -> Option<TypeRef> {
    let list = match side {
        Side::Allied => &["GGI", "E1"][..],
        Side::Soviet => &["FLAKT", "SHK", "E2"][..],
        Side::Yuri => &["BRUTE", "INIT"][..],
    };
    first_techno(list)
}

fn faction_scout(side: Side) -> Option<TypeRef> {
    let list = match side {
        Side::Allied => &["FV", "MTNK"][..],
        Side::Soviet => &["HTK", "HTNK"][..],
        Side::Yuri => &["LTNK", "HTK"][..],
    };
    first_techno(list)
}

fn faction_chrono_vanguard(side: Side) -> [Option<TypeRef>; 2] {
    match side {
        Side::Allied => [
            first_techno(&["SREF", "MGTK", "MTNK"]),
            first_techno(&["SREF", "MGTK", "MTNK"]),
        ],
        Side::Soviet => [
            first_techno(&["APOC", "HTNK"]),
            first_techno(&["APOC", "HTNK"]),
        ],
        Side::Yuri => [
            first_techno(&["YTNK", "LTNK"]),
            first_techno(&["TELE", "YTNK", "LTNK"]),
        ],
    }
}

fn first_techno(names: &[&str]) -> Option<TypeRef> {
    for &name in names {
        if let Ok(ty) = TypeRef::techno_type(name) {
            return Some(ty);
        }
    }
    None
}
