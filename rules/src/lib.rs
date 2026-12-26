//! Hextech Protocol — `rules.wasm` (lockstep simulation module).
//!
//! Runs identically on every peer (desktop and browser), automatically
//! serialized into saves and included in multiplayer frame checksums.
#![no_std]

mod draft;
mod effects;
mod rules_patch;
mod state;

use core::sync::atomic::Ordering::Relaxed;

use hextech_data::msg;
use vera20k_sdk::get;
use vera20k_sdk::prelude::*;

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
    pub static SECOND_WIND_USED: ObjectVar = ("HexSWUsed", Private, 0);
    pub static FREE_UNIT: ObjectVar = ("HexFreeUnit", Private, 0);
    pub static BIRTH_DONE: ObjectVar = ("HexBirthDone", Private, 0);
    pub static FRENZY_STACKS: ObjectVar = ("HexFrenzy", Private, 0);
    pub static SALVO_STATE: ObjectVar = ("HexSalvo", Private, 0);
}

vera20k_sdk::notify_names! {
    pub static HEX_OFFER: Notify = "HexOffer";
    pub static HEX_PICKED: Notify = "HexPicked";
    pub static HEX_REROLLED: Notify = "HexRerolled";
    pub static HEX_SPAWN: Notify = "HexSpawn";
}

// Dispatch keys for delivered events and synchronous decisions.
const EV_BIRTH: i32 = 1;
const EV_KILL_VEHICLE: i32 = 2;
const EV_KILL_OTHER: i32 = 3;
const EV_BERSERK: i32 = 4;
const EV_STOCK_MIND_FIRE: i32 = 5;
const EV_REFLECT: i32 = 6;
const EV_PROMOTED: i32 = 7;
const EV_SALVO_FIRE: i32 = 8;

const DEC_TAKE_DAMAGE: i32 = 10;

// ------------------------------------------------------------- Lifecycle

fn start() {
    state::init_houses();
    draft::roll_tier_plan();
    setup_triggers();
}

fn setup_triggers() {
    let birth = Trigger::on(Event::BIRTH).enqueue(EV_BIRTH).done().ok();
    let kill_veh = Trigger::on(Event::KILLED).enqueue(EV_KILL_VEHICLE).done().ok();
    let kill_other = Trigger::on(Event::KILLED).enqueue(EV_KILL_OTHER).done().ok();

    // Heavy triggers start disabled until at least one house picks their augment.
    // Note: Do not pre-filter HealthPercent < 50 on the trigger itself because
    // a hit crossing from >=50% to <50% HP must activate Berserker Blood right away;
    // `on_take_damage_berserk` checks post-damage HealthPercent < 50.
    let berserk = Trigger::on(Event::TAKE_DAMAGE)
        .disabled()
        .enqueue(EV_BERSERK)
        .done()
        .ok();
    if let Some(t) = berserk {
        state::TRIG_BERSERK.store(t.0, Relaxed);
    }

    // Separate unfiltered TAKE_DAMAGE trigger for G04 Reactive Armor so it reflects
    // at 1..100% HP (never gated on HealthPercent < 50).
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
            if let Some(t) = birth {
                let _ = t.bind(ty);
            }
            // Bind synchronous damage decisions across all combat categories for
            // crits (S09/G12/P13), Giant Slayer (G10), Armor Piercer (G12) and Second Wind (P03).
            if matches!(cat, 0..=3) {
                if let Some(t) = dec_dmg {
                    let _ = t.bind(ty);
                }
            }
            match cat {
                // Vehicle
                1 => {
                    if let Some(t) = kill_veh {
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
                }
                // Infantry or Aircraft
                0 | 2 => {
                    if let Some(t) = kill_other {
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
                }
                // Building (defense towers can promote and benefit from G11 Veteran Cradle)
                3 => {
                    if let Some(t) = promoted {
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

    // Also bind salvo fire events to Kirov (`ZEP`) and Prism Tower (`ATESLA`)
    // for faction-exclusive Prismatic augments (`P10_IRON_TIDE`, `P11_PRISM_MATRIX`).
    if let Some(t) = salvo_fire {
        for special in ["ZEP", "ATESLA"] {
            if let Ok(ty) = TypeRef::techno_type(special) {
                let _ = t.bind(ty);
            }
        }
    }

    // Track captures by stock (non-P09) Masterminds so they still overload at 4..6 captives
    // while `[CombatDamage] OverloadCount` starts at 6 for clean P09 `MIND2` behavior.
    if let Ok(mind_ty) = TypeRef::techno_type("MIND") {
        let _ = Trigger::on(Event::FIRE)
            .bind(mind_ty)
            .enqueue(EV_STOCK_MIND_FIRE)
            .done();
    }
}

/// Returns `true` only for normal multiplayer-buildable TechnoTypes:
/// - `TechLevel` in `1..=10` (post-map-override, so civilians, animals, campaign/cut
///   units, `MISSING CAMEO` placeholders, internal clones like `YURI2`, and dry-map
///   shipyards are excluded automatically)
/// - positive `Cost`
/// - not `Slaved=yes`
/// - `Owner=` lists at least one playable multiplayer country.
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
    // Immediate same-frame flush for Second Wind (P03) and Collector (P13) intercepts.
    effects::flush_same_frame();

    let now = frame();
    // Poll recently queued factory units so G05/S03/passives fire as soon as they
    // exit onto the map (`OnMap == 1`) without touching cancelled limbo orders.
    if now % 5 == 0 {
        effects::poll_limbo_births();
    }
    if now % 15 != 0 {
        return;
    }
    draft::tick_draft(now);
    effects::tick_periodic(now);
}

fn handle_message(sender: House, data: &[u8]) {
    let Some(&op) = data.first() else {
        return;
    };
    match op {
        msg::OP_PICK if data.len() == 3 => {
            draft::handle_pick_msg(sender, data[1], data[2]);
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
    EV_KILL_VEHICLE => effects::on_killed_vehicle,
    EV_KILL_OTHER => effects::on_killed_other,
    EV_BERSERK => effects::on_take_damage_berserk,
    EV_STOCK_MIND_FIRE => effects::on_stock_mind_fire,
    EV_REFLECT => effects::on_take_damage_reflect,
    EV_PROMOTED => effects::on_promoted,
    EV_SALVO_FIRE => effects::on_fire_salvo,
);
vera20k_sdk::on_decide!(
    shared_delivery:
    DEC_TAKE_DAMAGE => effects::decide_take_damage,
);
vera20k_sdk::on_message!(shared_delivery: handle_message);
