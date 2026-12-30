//! Real-engine integration tests for Batch 4 (`S26`–`S31`, `G30`–`G35`, `P32`–`P37`).

use hextech_data::{Tier, by_id, id, msg, unpack_golden, unpack_picked};
use vera20k_sim::sim::command::{Command, CommandEnvelope};
use vera20k_sim::sim::ext_state::modifiers::Stat;
use vera20k_sim::sim::ext_state::vars::Holder;
use vera20k_sim::sim::ext_state::ModuleSource;
use vera20k_sim::sim::mission::{MissionId, MissionType};
use vera20k_sim::sim::world::FrameEffects;
use vera20k_skirmish_launch::skirmish_launch::LaunchCountry;

use crate::harness::{MAP_LAND, Match, assert_approx, load_match};

fn game() -> Match {
    load_match(LaunchCountry::Russia, LaunchCountry::America, MAP_LAND, 401)
}

fn ov(m: &Match, obj: u64, name: &str) -> i64 {
    let vars = m.scene.sim().ext_modules().vars();
    let v = vars.find(ModuleSource::Mod, name).expect("object variable");
    vars.read(v, Some(Holder::Object(obj))).0
}

fn hp(m: &Match, obj: u64) -> i32 {
    m.health(obj).unwrap_or(0)
}

/// Applies a hit and returns the health lost.
fn hit(m: &mut Match, target: u64, damage: i32, attacker: Option<u64>) -> i32 {
    let before = hp(m, target);
    m.deal_damage(target, damage, attacker, "AP");
    let after = hp(m, target);
    m.tick_n(2);
    before - after
}

fn cells(m: &Match, n: usize) -> Vec<(u16, u16)> {
    let c = m.find_free_land_cells(m.base_cell(m.human), n);
    assert_eq!(c.len(), n);
    c
}

/// Scripted hits are the only damage these checks measure, so spawned units
/// stay asleep until a test needs them to shoot.
fn hold(m: &mut Match, ids: &[u64]) {
    for &id in ids {
        m.scene
            .runtime
            .simulation
            .entities_mut_for_test()
            .mission_mut_for_test(id)
            .expect("unit")
            .set_current_for_test(MissionId::from_known(MissionType::Sleep), 0);
    }
}

fn order_move(m: &mut Match, unit: u64, cell: (u16, u16)) {
    let sim = &mut m.scene.runtime.simulation;
    let cmd = Command::Move {
        entity_id: unit,
        target_rx: cell.0,
        target_ry: cell.1,
    };
    let record = sim
        .encode_megamission_record(m.human, &cmd)
        .expect("move order");
    let tick = sim.session().tick();
    sim.queue_command(CommandEnvelope::synchronized(record, tick));
}

#[test]
fn b4_g28_fatal_decision_with_other_house_s29_and_own_p34() {
    let mut m = game();
    let c = cells(&m, 5);
    let killer = m.spawn("HTNK", m.human, c[0]);
    let ally = m.spawn("MTNK", m.enemy, c[1]);
    let first = m.spawn("MTNK", m.enemy, c[2]);
    let second = m.spawn("MTNK", m.enemy, c[3]);
    let third = m.spawn("MTNK", m.enemy, c[4]);
    m.tick_n(2);
    hold(&mut m, &[killer, ally, first, second, third]);
    m.grant_enemy(id::G28_BLOOD_VENGEANCE);
    m.grant_human(id::S29_FRONTLINE_EXPRESS);
    hit(&mut m, first, 5000, Some(killer));
    assert!(!m.is_alive(first));
    assert!(m.stat_f64(ally, Stat::Firepower) > 1.0, "G28 must still activate");

    m.grant_enemy(id::P34_DELAYED_DAMAGE);
    hit(&mut m, second, 40, Some(killer));
    assert!(ov(&m, second, "HexB4Delayed") > 0);
    hit(&mut m, second, 5000, Some(killer));
    assert!(!m.is_alive(second));

    // G33 also needs the paid-unit flag; both batches must share the sample.
    m.grant_enemy(id::G33_MOBILIZATION);
    hit(&mut m, third, 5000, Some(killer));
    assert!(!m.is_alive(third));
    assert_eq!(m.house_var(m.enemy_idx, "HexB4Mobil"), 700);
}

#[test]
fn b4_s26_narrow_escape_triggers_only_when_crossing_threshold() {
    let mut m = game();
    let c = cells(&m, 2);
    let tank = m.spawn("HTNK", m.human, c[0]);
    let enemy = m.spawn("MTNK", m.enemy, c[1]);
    m.tick_n(2);
    hold(&mut m, &[tank, enemy]);
    m.grant_human(id::S26_NARROW_ESCAPE);

    m.set_health(tank, 150);
    hit(&mut m, tank, 30, Some(enemy));
    let after = hp(&m, tank);
    assert!(after > 120 && after < 180, "heals after crossing 35%, hp={after}");
    assert_approx(m.stat_f64(tank, Stat::Speed), 1.5, 0.03, "S26 speed");

    m.set_health(tank, 150);
    let d = hit(&mut m, tank, 30, Some(enemy));
    assert_eq!(hp(&m, tank), 150 - d, "cooldown prevents another heal");
    m.tick_n(185);
    assert_approx(m.stat_f64(tank, Stat::Speed), 1.0, 0.03, "S26 speed expires");
}

#[test]
fn b4_s27_first_strike_and_s31_close_quarters() {
    let mut m = game();
    let c = cells(&m, 4);
    let a = m.spawn("HTNK", m.human, c[0]);
    let b = m.spawn("HTNK", m.human, c[1]);
    let e1 = m.spawn("APOC", m.enemy, c[2]);
    let e2 = m.spawn("APOC", m.enemy, c[3]);
    m.tick_n(2);
    hold(&mut m, &[a, b, e1, e2]);

    let base = hit(&mut m, e2, 40, Some(a));
    m.set_health(e2, 800);
    m.grant_human(id::S27_FIRST_STRIKE);
    let first = hit(&mut m, e1, 40, Some(a));
    assert_eq!(first, base + 64, "8% of 800 HP = 64");
    m.set_health(e1, 800);
    let second = hit(&mut m, e1, 40, Some(b));
    assert_eq!(second, base, "target cooldown survives healing");

    m.grant_human(id::S31_CLOSE_QUARTERS);
    // Place a fresh pair next to each other.
    let p = m.scene.sim().entities().get(a).unwrap().position;
    let near = m.spawn_near("APOC", m.enemy, (p.rx() + 1, p.ry()));
    m.tick_n(2);
    hold(&mut m, &[a, near]);
    let q = m.scene.sim().entities().get(near).unwrap().position;
    let dx = i32::from(p.rx()) - i32::from(q.rx());
    let dy = i32::from(p.ry()) - i32::from(q.ry());
    m.set_health(near, 700);
    let d = hit(&mut m, near, 40, Some(a));
    if dx * dx + dy * dy <= 9 {
        assert!((d - (base as f64 * 1.25).round() as i32).abs() <= 1, "close damage {d}, base {base}");
    } else {
        assert_eq!(d, base);
    }
}

#[test]
fn b4_s28_prototype_and_s29_frontline_express() {
    let mut m = game();
    let factory = m.spawn_near("NAWEAP", m.human, m.base_cell(m.human));
    m.tick_n(2);
    m.grant_human(id::S28_PROTOTYPE);
    m.grant_human(id::S29_FRONTLINE_EXPRESS);

    let before = m.credits(m.human);
    let first = m.spawn_from_factory("HTNK", m.human, factory);
    assert_eq!(m.credits(m.human) - before, 450, "half of Rhino's $900");
    assert_eq!(m.rank(first), 1);
    assert_approx(m.stat_f64(first, Stat::Speed), 1.5, 0.03, "S29 speed");
    assert_approx(m.stat_f64(first, Stat::Armor), 1.25, 0.03, "S29 armor");

    let before = m.credits(m.human);
    let second = m.spawn_from_factory("HTNK", m.human, factory);
    assert_eq!(m.credits(m.human), before, "same type is rewarded once");
    assert_eq!(m.rank(second), 0);

    let miner = m.spawn_from_factory("HARV", m.human, factory);
    assert_eq!(m.credits(m.human), before, "miners are excluded");
    assert_approx(m.stat_f64(miner, Stat::Speed), 1.0, 0.03, "miner speed");

    let free = m.spawn_near("APOC", m.human, m.base_cell(m.human));
    m.tick_n(3);
    assert_eq!(m.credits(m.human), before, "non-factory units are excluded");
    assert_approx(m.stat_f64(free, Stat::Speed), 1.0, 0.03, "free unit speed");

    m.tick_n(455);
    assert_approx(m.stat_f64(first, Stat::Speed), 1.0, 0.03, "S29 expires");
}

#[test]
fn b4_s30_spare_parts_repairs_once_after_disengaging() {
    let mut m = game();
    let c = cells(&m, 2);
    let tank = m.spawn("HTNK", m.human, c[0]);
    let enemy = m.spawn("MTNK", m.enemy, c[1]);
    m.tick_n(2);
    hold(&mut m, &[tank, enemy]);
    m.grant_human(id::S30_SPARE_PARTS);
    m.set_health(tank, 200);
    hit(&mut m, tank, 10, Some(enemy));
    let damaged = hp(&m, tank);
    m.tick_n(150);
    assert_eq!(hp(&m, tank), damaged, "must wait 12 seconds");
    m.tick_n(45);
    assert_eq!(hp(&m, tank), damaged + 140, "repairs 35% of 400");
    m.set_health(tank, 100);
    m.tick_n(210);
    assert_eq!(hp(&m, tank), 100, "one repair kit per tank");
}

#[test]
fn b4_g30_focus_fire_requires_two_different_units() {
    let mut m = game();
    let c = cells(&m, 3);
    let a = m.spawn("HTNK", m.human, c[0]);
    let b = m.spawn("HTNK", m.human, c[1]);
    let e = m.spawn("APOC", m.enemy, c[2]);
    m.tick_n(2);
    hold(&mut m, &[a, b, e]);
    m.grant_human(id::G30_FOCUS_FIRE);
    let d1 = hit(&mut m, e, 40, Some(a));
    let d2 = hit(&mut m, e, 40, Some(a));
    assert_eq!(d1, d2, "one unit cannot focus fire alone");
    let d3 = hit(&mut m, e, 40, Some(b));
    assert_eq!(d3, d1, "second attacker applies the mark");
    let d4 = hit(&mut m, e, 40, Some(a));
    assert!((d4 - (d1 as f64 * 1.3).round() as i32).abs() <= 1, "focused {d4} vs {d1}");
    m.tick_n(160);
    let d5 = hit(&mut m, e, 40, Some(a));
    assert_eq!(d5, d1, "mark expires");
}

#[test]
fn b4_g31_armor_plates_absorb_and_restore() {
    let mut m = game();
    let c = cells(&m, 2);
    let tank = m.spawn("APOC", m.human, c[0]);
    let enemy = m.spawn("MTNK", m.enemy, c[1]);
    m.tick_n(2);
    hold(&mut m, &[tank, enemy]);
    let base = hit(&mut m, tank, 100, Some(enemy));
    m.grant_human(id::G31_ARMOR_PLATES);
    assert_eq!(ov(&m, tank, "HexB4Plates"), 2);
    let small = hit(&mut m, tank, 10, Some(enemy));
    assert!(small < 40);
    assert_eq!(ov(&m, tank, "HexB4Plates"), 2);
    let d1 = hit(&mut m, tank, 100, Some(enemy));
    assert!((d1 - (base as f64 * 0.3).round() as i32).abs() <= 1, "{d1} vs {base}");
    hit(&mut m, tank, 100, Some(enemy));
    assert_eq!(ov(&m, tank, "HexB4Plates"), 0);
    assert_eq!(hit(&mut m, tank, 100, Some(enemy)), base);
    m.tick_n(150);
    assert_eq!(ov(&m, tank, "HexB4Plates"), 1);
}

#[test]
fn b4_g32_shared_glory_g33_mobilization_g34_ammo_recovery() {
    let mut m = game();
    let c = cells(&m, 6);
    let killer = m.spawn("HTNK", m.human, c[0]);
    let p = m.scene.sim().entities().get(killer).unwrap().position;
    let ally = m.spawn_near("HTNK", m.human, (p.rx() + 1, p.ry()));
    let v1 = m.spawn("APOC", m.enemy, c[1]);
    let v2 = m.spawn("APOC", m.enemy, c[2]);
    let lost1 = m.spawn("APOC", m.human, c[3]);
    let lost2 = m.spawn("HTNK", m.human, c[4]);
    let enemy = m.spawn("MTNK", m.enemy, c[5]);
    m.tick_n(2);
    hold(&mut m, &[killer, ally, v1, v2, lost1, lost2, enemy]);
    m.grant_human(id::G32_SHARED_GLORY);
    m.grant_human(id::G34_AMMO_RECOVERY);
    m.grant_human(id::G33_MOBILIZATION);

    let before = format!("{:?}", m.scene.sim().entities().get(ally).unwrap().veterancy);
    m.set_health(v1, 10);
    hit(&mut m, v1, 100, Some(killer));
    assert!(!m.is_alive(v1));
    let after = format!("{:?}", m.scene.sim().entities().get(ally).unwrap().veterancy);
    assert_ne!(before, after, "nearby ally gains experience");
    assert_approx(m.stat_f64(killer, Stat::Rof), 0.4, 0.03, "G34 reload prepared before next shot");

    m.set_health(v2, 700);
    let d = hit(&mut m, v2, 40, Some(killer));
    assert!(d > 0);

    m.deal_damage(lost1, 5000, Some(enemy), "AP");
    m.tick_n(2);
    // Apocalypse costs $1750.
    assert_eq!(m.house_var(m.human_idx, "HexB4Mobil"), 1750);
    assert_approx(m.house_build_time(m.human_idx), 1.0, 0.02, "below threshold");
    m.deal_damage(lost2, 5000, Some(enemy), "AP");
    m.tick_n(2);
    assert_eq!(m.house_var(m.human_idx, "HexB4Mobil"), 650);
    assert_approx(m.house_build_time(m.human_idx), 1.0 / 1.8, 0.02, "G33 build speed");
}

#[test]
fn b4_g35_overkill_transfers_without_chaining() {
    let mut m = game();
    let c = cells(&m, 2);
    let a = m.spawn("HTNK", m.human, c[0]);
    let v = m.spawn("MTNK", m.enemy, c[1]);
    let p = m.scene.sim().entities().get(v).unwrap().position;
    let n1 = m.spawn_near("APOC", m.enemy, (p.rx() + 1, p.ry()));
    let n2 = m.spawn_near("APOC", m.enemy, (p.rx() + 2, p.ry()));
    m.tick_n(2);
    hold(&mut m, &[a, v, n1, n2]);
    m.grant_human(id::G35_OVERKILL);

    m.set_health(v, 20);
    m.deal_damage(v, 200, Some(a), "HexOverflowWH");
    m.tick_n(2);
    assert!(!m.is_alive(v));
    assert_eq!(hp(&m, n1) + hp(&m, n2), 1600, "secondary damage never overflows");

    let p = m.scene.sim().entities().get(n1).unwrap().position;
    let v2 = m.spawn_near("MTNK", m.enemy, (p.rx(), p.ry() + 1));
    m.tick_n(2);
    hold(&mut m, &[a, n1, n2, v2]);
    m.set_health(v2, 20);
    m.deal_damage(v2, 200, Some(a), "AP");
    m.tick_n(2);
    assert!(!m.is_alive(v2));
    let lost1 = 800 - hp(&m, n1);
    let lost2 = 800 - hp(&m, n2);
    assert!(lost1 + lost2 > 0 && lost1 + lost2 <= 300, "overflow {lost1}, {lost2}");
    assert!(lost1 == 0 || lost2 == 0, "only the nearest enemy receives overflow");
}

#[test]
fn b4_p32_shield_and_p34_delayed_damage() {
    let mut m = game();
    let c = cells(&m, 3);
    let tank = m.spawn("HTNK", m.human, c[0]);
    let enemy = m.spawn("MTNK", m.enemy, c[1]);
    let victim = m.spawn("MTNK", m.enemy, c[2]);
    m.tick_n(2);
    hold(&mut m, &[tank, enemy, victim]);
    m.grant_human(id::P32_ENERGY_SHIELD);
    m.grant_human(id::P34_DELAYED_DAMAGE);
    assert_eq!(ov(&m, tank, "HexB4Shield"), 140);

    // HexOverflowWH deals exactly its amount, independent of armor.
    m.deal_damage(tank, 100, Some(enemy), "HexOverflowWH");
    m.tick_n(2);
    assert_eq!(ov(&m, tank, "HexB4Shield"), 40);
    assert_eq!(hp(&m, tank), 400);

    m.deal_damage(tank, 140, Some(enemy), "HexOverflowWH");
    m.tick_n(2);
    assert_eq!(ov(&m, tank, "HexB4Shield"), 0);
    assert_eq!(hp(&m, tank), 350);
    assert_eq!(ov(&m, tank, "HexB4Delayed"), 50);

    m.tick_n(90);
    let mid = ov(&m, tank, "HexB4Delayed");
    assert!(mid > 0 && mid < 50, "partial settlement, remaining {mid}");
    assert_eq!(i64::from(hp(&m, tank)) + mid, 350);

    m.set_health(victim, 10);
    m.deal_damage(victim, 100, Some(tank), "AP");
    m.tick_n(2);
    assert!(!m.is_alive(victim));
    assert_eq!(ov(&m, tank, "HexB4Delayed"), 0, "own kill clears debt");
    let cleared = hp(&m, tank);
    m.tick_n(200);
    assert_eq!(hp(&m, tank), cleared);

    m.deal_damage(tank, 60, Some(enemy), "HexOverflowWH");
    m.tick_n(200);
    assert_eq!(hp(&m, tank), cleared - 60, "all delayed damage eventually applies");
    assert_eq!(ov(&m, tank, "HexB4Delayed"), 0);

    m.tick_n(320);
    assert_eq!(ov(&m, tank, "HexB4Shield"), 140, "shield regenerates out of combat");
}

#[test]
fn b4_p35_flagship_aura_transfer_and_loss() {
    let mut m = game();
    let c = cells(&m, 3);
    let rhino = m.spawn("HTNK", m.human, c[0]);
    let p = m.scene.sim().entities().get(rhino).unwrap().position;
    let ally = m.spawn_near("HTNK", m.human, (p.rx() + 1, p.ry()));
    let miner = m.spawn("HARV", m.human, c[1]);
    let enemy = m.spawn("MTNK", m.enemy, c[2]);
    m.tick_n(2);
    hold(&mut m, &[rhino, ally, miner, enemy]);
    m.grant_human(id::P35_FLAGSHIP);
    m.tick_n(16);
    let flags = [rhino, ally].iter().filter(|&&t| ov(&m, t, "HexB4Flagship") == 1).count();
    assert_eq!(flags, 1);
    assert_eq!(ov(&m, miner, "HexB4Flagship"), 0);
    let first = if ov(&m, rhino, "HexB4Flagship") == 1 { rhino } else { ally };
    assert_approx(m.stat_f64(first, Stat::Armor), 2.5, 0.03, "flagship armor");
    assert!(m.house_var(m.human_idx, "HexB4FlagHud") > 0);

    let apoc = m.spawn_near("APOC", m.human, (p.rx() + 2, p.ry()));
    m.tick_n(2);
    hold(&mut m, &[rhino, ally, miner, enemy, apoc]);
    m.tick_n(170);
    assert_eq!(ov(&m, apoc, "HexB4Flagship"), 1, "transfers to more expensive tank");
    assert_eq!(ov(&m, first, "HexB4Flagship"), 0);
    assert_approx(m.stat_f64(apoc, Stat::Firepower), 1.5, 0.03, "flagship firepower");

    {
        let runtime = &mut m.scene.runtime;
        let rules = &runtime.resources.rules;
        let overlay = rules.overlay_registry();
        let e = m.enemy;
        runtime.simulation.change_owner_with_rules(
            apoc, e, rules, Some(overlay), &mut FrameEffects::default(),
        );
    }
    m.tick_n(3);
    hold(&mut m, &[rhino, ally, miner, enemy, apoc]);
    assert_eq!(ov(&m, apoc, "HexB4Flagship"), 0);
    assert!(m.house_var(m.human_idx, "HexB4FlagHud") < 0, "countdown after capture");
    for _ in 0..44 {
        hold(&mut m, &[rhino, ally, miner, enemy, apoc]);
        m.tick_n(20);
    }
    assert_eq!(ov(&m, rhino, "HexB4Flagship") + ov(&m, ally, "HexB4Flagship"), 0);
    m.tick_n(40);
    assert_eq!(ov(&m, rhino, "HexB4Flagship") + ov(&m, ally, "HexB4Flagship"), 1);

    let current = if ov(&m, rhino, "HexB4Flagship") == 1 { rhino } else { ally };
    m.deal_damage(current, 10000, Some(enemy), "AP");
    m.tick_n(3);
    assert!(m.house_var(m.human_idx, "HexB4FlagHud") < 0);
}

#[test]
fn b4_p36_golden_age_two_choices_and_timeout() {
    let mut m = game();
    m.grant_human(id::P36_GOLDEN_AGE);
    let state = m.house_var(m.human_idx, "HexGoldenState");
    assert_eq!(state & 0xFF, 1);
    let cards = unpack_golden(m.house_var(m.human_idx, "HexGoldenCards"));
    for (i, &c) in cards.iter().enumerate() {
        assert_eq!(by_id(c).expect("five cards").tier, Tier::Gold);
        assert_ne!(c, id::G17_ALCHEMY_TRANSMUTE);
        assert!(!cards[..i].contains(&c));
    }
    let round = ((state >> 8) & 0xFF) as u8;
    m.send_mod_msg(&[msg::OP_GOLDEN_PICK, round, 4, 1]);
    let state2 = m.house_var(m.human_idx, "HexGoldenState");
    assert_eq!(state2 & 0xFF, 2);

    // A stale message from the first stage is ignored.
    m.send_mod_msg(&[msg::OP_GOLDEN_PICK, round, 0, 1]);
    assert_eq!(m.house_var(m.human_idx, "HexGoldenState") & 0xFF, 2);

    m.send_mod_msg(&[msg::OP_GOLDEN_PICK, round, 1, 2]);
    assert_eq!(m.house_var(m.human_idx, "HexGoldenState"), 0);
    let picked = unpack_picked(m.house_var(m.human_idx, "HexPicked"));
    assert!(picked.contains(&cards[4]) && picked.contains(&cards[1]));
    assert!(!picked.contains(&id::P36_GOLDEN_AGE));

    m.grant_enemy(id::P36_GOLDEN_AGE);
    let ai = unpack_picked(m.house_var(m.enemy_idx, "HexPicked"));
    assert_eq!(ai.iter().filter(|&&c| by_id(c).is_some_and(|d| d.tier == Tier::Gold)).count(), 2);

    let mut m = game();
    m.grant_human(id::P36_GOLDEN_AGE);
    m.trigger_round(1);
    let picked = unpack_picked(m.house_var(m.human_idx, "HexPicked"));
    assert_eq!(picked.iter().filter(|&&c| c != 0).count(), 2, "new round completes pending choices");
    assert!(m.house_var(m.human_idx, "HexOfferRound") > 0);
}

#[test]
fn b4_p33_dual_fire_control_fires_at_two_targets() {
    let mut m = game();
    let c = cells(&m, 1);
    let a = m.spawn("HTNK", m.human, c[0]);
    m.tick_n(2);
    m.grant_human(id::P33_DUAL_FIRE_CONTROL);
    let p = m.scene.sim().entities().get(a).unwrap().position;
    let e1 = m.spawn_near("APOC", m.enemy, (p.rx() + 2, p.ry()));
    let e2 = m.spawn_near("APOC", m.enemy, (p.rx() + 2, p.ry() + 1));
    hold(&mut m, &[e1, e2]);
    for _ in 0..120 {
        m.tick();
        if hp(&m, e1) < 800 && hp(&m, e2) < 800 {
            break;
        }
    }
    m.tick_n(3);
    assert!(hp(&m, e1) < 800, "first enemy damaged: {}", hp(&m, e1));
    assert!(hp(&m, e2) < 800, "second enemy damaged: {}", hp(&m, e2));
}

#[test]
fn b4_p37_kinetic_shell_charges_from_movement() {
    let mut m = game();
    let c = cells(&m, 1);
    let a = m.spawn("HTNK", m.human, c[0]);
    m.tick_n(2);
    m.grant_human(id::P37_KINETIC_SHELL);
    hold(&mut m, &[a]);
    assert_eq!(ov(&m, a, "HexB4KineticOn"), 1);
    m.tick_n(30);
    assert_eq!(ov(&m, a, "HexB4Kinetic"), 0, "stationary tank stores nothing");

    let start = m.scene.sim().entities().get(a).unwrap().position;
    let dest = m
        .find_free_land_cells((start.rx(), start.ry()), 24)
        .into_iter()
        .find(|&(x, y)| {
            let dx = i32::from(x) - i32::from(start.rx());
            let dy = i32::from(y) - i32::from(start.ry());
            dx * dx + dy * dy >= 36
        })
        .expect("a cell at least six cells away");
    order_move(&mut m, a, dest);
    let mut charged = false;
    for _ in 0..360 {
        m.tick();
        if ov(&m, a, "HexB4Kinetic") >= 1 {
            charged = true;
            break;
        }
    }
    assert!(charged, "moving three cells stores one charge");
    for _ in 0..360 {
        m.tick();
        if ov(&m, a, "HexB4Kinetic") >= 2 {
            break;
        }
    }
    assert_eq!(ov(&m, a, "HexB4Kinetic"), 2, "charges are capped at two");

    let p = m.scene.sim().entities().get(a).unwrap().position;
    let e1 = m.spawn_near("APOC", m.enemy, (p.rx() + 2, p.ry()));
    let e2 = m.spawn_near("APOC", m.enemy, (p.rx() + 2, p.ry() + 1));
    hold(&mut m, &[e1, e2]);
    for _ in 0..150 {
        m.tick();
        if ov(&m, a, "HexB4Kinetic") < 2 {
            break;
        }
    }
    assert_eq!(ov(&m, a, "HexB4Kinetic"), 1, "firing consumes one charge");
    m.tick_n(15);
    assert!(hp(&m, e1) < 800 || hp(&m, e2) < 800);
}

fn wake(m: &mut Match, id: u64) {
    m.scene
        .runtime
        .simulation
        .entities_mut_for_test()
        .mission_mut_for_test(id)
        .expect("unit")
        .set_current_for_test(MissionId::from_known(MissionType::Guard), 0);
}

#[test]
fn b4_s08_g01_g11_exact_unit_cost_on_live_kills_and_crush() {
    let mut m = load_match(LaunchCountry::Russia, LaunchCountry::Russia, MAP_LAND, 451);
    let c = cells(&m, 6);
    let killer = m.spawn("HTNK", m.human, c[0]);
    let enemy_shooter = m.spawn("HTNK", m.enemy, c[5]);
    let enemy_brck = m.spawn_near("NAHAND", m.enemy, c[1]);
    m.tick_n(2);
    hold(&mut m, &[killer, enemy_shooter]);
    m.grant_human(id::S08_FIELD_SALVAGE);
    m.grant_human(id::G01_BLOOD_BOUNTY);
    m.grant_human(id::G11_VETERAN_CRADLE);

    // 1. Real crush kill of factory-trained enemy E2 ($100 -> G01 exact $20, NOT fallback $50; G11 exact 2x XP)
    let v_crush = m.spawn_from_factory("E2", m.enemy, enemy_brck);
    hold(&mut m, &[v_crush]);
    // Move killer adjacent to v_crush and crush it.
    let vc_pos = m.scene.sim().entities().get(v_crush).unwrap().position;
    let crusher = m.spawn_near("HTNK", m.human, (vc_pos.rx() + 1, vc_pos.ry()));
    m.tick_n(2);
    hold(&mut m, &[crusher]);
    m.set_credits(m.human, 1000);
    let xp_before = f32::from_bits(m.scene.sim().entities().get(crusher).unwrap().veterancy.raw().bits());
    {
        let sim = &mut m.scene.runtime.simulation;
        let cmd = Command::MoveToObject { entity_id: crusher, target_id: v_crush };
        let record = sim.encode_megamission_record(m.human, &cmd).expect("crush");
        let tick = sim.session().tick();
        sim.queue_command(CommandEnvelope::synchronized(record, tick));
    }
    for _ in 0..80 {
        m.tick();
        if !m.is_alive(v_crush) { break; }
    }
    assert!(!m.is_alive(v_crush), "crusher must crush enemy E2");
    m.tick_n(3);
    let xp_after = f32::from_bits(m.scene.sim().entities().get(crusher).unwrap().veterancy.raw().bits());
    assert_eq!(m.credits(m.human) - 1000, 20, "G01 crush E2 ($100) must pay $20");
    assert_approx(f64::from(xp_after - xp_before), 200.0 / 2700.0, 0.005, "G11 crush E2 exact 2x XP");
    hold(&mut m, &[crusher]);

    // 2. Real gunfire kill of enemy E2 ($100 -> G01 exact $20, NOT fallback $50)
    let p = m.scene.sim().entities().get(killer).unwrap().position;
    let v_shot_e2 = m.spawn_near("E2", m.enemy, (p.rx() + 2, p.ry()));
    m.tick_n(2);
    hold(&mut m, &[v_shot_e2]);
    m.set_health(v_shot_e2, 5);
    m.set_credits(m.human, 1000);
    wake(&mut m, killer);
    for _ in 0..100 {
        m.tick();
        if !m.is_alive(v_shot_e2) { break; }
    }
    assert!(!m.is_alive(v_shot_e2), "killer must shoot enemy E2");
    m.tick_n(3);
    assert_eq!(m.credits(m.human) - 1000, 20, "G01 shot E2 ($100) must pay $20");
    hold(&mut m, &[killer]);

    // 3. Real gunfire kill of own APOC ($1750 -> S08 exact $437, NOT fallback $200)
    let enemy_gun1 = m.spawn("HTNK", m.enemy, c[3]);
    let pe1 = m.scene.sim().entities().get(enemy_gun1).unwrap().position;
    let own_apoc = m.spawn_near("APOC", m.human, (pe1.rx() + 2, pe1.ry()));
    hold(&mut m, &[own_apoc]);
    m.set_health(own_apoc, 5);
    m.set_credits(m.human, 1000);
    for _ in 0..120 {
        m.tick();
        if !m.is_alive(own_apoc) { break; }
    }
    assert!(!m.is_alive(own_apoc), "enemy must kill own APOC");
    m.tick_n(3);
    assert_eq!(m.credits(m.human) - 1000, 437, "S08 shot APOC ($1750) must refund $437");
    hold(&mut m, &[enemy_gun1]);

    // 4. Real gunfire kill of own E2 ($100 -> S08 exact $25, NOT fallback $62)
    let enemy_gun2 = m.spawn("HTNK", m.enemy, c[4]);
    let pe2 = m.scene.sim().entities().get(enemy_gun2).unwrap().position;
    let own_e2 = m.spawn_near("E2", m.human, (pe2.rx() + 2, pe2.ry()));
    hold(&mut m, &[own_e2]);
    m.set_health(own_e2, 5);
    m.set_credits(m.human, 1000);
    for _ in 0..120 {
        m.tick();
        if !m.is_alive(own_e2) { break; }
    }
    assert!(!m.is_alive(own_e2), "enemy must kill own E2");
    m.tick_n(3);
    assert_eq!(m.credits(m.human) - 1000, 25, "S08 shot E2 ($100) must refund $25");
}

#[test]
fn b4_p13_execute_bypasses_g31_plates_and_p32_shield() {
    let mut m = game();
    let c = cells(&m, 5);
    let attacker = m.spawn("HTNK", m.human, c[0]);
    let low_both = m.spawn("HTNK", m.enemy, c[1]);
    let high_shield = m.spawn("HTNK", m.enemy, c[2]);
    let high_break = m.spawn("APOC", m.enemy, c[3]); // 800 HP (15% = 120), 280 shield
    let inf_att = m.spawn("E2", m.human, c[4]);
    m.tick_n(2);
    hold(&mut m, &[attacker, low_both, high_shield, high_break, inf_att]);

    m.grant_human(id::P13_THE_COLLECTOR);
    m.grant_human(id::G25_SHARPSHOOTER);
    m.grant_enemy(id::G31_ARMOR_PLATES);
    m.grant_enemy(id::P32_ENERGY_SHIELD);

    // 1. Already below 15% HP (50 / 400) with full 2 plates + 140 shield -> instant execute through shield & plates!
    m.set_health(low_both, 50);
    m.set_credits(m.human, 1000);
    m.deal_damage(low_both, 10, Some(attacker), "AP");
    m.tick_n(3);
    assert!(
        !m.is_alive(low_both),
        "P13 execute must kill <15% HP target through G31 plates and P32 shield (hp={:?}, shield={})",
        m.health(low_both),
        ov(&m, low_both, "HexB4Shield")
    );
    assert_eq!(m.credits(m.human), 1150, "P13 execute must grant $150 bounty");

    // 2. Above 15% HP (70 / 400) with 140 shield hit by 20 dmg -> absorbed by shield, HP stays 70 -> no execute.
    m.set_health(high_shield, 70);
    m.set_credits(m.human, 1000);
    m.deal_damage(high_shield, 20, Some(attacker), "AP");
    m.tick_n(3);
    assert!(m.is_alive(high_shield), "shield absorbed hit before HP dropped under 15%");
    assert_eq!(hp(&m, high_shield), 70);
    assert_eq!(m.credits(m.human), 1000);

    // 3. Above 15% HP (130 / 800), drain plates & reduce shield to 10, then deal 20 dmg (even with 175% crit = 35,
    //    breaks 10 shield and drops HP to 105..120 < 120 without one-shotting 130 HP) -> triggers execute!
    m.set_health(high_break, 500);
    m.deal_damage(high_break, 45, Some(attacker), "AP");
    m.deal_damage(high_break, 45, Some(attacker), "AP");
    m.tick_n(2);
    assert_eq!(ov(&m, high_break, "HexB4Plates"), 0);
    while ov(&m, high_break, "HexB4Shield") > 10 {
        let cur = ov(&m, high_break, "HexB4Shield") as i32;
        let chip = (cur - 10).min(15);
        m.deal_damage(high_break, chip, Some(attacker), "HexOverflowWH");
        m.tick();
    }
    let rem_shield = ov(&m, high_break, "HexB4Shield") as i32;
    assert!(rem_shield <= 10 && rem_shield >= 1, "rem_shield={rem_shield}");
    m.set_health(high_break, 130); // 16.25% HP (above 15% = 120)
    m.set_credits(m.human, 1000);
    m.deal_damage(high_break, rem_shield + 15, Some(attacker), "AP");
    m.tick_n(3);
    assert!(!m.is_alive(high_break), "P13 executes when post-shield HP drops under 15%");
    assert_eq!(m.credits(m.human), 1150);

    // 4. G25 Sharpshooter 20% execute on <50% HP infantry must also bypass P32 shield!
    let enemy_pile = m.spawn_near("GAPILE", m.enemy, c[1]);
    m.tick_n(2);
    let mut g25_killed_through_shield = false;
    for _ in 0..30 {
        let inf_tgt = m.spawn_from_factory("E1", m.enemy, enemy_pile); // 125 HP, 43 shield via BIRTH
        hold(&mut m, &[inf_tgt]);
        m.set_health(inf_tgt, 40); // 32% HP (< 50%, > 15% so P13 doesn't trigger)
        let sh_before = ov(&m, inf_tgt, "HexB4Shield");
        assert!(sh_before >= 40, "factory E1 must start with P32 shield, got {sh_before}");
        m.deal_damage(inf_tgt, 5, Some(inf_att), "SA");
        m.tick_n(16); // clear G25 15-frame execute CD
        if !m.is_alive(inf_tgt) {
            g25_killed_through_shield = true;
            break;
        }
    }
    assert!(g25_killed_through_shield, "G25 execute must bypass P32 energy shield");
}

#[test]
fn b4_p37_kinetic_shell_uses_main_warhead_at_75_percent_uncapped() {
    let mut m = game();
    let c = cells(&m, 2);
    let a = m.spawn("HTNK", m.human, c[0]);
    let tesla = m.spawn("TTNK", m.human, c[1]); // 135 dmg Electric warhead
    m.tick_n(2);
    m.grant_human(id::P37_KINETIC_SHELL);
    m.grant_enemy(id::G04_REACTIVE_ARMOR); // also verify splash does not trigger G04 reflect
    hold(&mut m, &[a, tesla]);

    let start = m.scene.sim().entities().get(a).unwrap().position;
    let dest = m
        .find_free_land_cells((start.rx(), start.ry()), 24)
        .into_iter()
        .find(|&(x, y)| {
            let dx = i32::from(x) - i32::from(start.rx());
            let dy = i32::from(y) - i32::from(start.ry());
            dx * dx + dy * dy >= 36
        })
        .expect("a cell at least six cells away");
    order_move(&mut m, a, dest);
    for _ in 0..360 {
        m.tick();
        if ov(&m, a, "HexB4Kinetic") >= 2 {
            break;
        }
    }
    assert_eq!(ov(&m, a, "HexB4Kinetic"), 2);

    // Place a heavy target (APOC, 800 HP, Heavy armor: AP Verses 100%) and two adjacent enemies
    // within 1.5 cells: another APOC (Heavy: AP 100%) and a Conscript (E2, 125 HP, None armor: AP 25%).
    // Note: enemy has G04 (+20% armor -> /1.20).
    let p = m.scene.sim().entities().get(a).unwrap().position;
    let main = m.spawn_near("APOC", m.enemy, (p.rx() + 2, p.ry()));
    let mp = m.scene.sim().entities().get(main).unwrap().position;
    let near_apoc = m.spawn_near("APOC", m.enemy, (mp.rx() + 1, mp.ry()));
    let near_inf = m.spawn_near("E2", m.enemy, (mp.rx(), mp.ry() + 1));
    hold(&mut m, &[main, near_apoc, near_inf]);

    // Wake shooter to fire 1 kinetic shot.
    let shooter_hp_before = hp(&m, a);
    wake(&mut m, a);
    for _ in 0..150 {
        m.tick();
        if ov(&m, a, "HexB4Kinetic") < 2 {
            break;
        }
    }
    hold(&mut m, &[a]);
    m.tick_n(12);

    let main_lost = 800 - hp(&m, main);
    let apoc_lost = 800 - hp(&m, near_apoc);
    let inf_lost = 125 - hp(&m, near_inf);
    // Rhino main gun = 90 dmg AP. 75% = 68. Against G04 (+20% armor):
    // - Heavy APOC (100% AP): 68 / 1.20 ≈ 57 dmg (NOT old 113 true dmg!)
    // - Infantry E2 (25% AP): 68 * 0.25 / 1.20 ≈ 14 dmg (NOT old 113 instant-kill!)
    assert!(
        (45..=70).contains(&apoc_lost),
        "P37 splash on Heavy APOC should be ~57 (75% AP / 1.2 armor), got {apoc_lost}"
    );
    assert!(
        m.is_alive(near_inf) && (10..=22).contains(&inf_lost),
        "P37 splash on E2 must use AP 25% verses (~14 dmg, not 100% true dmg), got {inf_lost}"
    );
    // G04 reflects ONLY the main shot (~main_lost/4), NOT the splash hits!
    let shooter_lost = shooter_hp_before - hp(&m, a);
    let expected_reflect = (main_lost + 2) / 4;
    assert!(
        (shooter_lost - expected_reflect).abs() <= 3,
        "G04 must reflect only main shot (~{expected_reflect}), not splash (lost={shooter_lost})"
    );

    // Also verify NO damage cap: with P01 Glass Cannon (+75% FP), TTNK (135 dmg Electric) ->
    // 135 * 1.75 * 0.75 = 177 raw -> against G04 (+20% armor, Electric vs Heavy 100%) = ~148 > 120!
    m.grant_human(id::P01_GLASS_CANNON);
    let tstart = m.scene.sim().entities().get(tesla).unwrap().position;
    let tdest = m
        .find_free_land_cells((tstart.rx(), tstart.ry()), 24)
        .into_iter()
        .find(|&(x, y)| {
            let dx = i32::from(x) - i32::from(tstart.rx());
            let dy = i32::from(y) - i32::from(tstart.ry());
            dx * dx + dy * dy >= 36
        })
        .expect("tesla dest");
    order_move(&mut m, tesla, tdest);
    for _ in 0..360 {
        m.tick();
        if ov(&m, tesla, "HexB4Kinetic") >= 1 {
            break;
        }
    }
    let tp = m.scene.sim().entities().get(tesla).unwrap().position;
    let tmain = m.spawn_near("APOC", m.enemy, (tp.rx() + 2, tp.ry()));
    let tmp = m.scene.sim().entities().get(tmain).unwrap().position;
    let tnear = m.spawn_near("APOC", m.enemy, (tmp.rx() + 1, tmp.ry()));
    hold(&mut m, &[tmain, tnear]);
    wake(&mut m, tesla);
    for _ in 0..150 {
        m.tick();
        if ov(&m, tesla, "HexB4Kinetic") == 0 {
            break;
        }
    }
    hold(&mut m, &[tesla]);
    m.tick_n(12);
    let tnear_lost = 800 - hp(&m, tnear);
    assert!(
        tnear_lost > 130,
        "P37 splash must have NO cap (P01 TTNK 75% splash should be ~148 > 130, got {tnear_lost})"
    );
}

#[test]
fn b4_mod_damage_respects_p03_second_wind_p27_and_p32_shield() {
    let mut m = game();
    let c = cells(&m, 4);
    let killer = m.spawn("APOC", m.human, c[0]);
    let bomb1 = m.spawn_near("APOC", m.enemy, (c[1].0, c[1].1));
    let bomb2 = m.spawn_near("APOC", m.enemy, (c[1].0 + 1, c[1].1));
    let delayed_tank = m.spawn_near("MTNK", m.enemy, c[3]);
    m.tick_n(2);
    hold(&mut m, &[killer, bomb1, bomb2, delayed_tank]);

    m.grant_human(id::P24_CHAIN_DETONATION);
    m.grant_enemy(id::P03_SECOND_WIND);
    m.tick_n(2);

    // Put bomb1 & bomb2's P03 on cooldown first (180-frame duration -> 6-min cooldown).
    m.set_health(bomb1, 10);
    m.deal_damage(bomb1, 500, Some(killer), "AP");
    m.set_health(bomb2, 10);
    m.deal_damage(bomb2, 500, Some(killer), "AP");
    m.tick_n(185);
    assert!(m.is_alive(bomb1) && m.is_alive(bomb2));

    // Spawn victims right beside bomb1's live position, then grant P32 + P34:
    // - low_tank (MTNK): vehicle covered by P03 Second Wind
    // - low_inf (E2): infantry excluded from P03 Second Wind (must die to P24 blast)
    // - shielded_inf (E2): full P32 shield (43) absorbs part of P24 blast + P34 delays rest
    let bp = m.scene.sim().entities().get(bomb1).unwrap().position;
    let low_tank = m.spawn_near("MTNK", m.enemy, (bp.rx(), bp.ry() + 1));
    let low_inf = m.spawn_near("E2", m.enemy, (bp.rx() - 1, bp.ry()));
    let shielded_inf = m.spawn_near("E2", m.enemy, (bp.rx() + 1, bp.ry()));
    hold(&mut m, &[bomb1, bomb2, low_tank, low_inf, shielded_inf, delayed_tank, killer]);
    m.grant_enemy(id::P32_ENERGY_SHIELD);
    m.grant_enemy(id::P34_DELAYED_DAMAGE);
    m.tick_n(2);
    assert!(ov(&m, shielded_inf, "HexB4Shield") >= 40, "shielded_inf starts with P32 shield");
    while ov(&m, low_tank, "HexB4Shield") > 0 {
        m.deal_damage(low_tank, 40, Some(killer), "HexOverflowWH");
        m.tick();
    }
    while ov(&m, low_inf, "HexB4Shield") > 0 {
        m.deal_damage(low_inf, 15, Some(killer), "HexOverflowWH");
        m.tick();
    }
    m.set_health(low_tank, 20);
    m.set_health(low_inf, 20);
    m.set_health(shielded_inf, 125);
    m.set_health(bomb1, 10);
    m.set_health(bomb2, 10);

    // 1. Kill bomb1 (APOC, 800 HP) -> P24 detonates for 240 dmg on adjacent units!
    m.deal_damage(bomb1, 5000, Some(killer), "AP");
    m.tick_n(4);
    assert!(!m.is_alive(bomb1), "bomb1 died and triggered P24");

    // low_tank MUST survive at 1 HP with P03 Second Wind active (ROF x0.67, Speed x1.20)!
    assert!(m.is_alive(low_tank), "P24 blast must NOT bypass vehicle P03 Second Wind");
    assert_eq!(
        hp(&m, low_tank),
        1,
        "low_tank locked at 1 HP by P03 (shield={}, delayed={})",
        ov(&m, low_tank, "HexB4Shield"),
        ov(&m, low_tank, "HexB4Delayed")
    );
    assert_approx(m.stat_f64(low_tank, Stat::Rof), 0.67, 0.03, "low_tank P03 +50% ROF");
    assert_approx(m.stat_f64(low_tank, Stat::Speed), 1.20, 0.03, "low_tank P03 +20% speed");

    // low_inf MUST die because infantry is excluded from P03!
    assert!(!m.is_alive(low_inf), "infantry is excluded from P03 Second Wind");

    // shielded_inf MUST have P32 shield absorb + P34 delay (240 - 43 = 197 -> 98 delayed, 99 immediate -> ~26 HP left)!
    assert!(m.is_alive(shielded_inf), "P24 blast must respect P32 shield + P34 delay");
    assert_eq!(ov(&m, shielded_inf, "HexB4Shield"), 0, "P32 shield absorbed P24 blast");
    assert!(ov(&m, shielded_inf, "HexB4Delayed") > 0, "P34 delayed half of post-shield P24 blast");

    // 2. Spawn a fresh DTRUCK next to low_tank — DTRUCK is excluded from P03 so it dies
    //    immediately and triggers a second P24 blast right beside low_tank!
    let lp = m.scene.sim().entities().get(low_tank).unwrap().position;
    let bomb_dt = m.spawn_near("DTRUCK", m.enemy, (lp.rx() + 1, lp.ry()));
    hold(&mut m, &[bomb_dt]);
    m.set_health(bomb_dt, 10);
    m.deal_damage(bomb_dt, 5000, Some(killer), "AP");
    m.tick_n(4);
    assert!(!m.is_alive(bomb_dt), "bomb_dt died and triggered second P24");
    assert!(m.is_alive(low_tank), "second P24 blast must NOT kill P03-locked vehicle");
    assert_eq!(hp(&m, low_tank), 1);

    // 3. P34 delayed debt tick reaching lethal damage on delayed_tank MUST ALSO trigger P03!
    while ov(&m, delayed_tank, "HexB4Shield") > 0 {
        m.deal_damage(delayed_tank, 40, Some(killer), "HexOverflowWH");
        m.tick();
    }
    m.set_health(delayed_tank, 120);
    m.deal_damage(delayed_tank, 100, Some(killer), "HexOverflowWH"); // 50 immediate (HP=70), 50 delayed
    m.tick_n(2);
    assert!(ov(&m, delayed_tank, "HexB4Delayed") >= 45);
    m.set_health(delayed_tank, 10); // remaining ~50 delayed debt is now lethal!
    m.tick_n(190);
    assert!(m.is_alive(delayed_tank), "P34 delayed debt tick must trigger P03 instead of bypassing it");
    assert_approx(m.stat_f64(delayed_tank, Stat::Rof), 0.67, 0.03, "delayed_tank activated P03");
}

#[test]
fn b4_sref_weapon1_tank_gets_flagship_and_batch4_effects() {
    let mut m = load_match(LaunchCountry::America, LaunchCountry::Russia, MAP_LAND, 412);
    let c = cells(&m, 5);
    let mtnk = m.spawn("MTNK", m.human, c[0]);
    let sref = m.spawn("SREF", m.human, c[1]);
    let cmin = m.spawn("CMIN", m.human, c[2]);
    let amcv = m.spawn("AMCV", m.human, c[3]);
    m.tick_n(2);
    hold(&mut m, &[mtnk, sref, cmin, amcv]);

    // SREF ($1200) uses WeaponCount=1 / Weapon1=Comet (no Primary/Secondary in stock rulesmd.ini).
    // It must still be classified as an armed ground tank, beat MTNK ($700) for P35 Flagship,
    // and receive Batch 4 tank/combat unit resources (G31 plates, P32 shield, P37 kinetic).
    m.grant_human(id::P35_FLAGSHIP);
    m.grant_human(id::G31_ARMOR_PLATES);
    m.grant_human(id::P32_ENERGY_SHIELD);
    m.grant_human(id::P37_KINETIC_SHELL);
    m.tick_n(30);

    assert_eq!(ov(&m, sref, "HexB4Flagship"), 1, "SREF ($1200) must be appointed P35 Flagship");
    assert_eq!(ov(&m, mtnk, "HexB4Flagship"), 0, "cheaper MTNK must not beat SREF");
    assert_eq!(ov(&m, cmin, "HexB4Flagship"), 0, "CMIN miner must stay excluded");
    assert_eq!(ov(&m, amcv, "HexB4Flagship"), 0, "AMCV must stay excluded");
    assert_approx(m.stat_f64(sref, Stat::Armor), 2.5, 0.03, "SREF flagship armor x2.5");
    assert_approx(m.stat_f64(sref, Stat::Firepower), 1.5, 0.03, "SREF flagship firepower x1.5");
    assert_eq!(ov(&m, sref, "HexB4Plates"), 2, "SREF receives G31 armor plates");
    assert!(ov(&m, sref, "HexB4Shield") > 0, "SREF receives P32 energy shield");
    assert_eq!(ov(&m, sref, "HexB4KineticOn"), 1, "SREF tracks P37 kinetic shell");

    // When a more expensive BFRT ($2000) arrives and flagship is out of combat for 10s,
    // Flagship transfers to BFRT and nearby SREF receives the +20% flagship aura instead.
    let sp = m.scene.sim().entities().get(sref).unwrap().position;
    let bfrt = m.spawn_near("BFRT", m.human, (sp.rx() + 1, sp.ry()));
    m.tick_n(2);
    hold(&mut m, &[mtnk, sref, cmin, amcv, bfrt]);
    m.tick_n(175);

    assert_eq!(ov(&m, bfrt, "HexB4Flagship"), 1, "BFRT ($2000) takes over Flagship");
    assert_eq!(ov(&m, sref, "HexB4Flagship"), 0, "SREF relinquishes Flagship");
    assert_approx(m.stat_f64(sref, Stat::Armor), 1.2, 0.03, "SREF receives +20% Flagship aura armor");
    assert_approx(m.stat_f64(sref, Stat::Firepower), 1.2, 0.03, "SREF receives +20% Flagship aura firepower");
}
