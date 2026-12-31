//! Implementations of all 38 Hextech Augments across:
//! - On-pick immediate effects & retro-applied modifiers
//! - `Birth` passive modifiers & bonus spawns
//! - `Killed` reactive effects (salvage, bounty/heal, rad martyrdom, drone infection, kill frenzy)
//! - `TakeDamage` reactive effects (Reactive Armor, Berserker Blood) & `Promoted` (Veteran Cradle)
//! - Synchronous `TakeDamage` decision (crits, Giant Slayer, Armor Piercer, Collector, Second Wind)
//!   and `Fire` decision (Double Salvo)
//! - Periodic ticks (war bonds, building/vehicle regen, iron curtain, paradrop, orbital strike,
//!   secret tech expiry, faction upgrades)

use core::sync::atomic::{AtomicI64, AtomicU32, Ordering::Relaxed};

use hextech_data::{AugmentMask, Line, Tier, by_id, id};
use vera20k_sdk::prelude::*;
use vera20k_sdk::{NO_HANDLE, PromotedEvent, get, lookup, set};

use crate::effects_b2;
pub use crate::effects_b2::{house_owns_shipyard, is_house_behind_fast};
use crate::effects_b3;
use crate::rules_patch::{
    HEX_BURST_WH, HEX_CHAIN_WH, HEX_ORBITAL_WH, HEX_RAD_DEATH_WH, HEX_REFLECT_WH, MIND2_TYPE,
    YAPSYT2_TYPE, YURI2_TYPE, YURIPR2_TYPE,
};
use crate::state::{self, HouseSlot, Side};
use crate::{
    BIRTH_DONE, BORN_ELITE, FREE_UNIT, FRENZY_STACKS, HEX_SPAWN, IRON_NEXT, IRON_PULSE_UNTIL,
    NATIVE_SW_TIMERS, ORBITAL_NEXT, P30_CAPTURED, PARADROP_NEXT, SALVO_STATE, SECOND_WIND_USED,
    SECRET_UNTIL,
};

// Distinct modifier groups so no two augments ever overwrite each other.
const GRP_S02_BUILD: i32 = 102;
const GRP_S04_ARMOR: i32 = 104;
const GRP_S06_SPEED: i32 = 106;
const GRP_S06_ROT: i32 = 107;
const GRP_S07_RANGE: i32 = 108;
/// Shared immunity override group (`P05` Chrono/EMP immunity).
const GRP_IMMUNITY: i32 = 204;
const GRP_G04_ARMOR: i32 = 205;
const GRP_G07_ROF: i32 = 207;
const GRP_G07_SPEED: i32 = 208;
const GRP_G09_SPEED: i32 = 209;
const GRP_G09_ARMOR: i32 = 210;
const GRP_G09_ROF: i32 = 211;
const GRP_G11_FIRE: i32 = 212;
const GRP_G11_SPEED: i32 = 213;
const GRP_G11_TINT: i32 = 214;
const GRP_G12_FIRE: i32 = 215;
const GRP_P01_FIRE: i32 = 301;
const GRP_P01_ROF: i32 = 302;
const GRP_P01_ARMOR: i32 = 303;
const GRP_P03_SPEED: i32 = 304;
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
const GRP_P12_ROF: i32 = 317;
const GRP_P12_SPEED: i32 = 318;
const GRP_P12_TINT: i32 = 319;
const GRP_P03_UNKILLABLE: i32 = 320;
const GRP_SALVO_FAST: i32 = 321;
const GRP_SALVO_RELOAD: i32 = 322;
const GRP_P12_FIRE: i32 = 323;
const GRP_P06_SPAWN_TINT: i32 = 324;
pub(crate) const GRP_PICK_FLASH: i32 = 400;

/// Bitmask for `ImmunityFlags` (appendix 7.2):
/// 0 mind control, 1 radiation, 2 poison, 4 chrono, 5 EMP, 6 berserk.
const IMMUNE_MIND_CONTROL: i64 = 1 << 0;
const IMMUNE_P05: i64 = (1 << 4) | (1 << 5);
const IMMUNE_G14_BASE: i64 = (1 << 1) | (1 << 2) | (1 << 6);
const IMMUNE_G14_HEAVY: i64 = 1 << 0;
/// Bit flags stored in `BORN_ELITE` (`HexBornElite`).
pub(crate) const BORN_ELITE_FLAG: i64 = 1 << 0;
const BORN_ELITE_MC_IMMUNE: i64 = 1 << 1;

const SOVIET_HEAVY: &[&str] = &["HTNK", "APOC", "TTNK", "ZEP"];
const SOVIET_SALVO: &[&str] = &["APOC", "ZEP"];
const ALLIED_PRISM_CORE: &[&str] = &["SREF", "ATESLA", "MGTK", "CLEG"];
const ALLIED_PRISM_DOUBLE: &[&str] = &["SREF", "ATESLA"];
/// Units excluded from `P02_DOUBLE_SALVO` (mind controllers, aerial discs/blimps, spawners).
const P02_EXCLUDED: &[&str] = &["MIND", MIND2_TYPE, "DISK", "ZEP", "V3", "CARRIER", "DRED"];

// Rapid double/triple-tap salvo timing for P02 / P10 / P11:
// Fires real full consecutive shots ~0.15-0.25s apart at 60 TPS (each with its own real
// laser beam, lightning bolt, muzzle flash, sound, shell and explosion) while keeping the
// exact 1.00x reload cycle (`0.16 + 0.84 = 1.00` for 2x, `0.16 + 0.16 + 0.68 = 1.00` for 3x).
const SALVO_FAST_ROF: f64 = 0.16;
const SALVO_RELOAD_2X: f64 = 5.25; // 0.16 * 5.25 = 0.84
const SALVO_RELOAD_3X: f64 = 4.25; // 0.16 * 4.25 = 0.68
const SALVO_WINDOW_FRAMES: i32 = 48;
/// Suicide/self-detonating units excluded from P03 Second Wind invulnerability.
const SECOND_WIND_EXCLUDED: &[&str] = &["DTRUCK", "TERROR"];
/// The 6 retail superweapon buildings whose superweapon has `DisableableFromShell=yes`.
/// When a player picks `P14_SECRET_PROTOCOL` in a match with the lobby Super Weapons switch
/// OFF, the engine allows building them (via `IgnorePrerequisites`) but suppresses native
/// provider grants; we bridge them with `one_time_super_weapon` cycles tied to building life.
const P14_SUPERWEAPON_BUILDINGS: [(&str, &str); 6] = [
    ("NAMISL", "NukeSpecial"),
    ("GAWEAT", "LightningStormSpecial"),
    ("YAPPET", "PsychicDominatorSpecial"),
    ("NAIRON", "IronCurtainSpecial"),
    ("GACSPH", "ChronoSphereSpecial"),
    ("YAGNTC", "GeneticConverterSpecial"),
];

// Centralized timing constants (logic frames: 15 frames = 1 game sec, 60 frames = 1 real sec at 60 TPS).
const SUBSIDY_INTERVAL_FRAMES: i32 = 900;         // S01: 60 game sec (15s @ 60 TPS)
const REGEN_INTERVAL_FRAMES: i32 = 120;           // S04/S11: 8 game sec (2s @ 60 TPS)
const IRON_INTERVAL_FRAMES: i32 = 4500;           // G06: 5 game min (75s @ 60 TPS, matches stock Iron Curtain)
const PARADROP_INTERVAL_FRAMES: i32 = 3600;       // G08: 4 game min (60s @ 60 TPS, matches stock Paradrop)
const VETERAN_FURY_DURATION_FRAMES: i32 = 360;    // G11: 24 game sec (6s @ 60 TPS)
const SECOND_WIND_DURATION_FRAMES: i32 = 180;     // P03: 12 game sec (3s @ 60 TPS / 2s @ 90 TPS)
const SECOND_WIND_COOLDOWN_FRAMES: i32 = 5400;    // P03: 360 game sec / 6 min (90s @ 60 TPS / 60s @ 90 TPS)
const SECOND_WIND_MAX_KILL_HEALS: u8 = 2;         // P03: at most 2 kill-heals (15% each = 30% max HP)

/// Packs P03 expiry frame (low 32 bits) and kill-heal count (bits 32..40) into `HexSWUsed`.
#[inline]
fn sw_pack(expire: i32, heals: u8) -> i64 {
    i64::from(expire as u32) | (i64::from(heals) << 32)
}

#[inline]
fn sw_unpack(raw: i64) -> (i32, u8) {
    (raw as i32, ((raw >> 32) & 0xFF) as u8)
}
const ORBITAL_INTERVAL_FRAMES: i32 = 1800;        // P04: 2 game min (30s @ 60 TPS)
const ORBITAL_RETRY_FRAMES: i32 = 300;            // P04: 20 game sec (5s @ 60 TPS) when no visible enemies
const IRON_TIDE_HEAL_INTERVAL_FRAMES: i32 = 120;  // P10: 8 game sec (2s @ 60 TPS)
const P06_SPAWN_IMMUNE_FRAMES: i32 = 45;          // P06: 3 game sec (0.75s @ 60 TPS / 0.5s @ 90 TPS)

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
            let _ = Action::add_money(house, state::scale_cash(2500));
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
            let _ = Action::add_money(house, state::scale_cash(800));
            grant_super_weapon_any(house, &["SpyPlaneSpecial", "PsychicRevealSpecial"]);
            if let Some(ty) = faction_scout(slot.side()) {
                let mut spawned = 0u8;
                let mut last_cell = Cell(NO_HANDLE);
                for _ in 0..2 {
                    if let Some((unit, cell)) = spawn_unit_for_house(house, ty, false) {
                        mark_free_unit(unit);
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
        id::S08_FIELD_SALVAGE | id::G01_BLOOD_BOUNTY | id::G11_VETERAN_CRADLE => {
            seed_live_unit_costs();
        }
        id::S10_DICE_MANIAC => {
            let _ = Action::add_money(house, state::scale_cash(1000));
        }
        id::S11_FIELD_REPAIR => {
            slot.last_vehicle_heal.store(now, Relaxed);
        }
        id::G09_AIR_SUPREMACY => {
            spawn_air_supremacy(slot);
        }
        id::G06_IRON_SUPPORT => {
            grant_super_weapon_any(house, &["IronCurtainSpecial", "ForceShieldSpecial"]);
            // Keep recharge countdown paused (`0`) until the player actually uses the
            // granted Iron Curtain; `tick_periodic` starts the 5-min timer once consumed.
            slot.last_iron.store(0, Relaxed);
            let _ = IRON_NEXT.set(house, 0);
        }
        id::G08_ELITE_PARADROP => {
            spawn_elite_paradrop(slot);
            slot.last_paradrop.store(now, Relaxed);
            let _ = PARADROP_NEXT.set(house, i64::from(now + PARADROP_INTERVAL_FRAMES));
        }
        id::P04_ORBITAL_STRIKE => {
            if run_orbital_strike(slot) {
                slot.last_orbital.store(now, Relaxed);
                let _ = ORBITAL_NEXT.set(house, i64::from(now + ORBITAL_INTERVAL_FRAMES));
            } else {
                // No enemy mobile units currently in vision: retry after ORBITAL_RETRY_FRAMES.
                slot.last_orbital
                    .store(now - (ORBITAL_INTERVAL_FRAMES - ORBITAL_RETRY_FRAMES), Relaxed);
                let _ = ORBITAL_NEXT.set(house, i64::from(now + ORBITAL_RETRY_FRAMES));
            }
        }
        id::P05_CHRONO_VANGUARD => {
            spawn_chrono_vanguard(slot);
        }
        id::P08_ARMS_RACE => {
            let _ = Action::add_money(house, state::scale_cash(5000));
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
                    mark_free_unit(unit);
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
                    mark_free_unit(unit);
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
                    mark_free_unit(unit);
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
        id::P14_SECRET_PROTOCOL => {
            spawn_secret_protocol(slot);
            enable_secret_protocol_window(slot, now);
        }
        _ => {
            effects_b2::on_augment_picked_b2(slot, aug_id, now);
        }
    }

    // 2. Retro-apply passive modifiers + brief visual flash to all existing house objects.
    // On large (>8 house) maps, skip purely cosmetic pick-flash tints on AI units to save
    // frame budget and stay well below the 4096-modifier global cap.
    let do_flash = slot.is_human() || state::active_slots().len() <= 8;
    let mut page_buf = [0i64; 64];
    let mut after = 0;
    let mut pages = 0usize;
    while pages < 12 {
        if budget_left() < 100_000 {
            break;
        }
        let Ok((n, next)) = Find::objects().owned_by(house).page(&mut page_buf, after) else {
            break;
        };
        for &raw in &page_buf[..n] {
            if budget_left() < 90_000 {
                crate::effects_b4::on_picked(slot, aug_id);
                return;
            }
            let obj = Techno(raw);
            if let Some(cat) = object_category(obj) {
                apply_passive_modifiers(obj, cat, mask);
                if do_flash
                    && matches!(cat, Category::Infantry | Category::Vehicle | Category::Aircraft)
                {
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
    crate::effects_b4::on_picked(slot, aug_id);
}

/// Applies all passive modifiers implied by `mask` to `obj` of `cat`.
/// Idempotent because every modifier uses its own exclusion group.
pub fn apply_passive_modifiers(obj: Techno, cat: Category, mask: AugmentMask) {
    if mask.is_empty() {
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
        // Unified immunity bitmask merge (`P05` Chrono/EMP + per-unit P05 vanguard mind-control
        // immunity + `G14` Radiation/Poison/Berserk + Heavy MindControl) so augments compose cleanly
        // in a single `GRP_IMMUNITY` override.
        let mut extra_immune = 0i64;
        if has(mask, id::P05_CHRONO_VANGUARD) {
            extra_immune |= IMMUNE_P05;
        }
        if BORN_ELITE.get(obj).unwrap_or(0) & BORN_ELITE_MC_IMMUNE != 0 {
            extra_immune |= IMMUNE_MIND_CONTROL;
        }
        if has(mask, id::G14_COUNTER_PROTOCOL) {
            extra_immune |= IMMUNE_G14_BASE;
            if get(obj, Prop::Strength).unwrap_or(0) >= 450 {
                extra_immune |= IMMUNE_G14_HEAVY;
            }
        }
        if extra_immune != 0 {
            let base = get(obj, Prop::ImmunityFlags).unwrap_or(0);
            let _ = Modifier::new(
                obj,
                Prop::ImmunityFlags,
                ModifierOp::Override,
                (base | extra_immune) & 0x7F,
                -1,
                0,
                GRP_IMMUNITY,
            );
        }
    }

    if has(mask, id::G09_AIR_SUPREMACY)
        && (cat == Category::Aircraft || matches_any_type(obj, &["JUMPJET", "SCHP", "DISK"]))
    {
        let _ = Modifier::new(
            obj,
            Prop::SpeedMultiplier,
            ModifierOp::Multiply,
            fixed(1.25),
            -1,
            0,
            GRP_G09_SPEED,
        );
        let _ = Modifier::new(
            obj,
            Prop::ArmorMultiplier,
            ModifierOp::Multiply,
            fixed(1.30),
            -1,
            0,
            GRP_G09_ARMOR,
        );
        let _ = Modifier::new(
            obj,
            Prop::ROFMultiplier,
            ModifierOp::Multiply,
            fixed(0.77),
            -1,
            0,
            GRP_G09_ROF,
        );
    }

    if has(mask, id::G12_ARMOR_PIERCER) {
        let _ = Modifier::new(
            obj,
            Prop::FirepowerMultiplier,
            ModifierOp::Multiply,
            fixed(1.15),
            -1,
            0,
            GRP_G12_FIRE,
        );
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

    // P02 / P10 / P11 rapid double/triple-tap salvo base fast-rearm modifier.
    if salvo_extra_shots(obj, cat, mask) > 0 {
        let _ = Modifier::new(
            obj,
            Prop::ROFMultiplier,
            ModifierOp::Multiply,
            fixed(SALVO_FAST_ROF),
            -1,
            0,
            GRP_SALVO_FAST,
        );
    }

    // P07: Immediately empower already-wounded mobile units (< 50% HP) when picked.
    if is_mobile && has(mask, id::P07_BERSERKER_BLOOD) {
        if let Ok(hp_pct) = get(obj, Prop::HealthPercent) {
            if hp_pct > 0 && hp_pct < 50 {
                apply_berserk_modifiers(obj);
            }
        }
    }

    // Batch 2 & Batch 3 passive modifiers.
    if let Ok(owner) = obj.owner() {
        if let Some(slot) = state::slot_of(owner) {
            effects_b2::apply_passive_modifiers_b2(obj, cat, slot, mask);
            effects_b3::apply_passive_modifiers_b3(obj, cat, slot, mask);
            crate::effects_b4::track(obj, cat, owner, mask);
        }
    }
}

// ------------------------------------------------------------ Event hooks

pub fn on_birth(event: BirthEvent) {
    let obj = event.object();
    if obj.is_none() {
        return;
    }

    // Cache mobile unit cost at birth so `S08`/`G01`/`G11` still know exact cost
    // even on non-damage kills (e.g. tank crushes) where `Event::KILLED` sees `Status::Gone`.
    if let Some(cat) = object_category(obj) {
        if matches!(cat, Category::Infantry | Category::Vehicle | Category::Aircraft) {
            if let Ok(cost) = obj.type_ref().and_then(|ty| get(ty, Prop::Cost)) {
                if cost > 0 {
                    state::record_unit_cost(obj, cost as i32);
                }
            }
        }
    }

    // Factory-built objects fire `Event::BIRTH` while still in limbo (`OnMap == 0`,
    // `producer == NO_HANDLE`). Queue them unconditionally (even before an augment is
    // picked) so `poll_limbo_births()` finalizes passives, S03 rank, G05 bonus infantry
    // and P09 upgrades the moment they actually exit onto the map (`OnMap == 1`)—never
    // triggering on cancelled sidebar orders.
    if get(obj, Prop::OnMap) != Ok(1) {
        state::track_limbo(obj);
        if let Ok(house) = obj.owner() {
            if let Some(slot) = state::slot_of(house) {
                let mask = slot.mask();
                if !mask.is_empty() {
                    if let Some(cat) = object_category(obj) {
                        apply_passive_modifiers(obj, cat, mask);
                    }
                }
            }
        }
        return;
    }

    on_object_entered_map(obj, event.producer(), false);
}

/// Polls recently queued in-limbo factory objects and finalizes them as soon as
/// they enter the map (`OnMap == 1`). Cancelled/deleted limbo objects are dropped.
/// Defers remaining queued units to the next 5-frame tick if frame budget runs low.
pub fn poll_limbo_births() {
    state::retain_limbo(|obj| {
        if budget_left() < 120_000 {
            return true;
        }
        match get(obj, Prop::OnMap) {
            Ok(1) => {
                on_object_entered_map(obj, Techno(NO_HANDLE), true);
                false
            }
            Ok(_) => true,
            Err(_) => false,
        }
    });
}

fn on_object_entered_map(obj: Techno, producer: Techno, from_limbo: bool) {
    if BIRTH_DONE.get(obj) == Ok(1) {
        return;
    }
    let _ = BIRTH_DONE.set(obj, 1);

    let Ok(house) = obj.owner() else {
        return;
    };
    let Some(slot) = state::slot_of(house) else {
        return;
    };
    let mask = slot.mask();
    if mask.is_empty() {
        return;
    }
    let Some(cat) = object_category(obj) else {
        return;
    };

    apply_passive_modifiers(obj, cat, mask);

    // S03: Newly trained combat infantry start as Veterans (run BEFORE P09 upgrade so
    // `YURI -> YURI2` and `YURIPR -> YURIPR2` preserve Veteran rank; skip free Slaves).
    if cat == Category::Infantry
        && has(mask, id::S03_ELITE_DRAFT)
        && is_trainable(obj)
        && !is_free_slave_unit(obj)
    {
        if get(obj, Prop::Rank).unwrap_or(0) < 1 {
            let _ = set(obj, Prop::Rank, 1);
        }
    }

    // G05: Every newly built ground vehicle spawns 2 bonus basic infantry at the factory.
    // Skips free/summoned vehicles (S05/P05/P06/P10/P11/P14), in-place `MIND2` upgrades,
    // shipyard naval vessels (`Naval=yes`), and pack/unpack deployable utilities (`DeploysInto=`
    // like MCVs and Slave Miners) so packing/unpacking can never farm free infantry.
    if cat == Category::Vehicle
        && has(mask, id::G05_SWARM_DOCTRINE)
        && !is_free_unit(obj)
        && !matches_any_type(obj, &[MIND2_TYPE])
        && !is_naval_vehicle(obj)
        && !has_deploys_into(obj)
    {
        spawn_g05_bonus_infantry(obj, producer, house, slot.side(), mask);
    }

    crate::effects_b4::on_entered_map(obj, cat, slot, mask, producer, from_limbo);
    // Batch 2 & Batch 3 birth hooks.
    effects_b2::on_object_entered_map_b2(obj, cat, slot, mask, producer, from_limbo);
    effects_b3::on_object_entered_map_b3(obj, cat, slot, mask, producer, from_limbo);

    // P09: Upgrade newly trained/built Yuri mind-control units & towers into
    // overclocked variants (`YURI2`, `YURIPR2`, `MIND2`, `YAPSYT2`).
    if has(mask, id::P09_PSYCHIC_OVERCLOCK) {
        match cat {
            Category::Infantry => {
                let _ = try_upgrade_yuri_unit(obj, house, mask);
            }
            Category::Vehicle => {
                if matches_any_type(obj, &["MIND"]) {
                    let _ = try_upgrade_mastermind(obj, house, mask);
                }
            }
            Category::Building => {
                let _ = try_upgrade_psychic_tower(obj, house, mask);
            }
            _ => {}
        }
    }
}

fn valid_cell_of(obj: Techno) -> Option<Cell> {
    if obj.is_none() {
        return None;
    }
    let cell = Cell(get(obj, Prop::Cell).ok()?);
    if cell.x() > 0 && cell.y() > 0 {
        Some(cell)
    } else {
        None
    }
}

fn spawn_g05_bonus_infantry(
    obj: Techno,
    producer: Techno,
    house: House,
    side: Side,
    mask: AugmentMask,
) {
    let Some(inf_ty) = faction_basic_infantry(side) else {
        return;
    };
    let anchor = valid_cell_of(producer).or_else(|| valid_cell_of(obj));
    for _ in 0..2 {
        let spawned = anchor
            .and_then(|cell| spawn_near_compact(cell, inf_ty, house, 6))
            .or_else(|| spawn_unit_for_house(house, inf_ty, false).map(|(u, _)| u));
        if let Some(unit) = spawned {
            mark_free_unit(unit);
            apply_passive_modifiers(unit, Category::Infantry, mask);
            if has(mask, id::S03_ELITE_DRAFT) {
                let _ = set(unit, Prop::Rank, 1);
            }
        }
    }
}

/// Tracks captures made by non-P09 stock `MIND` units so they keep normal
/// 4..6-captive overload damage while `[CombatDamage] OverloadCount` starts at 6.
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

#[derive(Clone, Copy, PartialEq, Eq)]
enum KillKind {
    LandVehicle,
    NavalVehicle,
    PaidInfantry,
    BruteInfantry,
    FreeOrSlaveInfantry,
    Aircraft,
}

pub fn on_killed_land_vehicle(event: KilledEvent) {
    handle_killed(event, KillKind::LandVehicle);
}

pub fn on_killed_naval_vehicle(event: KilledEvent) {
    handle_killed(event, KillKind::NavalVehicle);
}

pub fn on_killed_paid_infantry(event: KilledEvent) {
    handle_killed(event, KillKind::PaidInfantry);
}

pub fn on_killed_brute_infantry(event: KilledEvent) {
    handle_killed(event, KillKind::BruteInfantry);
}

pub fn on_killed_free_infantry(event: KilledEvent) {
    handle_killed(event, KillKind::FreeOrSlaveInfantry);
}

pub fn on_killed_aircraft(event: KilledEvent) {
    handle_killed(event, KillKind::Aircraft);
}

fn handle_killed(event: KilledEvent, kind: KillKind) {
    let rec = event.0;
    let victim = event.victim();
    let victim_house = rec.house();
    let killer = event.killer();
    let pos = event.position();
    let cell = Cell::at(
        (pos[0] / 256).clamp(1, 511) as u16,
        (pos[1] / 256).clamp(1, 511) as u16,
    );

    // Dead victims are usually already `Status::Gone` by the time `Event::KILLED`
    // is delivered to `on_events`, so classify category / naval / slave from the
    // bound dispatch key instead of calling `victim.type_ref()` on a gone handle.
    let victim_is_vehicle = matches!(kind, KillKind::LandVehicle | KillKind::NavalVehicle);
    let victim_is_naval = kind == KillKind::NavalVehicle;
    let victim_is_paid_infantry = matches!(kind, KillKind::PaidInfantry | KillKind::BruteInfantry);
    let victim_is_brute = kind == KillKind::BruteInfantry;
    let victim_is_slave =
        kind == KillKind::FreeOrSlaveInfantry || is_free_slave_unit(victim);

    let cached_fatal = state::take_fatal_unit_cost(victim);
    let cached_birth = state::take_unit_cost(victim);
    let victim_cost = if victim_is_slave {
        0
    } else if let Some(c) = cached_fatal {
        c
    } else if let Ok(c) = victim.type_ref().and_then(|ty| get(ty, Prop::Cost)) {
        c.max(0) as i32
    } else if let Some(c) = cached_birth {
        c
    } else {
        match kind {
            KillKind::LandVehicle | KillKind::NavalVehicle => 800,
            KillKind::Aircraft => 1200,
            KillKind::PaidInfantry => 250,
            KillKind::BruteInfantry => 500,
            KillKind::FreeOrSlaveInfantry => 0,
        }
    };

    // Delivered kills may have lost their object variables. Consume the mirror
    // once here, rather than scanning it on every live-unit query.
    let victim_is_free = state::take_free_unit(victim) || victim_is_slave || FREE_UNIT.get(victim) == Ok(1);

    // Victim-side augments: S08 (Salvage) and G02 (Rad Martyrdom).
    let victim_mask = state::house_mask(victim_house);
    // S08: Never refund free bonus/summoned units, Slaves, or $0 units; clamp at 20..1000.
    if has(victim_mask, id::S08_FIELD_SALVAGE) && !victim_is_free && victim_cost > 0 {
        let refund = (victim_cost / 4).clamp(20, 1000);
        let _ = Action::add_money(victim_house, refund);
    }
    // Resolve killer house (if any) before G02 / Batch 2 kill hooks so G02 can
    // scan the killer's house first via indexed `owned_by` without a full-map scan.
    let killer_house_opt = if killer.is_none() {
        None
    } else {
        killer.owner().ok().filter(|&kh| kh != victim_house)
    };

    // G02: Enemy-only high-energy radiation blast (never harms allies!).
    if victim_is_vehicle && has(victim_mask, id::G02_RAD_MARTYRDOM) {
        if let Some(anim) = first_anim(&["RING1", "TWLT070", "S_BANG48"]) {
            let _ = Action::spawn_anim(cell, anim);
        }
        if budget_left() >= 120_000 {
            if let Some(wh) = first_warhead(&[HEX_RAD_DEATH_WH, "HE", "AP"]) {
                let mut near_buf = [0i64; 32];
                let mut hit_count = 0usize;
                let mut enemies = [House(NO_HANDLE); hextech_data::MAX_HOUSES];
                let ecount = collect_living_related_houses(victim_house, Relation::Enemy, &mut enemies);
                // Prioritize killer's house first (most likely standing next to the wreck).
                if let Some(kh) = killer_house_opt {
                    if let Some(pos) = enemies[..ecount].iter().position(|&h| h == kh) {
                        enemies.swap(0, pos);
                    }
                }
                for &eh in &enemies[..ecount] {
                    if hit_count >= 32 || budget_left() < 100_000 {
                        break;
                    }
                    if let Ok((n, _)) = Find::objects()
                        .owned_by(eh)
                        .near(cell, 768)
                        .where_prop(Prop::OnMap, Op::Eq, 1)
                        .page(&mut near_buf, 0)
                    {
                        for &raw in &near_buf[..n] {
                            if hit_count >= 32 || budget_left() < 100_000 {
                                break;
                            }
                            deal_mod_damage(
                                Techno(raw),
                                220,
                                wh,
                                Techno(NO_HANDLE),
                                victim_house,
                                ModDmgKind::Normal,
                            );
                            hit_count += 1;
                        }
                    }
                }
            }
        }
    }

    effects_b2::on_killed_b2(
        victim_is_paid_infantry,
        victim_is_brute,
        victim_house,
        victim_mask,
        victim_is_free,
        victim_is_slave,
        victim_cost,
        cell,
        killer_house_opt,
    );

    // Killer-side augments: G01 (Blood Bounty), G11 (Veteran Cradle), P06 (Terror Drone), P12 (Kill Frenzy).
    let Some(killer_house) = killer_house_opt else {
        return;
    };
    let killer_mask = state::house_mask(killer_house);
    if has(killer_mask, id::G01_BLOOD_BOUNTY) {
        if victim_cost > 0 && !victim_is_slave {
            let bounty = (victim_cost / 5).clamp(20, 800);
            let _ = Action::add_money(killer_house, bounty);
        }
        if let Ok(strength) = get(killer, Prop::Strength) {
            let heal_amt = ((strength / 4).max(20)) as i32;
            let _ = Action::heal(killer, heal_amt);
        }
    }
    // P03: Second Wind kill-sustain — kills scored during active invulnerability heal 15% max HP
    // (slaves included; capped at 2 heals / 30% max HP per activation; no expiry heal).
    if has(killer_mask, id::P03_SECOND_WIND) {
        let now = frame();
        let (sw_until, heals) = sw_unpack(SECOND_WIND_USED.get(killer).unwrap_or(0));
        if sw_until > now && heals < SECOND_WIND_MAX_KILL_HEALS {
            if let Ok(strength) = get(killer, Prop::Strength) {
                let heal_amt = ((strength * 15 / 100).max(15)) as i32;
                let _ = Action::heal(killer, heal_amt);
                let _ = SECOND_WIND_USED.set(killer, sw_pack(sw_until, heals + 1));
            }
        }
    }
    if has(killer_mask, id::G11_VETERAN_CRADLE) && victim_cost > 0 && !victim_is_slave {
        let _ = Action::add_experience(killer, victim_cost);
    }
    if has(killer_mask, id::P12_KILL_FRENZY) {
        let cur = FRENZY_STACKS.get(killer).unwrap_or(0);
        let next = (cur + 1).min(5);
        if next > cur && FRENZY_STACKS.set(killer, next).is_ok() {
            const ROF_TABLE: [f64; 6] = [1.0, 0.90, 0.83, 0.76, 0.71, 0.66];
            const SPD_TABLE: [f64; 6] = [1.0, 1.06, 1.12, 1.18, 1.24, 1.30];
            const FIRE_TABLE: [f64; 6] = [1.0, 1.05, 1.10, 1.15, 1.20, 1.25];
            let idx = next as usize;
            let _ = Modifier::new(
                killer,
                Prop::ROFMultiplier,
                ModifierOp::Multiply,
                fixed(ROF_TABLE[idx]),
                -1,
                0,
                GRP_P12_ROF,
            );
            let _ = Modifier::new(
                killer,
                Prop::SpeedMultiplier,
                ModifierOp::Multiply,
                fixed(SPD_TABLE[idx]),
                -1,
                0,
                GRP_P12_SPEED,
            );
            let _ = Modifier::new(
                killer,
                Prop::FirepowerMultiplier,
                ModifierOp::Multiply,
                fixed(FIRE_TABLE[idx]),
                -1,
                0,
                GRP_P12_FIRE,
            );
            if next >= 5 {
                let _ = Modifier::new(
                    killer,
                    Prop::TintColor,
                    ModifierOp::Override,
                    0xE060FF,
                    -1,
                    0,
                    GRP_P12_TINT,
                );
            }
        }
    }
    if victim_is_vehicle
        && !victim_is_naval
        && has(killer_mask, id::P06_DRONE_INFECTION)
        && random(0, 99) < 65
    {
        state::queue_p06_spawn(killer_house, cell);
    }
}

pub(crate) fn spawn_p06_drone_now(killer_house: House, cell: Cell, retries: u32) -> bool {
    if get(killer_house, Prop::IsDefeated) == Ok(1) {
        return false;
    }
    let killer_mask = state::house_mask(killer_house);
    if !has(killer_mask, id::P06_DRONE_INFECTION) {
        return false;
    }
    if budget_left() < 140_000 {
        return retries < 4;
    }
    let Ok(drone_ty) = TypeRef::techno_type("DRON") else {
        return false;
    };
    match spawn_near_compact_try(cell, drone_ty, killer_house, 4) {
        Ok(drone) => {
            mark_free_unit(drone);
            apply_passive_modifiers(drone, Category::Vehicle, killer_mask);
            // Brief spawn damage immunity so drones survive residual focus fire / friendly splash.
            let expire = frame() + P06_SPAWN_IMMUNE_FRAMES;
            let _ = IRON_PULSE_UNTIL.set(drone, i64::from(expire));
            let _ = Modifier::new(
                drone,
                Prop::TintColor,
                ModifierOp::Override,
                0x18E898,
                P06_SPAWN_IMMUNE_FRAMES,
                0,
                GRP_P06_SPAWN_TINT,
            );
            false
        }
        Err(SpawnErr::BudgetStop) => retries < 4,
        Err(SpawnErr::NoCell) => false,
    }
}

/// G04 Reactive Armor — reflects 25% of damage received at ALL HP levels (1..100%),
/// including lethal hits (using `event.0.house()` fallback when the victim just died).
pub fn on_take_damage_reflect(event: TakeDamageEvent) {
    if budget_left() < 100_000 {
        return;
    }
    let unit = event.victim();
    let house = match unit.owner() {
        Ok(h) => h,
        Err(_) => event.0.house(),
    };
    if house.is_none() {
        return;
    }
    let mask = state::house_mask(house);
    if !has(mask, id::G04_REACTIVE_ARMOR) {
        return;
    }
    let attacker = event.attacker();
    let dmg = event.damage();
    if attacker.is_none() || dmg < 4 {
        return;
    }
    let Ok(att_house) = attacker.owner() else {
        return;
    };
    if att_house == house {
        return;
    }
    let reflect_id = lookup(NameKind::Warhead, HEX_REFLECT_WH).unwrap_or(-2);
    let chain_id = lookup(NameKind::Warhead, HEX_CHAIN_WH).unwrap_or(-3);
    let burst_id = lookup(NameKind::Warhead, HEX_BURST_WH).unwrap_or(-4);
    if event.warhead() == reflect_id
        || crate::effects_b4::is_b4_warhead(event.warhead())
        || crate::effects_b4::consume_splash_hit(attacker, unit, 2)
        || event.warhead() == chain_id
        || event.warhead() == burst_id
    {
        return;
    }
    if let Ok(wh) = TypeRef::warhead(HEX_REFLECT_WH) {
        let reflect = ((dmg + 2) / 4).clamp(1, 250) as i32;
        deal_mod_damage(
            attacker,
            reflect,
            wh,
            Techno(NO_HANDLE),
            house,
            ModDmgKind::Normal,
        );
    }
}

/// G11 Veteran Cradle & P26 Legend Legion — on unit promotion.
pub fn on_promoted(event: PromotedEvent) {
    let unit = event.object();
    let Ok(house) = unit.owner() else {
        return;
    };
    let Some(slot) = state::slot_of(house) else {
        return;
    };
    let mask = slot.mask();
    effects_b3::on_unit_promoted_b3(unit, slot, mask);
    if !has(mask, id::G11_VETERAN_CRADLE) {
        return;
    }
    if let Ok(strength) = get(unit, Prop::Strength) {
        let _ = Action::heal(unit, strength as i32);
    }
    let _ = Modifier::new(
        unit,
        Prop::FirepowerMultiplier,
        ModifierOp::Multiply,
        fixed(1.25),
        VETERAN_FURY_DURATION_FRAMES,
        0,
        GRP_G11_FIRE,
    );
    let _ = Modifier::new(
        unit,
        Prop::SpeedMultiplier,
        ModifierOp::Multiply,
        fixed(1.20),
        VETERAN_FURY_DURATION_FRAMES,
        0,
        GRP_G11_SPEED,
    );
    let _ = Modifier::new(
        unit,
        Prop::TintColor,
        ModifierOp::Override,
        0xFFD840,
        VETERAN_FURY_DURATION_FRAMES,
        0,
        GRP_G11_TINT,
    );
}

fn apply_berserk_modifiers(unit: Techno) {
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

/// P07 Berserker Blood — empower unit below 50% HP.
pub fn on_take_damage_berserk(event: TakeDamageEvent) {
    let unit = event.victim();
    let Ok(house) = unit.owner() else {
        return;
    };
    let mask = state::house_mask(house);
    if !has(mask, id::P07_BERSERKER_BLOOD) {
        return;
    }
    let Ok(hp_pct) = get(unit, Prop::HealthPercent) else {
        return;
    };
    if hp_pct >= 50 || hp_pct <= 0 {
        return;
    }
    apply_berserk_modifiers(unit);
}

// ------------------------------------------------------- Synchronous decides

/// Synchronous `TakeDamage` decisions:
/// - Attacker-side: `G10_GIANT_SLAYER`, `G12_ARMOR_PIERCER`, crits (`S09`/`G12`/`P13`), `P13_THE_COLLECTOR` execute
/// - Victim-side: `P03_SECOND_WIND` lethal-hit intercept (vehicles & aircraft; excludes infantry & suicide units)
pub fn decide_take_damage(mut d: TakeDamageDecision) {
    let orig_dmg = d.previous();
    if orig_dmg <= 0 {
        return;
    }
    let mut dmg = orig_dmg;
    let victim = d.victim();
    let Ok(victim_house) = victim.owner() else {
        return;
    };
    let wh = d.warhead();
    let attacker = d.attacker();
    let now = frame();

    // Never mitigate or prevent engine defeat/surrender/forced-kill damage (`Blowup_All`,
    // `Flag_To_Die`, bridge collapse, Chronosphere/IronCurtain organic kills).
    let victim_defeating = get(victim_house, Prop::IsDefeated) == Ok(1)
        || state::slot_of(victim_house)
            .is_some_and(|s| s.defeat_blowup_frame.load(Relaxed) == now);
    let system_forced_kill = attacker.is_none()
        && state::is_c4_warhead_id(wh)
        && dmg >= get(victim, Prop::Health).unwrap_or(0);
    if victim_defeating || system_forced_kill {
        return;
    }

    let victim_cat = object_category(victim);
    let victim_mask = state::house_mask(victim_house);
    let is_sw = state::is_sw_warhead_id(wh);

    // 0a. Victim-side P27 (Iron Pulse): 14s damage immunity short-circuits all damage & procs.
    if effects_b3::is_p27_shielded(victim, now) {
        d.set_result(0);
        return;
    }

    let exempt = effects_b3::is_exempt_hex_warhead(wh);
    let attacker_house = if attacker.is_none() { None } else { attacker.owner().ok() };
    let att_slot = attacker_house.filter(|&h| h != victim_house).and_then(state::slot_of);
    let att_mask = att_slot.map_or(AugmentMask::EMPTY, HouseSlot::mask);
    let mut b4 = crate::effects_b4::begin_hit(
        victim, victim_house, victim_mask, attacker, attacker_house.unwrap_or(House(NO_HANDLE)),
        att_mask, wh, exempt,
    );
    if let Some(exact) = crate::effects_b4::exact_delayed(victim, wh) {
        dmg = exact;
    }

    // 0b. Victim-side P18 (Micro Dodge): 25% dodge against non-superweapon attacks on non-buildings.
    // Returning 0 short-circuits `object_health::commit` (Unaffected), skipping damage, execute,
    // reflect, paralysis and chain lightning.
    if victim_cat != Some(Category::Building)
        && has(victim_mask, id::P18_MICRO_DODGE)
        && !is_sw
        && !b4.delayed
        && random(0, 99) < 25
    {
        let att_house = attacker_house.unwrap_or(House(NO_HANDLE));
        state::queue_miss_dodge(victim, victim_house, att_house);
        d.set_result(0);
        return;
    }

    // 0.5. Victim-side G14 (Counter Protocol): -50% damage from superweapon warheads.
    if is_sw && has(victim_mask, id::G14_COUNTER_PROTOCOL) {
        dmg = (dmg / 2).max(1);
    }

    let victim_strength = get(victim, Prop::Strength).unwrap_or(0);
    let victim_hp = get(victim, Prop::Health).unwrap_or(0);
    let (sw_until, _) = sw_unpack(SECOND_WIND_USED.get(victim).unwrap_or(0));
    let sw_active = state::second_wind_contains(victim) || (sw_until > 0 && now < sw_until);

    // 1. Attacker-side damage augments (ignore self-damage, friendly fire, and exempt Hextech WHs).
    let mut collector_exec: Option<(House, Cell)> = None;
    if !exempt && !att_mask.is_empty() {
        // Batch 3 attacker-side transforms: S20 anti-air, G27 demolition, G25 sharpshooter.
        dmg = effects_b3::apply_attacker_damage_b3(
            dmg, attacker, att_mask, att_slot, victim, victim_cat, victim_hp,
            victim_strength, wh, sw_active, now,
        );
        // G10: Giant Slayer — infantry & light vehicles (<400 HP) deal +40% vs heavy units (>=400 HP).
        if has(att_mask, id::G10_GIANT_SLAYER)
            && victim_cat != Some(Category::Building)
            && victim_strength >= 400
        {
            let att_cat = object_category(attacker);
            let att_str = get(attacker, Prop::Strength).unwrap_or(999);
            if matches!(att_cat, Some(Category::Infantry))
                || (att_cat == Some(Category::Vehicle) && att_str < 400)
            {
                dmg = (dmg * 140 + 50) / 100;
            }
        }

        // G12: Armor Piercer — +20% bonus damage vs buildings and heavy units (>=400 HP).
        if has(att_mask, id::G12_ARMOR_PIERCER)
            && (victim_cat == Some(Category::Building) || victim_strength >= 400)
        {
            dmg = (dmg * 120 + 50) / 100;
        }

        // Crits: S09 (+20%, 1.5x), G12 (+15%, 1.5x), P13 (+30%, 1.75x).
        let mut crit_chance = 0i32;
        if has(att_mask, id::S09_JEWELED_ROUNDS) {
            crit_chance += 20;
        }
        if has(att_mask, id::G12_ARMOR_PIERCER) {
            crit_chance += 15;
        }
        if has(att_mask, id::P13_THE_COLLECTOR) {
            crit_chance += 30;
        }
        if crit_chance > 0 && random(0, 99) < crit_chance.min(65) {
            let mult = if has(att_mask, id::P13_THE_COLLECTOR) {
                175
            } else {
                150
            };
            dmg = (dmg * mult + 50) / 100;
        }
    }

    if b4.active {
        if !b4.execute {
            b4.execute = crate::effects_b3::take_g25_execute();
        }
        dmg = crate::effects_b4::attack(&mut b4, dmg, wh);
    } else {
        let _ = crate::effects_b3::take_g25_execute();
    }

    // P13: Collector Execute — execute non-building enemies that are already
    // under 15% HP (bypasses G31 plates, P32 shield, and P34 delay based on HP alone)
    // or brought under 15% HP by the post-defense damage of this hit, awarding $150.
    // Never triggers against Unkillable targets (e.g. active P03 Second Wind).
    let collector_eligible = !exempt
        && has(att_mask, id::P13_THE_COLLECTOR)
        && victim_cat != Some(Category::Building)
        && victim_strength > 0
        && victim_hp > 0
        && !sw_active
        && get(victim, Prop::Unkillable).unwrap_or(0) == 0;
    if collector_eligible && victim_hp * 100 < victim_strength * 15 {
        if let Some(att_house) = attacker_house {
            dmg = dmg.max(victim_hp + 10);
            b4.execute = true;
            let cell = get(victim, Prop::Cell).map(Cell).unwrap_or(Cell(NO_HANDLE));
            collector_exec = Some((att_house, cell));
        }
    }

    dmg = crate::effects_b4::defend(&mut b4, dmg, is_sw);

    if collector_eligible
        && !b4.execute
        && dmg > 0
        && dmg < victim_hp
        && (victim_hp - dmg) * 100 < victim_strength * 15
    {
        if let Some(att_house) = attacker_house {
            dmg = victim_hp + 10;
            b4.execute = true;
            let cell = get(victim, Prop::Cell).map(Cell).unwrap_or(Cell(NO_HANDLE));
            collector_exec = Some((att_house, cell));
        }
    }
    if !exempt {
        crate::effects_b4::record_secondary(&b4);
    }

    // 2. Victim-side P03 (Second Wind) for vehicles & aircraft (excludes infantry and suicide
    // units) — 180-frame (12 game sec / 3s @ 60 TPS / 2s @ 90 TPS) unkillable fury with
    // 5400-frame (360 game sec / 6 min / 90s @ 60 TPS / 60s @ 90 TPS) per-unit cooldown.
    let sw_eligible = matches!(
        victim_cat,
        Some(Category::Vehicle | Category::Aircraft)
    ) && !matches_any_type(victim, SECOND_WIND_EXCLUDED);
    if sw_eligible
        && has(victim_mask, id::P03_SECOND_WIND)
        && victim_hp > 0
        && dmg >= victim_hp
    {
        if sw_active {
            d.set_result((victim_hp - 1).max(0));
            crate::effects_b4::finish_hit(&b4, (victim_hp - 1).max(0), true);
            return;
        }
        let sw_ready = sw_until == 0 || now >= sw_until + SECOND_WIND_COOLDOWN_FRAMES;
        if sw_ready {
            d.set_result((victim_hp - 1).max(0));
            state::queue_second_wind(victim);
            crate::effects_b4::finish_hit(&b4, (victim_hp - 1).max(0), true);
            return;
        }
    }

    // 2b. Attacker-side P30 (Force Requisition): 20% chance when dealing fatal damage
    // to an enemy vehicle (excluding suicide bomb truck and already-captured vehicles)
    // to spare it at 1 HP and defect it to the attacker at 50% HP in same-frame flush!
    if victim_cat == Some(Category::Vehicle)
        && victim_hp > 0
        && dmg >= victim_hp
        && !sw_active
        && get(victim, Prop::Unkillable).unwrap_or(0) == 0
    {
        let attacker = d.attacker();
        if !attacker.is_none() {
            if let Ok(att_house) = attacker.owner() {
                if !att_house.is_none()
                    && att_house != victim_house
                    && has(state::house_mask(att_house), id::P30_FORCE_REQUISITION)
                    && !matches_any_type(victim, &["DTRUCK"])
                    && P30_CAPTURED.get(victim) != Ok(1)
                    && !state::is_p30_pending(victim)
                    && random(0, 99) < 20
                {
                    d.set_result((victim_hp - 1).max(0));
                    state::queue_p30_requisition(victim, att_house);
                    crate::effects_b4::finish_hit(&b4, (victim_hp - 1).max(0), true);
                    return;
                }
            }
        }
    }

    crate::effects_b4::finish_hit(&b4, dmg, false);

    // Only grant Collector execute bounty when the hit actually kills (not saved by Second Wind).
    if let Some((att_house, cell)) = collector_exec {
        if dmg >= victim_hp {
            state::queue_collector_exec(att_house, cell);
        }
    }

    if dmg != orig_dmg {
        d.set_result(dmg);
    }
}

pub(crate) fn salvo_extra_shots_b4(obj: Techno, mask: AugmentMask) -> u8 {
    salvo_extra_shots(obj, Category::Vehicle, mask)
}

fn salvo_extra_shots(obj: Techno, cat: Category, mask: AugmentMask) -> u8 {
    let mut extra = 0u8;
    if has(mask, id::P02_DOUBLE_SALVO)
        && cat == Category::Vehicle
        && !matches_any_type(obj, P02_EXCLUDED)
    {
        extra += 1;
    }
    if has(mask, id::P10_IRON_TIDE) && matches_any_type(obj, SOVIET_SALVO) {
        extra += 1;
    }
    if has(mask, id::P11_PRISM_MATRIX) && matches_any_type(obj, ALLIED_PRISM_DOUBLE) {
        extra += 1;
    }
    extra
}

/// Real staggered double/triple-tap salvo driver for `P02_DOUBLE_SALVO`,
/// `P10_IRON_TIDE` (`APOC`/`ZEP`), and `P11_PRISM_MATRIX` (`SREF`/`ATESLA`).
///
/// Every salvo shot executes through native `FireAt` so beam/bolt/cannon/bomb
/// visuals, muzzle flashes, sounds, and Prism scatter all fire visibly twice
/// (or three times when stacked) ~0.15-0.25s apart at 60 TPS, then enter the
/// complementary reload (`0.16 + 0.84 = 1.00`, or `0.16 + 0.16 + 0.68 = 1.00`).
pub fn on_fire_salvo(event: FireEvent) {
    let shooter = event.shooter();
    let Ok(house) = shooter.owner() else {
        return;
    };
    let mask = state::house_mask(house);
    if mask.is_empty() {
        return;
    }
    let Some(cat) = object_category(shooter) else {
        return;
    };
    let extra = salvo_extra_shots(shooter, cat, mask);
    if extra == 0 {
        return;
    }
    let burst = if event.weapon() >= 0 {
        let w = TypeRef::new(NameKind::Weapon, event.weapon());
        (get(w, Prop::Burst).unwrap_or(1) as i32).clamp(1, 8)
    } else {
        1
    };
    let total_shots = burst * (1 + i32::from(extra));

    let now = frame();
    let raw = SALVO_STATE.get(shooter).unwrap_or(0);
    let prev_step = (raw >> 32) as i32;
    let prev_exp = (raw & 0xFFFF_FFFF) as i32;
    let cur_step = if prev_step > 0 && now <= prev_exp {
        prev_step
    } else {
        0
    };
    let next_step = cur_step + 1;

    if next_step >= total_shots {
        // Final shot of the salvo just fired with the full complementary reload;
        // disarm the reload multiplier so the next cycle opens with rapid double-tap.
        let _ = SALVO_STATE.set(shooter, 0);
        let _ = Action::remove_modifiers(shooter, GRP_SALVO_RELOAD, None);
    } else {
        let exp = now + SALVO_WINDOW_FRAMES;
        let _ = SALVO_STATE.set(shooter, ((next_step as i64) << 32) | ((exp as u32) as i64));
        if next_step >= total_shots - burst {
            let mult = if extra >= 2 {
                SALVO_RELOAD_3X
            } else {
                SALVO_RELOAD_2X
            };
            let _ = Modifier::new(
                shooter,
                Prop::ROFMultiplier,
                ModifierOp::Multiply,
                fixed(mult),
                SALVO_WINDOW_FRAMES,
                0,
                GRP_SALVO_RELOAD,
            );
        }
    }
}

fn activate_second_wind_now(unit: Techno, now: i32) {
    let (prev, _) = sw_unpack(SECOND_WIND_USED.get(unit).unwrap_or(0));
    if prev > 0 && now < prev + SECOND_WIND_COOLDOWN_FRAMES {
        return;
    }
    let sw_expire = (now + SECOND_WIND_DURATION_FRAMES).max(1);
    if SECOND_WIND_USED.set(unit, sw_pack(sw_expire, 0)).is_err() {
        return;
    }
    state::track_second_wind_active(unit, sw_expire);
    // Lock at >=1 HP for 180 frames (12 game sec / 3s @ 60 TPS / 2s @ 90 TPS) with +50% ROF
    // and +20% move speed.
    let _ = Modifier::new(
        unit,
        Prop::Unkillable,
        ModifierOp::Override,
        1,
        SECOND_WIND_DURATION_FRAMES,
        0,
        GRP_P03_UNKILLABLE,
    );
    let _ = Modifier::new(
        unit,
        Prop::SpeedMultiplier,
        ModifierOp::Multiply,
        fixed(1.20),
        SECOND_WIND_DURATION_FRAMES,
        0,
        GRP_P03_SPEED,
    );
    let _ = Modifier::new(
        unit,
        Prop::ROFMultiplier,
        ModifierOp::Multiply,
        fixed(0.67),
        SECOND_WIND_DURATION_FRAMES,
        0,
        GRP_P03_ROF,
    );
    let _ = Modifier::new(
        unit,
        Prop::TintColor,
        ModifierOp::Override,
        0xFFD700,
        SECOND_WIND_DURATION_FRAMES,
        0,
        GRP_P03_TINT,
    );
    if let Some(anim) = first_anim(&["IRONFX", "WARPAWAY", "TWLT036"]) {
        let _ = Action::spawn_anim(unit, anim);
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ModDmgKind {
    Normal,
    KineticSplash,
    DelayedDebt,
}

fn armor_index_of(obj: Techno) -> usize {
    let Ok(ty_raw) = get(obj, Prop::Type) else {
        return 0;
    };
    let ty = TypeRef(ty_raw);
    let mut name_buf = [0u8; 64];
    let Ok(ty_name) = vera20k_sdk::name_of(NameKind::TechnoType, ty.id(), &mut name_buf) else {
        return 0;
    };
    let mut val_buf = [0u8; 32];
    let Ok(armor) = Rules::get(ty_name, "Armor", &mut val_buf) else {
        return 0;
    };
    let a = armor.trim_ascii();
    if a.eq_ignore_ascii_case("none") {
        0
    } else if a.eq_ignore_ascii_case("flak") {
        1
    } else if a.eq_ignore_ascii_case("plate") {
        2
    } else if a.eq_ignore_ascii_case("light") {
        3
    } else if a.eq_ignore_ascii_case("medium") {
        4
    } else if a.eq_ignore_ascii_case("heavy") {
        5
    } else if a.eq_ignore_ascii_case("wood") {
        6
    } else if a.eq_ignore_ascii_case("steel") {
        7
    } else if a.eq_ignore_ascii_case("concrete") {
        8
    } else if a.eq_ignore_ascii_case("special_1") {
        9
    } else if a.eq_ignore_ascii_case("special_2") {
        10
    } else {
        0
    }
}

fn warhead_verse_pct(wh: TypeRef, armor_idx: usize) -> i64 {
    let mut wh_buf = [0u8; 64];
    let Ok(wh_name) = vera20k_sdk::name_of(NameKind::Warhead, wh.id(), &mut wh_buf) else {
        return 100;
    };
    let mut v_buf = [0u8; 128];
    let Ok(verses) = Rules::get(wh_name, "Verses", &mut v_buf) else {
        return 100;
    };
    let Some(entry) = verses.split(',').nth(armor_idx) else {
        return 100;
    };
    let trimmed = entry.trim_ascii().trim_end_matches('%');
    vera20k_sdk::ini::int(trimmed).unwrap_or(100).max(0)
}

/// Applies module-originated damage (`P24`, `P19`, `G02`, `G04`, `P04`, `G35`, `P37`, `P34`)
/// through the victim's defensive pipeline (`P27` Iron Pulse, `P18` Micro Dodge, `G31` Armor
/// Plates, `P32` Energy Shield, `P34` Delayed Damage, `S26` Narrow Escape, and `P03` Second Wind).
/// Needed because VERA20k's no-reentry rule skips `decide_take_damage` for `Action::damage*`
/// invoked while `rules.wasm` is already on the call stack.
pub(crate) fn deal_mod_damage(
    victim: Techno,
    raw_dmg: i32,
    wh: TypeRef,
    source: Techno,
    source_house: House,
    kind: ModDmgKind,
) {
    if victim.is_none() || raw_dmg <= 0 {
        return;
    }
    let Ok(victim_house) = victim.owner() else {
        return;
    };
    let victim_hp = get(victim, Prop::Health).unwrap_or(0);
    if victim_hp <= 0 {
        return;
    }
    let now = frame();
    if get(victim_house, Prop::IsDefeated) == Ok(1)
        || state::slot_of(victim_house)
            .is_some_and(|s| s.defeat_blowup_frame.load(Relaxed) == now)
    {
        if !source.is_none() {
            let _ = Action::damage_from(victim, raw_dmg, wh, source);
        } else {
            let _ = Action::damage(victim, raw_dmg, wh);
        }
        return;
    }

    // 1. Victim-side P27 (Iron Pulse): 14s full damage immunity.
    if effects_b3::is_p27_shielded(victim, now) {
        return;
    }

    let is_delayed = kind == ModDmgKind::DelayedDebt;
    let victim_cat = object_category(victim);
    let victim_mask = state::house_mask(victim_house);
    let att_house = if !source_house.is_none() {
        source_house
    } else if !source.is_none() {
        source.owner().unwrap_or(House(NO_HANDLE))
    } else {
        House(NO_HANDLE)
    };

    // 2. Estimate real post-warhead, post-armor HP loss (`distance = 0`).
    let v_pct = if is_delayed {
        100
    } else {
        warhead_verse_pct(wh, armor_index_of(victim))
    };
    if v_pct <= 0 {
        return;
    }
    let armor_mult = get(victim, Prop::ArmorMultiplier).unwrap_or(FIXED_ONE);
    let armor_mult = if armor_mult > 0 { armor_mult } else { FIXED_ONE };
    let defended = (i64::from(raw_dmg) * FIXED_ONE) / armor_mult;
    let eff_dmg = ((defended * v_pct) / 100).max(1);
    let denom = armor_mult.saturating_mul(100);
    let eff_upper = ((i64::from(raw_dmg) * FIXED_ONE * v_pct + denom - 1) / denom).max(1);

    // 3. Victim-side P18 (Micro Dodge): 25% dodge against non-delayed hits on non-buildings.
    if !is_delayed
        && victim_cat != Some(Category::Building)
        && has(victim_mask, id::P18_MICRO_DODGE)
        && random(0, 99) < 25
    {
        state::queue_miss_dodge(victim, victim_house, att_house);
        return;
    }

    // 4. Batch 4 victim defenses (`G31` plates, `P32` shield, `P34` delay) for non-delayed hits.
    let mut b4 = if is_delayed {
        crate::effects_b4::Hit::NONE
    } else {
        let att_mask = if att_house.is_none() || att_house == victim_house {
            AugmentMask::EMPTY
        } else {
            state::house_mask(att_house)
        };
        crate::effects_b4::begin_hit(
            victim,
            victim_house,
            victim_mask,
            source,
            att_house,
            att_mask,
            wh.id(),
            true,
        )
    };
    let final_eff = if is_delayed {
        eff_dmg
    } else {
        crate::effects_b4::defend(&mut b4, eff_dmg, false)
    };
    if final_eff <= 0 {
        return;
    }

    // 5. Victim-side P03 (Second Wind): intercept lethal mod damage immediately so multi-blast
    //    chains (e.g. multiple P24 detonations in the same frame) can never kill through lock.
    let sw_eligible = matches!(
        victim_cat,
        Some(Category::Vehicle | Category::Aircraft)
    ) && !matches_any_type(victim, SECOND_WIND_EXCLUDED);
    let mut sw_can_save = false;
    if sw_eligible && has(victim_mask, id::P03_SECOND_WIND) {
        let (sw_until, _) = sw_unpack(SECOND_WIND_USED.get(victim).unwrap_or(0));
        let sw_active = state::second_wind_contains(victim) || (sw_until > 0 && now < sw_until);
        let sw_ready = sw_until == 0 || now >= sw_until + SECOND_WIND_COOLDOWN_FRAMES;
        if sw_active || sw_ready {
            sw_can_save = true;
            let lethal = final_eff >= victim_hp
                || (final_eff == eff_dmg && eff_upper >= victim_hp);
            if lethal {
                if !sw_active {
                    activate_second_wind_now(victim, now);
                }
                if victim_hp > 1 {
                    let _ = victim.set_health(1);
                }
                if has(victim_mask, id::P07_BERSERKER_BLOOD) {
                    apply_berserk_modifiers(victim);
                }
                if !is_delayed {
                    crate::effects_b4::finish_hit(&b4, (victim_hp - 1).max(0), true);
                }
                return;
            }
        }
    }

    // 6. Commit engine damage (preserve exact `raw_dmg` when unreduced, scale cleanly when
    //    partially absorbed by G31/P32/P34, and clamp safely away from accidental P03 death).
    let mut send_raw = if final_eff == eff_dmg {
        raw_dmg
    } else {
        ((i64::from(raw_dmg) * final_eff + eff_dmg / 2) / eff_dmg).max(1) as i32
    };
    if sw_can_save {
        let max_safe_raw = ((victim_hp - 1).max(0) * denom) / (FIXED_ONE * v_pct);
        if max_safe_raw <= 0 {
            return;
        }
        if i64::from(send_raw) > max_safe_raw {
            send_raw = max_safe_raw as i32;
        }
    }
    if send_raw <= 0 {
        return;
    }

    if kind == ModDmgKind::KineticSplash {
        crate::effects_b4::record_splash_hit(source, victim);
    }
    if !source.is_none() {
        let _ = Action::damage_from(victim, send_raw, wh, source);
    } else {
        let _ = Action::damage(victim, send_raw, wh);
    }
    if !is_delayed {
        crate::effects_b4::finish_hit(&b4, final_eff, false);
    }
}

/// Drains queued Second Wind (P03) activations, drops expired active entries (no expiry heal;
/// kill-only sustain), strips defeated houses' P03 locks, and flushes Collector execute (P13)
/// bounties right away.
pub fn flush_same_frame() {
    let now = frame();
    // Drop expired P03 entries (modifiers expire automatically; no guaranteed end-of-window heal),
    // and strip+finish any P03-locked unit whose owner has since been defeated (e.g.
    // under Phobos `Unkillable` clamp during `Blowup_All` / `Flag_To_Die`).
    state::drain_expired_or_defeated_second_wind(
        now,
        |unit| {
            unit.owner().is_ok_and(|h| {
                get(h, Prop::IsDefeated) == Ok(1)
                    || state::slot_of(h)
                        .is_some_and(|s| s.defeat_blowup_frame.load(Relaxed) == now)
            })
        },
        |_| {},
        |unit| {
            let _ = Action::remove_modifiers(unit, GRP_P03_UNKILLABLE, None);
            let _ = Action::remove_modifiers(unit, GRP_P03_SPEED, None);
            let _ = Action::remove_modifiers(unit, GRP_P03_ROF, None);
            let _ = Action::remove_modifiers(unit, GRP_P03_TINT, None);
            let _ = SECOND_WIND_USED.set(unit, 0);
            if let Ok(hp) = get(unit, Prop::Health) {
                if hp > 0 {
                    let c4_id = state::c4_warhead_id();
                    if c4_id >= 0 {
                        let wh = TypeRef::new(NameKind::Warhead, c4_id);
                        let _ = Action::damage(unit, (hp as i32).saturating_add(1000), wh);
                    }
                }
            }
        },
    );

    state::drain_second_wind(|unit| {
        let defeated = unit.owner().is_ok_and(|h| {
            get(h, Prop::IsDefeated) == Ok(1)
                || state::slot_of(h).is_some_and(|s| s.defeat_blowup_frame.load(Relaxed) == now)
        });
        if !defeated {
            activate_second_wind_now(unit, now);
        }
    });

    state::drain_collector_exec(|house, cell| {
        let _ = Action::add_money(house, state::scale_cash(150));
        if !cell.is_none() {
            // Use one-shot `WARPAWAY` (LoopCount=1); NEVER use `CHRONOAR` (LoopCount=-1 loops forever!).
            if let Some(anim) = first_anim(&["WARPAWAY", "TWLT070", "S_BANG48"]) {
                let _ = Action::spawn_anim(cell, anim);
            }
        }
    });

    state::drain_p06_spawns(spawn_p06_drone_now);

    effects_b2::flush_same_frame_b2(now);
    effects_b3::flush_same_frame_b3(now);
}

// ------------------------------------------------------------ Periodic ticks

fn tick_combat_cleanup(now: i32) {
    // Strip P07 Berserker Blood modifiers from units healed back >= 50% HP.
    state::retain_berserk(|unit| {
        if budget_left() < 120_000 {
            return true;
        }
        match get(unit, Prop::HealthPercent) {
            Ok(pct) if pct > 0 && pct < 50 => true,
            Ok(_) => {
                let _ = Action::remove_modifiers(unit, GRP_P07_FIRE, None);
                let _ = Action::remove_modifiers(unit, GRP_P07_ROF, None);
                let _ = Action::remove_modifiers(unit, GRP_P07_SPEED, None);
                let _ = Action::remove_modifiers(unit, GRP_P07_TINT, None);
                false
            }
            Err(_) => false,
        }
    });

    // Apply normal 4..5-captive overload damage to non-P09 stock `MIND` units.
    tick_stock_mind_overload(now);
}

/// One visit per house per game second, distributed over the frame cycle.
pub fn tick_periodic(now: i32) {
    if budget_left() < 120_000 {
        return;
    }
    if state::periodic_phase(now, 1) {
        tick_combat_cleanup(now);
    }
    let slots = state::periodic_slots(now, 0);
    if !slots.is_empty() {
        for slot in slots {
            if budget_left() < 120_000 {
                break;
            }
            let house = slot.house();
            let mask = slot.mask();
            if mask.is_empty() || get(house, Prop::IsDefeated) == Ok(1) {
                continue;
            }

            // P09: Catch any straggler YURI / YURIPR / MIND / YAPSYT every 60 frames
            // (new builds are already upgraded on Event::BIRTH) and keep YURIPR BuildLimit synced.
            if has(mask, id::P09_PSYCHIC_OVERCLOCK)
                && now - slot.last_p09_catchup.load(Relaxed) >= 60
            {
                slot.last_p09_catchup.store(now, Relaxed);
                upgrade_existing_psychic_assets(house, mask);
            }

            // S01: periodic subsidy every 60 game sec (900 frames; 15s @ 60 TPS), scaled.
            if has(mask, id::S01_WAR_BONDS)
                && now - slot.last_subsidy.load(Relaxed) >= SUBSIDY_INTERVAL_FRAMES
            {
                slot.last_subsidy.store(now, Relaxed);
                let _ = Action::add_money(house, state::scale_cash(300));
            }

            // S04: Heal buildings 3% every 8 game sec (120 frames; 2s @ 60 TPS).
            if has(mask, id::S04_IRON_BASTION)
                && now - slot.last_building_heal.load(Relaxed) >= REGEN_INTERVAL_FRAMES
            {
                slot.last_building_heal.store(now, Relaxed);
                heal_buildings(house);
            }

            // S11: Field Repair — heal damaged vehicles 3% every 8 game sec (120 frames; 2s @ 60 TPS).
            if has(mask, id::S11_FIELD_REPAIR)
                && now - slot.last_vehicle_heal.load(Relaxed) >= REGEN_INTERVAL_FRAMES
            {
                slot.last_vehicle_heal.store(now, Relaxed);
                heal_vehicles(house);
            }

            // P14: Secret Protocol — expire temporary IgnorePrerequisites after 8 min (7200 frames).
            let until = slot.ignore_prereq_until.load(Relaxed);
            if until > 0 && now >= until {
                expire_secret_protocol_window(slot);
            }

            // P14: Keep superweapon buildings built via Secret Protocol functional with full
            // countdown timers even in matches where the lobby "Super Weapons" option is OFF.
            if has(mask, id::P14_SECRET_PROTOCOL) {
                sync_p14_superweapons(slot);
            }

            // G06: Pause 5-min recharge timer while the granted Iron Curtain is still
            // unused/ready. Once fired/consumed, start a 5 game min (4500 frames) timer
            // and re-grant a ready Iron Curtain when it finishes.
            if has(mask, id::G06_IRON_SUPPORT) {
                if has_ready_iron_curtain(house) {
                    if slot.last_iron.load(Relaxed) != 0 {
                        slot.last_iron.store(0, Relaxed);
                        let _ = IRON_NEXT.set(house, 0);
                    }
                } else {
                    let due = slot.last_iron.load(Relaxed);
                    if due <= 0 {
                        let next_due = now + IRON_INTERVAL_FRAMES;
                        slot.last_iron.store(next_due, Relaxed);
                        let _ = IRON_NEXT.set(house, i64::from(next_due));
                    } else if now >= due {
                        slot.last_iron.store(0, Relaxed);
                        let _ = IRON_NEXT.set(house, 0);
                        grant_super_weapon_any(
                            house,
                            &["IronCurtainSpecial", "ForceShieldSpecial"],
                        );
                        if slot.is_human() {
                            let payload = [id::G06_IRON_SUPPORT, 1, 0, 0, 0, 0];
                            let _ = HEX_SPAWN.send(house, &payload);
                        }
                    }
                }
            }

            // G08: Elite 5-man infantry drop every 4 game min (3600 frames; 60s @ 60 TPS, matches stock Paradrop).
            if has(mask, id::G08_ELITE_PARADROP)
                && now - slot.last_paradrop.load(Relaxed) >= PARADROP_INTERVAL_FRAMES
            {
                slot.last_paradrop.store(now, Relaxed);
                let _ = PARADROP_NEXT.set(house, i64::from(now + PARADROP_INTERVAL_FRAMES));
                spawn_elite_paradrop(slot);
            }

            // P04: Precision orbital strike on visible enemy mobile units every 3 game min (2700 frames; 45s @ 60 TPS).
            if has(mask, id::P04_ORBITAL_STRIKE)
                && now - slot.last_orbital.load(Relaxed) >= ORBITAL_INTERVAL_FRAMES
            {
                if run_orbital_strike(slot) {
                    slot.last_orbital.store(now, Relaxed);
                    let _ = ORBITAL_NEXT.set(house, i64::from(now + ORBITAL_INTERVAL_FRAMES));
                } else {
                    // Retry in 20 game sec (300 frames; 5s @ 60 TPS) once enemy mobile units enter vision.
                    slot.last_orbital
                        .store(now - (ORBITAL_INTERVAL_FRAMES - ORBITAL_RETRY_FRAMES), Relaxed);
                    let _ = ORBITAL_NEXT.set(house, i64::from(now + ORBITAL_RETRY_FRAMES));
                }
            }

            // P10: Iron Tide — Soviet heavy armor regenerates 5% HP every 8 game sec (120 frames; 2s @ 60 TPS).
            if has(mask, id::P10_IRON_TIDE)
                && now - slot.last_iron_tide_heal.load(Relaxed) >= IRON_TIDE_HEAL_INTERVAL_FRAMES
            {
                slot.last_iron_tide_heal.store(now, Relaxed);
                heal_soviet_heavy(house);
            }
        }
    }

    if budget_left() >= 120_000 {
        effects_b2::tick_periodic_b2(now);
    }
    if budget_left() >= 120_000 {
        effects_b3::tick_periodic_b3(now);
    }
    sync_native_sw_timer_count();
}

// ------------------------------------------------------------ Helpers

fn seed_live_unit_costs() {
    if state::UNIT_COSTS_SEEDED.swap(1, Relaxed) != 0 {
        return;
    }
    let mut buf = [0i64; 64];
    for slot in state::active_slots() {
        if budget_left() < 120_000 {
            break;
        }
        let mut after = 0;
        for _ in 0..8 {
            if budget_left() < 110_000 {
                break;
            }
            let Ok((n, next)) = Find::objects()
                .owned_by(slot.house())
                .where_prop(Prop::Category, Op::Ne, Category::Building as i64)
                .page(&mut buf, after)
            else {
                break;
            };
            for &raw in &buf[..n] {
                let obj = Techno(raw);
                if let Ok(cost) = obj.type_ref().and_then(|ty| get(ty, Prop::Cost)) {
                    if cost > 0 {
                        state::record_unit_cost(obj, cost as i32);
                    }
                }
            }
            if next == 0 {
                break;
            }
            after = next;
        }
    }
}

fn has(mask: AugmentMask, aug_id: u8) -> bool {
    mask.has(aug_id)
}

pub(crate) fn matches_any_type(obj: Techno, names: &[&str]) -> bool {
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

pub(crate) fn preserve_unit_state(new_unit: Techno, rank: i64, hp: Option<i64>, facing: Option<i64>) {
    // Prevent mod in-place replacements (`P09` upgrades, `S13` power plants & reactor crew)
    // from re-entering `on_object_entered_map` via `Action::create_object`'s `Birth(obj, None)`.
    let _ = BIRTH_DONE.set(new_unit, 1);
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
fn try_upgrade_yuri_unit(obj: Techno, house: House, mask: AugmentMask) -> bool {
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
    let was_free = is_free_unit(obj);
    let upgraded = Action::create_object(cell, dst_ty, house)
        .ok()
        .or_else(|| spawn_near(cell, dst_ty, house));
    if let Some(new_unit) = upgraded {
        if was_free {
            mark_free_unit(new_unit);
        }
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

/// Replaces stock `MIND` -> `MIND2` (6 safe pips, zero overload VFX at 1..6
/// captives, native overload at 7+).
fn try_upgrade_mastermind(obj: Techno, house: House, mask: AugmentMask) -> bool {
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
    let was_free = is_free_unit(obj);

    // Remove first so `MIND2` spawns cleanly on the exact same cell.
    let _ = Action::remove(obj);
    let upgraded = Action::create_object(cell, dst_ty, house)
        .ok()
        .or_else(|| spawn_near(cell, dst_ty, house));
    if let Some(new_unit) = upgraded {
        if was_free {
            mark_free_unit(new_unit);
        }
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
        if was_free {
            mark_free_unit(restored);
        }
        preserve_unit_state(restored, rank, hp, facing);
        apply_passive_modifiers(restored, Category::Vehicle, mask);
    }
    false
}

/// Replaces stock Psychic Tower `YAPSYT` -> `YAPSYT2` (doubled 6-target control).
fn try_upgrade_psychic_tower(obj: Techno, house: House, mask: AugmentMask) -> bool {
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

pub(crate) fn collect_owned_of_type(house: House, ty: TypeRef, out: &mut [i64; 32]) -> usize {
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

fn upgrade_existing_psychic_assets(house: House, mask: AugmentMask) {
    let mut buf = [NO_HANDLE; 32];
    for name in ["YURI", "YURIPR"] {
        if let Ok(ty) = TypeRef::techno_type(name) {
            let n = collect_owned_of_type(house, ty, &mut buf);
            for &raw in &buf[..n] {
                if budget_left() < 100_000 { return; }
                let _ = try_upgrade_yuri_unit(Techno(raw), house, mask);
            }
        }
    }
    if let Ok(ty) = TypeRef::techno_type("MIND") {
        let n = collect_owned_of_type(house, ty, &mut buf);
        for &raw in &buf[..n] {
            if budget_left() < 100_000 { return; }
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
        if budget_left() < 100_000 {
            break;
        }
        let Ok((n, next)) = Find::objects()
            .owned_by(house)
            .where_prop(Prop::OnMap, Op::Eq, 1)
            .where_prop(Prop::HealthPercent, Op::Lt, 100)
            .page(&mut buf, after)
        else {
            break;
        };
        for &raw in &buf[..n] {
            let obj = Techno(raw);
            if budget_left() < 80_000 { return; }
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

pub(crate) fn object_category(obj: Techno) -> Option<Category> {
    match get(obj, Prop::Category).ok()? {
        0 => Some(Category::Infantry),
        1 => Some(Category::Vehicle),
        2 => Some(Category::Aircraft),
        3 => Some(Category::Building),
        _ => None,
    }
}

pub(crate) fn mark_free_unit(unit: Techno) {
    let _ = FREE_UNIT.set(unit, 1);
    state::record_free_unit(unit);
}

pub(crate) fn is_free_unit(unit: Techno) -> bool {
    match FREE_UNIT.get(unit) {
        Ok(value) => value == 1,
        Err(_) => state::is_free_unit_cached(unit),
    }
}

pub(crate) fn is_naval_vehicle(obj: Techno) -> bool {
    let Ok(ty_raw) = get(obj, Prop::Type) else {
        return false;
    };
    let ty = TypeRef(ty_raw);
    let mut name_buf = [0u8; 64];
    let Ok(ty_name) = vera20k_sdk::name_of(NameKind::TechnoType, ty.id(), &mut name_buf) else {
        return false;
    };
    let mut val_buf = [0u8; 32];
    if let Ok(v) = Rules::get(ty_name, "Naval", &mut val_buf) {
        if matches!(v.trim_ascii().as_bytes().first(), Some(b'y' | b'Y' | b't' | b'T' | b'1')) {
            return true;
        }
    }
    false
}

pub(crate) fn is_trainable(obj: Techno) -> bool {
    // Mind-control Yuri infantry (`YURI`/`YURIPR` and overclocked clones) should not
    // receive promotion stars from S03 or bonus spawns.
    if matches_any_type(obj, &["YURI", YURI2_TYPE, "YURIPR", YURIPR2_TYPE]) {
        return false;
    }
    let Ok(ty_raw) = get(obj, Prop::Type) else {
        return true;
    };
    let ty = TypeRef(ty_raw);
    let mut name_buf = [0u8; 64];
    let Ok(ty_name) = vera20k_sdk::name_of(NameKind::TechnoType, ty.id(), &mut name_buf) else {
        return true;
    };
    let mut val_buf = [0u8; 32];
    if let Ok(v) = Rules::get(ty_name, "Trainable", &mut val_buf) {
        if matches!(v.trim_ascii().as_bytes().first(), Some(b'n' | b'N' | b'f' | b'F' | b'0')) {
            return false;
        }
    }
    true
}

pub(crate) fn is_free_slave_unit(obj: Techno) -> bool {
    if matches_any_type(obj, &["SLAV"]) {
        return true;
    }
    let Ok(ty_raw) = get(obj, Prop::Type) else {
        return false;
    };
    let ty = TypeRef(ty_raw);
    let mut name_buf = [0u8; 64];
    let Ok(ty_name) = vera20k_sdk::name_of(NameKind::TechnoType, ty.id(), &mut name_buf) else {
        return false;
    };
    let mut val_buf = [0u8; 32];
    if let Ok(v) = Rules::get(ty_name, "Slaved", &mut val_buf) {
        if matches!(v.trim_ascii().as_bytes().first(), Some(b'y' | b'Y' | b't' | b'T' | b'1')) {
            return true;
        }
    }
    false
}

pub(crate) fn has_deploys_into(obj: Techno) -> bool {
    let Ok(ty_raw) = get(obj, Prop::Type) else {
        return false;
    };
    let ty = TypeRef(ty_raw);
    let mut name_buf = [0u8; 64];
    let Ok(ty_name) = vera20k_sdk::name_of(NameKind::TechnoType, ty.id(), &mut name_buf) else {
        return false;
    };
    let mut val_buf = [0u8; 32];
    if let Ok(v) = Rules::get(ty_name, "DeploysInto", &mut val_buf) {
        if !v.trim_ascii().is_empty() {
            return true;
        }
    }
    false
}

pub(crate) fn is_non_combat_utility_vehicle(obj: Techno) -> bool {
    let Ok(ty_raw) = get(obj, Prop::Type) else {
        return false;
    };
    let ty = TypeRef(ty_raw);
    let mut name_buf = [0u8; 64];
    let Ok(ty_name) = vera20k_sdk::name_of(NameKind::TechnoType, ty.id(), &mut name_buf) else {
        return false;
    };
    let mut val_buf = [0u8; 32];
    for key in ["Harvester", "ResourceGatherer", "DeploysInto"] {
        if let Ok(v) = Rules::get(ty_name, key, &mut val_buf) {
            let trimmed = v.trim_ascii();
            if key == "DeploysInto" {
                if !trimmed.is_empty() {
                    return true;
                }
            } else if matches!(trimmed.as_bytes().first(), Some(b'y' | b'Y' | b't' | b'T' | b'1')) {
                return true;
            }
        }
    }
    false
}

fn promote_existing_units(house: House, limit: usize) {
    let mut buf = [0i64; 64];
    let mut promoted = 0usize;
    let mut after = 0;
    while promoted < limit {
        let Ok((n, next)) = Find::objects()
            .owned_by(house)
            .where_prop(Prop::OnMap, Op::Eq, 1)
            .page(&mut buf, after)
        else {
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
            if !is_trainable(obj) || is_free_slave_unit(obj) {
                continue;
            }
            if cat == Category::Vehicle && is_non_combat_utility_vehicle(obj) {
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

fn heal_vehicles(house: House) {
    let mut buf = [0i64; 64];
    let mut after = 0;
    for _ in 0..4 {
        if budget_left() < 100_000 {
            break;
        }
        let Ok((n, next)) = Find::objects()
            .owned_by(house)
            .where_prop(Prop::Category, Op::Eq, Category::Vehicle as i64)
            .where_prop(Prop::OnMap, Op::Eq, 1)
            .where_prop(Prop::HealthPercent, Op::Lt, 100)
            .page(&mut buf, after)
        else {
            break;
        };
        for &raw in &buf[..n] {
            let v = Techno(raw);
            if let Ok(strength) = get(v, Prop::Strength) {
                let amount = ((strength * 4) / 100).max(12) as i32;
                let _ = Action::heal(v, amount);
            }
        }
        if next == 0 {
            break;
        }
        after = next;
    }
}

fn spawn_air_supremacy(slot: &HouseSlot) {
    let house = slot.house();
    let mask = slot.mask();
    let mut spawned = 0u8;
    let mut last_cell = Cell(NO_HANDLE);

    match slot.side() {
        Side::Allied => {
            let has_pad = ["GAAIRC", "AMRADR"].iter().any(|name| {
                TypeRef::techno_type(name)
                    .ok()
                    .is_some_and(|ty| house_owns_type(house, ty))
            });
            if has_pad {
                if let Some(ty) = first_techno(&["BEAG", "ORCA"]) {
                    if let Some((unit, cell)) = spawn_unit_for_house(house, ty, false) {
                        mark_free_unit(unit);
                        let _ = set(unit, Prop::Rank, 1);
                        let ucat = object_category(unit).unwrap_or(Category::Aircraft);
                        apply_passive_modifiers(unit, ucat, mask);
                        spawned += 1;
                        last_cell = cell;
                    }
                }
            }
            if spawned == 0 {
                if let Some(ty) = first_techno(&["JUMPJET", "E1"]) {
                    for _ in 0..2 {
                        if let Some((unit, cell)) = spawn_unit_for_house(house, ty, false) {
                            mark_free_unit(unit);
                            let _ = set(unit, Prop::Rank, 1);
                            apply_passive_modifiers(unit, Category::Infantry, mask);
                            spawned += 1;
                            last_cell = cell;
                        }
                    }
                }
            }
        }
        Side::Soviet => {
            if let Some(ty) = first_techno(&["SCHP", "ZEP"]) {
                if let Some((unit, cell)) = spawn_unit_for_house(house, ty, false) {
                    mark_free_unit(unit);
                    let _ = set(unit, Prop::Rank, 1);
                    let ucat = object_category(unit).unwrap_or(Category::Aircraft);
                    apply_passive_modifiers(unit, ucat, mask);
                    spawned += 1;
                    last_cell = cell;
                }
            }
        }
        Side::Yuri => {
            if let Some(ty) = first_techno(&["DISK", "SCHP"]) {
                if let Some((unit, cell)) = spawn_unit_for_house(house, ty, false) {
                    mark_free_unit(unit);
                    let _ = set(unit, Prop::Rank, 1);
                    let ucat = object_category(unit).unwrap_or(Category::Vehicle);
                    apply_passive_modifiers(unit, ucat, mask);
                    spawned += 1;
                    last_cell = cell;
                }
            }
        }
    }
    if spawned > 0 {
        notify_spawn(slot, id::G09_AIR_SUPREMACY, spawned, last_cell);
    }
}

fn spawn_secret_protocol(slot: &HouseSlot) {
    let house = slot.house();
    let mask = slot.mask();
    let ty_opt = match slot.side() {
        Side::Allied => first_techno(&["APOC", "HTNK"]),
        Side::Soviet => first_techno(&["SREF", "MTNK"]),
        Side::Yuri => first_techno(&["APOC", "HTNK"]),
    };
    let anim = first_anim(&["CHRONOTG", "WARPAWAY", "TWLT070"]);
    let mut spawned = 0u8;
    let mut last_cell = Cell(NO_HANDLE);
    if let Some(ty) = ty_opt {
        if let Some((tank, cell)) = spawn_unit_for_house(house, ty, false) {
            mark_free_unit(tank);
            let _ = BORN_ELITE.set(tank, BORN_ELITE_FLAG);
            let _ = set(tank, Prop::Rank, 2);
            apply_passive_modifiers(tank, Category::Vehicle, mask);
            let _ = Modifier::new(
                tank,
                Prop::TintColor,
                ModifierOp::Override,
                0x60FFAA,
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
        notify_spawn(slot, id::P14_SECRET_PROTOCOL, spawned, last_cell);
    }
}

/// 8 game minutes (`480` game seconds at 15 fps; ~2 real minutes at 60 fps):
/// comfortably enough to build two `$5000` Superweapons sequentially on 1 ConYard
/// (`2 * 3132 = 6264` frames + ~62s click/placement/power margin).
const SECRET_PROTOCOL_DURATION_FRAMES: i32 = 7200;

/// Identical-cameo faction duplicate TechnoTypes temporarily hidden during P14 so
/// the sidebar does not show 3 identical Engineers, 4 Attack Dogs, or 2 Airfields.
/// Re-allowed on window expiry so capturing enemy barracks later still works normally.
fn p14_temp_duplicate_types(slot: &HouseSlot) -> [&'static str; 5] {
    let (dup_eng1, dup_eng2) = match slot.side() {
        Side::Allied => ("SENGINEER", "YENGINEER"),
        Side::Soviet => ("ENGINEER", "YENGINEER"),
        Side::Yuri => ("ENGINEER", "SENGINEER"),
    };
    let dup_airfield = if state::is_americans(slot.house()) {
        "GAAIRC"
    } else {
        "AMRADR"
    };
    ["YDOG", "YADOG", dup_eng1, dup_eng2, dup_airfield]
}

fn enable_secret_protocol_window(slot: &HouseSlot, now: i32) {
    let house = slot.house();
    // Forbid every non-multiplayer / unbuildable / internal-clone TechnoType BEFORE
    // enabling `IgnorePrerequisites = 1` so the sidebar stays 100% clean (0 MISSING CAMEO).
    state::for_each_non_playable_type(|ty| {
        let _ = Action::allow_type(house, ty, false);
    });
    for dup_name in p14_temp_duplicate_types(slot) {
        if let Ok(ty) = TypeRef::techno_type(dup_name) {
            let _ = Action::allow_type(house, ty, false);
        }
    }
    let _ = set(house, Prop::IgnorePrerequisites, 1);
    let until = now + SECRET_PROTOCOL_DURATION_FRAMES;
    slot.ignore_prereq_until.store(until, Relaxed);
    let _ = SECRET_UNTIL.set(house, i64::from(until));
}

fn expire_secret_protocol_window(slot: &HouseSlot) {
    let house = slot.house();
    slot.ignore_prereq_until.store(0, Relaxed);
    let _ = SECRET_UNTIL.set(house, 0);
    for dup_name in p14_temp_duplicate_types(slot) {
        if let Ok(ty) = TypeRef::techno_type(dup_name) {
            let _ = Action::allow_type(house, ty, true);
        }
    }
    let _ = set(house, Prop::IgnorePrerequisites, 0);
}

/// Ensures superweapon buildings constructed via `P14_SECRET_PROTOCOL` charge and fire
/// normally even when the lobby `SuperWeapons` toggle is OFF.
///
/// - When `SuperWeapons` is ON: native `grant_provided_supers` activates the superweapon
///   as soon as construction finishes, so `Find::super_weapons()` is already non-empty
///   and this fallback is a no-op (preserving 100% native low-power/sell/destroy logic).
/// - When `SuperWeapons` is OFF: once a building finishes construction (`OnMap == 1`,
///   `UnderConstruction == 0`) and its superweapon is not active, we grant a charging
///   `one_time_super_weapon` (`TAction 33`, starts at 0% with the normal 5m/10m timer).
///   Firing consumes it and the next second starts the next recharge cycle if the building
///   still stands; selling/losing the building resets any P14-granted charge to 0% so
///   building-and-selling cannot be exploited.
fn sync_p14_superweapons(slot: &HouseSlot) {
    let house = slot.house();
    let mut granted = slot.p14_sw_granted_mask.load(Relaxed);
    let mut changed = false;
    for (idx, &(bldg_name, sw_name)) in P14_SUPERWEAPON_BUILDINGS.iter().enumerate() {
        if budget_left() < 100_000 {
            break;
        }
        let bit = 1u32 << idx;
        let (Ok(bldg_ty), Ok(sw_ty)) = (
            TypeRef::techno_type(bldg_name),
            TypeRef::super_weapon(sw_name),
        ) else {
            continue;
        };
        let owns_ready_bldg = Find::objects()
            .owned_by(house)
            .of_type(bldg_ty)
            .where_prop(Prop::OnMap, Op::Eq, 1)
            .where_prop(Prop::UnderConstruction, Op::Eq, 0)
            .first()
            != NO_HANDLE;
        let sw_active = Find::super_weapons()
            .owned_by(house)
            .of_type(sw_ty)
            .first()
            != NO_HANDLE;
        if owns_ready_bldg {
            if !sw_active && Action::one_time_super_weapon(house, sw_ty).is_ok() {
                // `one_time_super_weapon` starts ready; reset immediately so it runs
                // the full normal recharge countdown from 0% just like a native silo.
                let _ = Action::super_weapon_reset(house, sw_ty);
                granted |= bit;
                changed = true;
            }
        } else if (granted & bit) != 0 {
            if sw_active {
                let _ = Action::super_weapon_reset(house, sw_ty);
            } else {
                granted &= !bit;
                changed = true;
            }
        }
    }
    if changed {
        slot.p14_sw_granted_mask.store(granted, Relaxed);
    }
}

fn heal_buildings(house: House) {
    let mut buf = [0i64; 64];
    let mut after = 0;
    for _ in 0..4 {
        if budget_left() < 100_000 {
            break;
        }
        let Ok((n, next)) = Find::objects()
            .owned_by(house)
            .where_prop(Prop::Category, Op::Eq, Category::Building as i64)
            .where_prop(Prop::OnMap, Op::Eq, 1)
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
    let mut spawned = 0u8;
    let mut last_cell = Cell(NO_HANDLE);
    for _ in 0..5 {
        if let Some((unit, cell)) = spawn_unit_for_house(house, inf_ty, false) {
            mark_free_unit(unit);
            let _ = BORN_ELITE.set(unit, 1);
            let _ = set(unit, Prop::Rank, 2);
            apply_passive_modifiers(unit, Category::Infantry, mask);
            let _ = Modifier::new(
                unit,
                Prop::TintColor,
                ModifierOp::Override,
                0xFFD860,
                45,
                0,
                GRP_PICK_FLASH,
            );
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
    let anim = first_anim(&["CHRONOTG", "WARPAWAY", "TWLT070"]);
    let mut spawned = 0u8;
    let mut last_cell = Cell(NO_HANDLE);
    for tank_opt in roster {
        let Some(tank_ty) = tank_opt else {
            continue;
        };
        if let Some((tank, cell)) = spawn_unit_for_house(house, tank_ty, true) {
            mark_free_unit(tank);
            let _ = BORN_ELITE.set(tank, BORN_ELITE_FLAG | BORN_ELITE_MC_IMMUNE);
            let _ = set(tank, Prop::Rank, 2);
            let ucat = object_category(tank).unwrap_or(Category::Vehicle);
            apply_passive_modifiers(tank, ucat, mask);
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
        let _ = Action::add_money(house, state::scale_cash(3500));
        log("【海克斯】超时空奇袭：未找到可通行陆地格，已自动折算应急资金。");
    }
}

pub(crate) fn notify_spawn(slot: &HouseSlot, aug_id: u8, count: u8, cell: Cell) {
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

/// Collects living houses having `rel` (`Ally` or `Enemy`) with `house`, excluding `house`.
/// For `Ally`, restricts to combatant slots (`state::slot_of`); for `Enemy`, includes all
/// living enemy houses so map-placed enemy factions are also covered.
pub(crate) fn collect_living_related_houses(
    house: House,
    rel: Relation,
    out: &mut [House; hextech_data::MAX_HOUSES],
) -> usize {
    let mut count = 0usize;
    let mut buf = [NO_HANDLE; hextech_data::MAX_HOUSES];
    let mut after = 0;
    let require_slot = rel == Relation::Ally;
    for _ in 0..2 {
        let Ok((n, next)) = Find::houses()
            .seen_by(house)
            .where_prop(Prop::Relation, Op::Eq, rel as i64)
            .page(&mut buf, after)
        else {
            break;
        };
        for &raw in &buf[..n] {
            if count >= out.len() {
                return count;
            }
            let h = House(raw);
            if h == house {
                continue;
            }
            if require_slot && state::slot_of(h).is_none() {
                continue;
            }
            if get(h, Prop::IsDefeated) != Ok(1) {
                out[count] = h;
                count += 1;
            }
        }
        if next == 0 {
            break;
        }
        after = next;
    }
    count
}

/// Precision anti-army orbital strike: locks onto up to 4 distinct visible enemy
/// mobile units (never targets buildings/ConYards, never strikes shrouded fog,
/// never double-stacks the same cell). Returns `true` if at least 1 strike fired.
fn run_orbital_strike(slot: &HouseSlot) -> bool {
    if budget_left() < 140_000 {
        return false;
    }
    let house = slot.house();
    let Some(wh) = first_warhead(&[HEX_ORBITAL_WH, "AP", "SA"]) else {
        return false;
    };
    // Layered orbital strike VFX (all verified finite `loop_count=0`, `next=None`):
    // sky-to-ground ion beam + lightning blast fireball + expanding shockwave ring.
    let beam_anim = first_anim(&["IONBEAM"]);
    let blast_anim = first_anim(&["EXPLOLB", "TWLT070", "S_BANG48"]);
    let ring_anim = first_anim(&["RING1", "TWLT070"]);

    let mut enemies = [House(NO_HANDLE); hextech_data::MAX_HOUSES];
    let ecount = collect_living_related_houses(house, Relation::Enemy, &mut enemies);
    if ecount == 0 {
        return false;
    }
    let start = random(0, (ecount - 1) as i32) as usize;

    // Collect distinct, well-separated enemy mobile unit cells currently IN VISION,
    // querying each enemy via indexed `owned_by(eh)` (never a full-map scan).
    let mut targets = [Cell(NO_HANDLE); 24];
    let mut tcount = 0usize;
    let mut buf = [0i64; 64];
    for offset in 0..ecount {
        if tcount >= targets.len() || budget_left() < 120_000 {
            break;
        }
        let eh = enemies[(start + offset) % ecount];
        let mut after = 0;
        for _ in 0..2 {
            if tcount >= targets.len() || budget_left() < 110_000 {
                break;
            }
            let Ok((n, next)) = Find::objects()
                .owned_by(eh)
                .seen_by(house)
                .where_prop(Prop::Visible, Op::Eq, 1)
                .where_prop(Prop::Category, Op::Ne, Category::Building as i64)
                .where_prop(Prop::OnMap, Op::Eq, 1)
                .page(&mut buf, after)
            else {
                break;
            };
            for &raw in &buf[..n] {
                if tcount >= targets.len() {
                    break;
                }
                let obj = Techno(raw);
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
            if next == 0 {
                break;
            }
            after = next;
        }
    }

    if tcount == 0 {
        return false;
    }

    // Strike up to 4 distinct visible targets without replacement.
    let strikes = tcount.min(4);
    let mut last_pick = Cell(NO_HANDLE);
    for _ in 0..strikes {
        let idx = random(0, (tcount - 1) as i32) as usize;
        let pick = targets[idx];
        tcount -= 1;
        targets[idx] = targets[tcount];
        if let Some(a) = beam_anim {
            let _ = Action::spawn_anim(pick, a);
        }
        if let Some(a) = blast_anim {
            let _ = Action::spawn_anim(pick, a);
        }
        if let Some(a) = ring_anim {
            let _ = Action::spawn_anim(pick, a);
        }
        // Enemy-only orbital blast (1.8-cell radius, 260 center -> 35% edge falloff)
        // routed through `deal_mod_damage` so P03/P27/P32/P34/G31/P18 all apply properly.
        let px = i64::from(pick.x()) * 256 + 128;
        let py = i64::from(pick.y()) * 256 + 128;
        let mut hit_count = 0usize;
        let mut near_buf = [0i64; 32];
        for &eh in &enemies[..ecount] {
            if hit_count >= 24 || budget_left() < 90_000 {
                break;
            }
            if let Ok((n, _)) = Find::objects()
                .owned_by(eh)
                .near(pick, 461)
                .where_prop(Prop::OnMap, Op::Eq, 1)
                .page(&mut near_buf, 0)
            {
                for &raw in &near_buf[..n] {
                    if hit_count >= 24 {
                        break;
                    }
                    let tgt = Techno(raw);
                    let dist = match (get(tgt, Prop::X), get(tgt, Prop::Y)) {
                        (Ok(tx), Ok(ty)) => {
                            let dx = (tx - px).abs();
                            let dy = (ty - py).abs();
                            // Fast octagon distance approximation (within ~3% of Euclidean).
                            dx.max(dy) + (dx.min(dy) * 3) / 8
                        }
                        _ => 0,
                    };
                    if dist > 461 {
                        continue;
                    }
                    // Linear falloff: 100% at center -> 35% at 461 leptons (matches HEX_ORBITAL_WH).
                    let dmg = (260 * (46100 - dist * 65) / 46100).clamp(91, 260) as i32;
                    deal_mod_damage(tgt, dmg, wh, Techno(NO_HANDLE), house, ModDmgKind::Normal);
                    hit_count += 1;
                }
            }
        }
        last_pick = pick;
    }
    notify_spawn(slot, id::P04_ORBITAL_STRIKE, strikes as u8, last_pick);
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
            .where_prop(Prop::OnMap, Op::Eq, 1)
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
            let obj = Find::objects()
                .owned_by(house)
                .of_type(ty)
                .where_prop(Prop::OnMap, Op::Eq, 1)
                .first();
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
            .where_prop(Prop::OnMap, Op::Eq, 1)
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
        if let Ok((n, _)) = Find::objects()
            .owned_by(house)
            .where_prop(Prop::OnMap, Op::Eq, 1)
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
    count
}

pub(crate) fn spawn_unit_for_house(
    house: House,
    kind: TypeRef,
    prefer_frontline: bool,
) -> Option<(Techno, Cell)> {
    if budget_left() < 110_000 {
        return None;
    }
    let mut anchors = [Cell(NO_HANDLE); 12];
    let n = collect_spawn_anchors(house, prefer_frontline, &mut anchors);
    for &anchor in &anchors[..n] {
        if budget_left() < 100_000 {
            return None;
        }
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
    let mut tries = 0u32;

    for r in 1..=14i32 {
        if budget_left() < 100_000 {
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
                tries += 1;
                if (tries & 7) == 0 && budget_left() < 100_000 {
                    return None;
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
                tries += 1;
                if (tries & 7) == 0 && budget_left() < 100_000 {
                    return None;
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

pub(crate) enum SpawnErr {
    BudgetStop,
    NoCell,
}

/// Compact local spawn around `center` (tries `r = 0..=max_r`, starting on the
/// exact cell first — ideal for Drone Infection on wreckage and G05 beside factories).
pub(crate) fn spawn_near_compact(center: Cell, kind: TypeRef, house: House, max_r: i32) -> Option<Techno> {
    spawn_near_compact_try(center, kind, house, max_r).ok()
}

pub(crate) fn spawn_near_compact_try(
    center: Cell,
    kind: TypeRef,
    house: House,
    max_r: i32,
) -> core::result::Result<Techno, SpawnErr> {
    let cx = i32::from(center.x());
    let cy = i32::from(center.y());
    if cx >= 2 && cy >= 2 && cx <= 509 && cy <= 509 {
        if let Ok(unit) = Action::create_object(center, kind, house) {
            return Ok(unit);
        }
    }
    let mut tries = 0u32;
    for r in 1..=max_r {
        if budget_left() < 100_000 {
            return Err(SpawnErr::BudgetStop);
        }
        for dx in -r..=r {
            for dy in [-r, r] {
                let nx = cx + dx;
                let ny = cy + dy;
                if nx < 2 || ny < 2 || nx > 509 || ny > 509 {
                    continue;
                }
                tries += 1;
                if (tries & 7) == 0 && budget_left() < 100_000 {
                    return Err(SpawnErr::BudgetStop);
                }
                let cell = Cell::at(nx as u16, ny as u16);
                if let Ok(unit) = Action::create_object(cell, kind, house) {
                    return Ok(unit);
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
                tries += 1;
                if (tries & 7) == 0 && budget_left() < 100_000 {
                    return Err(SpawnErr::BudgetStop);
                }
                let cell = Cell::at(nx as u16, ny as u16);
                if let Ok(unit) = Action::create_object(cell, kind, house) {
                    return Ok(unit);
                }
            }
        }
    }
    Err(SpawnErr::NoCell)
}

/// Local fallback spawn around a unit's cell (used by P09 in-place upgrades).
fn spawn_near(center: Cell, kind: TypeRef, house: House) -> Option<Techno> {
    spawn_near_wide(center, kind, house).map(|(u, _)| u)
}

#[derive(Clone, Copy)]
pub(crate) struct SwRef(pub(crate) i64);

impl Ref for SwRef {
    fn raw(self) -> i64 {
        self.0
    }
}

const SW_TIMER_CACHE_CAP: usize = 16;
static SW_TIMER_CACHE_TY: [AtomicI64; SW_TIMER_CACHE_CAP] =
    [const { AtomicI64::new(NO_HANDLE) }; SW_TIMER_CACHE_CAP];
/// `0` = empty, `1` = ShowTimer=no, `2` = ShowTimer=yes.
static SW_TIMER_CACHE_FLAG: [AtomicU32; SW_TIMER_CACHE_CAP] =
    [const { AtomicU32::new(0) }; SW_TIMER_CACHE_CAP];
static LAST_NATIVE_SW_COUNT: AtomicU32 = AtomicU32::new(u32::MAX);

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
    let shows = vera20k_sdk::name_of(NameKind::SuperWeapon, ty.id(), &mut name_buf)
        .ok()
        .and_then(|name| Rules::get(state::trim_ascii(name), "ShowTimer", &mut val_buf).ok())
        .is_some_and(|v| {
            matches!(
                state::trim_ascii(v).as_bytes().first(),
                Some(b'y' | b'Y' | b't' | b'T' | b'1')
            )
        });
    if let Some(i) = empty {
        SW_TIMER_CACHE_TY[i].store(ty.0, Relaxed);
        SW_TIMER_CACHE_FLAG[i].store(if shows { 2 } else { 1 }, Relaxed);
    }
    shows
}

/// Publishes the total count of active `ShowTimer=yes` native superweapon timer lines
/// across ALL houses so `ui.wasm` bottom-right augment timers stack cleanly above enemy
/// and allied superweapons (since `client_find(SCOPE_SUPER_WEAPONS)` only lists own supers).
fn sync_native_sw_timer_count() {
    if budget_left() < 90_000 {
        return;
    }
    let mut buf = [0i64; 32];
    let mut after = 0;
    let mut shown = 0u32;
    for _ in 0..2 {
        let Ok((n, next)) = Find::super_weapons().page(&mut buf, after) else {
            break;
        };
        for &raw in &buf[..n] {
            if let Ok(ty_raw) = get(SwRef(raw), Prop::Type) {
                if sw_type_shows_timer(TypeRef(ty_raw)) {
                    shown += 1;
                    if shown >= 8 {
                        break;
                    }
                }
            }
        }
        if next == 0 || shown >= 8 {
            break;
        }
        after = next;
    }
    if LAST_NATIVE_SW_COUNT.swap(shown, Relaxed) != shown {
        let _ = NATIVE_SW_TIMERS.set(i64::from(shown));
    }
}

fn iron_support_sw_type() -> Option<TypeRef> {
    TypeRef::super_weapon("IronCurtainSpecial")
        .ok()
        .or_else(|| TypeRef::super_weapon("ForceShieldSpecial").ok())
}

fn has_ready_iron_curtain(house: House) -> bool {
    let Some(sw_ty) = iron_support_sw_type() else {
        return false;
    };
    let sw = Find::super_weapons()
        .owned_by(house)
        .of_type(sw_ty)
        .first();
    if sw == NO_HANDLE {
        return false;
    }
    let handle = SwRef(sw);
    get(handle, Prop::Ready) == Ok(1) || get(handle, Prop::ChargePercent).unwrap_or(0) >= 100
}

fn grant_super_weapon_any(house: House, names: &[&str]) {
    for &name in names {
        if let Ok(sw) = TypeRef::super_weapon(name) {
            if Action::one_time_super_weapon(house, sw).is_ok() {
                let _ = Action::super_weapon_set_charge(house, sw, 100);
                // Clear any P14 building-bridge ownership bit so G06/P08 gifted SWs
                // are never reset if the house does not own the corresponding silo.
                if let Some(slot) = state::slot_of(house) {
                    for (idx, &(_, sw_name)) in P14_SUPERWEAPON_BUILDINGS.iter().enumerate() {
                        if state::eq_ignore_ascii_case(sw_name, name) {
                            let cur = slot.p14_sw_granted_mask.load(Relaxed);
                            slot.p14_sw_granted_mask.store(cur & !(1u32 << idx), Relaxed);
                        }
                    }
                }
                return;
            }
        }
    }
}

pub(crate) fn first_warhead(names: &[&str]) -> Option<TypeRef> {
    for &name in names {
        if let Ok(wh) = TypeRef::warhead(name) {
            return Some(wh);
        }
    }
    None
}

pub(crate) fn first_anim(names: &[&str]) -> Option<i32> {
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
            first_techno(&["APOC", "HTNK"]),
            first_techno(&["APOC", "HTNK"]),
        ],
    }
}

pub(crate) fn first_techno(names: &[&str]) -> Option<TypeRef> {
    for &name in names {
        if let Ok(ty) = TypeRef::techno_type(name) {
            return Some(ty);
        }
    }
    None
}
