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
