//! Hextech Protocol v3.1 — `rules.wasm` (lockstep simulation module).
//!
//! Runs identically on every peer (desktop and browser), automatically
//! serialized into saves and included in multiplayer frame checksums.
#![no_std]

mod draft;
mod golden;
mod effects;
mod effects_b2;
mod effects_b3;
mod effects_b4;
mod rules_patch;
mod state;

use core::sync::atomic::Ordering::Relaxed;

use hextech_data::msg;
use vera20k_sdk::prelude::*;
use vera20k_sdk::{get, lookup};

// ------------------------------------------------ Declared variables & notify

vera20k_sdk::vars! {
    pub static TIER_PLAN: GlobalVar = ("HexTierPlan", Public, 0);
    pub static ROUND: GlobalVar = ("HexRound", Public, 0);
    pub static PICKED: HouseVar = ("HexPicked", Public, 0);
    pub static OFFER_ROUND: HouseVar = ("HexOfferRound", Private, 0);
    pub static OFFER_CARDS: HouseVar = ("HexOfferCards", Private, 0);
    pub static OFFER_DEADLINE: HouseVar = ("HexOfferDeadline", Private, 0);
    pub static REROLLS: HouseVar = ("HexRerolls", Private, 0);
    pub static IRON_NEXT: HouseVar = ("HexIronNext", Private, 0);
    pub static PARADROP_NEXT: HouseVar = ("HexDropNext", Private, 0);
    pub static ORBITAL_NEXT: HouseVar = ("HexOrbNext", Private, 0);
    pub static SECRET_UNTIL: HouseVar = ("HexSecUntil", Private, 0);
    pub static QUEST_PROG: HouseVar = ("HexQuestProg", Public, 0);
    pub static LAST_STAND_ON: HouseVar = ("HexLastStand", Public, 0);
    pub static NATIVE_SW_TIMERS: GlobalVar = ("HexNativeSw", Public, 0);
    pub static ECON_SCALE: GlobalVar = ("HexEconScale", Public, 100);
    pub static SUPPLY_NEXT: HouseVar = ("HexSupNext", Private, 0);
    pub static SECOND_WIND_USED: ObjectVar = ("HexSWUsed", Private, 0);
    pub static FREE_UNIT: ObjectVar = ("HexFreeUnit", Private, 0);
    pub static BIRTH_DONE: ObjectVar = ("HexBirthDone", Private, 0);
    pub static FRENZY_STACKS: ObjectVar = ("HexFrenzy", Private, 0);
    pub static SALVO_STATE: ObjectVar = ("HexSalvo", Private, 0);
    pub static EMP_CD: ObjectVar = ("HexEmpCd", Private, 0);
    pub static CAP_PAID: ObjectVar = ("HexCapPaid", Private, 0);
    pub static SPY_PAID: ObjectVar = ("HexSpyPaid", Private, 0);
    pub static OIL_PAID: ObjectVar = ("HexOilPaid", Private, 0);
    pub static VENGE_STACKS: ObjectVar = ("HexVenge", Private, 0);
    pub static IRON_PULSE_UNTIL: ObjectVar = ("HexIronPulse", Private, 0);
    pub static LEECH_CD: ObjectVar = ("HexLeechCd", Private, 0);
    pub static G23_EXIT_CD: ObjectVar = ("HexG23Cd", Private, 0);
    pub static G26_PAID: ObjectVar = ("HexG26Paid", Private, 0);
    pub static BORN_ELITE: ObjectVar = ("HexBornElite", Private, 0);
    pub static P26_COUNTED: ObjectVar = ("HexP26Cnt", Private, 0);
    pub static P30_CAPTURED: ObjectVar = ("HexP30Cap", Private, 0);
    pub static P31_BUFFED: ObjectVar = ("HexP31Buf", Private, 0);
    pub static B4_SHIELD: ObjectVar = ("HexB4Shield", InSight, 0);
    pub static B4_SHIELD_MAX: ObjectVar = ("HexB4ShieldMax", InSight, 0);
    pub static B4_PLATES: ObjectVar = ("HexB4Plates", InSight, 0);
    pub static B4_PLATES_ON: ObjectVar = ("HexB4PlatesOn", InSight, 0);
    pub static B4_KINETIC: ObjectVar = ("HexB4Kinetic", InSight, 0);
    pub static B4_KINETIC_ON: ObjectVar = ("HexB4KineticOn", InSight, 0);
    pub static B4_DELAYED: ObjectVar = ("HexB4Delayed", InSight, 0);
    pub static B4_FLAGSHIP: ObjectVar = ("HexB4Flagship", InSight, 0);
    pub static B4_FLAGSHIP_HUD: HouseVar = ("HexB4FlagHud", Public, 0);
    pub static B4_FLAGSHIP_OBJ: HouseVar = ("HexB4FlagObj", Private, 0);
    pub static B4_MOBILIZATION: HouseVar = ("HexB4Mobil", Private, 0);
    pub static GOLDEN_CARDS: HouseVar = ("HexGoldenCards", Private, 0);
    pub static GOLDEN_STATE: HouseVar = ("HexGoldenState", Private, 0);
    pub static G36_RAMP: ObjectVar = ("HexG36Ramp", Private, 0);
}

vera20k_sdk::notify_names! {
    pub static HEX_OFFER: Notify = "HexOffer";
    pub static HEX_PICKED: Notify = "HexPicked";
    pub static HEX_REROLLED: Notify = "HexRerolled";
    pub static HEX_SPAWN: Notify = "HexSpawn";
    pub static HEX_QUEST_DONE: Notify = "HexQuestDone";
    pub static HEX_MISS: Notify = "HexMiss";
}

// Dispatch keys for delivered events and synchronous decisions.
const EV_BIRTH: i32 = 1;
const EV_KILL_VEH_LAND: i32 = 2;
const EV_KILL_VEH_NAVAL: i32 = 3;
const EV_BERSERK: i32 = 4;
const EV_STOCK_MIND_FIRE: i32 = 5;
const EV_REFLECT: i32 = 6;
const EV_PROMOTED: i32 = 7;
const EV_SALVO_FIRE: i32 = 8;
const EV_FATAL_CONYARD: i32 = 9;
const EV_DEPLOYED: i32 = 11;
const EV_GARRISON_ADD: i32 = 12;
const EV_GARRISON_REM: i32 = 13;
const EV_IFV_ADD: i32 = 14;
const EV_IFV_REM: i32 = 15;
const EV_CRUSHED: i32 = 16;
const EV_MIND_TRANSFER: i32 = 17;
const EV_ON_HIT_DMG: i32 = 18;
const EV_KILL_INF_PAID: i32 = 19;
const EV_KILL_INF_FREE: i32 = 21;
const EV_KILL_AIR: i32 = 22;
const EV_HOUSE_XFER_BLDG: i32 = 24;
const EV_SPIED_BY: i32 = 25;
const EV_TRANSPORT_EXIT: i32 = 26;
const EV_SW_LAUNCHED: i32 = 27;

const DEC_TAKE_DAMAGE: i32 = 10;
const DEC_DEFEAT: i32 = 20;
const DEC_FATAL_BLDG: i32 = 23;
const DEC_PROD_ALLOWED: i32 = 28;
const DEC_FATAL_UNIT: i32 = 29;
const DEC_B4_FIRE: i32 = 30;
const EV_B4_FIRE: i32 = 31;
const EV_GATTLING_FIRE: i32 = 32;
const EV_KILL_INF_BRUTE: i32 = 33;

// ------------------------------------------------------------- Lifecycle

fn start() {
    state::init_houses();
    state::init_econ_scale();
    init_superweapon_warheads();
    effects_b4::init();
    effects_b3::scan_map_tech_buildings();
    draft::roll_tier_plan();
    setup_triggers();
}

/// Resolves all superweapon warhead IDs dynamically from merged rules so `G14`
/// (-50% SW damage) and `P18` (cannot dodge SW) stay accurate on retail and modded INI.
fn init_superweapon_warheads() {
    let mut buf = [0u8; 64];
    for (sec, key) in [
        ("General", "LightningWarhead"),
        ("NukePayload", "Warhead"),
        ("SpecialWeapons", "DominatorWarhead"),
        ("SpecialWeapons", "MutateWarhead"),
        ("SpecialWeapons", "MutateExplosionWarhead"),
    ] {
        if let Ok(val) = Rules::get(sec, key, &mut buf) {
            let trimmed = state::trim_ascii(val);
            if let Ok(wh_id) = lookup(NameKind::Warhead, trimmed) {
                state::push_sw_warhead_id(wh_id);
            }
        }
    }
    for fallback in ["NUKE", "NukeMaker", "IonCannon", "Mutate", "MutateExplosion"] {
        if let Ok(wh_id) = lookup(NameKind::Warhead, fallback) {
            state::push_sw_warhead_id(wh_id);
        }
    }
    // Resolve `[CombatDamage] C4Warhead=` (stock `Super`) so engine forced kills
    // (`Blowup_All`, `Flag_To_Die`, bridge collapse, Chronosphere/IronCurtain organic kills)
    // bypass all defensive augments.
    let mut c4_set = false;
    if let Ok(val) = Rules::get("CombatDamage", "C4Warhead", &mut buf) {
        let trimmed = state::trim_ascii(val);
        if let Ok(wh_id) = lookup(NameKind::Warhead, trimmed) {
            state::set_c4_warhead_id(wh_id);
            c4_set = true;
        }
    }
    if !c4_set {
        if let Ok(wh_id) = lookup(NameKind::Warhead, "Super") {
            state::set_c4_warhead_id(wh_id);
        }
    }
}

fn setup_triggers() {
    let birth = Trigger::on(Event::BIRTH).enqueue(EV_BIRTH).done().ok();
    let kill_veh_land = Trigger::on(Event::KILLED).enqueue(EV_KILL_VEH_LAND).done().ok();
    let kill_veh_naval = Trigger::on(Event::KILLED).enqueue(EV_KILL_VEH_NAVAL).done().ok();
    let kill_inf_paid = Trigger::on(Event::KILLED).enqueue(EV_KILL_INF_PAID).done().ok();
    let kill_inf_brute = Trigger::on(Event::KILLED).enqueue(EV_KILL_INF_BRUTE).done().ok();
    let kill_inf_free = Trigger::on(Event::KILLED).enqueue(EV_KILL_INF_FREE).done().ok();
    let kill_air = Trigger::on(Event::KILLED).enqueue(EV_KILL_AIR).done().ok();

    let berserk = Trigger::on(Event::TAKE_DAMAGE)
        .disabled()
        .enqueue(EV_BERSERK)
        .done()
        .ok();
    if let Some(t) = berserk {
        state::TRIG_BERSERK.store(t.0, Relaxed);
    }

    let reflect = Trigger::on(Event::TAKE_DAMAGE)
        .disabled()
        .enqueue(EV_REFLECT)
        .done()
        .ok();
    if let Some(t) = reflect {
        state::TRIG_REFLECT.store(t.0, Relaxed);
    }

    let promoted = Trigger::on(Event::PROMOTED)
        .disabled()
        .enqueue(EV_PROMOTED)
        .done()
        .ok();
    if let Some(t) = promoted {
        state::TRIG_PROMOTED.store(t.0, Relaxed);
    }

    let dec_dmg = Trigger::on(Event::TAKE_DAMAGE)
        .disabled()
        .decide_sync(DEC_TAKE_DAMAGE)
        .ok();
    if let Some(t) = dec_dmg {
        state::TRIG_DAMAGE_DECIDE.store(t.0, Relaxed);
    }

    let salvo_fire = Trigger::on(Event::FIRE)
        .disabled()
        .enqueue(EV_SALVO_FIRE)
        .done()
        .ok();
    if let Some(t) = salvo_fire {
        state::TRIG_SALVO_FIRE.store(t.0, Relaxed);
    }

    // Batch 2 lazy-enabled triggers.
    // S14 reads live building cost/type synchronously in `FatalDamageDecision` before
    // `uninit` removes the building; `EV_FATAL_CONYARD` catches non-damage erases (Chrono).
    let fatal_bldg = Trigger::on(Event::FATAL_DAMAGE)
        .disabled()
        .decide_sync(DEC_FATAL_BLDG)
        .ok();
    if let Some(t) = fatal_bldg {
        state::TRIG_FATAL_BLDG.store(t.0, Relaxed);
    }

    let fatal_conyard = Trigger::on(Event::FATAL_DAMAGE)
        .disabled()
        .enqueue(EV_FATAL_CONYARD)
        .done()
        .ok();
    if let Some(t) = fatal_conyard {
        state::TRIG_FATAL_CONYARD.store(t.0, Relaxed);
    }

    // Always enabled (fires only when a house holds nothing): handles both S14 Short-Game
    // ConYard rescue veto AND marking approved defeats so `Blowup_All` bypasses all defenses.
    let dec_defeat = Trigger::on(Event::DEFEAT)
        .decide_sync(DEC_DEFEAT)
        .ok();
    if let Some(t) = dec_defeat {
        state::TRIG_DEFEAT.store(t.0, Relaxed);
    }

    let deployed = Trigger::on(Event::DEPLOYED)
        .disabled()
        .enqueue(EV_DEPLOYED)
        .done()
        .ok();
    if let Some(t) = deployed {
        state::TRIG_DEPLOYED.store(t.0, Relaxed);
    }

    let garr_add = Trigger::on(Event::PASSENGER_ADDED)
        .disabled()
        .enqueue(EV_GARRISON_ADD)
        .done()
        .ok();
    if let Some(t) = garr_add {
        state::TRIG_GARRISON_ADD.store(t.0, Relaxed);
    }

    let garr_rem = Trigger::on(Event::PASSENGER_REMOVED)
        .disabled()
        .enqueue(EV_GARRISON_REM)
        .done()
        .ok();
    if let Some(t) = garr_rem {
        state::TRIG_GARRISON_REM.store(t.0, Relaxed);
    }

    let ifv_add = Trigger::on(Event::PASSENGER_ADDED)
        .disabled()
        .enqueue(EV_IFV_ADD)
        .done()
        .ok();
    if let Some(t) = ifv_add {
        state::TRIG_IFV_ADD.store(t.0, Relaxed);
    }

    let ifv_rem = Trigger::on(Event::PASSENGER_REMOVED)
        .disabled()
        .enqueue(EV_IFV_REM)
        .done()
        .ok();
    if let Some(t) = ifv_rem {
        state::TRIG_IFV_REM.store(t.0, Relaxed);
    }

    let crushed = Trigger::on(Event::CRUSHED)
        .disabled()
        .enqueue(EV_CRUSHED)
        .done()
        .ok();
    if let Some(t) = crushed {
        state::TRIG_CRUSHED.store(t.0, Relaxed);
    }

    let mind_xfer = Trigger::on(Event::HOUSE_TRANSFERRED)
        .disabled()
        .enqueue(EV_MIND_TRANSFER)
        .done()
        .ok();
    if let Some(t) = mind_xfer {
        state::TRIG_MIND_TRANSFER.store(t.0, Relaxed);
    }

    let on_hit_dmg = Trigger::on(Event::TAKE_DAMAGE)
        .disabled()
        .enqueue(EV_ON_HIT_DMG)
        .done()
        .ok();
    if let Some(t) = on_hit_dmg {
        state::TRIG_ON_HIT_DMG.store(t.0, Relaxed);
    }

    // Batch 3 lazy-enabled triggers.
    let house_xfer_bldg = Trigger::on(Event::HOUSE_TRANSFERRED)
        .disabled()
        .enqueue(EV_HOUSE_XFER_BLDG)
        .done()
        .ok();
    if let Some(t) = house_xfer_bldg {
        state::TRIG_HOUSE_XFER_BLDG.store(t.0, Relaxed);
    }

    let spied_by = Trigger::on(Event::SPIED_BY)
        .disabled()
        .enqueue(EV_SPIED_BY)
        .done()
        .ok();
    if let Some(t) = spied_by {
        state::TRIG_SPIED_BY.store(t.0, Relaxed);
    }

    let transport_exit = Trigger::on(Event::TRANSPORT_EXITED)
        .disabled()
        .enqueue(EV_TRANSPORT_EXIT)
        .done()
        .ok();
    if let Some(t) = transport_exit {
        state::TRIG_TRANSPORT_EXIT.store(t.0, Relaxed);
    }

    let sw_launched = Trigger::on(Event::SUPER_WEAPON_LAUNCHED)
        .disabled()
        .enqueue(EV_SW_LAUNCHED)
        .done()
        .ok();
    if let Some(t) = sw_launched {
        state::TRIG_SW_LAUNCHED.store(t.0, Relaxed);
    }

    let prod_allowed = Trigger::on(Event::PRODUCTION_ALLOWED)
        .disabled()
        .decide_sync(DEC_PROD_ALLOWED)
        .ok();
    if let Some(t) = prod_allowed {
        state::TRIG_PROD_ALLOWED.store(t.0, Relaxed);
    }

    let fatal_unit = Trigger::on(Event::FATAL_DAMAGE)
        .disabled()
        .decide_sync(DEC_FATAL_UNIT)
        .ok();
    if let Some(t) = fatal_unit {
        state::TRIG_FATAL_UNIT.store(t.0, Relaxed);
    }

    let b4_fire_dec = Trigger::on(Event::FIRE)
        .disabled()
        .decide_sync(DEC_B4_FIRE)
        .ok();
    if let Some(t) = b4_fire_dec {
        effects_b4::TRIG_FIRE_DECIDE.store(t.0, Relaxed);
    }
    let b4_fire_ev = Trigger::on(Event::FIRE)
        .disabled()
        .enqueue(EV_B4_FIRE)
        .done()
        .ok();
    if let Some(t) = b4_fire_ev {
        effects_b4::TRIG_FIRE_EVENT.store(t.0, Relaxed);
    }

    // Bind every TechnoType once during scenario start (generous 5M one-time budget).
    let mut buf = [0i64; 64];
    let mut after = 0;
    loop {
        let Ok((n, next)) = Find::types(TypeRef::any(NameKind::TechnoType)).page(&mut buf, after)
        else {
            break;
        };
        for &raw in &buf[..n] {
            let ty = TypeRef(raw);
            if !is_normal_multiplayer_type(ty) {
                state::push_non_playable_type(ty);
            }
            let cat = get(ty, Prop::Category).unwrap_or(-1);
            if cat == 2 {
                state::push_air_type(ty);
            }
            if let Some(t) = birth {
                let _ = t.bind(ty);
            }
            if matches!(cat, 0..=3) {
                if let Some(t) = dec_dmg {
                    let _ = t.bind(ty);
                }
                if let Some(t) = on_hit_dmg {
                    let _ = t.bind(ty);
                }
            }
            match cat {
                // Vehicle
                1 => {
                    if let Some(t) = b4_fire_dec {
                        let _ = t.bind(ty);
                    }
                    if let Some(t) = b4_fire_ev {
                        let _ = t.bind(ty);
                    }
                    if type_rule_truthy(ty, "Naval") {
                        if let Some(t) = kill_veh_naval {
                            let _ = t.bind(ty);
                        }
                    } else if let Some(t) = kill_veh_land {
                        let _ = t.bind(ty);
                    }
                    if let Some(t) = salvo_fire {
                        let _ = t.bind(ty);
                    }
                    if let Some(t) = berserk {
                        let _ = t.bind(ty);
                    }
                    if let Some(t) = reflect {
                        let _ = t.bind(ty);
                    }
                    if let Some(t) = promoted {
                        let _ = t.bind(ty);
                    }
                    if let Some(t) = deployed {
                        let _ = t.bind(ty);
                    }
                    if let Some(t) = crushed {
                        let _ = t.bind(ty);
                    }
                    if let Some(t) = mind_xfer {
                        let _ = t.bind(ty);
                    }
                    if let Some(t) = fatal_unit {
                        let _ = t.bind(ty);
                    }
                    if let Some(t) = transport_exit {
                        let _ = t.bind(ty);
                    }
                }
                // Infantry or Aircraft
                0 | 2 => {
                    if cat == 0 {
                        let cost = get(ty, Prop::Cost).unwrap_or(0);
                        let is_free_or_civ = cost <= 0
                            || type_rule_truthy(ty, "Slaved")
                            || type_rule_truthy(ty, "Civilian");
                        if is_free_or_civ {
                            if let Some(t) = kill_inf_free {
                                let _ = t.bind(ty);
                            }
                        } else if type_is_name(ty, "BRUTE") {
                            if let Some(t) = kill_inf_brute {
                                let _ = t.bind(ty);
                            }
                        } else if let Some(t) = kill_inf_paid {
                            let _ = t.bind(ty);
                        }
                    } else if let Some(t) = kill_air {
                        let _ = t.bind(ty);
                    }
                    if let Some(t) = berserk {
                        let _ = t.bind(ty);
                    }
                    if let Some(t) = reflect {
                        let _ = t.bind(ty);
                    }
                    if let Some(t) = promoted {
                        let _ = t.bind(ty);
                    }
                    if cat == 0 {
                        if let Some(t) = deployed {
                            let _ = t.bind(ty);
                        }
                        if let Some(t) = crushed {
                            let _ = t.bind(ty);
                        }
                        if let Some(t) = transport_exit {
                            let _ = t.bind(ty);
                        }
                    }
                    if let Some(t) = mind_xfer {
                        let _ = t.bind(ty);
                    }
                    if let Some(t) = fatal_unit {
                        let _ = t.bind(ty);
                    }
                }
                // Building
                3 => {
                    if let Some(t) = promoted {
                        let _ = t.bind(ty);
                    }
                    if let Some(t) = fatal_bldg {
                        let _ = t.bind(ty);
                    }
                    if let Some(t) = garr_add {
                        let _ = t.bind(ty);
                    }
                    if let Some(t) = garr_rem {
                        let _ = t.bind(ty);
                    }
                    if let Some(t) = house_xfer_bldg {
                        let _ = t.bind(ty);
                    }
                    if let Some(t) = spied_by {
                        let _ = t.bind(ty);
                    }
                }
                _ => {}
            }
        }
        if next == 0 {
            break;
        }
        after = next;
    }

    // Cache non-Aircraft aerial types for P22 Back to Basics.
    for air_name in ["JUMPJET", "SCHP", "DISK"] {
        if let Ok(ty) = TypeRef::techno_type(air_name) {
            state::push_air_type(ty);
        }
    }

    // Bind S14 fallback queued FatalDamage directly to the 3 faction ConYards.
    if let Some(t) = fatal_conyard {
        for cy in ["GACNST", "NACNST", "YACNST"] {
            if let Ok(ty) = TypeRef::techno_type(cy) {
                let _ = t.bind(ty);
            }
        }
    }

    // Bind G21 IFV passenger triggers directly to `FV`.
    if let Ok(fv_ty) = TypeRef::techno_type("FV") {
        if let Some(t) = ifv_add {
            let _ = t.bind(fv_ty);
        }
        if let Some(t) = ifv_rem {
            let _ = t.bind(fv_ty);
        }
    }

    // Bind S24 Allied Coalition `PRODUCTION_ALLOWED` directly to the 4 country-exclusive types.
    if let Some(t) = prod_allowed {
        for special in ["BEAG", "GTGCAN", "TNKD", "SNIPE"] {
            if let Ok(ty) = TypeRef::techno_type(special) {
                let _ = t.bind(ty);
            }
        }
    }

    // Bind salvo fire events to Kirov (`ZEP`) and Prism Tower (`ATESLA`).
    if let Some(t) = salvo_fire {
        for special in ["ZEP", "ATESLA"] {
            if let Ok(ty) = TypeRef::techno_type(special) {
                let _ = t.bind(ty);
            }
        }
    }

    // Track captures by stock (non-P09) Masterminds.
    if let Ok(mind_ty) = TypeRef::techno_type("MIND") {
        let _ = Trigger::on(Event::FIRE)
            .bind(mind_ty)
            .enqueue(EV_STOCK_MIND_FIRE)
            .done();
    }

    // G36 Gattling Overdrive: type-bound & lazy-enabled only when a Yuri house picks G36.
    let gattling_fire = Trigger::on(Event::FIRE)
        .disabled()
        .enqueue(EV_GATTLING_FIRE)
        .done()
        .ok();
    if let Some(t) = gattling_fire {
        state::TRIG_GATTLING_FIRE.store(t.0, Relaxed);
        for name in ["YTNK", "YAGGUN"] {
            if let Ok(ty) = TypeRef::techno_type(name) {
                let _ = t.bind(ty);
            }
        }
    }
}

fn type_is_name(ty: TypeRef, expected: &str) -> bool {
    let mut name_buf = [0u8; 64];
    let Ok(ty_name) = vera20k_sdk::name_of(NameKind::TechnoType, ty.id(), &mut name_buf) else {
        return false;
    };
    state::eq_ignore_ascii_case(ty_name, expected)
}

fn type_rule_truthy(ty: TypeRef, key: &str) -> bool {
    let mut name_buf = [0u8; 64];
    let Ok(ty_name) = vera20k_sdk::name_of(NameKind::TechnoType, ty.id(), &mut name_buf) else {
        return false;
    };
    let mut val_buf = [0u8; 32];
    if let Ok(v) = Rules::get(ty_name, key, &mut val_buf) {
        return matches!(
            state::trim_ascii(v).as_bytes().first(),
            Some(b'y' | b'Y' | b't' | b'T' | b'1')
        );
    }
    false
}

fn is_normal_multiplayer_type(ty: TypeRef) -> bool {
    let tl = get(ty, Prop::TechLevel).unwrap_or(-1);
    if !(1..=10).contains(&tl) {
        return false;
    }
    let cost = get(ty, Prop::Cost).unwrap_or(0);
    if cost <= 0 {
        return false;
    }
    let mut name_buf = [0u8; 64];
    let Ok(ty_name) = vera20k_sdk::name_of(NameKind::TechnoType, ty.id(), &mut name_buf) else {
        return false;
    };
    let mut val_buf = [0u8; 256];
    if let Ok(slaved) = Rules::get(ty_name, "Slaved", &mut val_buf) {
        let b = state::trim_ascii(slaved).as_bytes();
        if matches!(b.first(), Some(b'y' | b'Y' | b't' | b'T' | b'1')) {
            return false;
        }
    }
    let Ok(owners) = Rules::get(ty_name, "Owner", &mut val_buf) else {
        return false;
    };
    const PLAYABLE: [&str; 10] = [
        "British",
        "French",
        "Germans",
        "Americans",
        "Alliance",
        "Russians",
        "Confederation",
        "Africans",
        "Arabs",
        "YuriCountry",
    ];
    for entry in owners.split(',') {
        let trimmed = state::trim_ascii(entry);
        if PLAYABLE
            .iter()
            .any(|p| state::eq_ignore_ascii_case(trimmed, p))
        {
            return true;
        }
    }
    false
}

fn tick() {
    effects::flush_same_frame();

    // On large maps per-house timers are spread across the non-draft frames.
    //   0           -> scheduled rounds (`tick_draft`)
    //   5, 10       -> staggered AI draft offers & auto-picks (`tick_draft_staggered`)
    //   2, 7, 12    -> 5-frame factory limbo birth poll (`poll_limbo_births`)
    let now = frame();
    match now % 15 {
        0 => {
            draft::tick_draft(now);
        }
        5 | 10 => {
            draft::tick_draft_staggered(now);
        }
        2 | 7 | 12 => {
            effects::poll_limbo_births();
        }
        _ => {}
    }
    effects::tick_periodic(now);
    // Batch 4 can resume its queues next frame; leave the fixed lanes first.
    effects_b4::tick(now);
}

fn handle_message(sender: House, data: &[u8]) {
    let Some(&op) = data.first() else {
        return;
    };
    match op {
        msg::OP_PICK if data.len() == 3 => {
            draft::handle_pick_msg(sender, data[1], data[2]);
        }
        msg::OP_GOLDEN_PICK if data.len() == 4 => {
            golden::handle_pick(sender, data[1], data[2], data[3]);
        }
        msg::OP_REROLL if data.len() == 3 => {
            draft::handle_reroll_msg(sender, data[1], data[2]);
        }
        msg::OP_DEBUG_GRANT if data.len() == 3 => {
            draft::handle_debug_grant(sender, data[1], data[2]);
        }
        msg::OP_DEBUG_TRIGGER_ROUND if data.len() == 3 => {
            draft::handle_debug_trigger_round(sender, data[1]);
        }
        _ => {}
    }
}

vera20k_sdk::on_rules!(rules_patch::apply_rules_patches);
vera20k_sdk::on_scenario_start!(start);
vera20k_sdk::on_frame!(tick);
vera20k_sdk::on_events!(
    EV_BIRTH => effects::on_birth,
    EV_KILL_VEH_LAND => effects::on_killed_land_vehicle,
    EV_KILL_VEH_NAVAL => effects::on_killed_naval_vehicle,
    EV_KILL_INF_PAID => effects::on_killed_paid_infantry,
    EV_KILL_INF_BRUTE => effects::on_killed_brute_infantry,
    EV_KILL_INF_FREE => effects::on_killed_free_infantry,
    EV_KILL_AIR => effects::on_killed_aircraft,
    EV_BERSERK => effects::on_take_damage_berserk,
    EV_STOCK_MIND_FIRE => effects::on_stock_mind_fire,
    EV_REFLECT => effects::on_take_damage_reflect,
    EV_PROMOTED => effects::on_promoted,
    EV_SALVO_FIRE => effects::on_fire_salvo,
    EV_FATAL_CONYARD => effects_b2::on_conyard_fatal_fallback,
    EV_DEPLOYED => effects_b2::on_deployed,
    EV_GARRISON_ADD => effects_b2::on_garrison_added,
    EV_GARRISON_REM => effects_b2::on_garrison_removed,
    EV_IFV_ADD => effects_b2::on_ifv_passenger_changed,
    EV_IFV_REM => effects_b2::on_ifv_passenger_removed,
    EV_CRUSHED => effects_b2::on_crushed,
    EV_MIND_TRANSFER => effects_b2::on_mind_transfer,
    EV_ON_HIT_DMG => effects_b2::on_hit_damage,
    EV_HOUSE_XFER_BLDG => effects_b3::on_building_house_transferred,
    EV_SPIED_BY => effects_b3::on_building_spied,
    EV_TRANSPORT_EXIT => effects_b3::on_transport_exited,
    EV_SW_LAUNCHED => effects_b3::on_superweapon_launched,
    EV_B4_FIRE => effects_b4::on_fire,
    EV_GATTLING_FIRE => effects_b2::on_gattling_fire,
);
vera20k_sdk::on_decide!(
    shared_delivery:
    DEC_TAKE_DAMAGE => effects::decide_take_damage,
    DEC_DEFEAT => effects_b2::decide_defeat,
    DEC_FATAL_BLDG => effects_b2::decide_fatal_building,
    DEC_PROD_ALLOWED => effects_b3::decide_production_allowed,
    DEC_FATAL_UNIT => effects_b3::decide_fatal_unit,
    DEC_B4_FIRE => effects_b4::decide_fire,
);
vera20k_sdk::on_message!(shared_delivery: handle_message);
