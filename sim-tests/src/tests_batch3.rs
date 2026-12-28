//! Real-engine integration tests for all 22 Batch 3 augments (`S18`–`S25`, `G23`–`G29`, `P23`–`P29`).

use hextech_data::{
    by_id, id, unpack_picked, unpack_quest_prog_b3,
};
use vera20k_sim::sim::ext_state::modifiers::Stat;
use vera20k_sim::sim::ext_state::ModuleEvent;
use vera20k_sim::sim::world::FrameEffects;
use vera20k_skirmish_launch::skirmish_launch::{LaunchCountry, SkirmishLaunchOptions};

use crate::harness::{MAP_LAND, assert_approx, load_match, load_match_opts};

#[test]
fn s18_infiltration_expert_and_s19_oil_tycoon() {
    let mut m = load_match(LaunchCountry::America, LaunchCountry::Russia, MAP_LAND, 301);
    let cells = m.find_free_land_cells(m.base_cell(m.human), 8);
    let spy = m.spawn("SPY", m.human, cells[0]);
    let oil = m.spawn("CAOILD", m.enemy, cells[1]);
    m.tick_n(2);

    let eng_before = m.count_type(m.human, "ENGINEER");
    m.grant_human(id::S18_INFILTRATION_EXPERT);
    assert_eq!(
        m.count_type(m.human, "ENGINEER"),
        eng_before + 1,
        "S18 grants 1 free Engineer"
    );
    assert_approx(m.stat_f64(spy, Stat::Armor), 2.0, 0.05, "S18 Spy armor x2");
    assert_approx(m.stat_f64(spy, Stat::Speed), 1.30, 0.05, "S18 Spy speed x1.3");

    // Spy infiltration triggers Event::SPIED_BY -> +$500 once per building.
    let pre_spy_money = m.credits(m.human);
    {
        let runtime = &mut m.scene.runtime;
        let rules = &runtime.resources.rules;
        let ev = ModuleEvent {
            other: spy,
            ..ModuleEvent::new(2, oil)
        };
        runtime.simulation.raise_module_event(rules, &mut FrameEffects::default(), ev);
    }
    m.tick_n(3);
    assert_eq!(m.credits(m.human), pre_spy_money + 500, "S18 spy infiltration +$500");

    // Second infiltration on same building must NOT pay again (HexSpyPaid).
    let pre_spy2 = m.credits(m.human);
    {
        let runtime = &mut m.scene.runtime;
        let rules = &runtime.resources.rules;
        let ev = ModuleEvent {
            other: spy,
            ..ModuleEvent::new(2, oil)
        };
        runtime.simulation.raise_module_event(rules, &mut FrameEffects::default(), ev);
    }
    m.tick_n(3);
    assert_eq!(m.credits(m.human), pre_spy2, "S18 spy bounty 1x per building");

    // S19: grant Oil Tycoon, transfer Oil Derrick ownership to human -> +$500 (S18) + $750 (S19) + armor buff.
    m.grant_human(id::S19_OIL_TYCOON);
    let pre_cap = m.credits(m.human);
    {
        let runtime = &mut m.scene.runtime;
        let rules = &runtime.resources.rules;
        let overlay = rules.overlay_registry();
        let human = m.human;
        runtime.simulation.change_owner_with_rules(
            oil,
            human,
            rules,
            Some(overlay),
            &mut FrameEffects::default(),
        );
    }
    m.tick_n(3);
    assert_eq!(
        m.credits(m.human),
        pre_cap + 500 + 750,
        "S18 +$500 and S19 +$750 on first tech oil derrick capture"
    );
    // Armor has S18 1.50x (15s) * S19 1.50x = 2.25x.
    assert_approx(m.stat_f64(oil, Stat::Armor), 2.25, 0.05, "S18+S19 captured oil armor");
}

#[test]
fn s20_flak_network_and_s21_field_medic() {
    let mut m = load_match(LaunchCountry::America, LaunchCountry::Russia, MAP_LAND, 302);
    let cells = m.find_free_land_cells(m.base_cell(m.human), 8);
    let sam = m.spawn("NASAM", m.human, cells[0]);
    let jj = m.spawn("JUMPJET", m.human, cells[1]);
    let gi = m.spawn("E1", m.human, cells[2]);
    let enemy_air = m.spawn("JUMPJET", m.enemy, cells[3]);
    m.tick_n(3);

    m.grant_human(id::S20_FLAK_NETWORK);
    m.grant_human(id::S21_FIELD_MEDIC);

    assert_eq!(m.stat_i64(sam, Stat::RangeExtra), 512, "S20 +512 range on NASAM");
    assert_eq!(m.stat_i64(jj, Stat::RangeExtra), 0, "S20 must NOT buff JUMPJET range");

    // S20 +35% anti-air damage in decide_take_damage.
    let hp_before = m.health(enemy_air).unwrap();
    m.deal_damage(enemy_air, 50, Some(gi), "SA");
    let hp_after = m.health(enemy_air).unwrap();
    let dealt = hp_before - hp_after;
    assert!(dealt >= 60, "S20 boosts anti-air damage (+35%), dealt {dealt}");

    // Eliminate enemy_air so it cannot shoot `gi` while testing S21 periodic heal!
    m.deal_damage(enemy_air, 5000, Some(gi), "SA");
    m.tick_n(2);

    // S21 Field Medic heals damaged infantry after 120 frames (advance 150 to cross 15f tick + 120f interval).
    m.set_health(gi, 50);
    m.tick_n(150);
    assert!(m.health(gi).unwrap() > 50, "S21 heals damaged infantry (got {})", m.health(gi).unwrap());
}

#[test]
fn s22_war_loan_borrows_and_repays_with_debt_penalty() {
    let mut m = load_match(LaunchCountry::America, LaunchCountry::Russia, MAP_LAND, 303);
    m.set_credits(m.human, 0);
    m.grant_human(id::S22_WAR_LOAN);
    assert_eq!(m.credits(m.human), 3500, "S22 immediate +$3500 loan");

    // Advance 915 frames (60 game sec): 1st installment of $500 deducted.
    m.tick_n(915);
    assert!(m.credits(m.human) <= 3000, "S22 deducts 1st $500 installment (got {})", m.credits(m.human));
    let qp = m.house_var(m.human_idx, "HexQuestProg");
    let (paid, _, _, _, _) = unpack_quest_prog_b3(qp);
    assert_eq!(paid, 1, "S22 progress shows 1/8 repaid");

    // Drain cash to 0 before 2nd installment -> triggers +35% build time penalty.
    m.set_credits(m.human, 0);
    m.tick_n(690);
    assert_approx(m.house_build_time(m.human_idx), 1.35, 0.03, "S22 debt build penalty");

    // Repay debt -> penalty clears automatically.
    m.set_credits(m.human, 1000);
    m.tick_n(30);
    assert_approx(m.house_build_time(m.human_idx), 1.0, 0.03, "S22 penalty cleared after payment");
}

#[test]
fn s23_soviet_mobilization_and_s25_yuri_slave_contract() {
    // S23 Soviet People's Mobilization
    let mut m = load_match(LaunchCountry::Russia, LaunchCountry::America, MAP_LAND, 304);
    let brck = m.spawn_near("NAHAND", m.human, m.base_cell(m.human));
    m.tick();
    m.grant_human(id::S23_PEOPLES_MOBILIZATION);

    m.set_credits(m.human, 1000);
    let e2_before = m.count_type(m.human, "E2");
    let mut first_e2 = 0;
    for i in 0..5 {
        let u = m.spawn_from_factory("E2", m.human, brck);
        if i == 0 {
            first_e2 = u;
        }
    }
    assert_approx(m.stat_f64(first_e2, Stat::Armor), 1.25, 0.03, "S23 E2 +25% armor");
    // 5 E2 ($100 each) -> 5 * $15 refund = $75, plus 1 free Veteran E2 spawned (total +6 E2).
    assert_eq!(m.credits(m.human), 1075, "S23 15% refund on 5 E2");
    assert_eq!(m.count_type(m.human, "E2"), e2_before + 6, "S23 spawns 1 bonus E2 after 5");
}

#[test]
fn s25_yuri_slave_contract_buffs_slaves_and_refunds_smin() {
    let mut y = load_match(LaunchCountry::Yuri, LaunchCountry::Russia, MAP_LAND, 305);
    let cells = y.find_free_land_cells(y.base_cell(y.human), 6);
    let slav = y.spawn("SLAV", y.human, cells[0]);
    let smin = y.spawn("SMIN", y.human, cells[1]);
    let enemy_tank = y.spawn("HTNK", y.enemy, cells[2]);
    y.tick_n(3);
    y.grant_human(id::S25_SLAVE_CONTRACT);

    assert_approx(y.stat_f64(slav, Stat::Armor), 2.0, 0.05, "S25 SLAV armor x2");
    assert_approx(y.stat_f64(slav, Stat::Speed), 1.25, 0.05, "S25 SLAV speed x1.25");

    // Slave unloads 5 bales -> +$25 bonus.
    y.set_credits(y.human, 500);
    y.set_slave_bales(slav, 5);
    y.tick_n(20);
    y.set_slave_bales(slav, 0);
    y.tick_n(20);
    assert_eq!(y.credits(y.human), 525, "S25 slave unload +$5/bale");

    // Enemy destroys SMIN ($1500) -> 50% refund ($750).
    let pre_smin = y.credits(y.human);
    y.deal_damage(smin, 5000, Some(enemy_tank), "AP");
    y.tick_n(4);
    assert!(y.credits(y.human) >= pre_smin + 700, "S25 SMIN destroyed refunds 50%");
}

#[test]
fn s24_allied_coalition_enforces_prerequisites_and_buffs_stats() {
    let mut m = load_match(LaunchCountry::America, LaunchCountry::Russia, MAP_LAND, 306);
    let cells = m.find_free_land_cells(m.base_cell(m.human), 8);
    let tnkd = m.spawn("TNKD", m.human, cells[0]);
    m.tick();
    m.grant_human(id::S24_ALLIED_COALITION);

    // No free unit gifted; TNKD gets +10% firepower & +10% armor.
    assert_approx(m.stat_f64(tnkd, Stat::Firepower), 1.10, 0.03, "S24 TNKD +10% fire");
    assert_approx(m.stat_f64(tnkd, Stat::Armor), 1.10, 0.03, "S24 TNKD +10% armor");

    // Without War Factory + Airforce Command HQ, America must NOT be granted TNKD via PRODUCTION_ALLOWED!
    m.tick_n(20);
    let can_build_without_prereq = {
        let sim = m.scene.sim();
        let rules = &m.scene.runtime.resources.rules;
        let obj = rules.object("TNKD").expect("TNKD");
        vera20k_sim::sim::production::can_build(
            sim.entities(),
            sim.interner(),
            sim.type_tech_levels(),
            sim.production(),
            sim.session(),
            sim.debug_tools(),
            sim.houses(),
            sim.trigger_runtime(),
            sim.ext_modules(),
            rules,
            m.human,
            obj,
            false,
            true,
        ) != vera20k_sim::sim::production::CanBuild::No
    };
    assert!(!can_build_without_prereq, "S24 must enforce prerequisites before granting TNKD");

    // Build GAWEAP + GAAIRC -> after 15-frame prereq refresh, TNKD becomes buildable for America!
    let _weap = m.spawn_near("GAWEAP", m.human, m.base_cell(m.human));
    let _airc = m.spawn_near("GAAIRC", m.human, m.base_cell(m.human));
    m.tick_n(20);
    let can_build_with_prereq = {
        let sim = m.scene.sim();
        let rules = &m.scene.runtime.resources.rules;
        let obj = rules.object("TNKD").expect("TNKD");
        vera20k_sim::sim::production::can_build(
            sim.entities(),
            sim.interner(),
            sim.type_tech_levels(),
            sim.production(),
            sim.session(),
            sim.debug_tools(),
            sim.houses(),
            sim.trigger_runtime(),
            sim.ext_modules(),
            rules,
            m.human,
            obj,
            false,
            true,
        ) != vera20k_sim::sim::production::CanBuild::No
    };
    assert!(can_build_with_prereq, "S24 unlocks TNKD once GAWEAP + GAAIRC are built");
}

#[test]
fn g23_mobile_assault_g24_sw_overload_g25_sharpshooter_g26_fortress_works() {
    let mut opts = SkirmishLaunchOptions::default();
    opts.unit_count = 0;
    opts.super_weapons = true;
    let mut m = load_match_opts(LaunchCountry::America, LaunchCountry::Russia, MAP_LAND, 307, opts);
    let cells = m.find_free_land_cells(m.base_cell(m.human), 10);
    let fv = m.spawn("FV", m.human, cells[0]);
    let snipe = m.spawn("SNIPE", m.human, cells[1]);
    let gi = m.spawn("E1", m.human, cells[2]);
    let enemy_inf = m.spawn("E2", m.enemy, cells[3]);
    let pill = m.spawn("GAPILL", m.human, cells[4]);
    let _powr = m.spawn_near("GAPOWR", m.human, m.base_cell(m.human));
    let _powr2 = m.spawn_near("GAPOWR", m.human, m.base_cell(m.human));
    let weat = m.spawn_near("GAWEAT", m.human, m.base_cell(m.human));
    m.tick_n(3);

    m.grant_human(id::G23_MOBILE_ASSAULT);
    m.grant_human(id::G24_SUPERWEAPON_OVERLOAD);
    m.grant_human(id::G25_SHARPSHOOTER);
    m.grant_human(id::G26_FORTRESS_WORKS);
    m.tick_n(20);

    assert_approx(m.stat_f64(fv, Stat::Speed), 1.25, 0.03, "G23 FV speed");
    assert_approx(m.stat_f64(fv, Stat::Armor), 1.30, 0.03, "G23 FV armor");
    assert_approx(m.stat_f64(weat, Stat::Armor), 1.40, 0.03, "G24 SW building armor");
    assert_eq!(m.stat_i64(snipe, Stat::RangeExtra), 256, "G25 SNIPE +256 range");
    assert_approx(m.stat_f64(pill, Stat::Armor), 1.30, 0.03, "G26 defense armor");

    // G24 boosted LightningStormSpecial to >= 26% (remaining < 76% of 9000 = 6840 frames).
    let rem = m.superweapon_charge_ticks(m.human, "LightningStormSpecial");
    assert!(rem < 7000, "G24 jump-started SW charge to >= 26% (remaining {rem} frames)");

    // G25 infantry vs infantry +50% damage (SA vs E2 flak = 75% -> 20*0.75=15 -> *1.50 = 23).
    let hp_before = m.health(enemy_inf).unwrap();
    m.deal_damage(enemy_inf, 20, Some(gi), "SA");
    let dealt = hp_before - m.health(enemy_inf).unwrap();
    assert!(dealt >= 22, "G25 boosts inf-vs-inf damage (+50% over base 15), dealt {dealt}");

    // G26 auto-heals damaged defense building and refunds 25% on newly completed defense building.
    m.set_health(pill, 100);
    m.tick_n(105);
    assert!(m.health(pill).unwrap() > 100, "G26 heals damaged defense building");

    let pre_pill = m.credits(m.human);
    let _pill2 = m.spawn_near("GAPILL", m.human, m.base_cell(m.human));
    m.tick_n(20);
    assert_eq!(m.credits(m.human), pre_pill + 125, "G26 refunds 25% of $500 GAPILL");
}

#[test]
fn g27_demolition_g28_vengeance_g29_allies_p23_to_p29() {
    let mut m = load_match(LaunchCountry::America, LaunchCountry::Russia, MAP_LAND, 308);
    let cells = m.find_free_land_cells(m.base_cell(m.human), 16);
    let killer = m.spawn("MTNK", m.human, cells[0]);
    let ally1 = m.spawn("MTNK", m.human, cells[1]);
    let dying_friend = m.spawn_near("MTNK", m.human, (cells[1].0 + 1, cells[1].1));
    let enemy_tank = m.spawn("HTNK", m.enemy, cells[3]);
    let enemy_neighbor = m.spawn_near("E2", m.enemy, (cells[3].0 + 1, cells[3].1));
    let enemy_powr = m.spawn("NAPOWR", m.enemy, cells[5]);
    m.tick_n(3);

    // Grant G27, G28, P23, P24, P25, P27
    m.grant_human(id::G27_QUEST_DEMOLITION);
    m.grant_human(id::G28_BLOOD_VENGEANCE);
    m.grant_human(id::P23_TIME_REWIND);
    m.grant_human(id::P24_CHAIN_DETONATION);
    m.grant_human(id::P25_LIFE_LEECH);
    m.grant_human(id::P27_IRON_PULSE);
    m.tick_n(3);

    // P25 Life Leech on hitting enemy building.
    m.set_health(killer, 100);
    m.deal_damage(enemy_powr, 100, Some(killer), "AP");
    m.tick_n(3);
    assert!(m.health(killer).unwrap() > 100, "P25 leeches HP on damage");

    // Destroy enemy building -> G27 progress = 1/10!
    m.deal_damage(enemy_powr, 5000, Some(killer), "AP");
    m.tick_n(4);
    let (_, g27_k, _, _, _) = unpack_quest_prog_b3(m.house_var(m.human_idx, "HexQuestProg"));
    assert_eq!(g27_k, 1, "G27 counts destroyed enemy building");

    // P24 Chain Detonation on killing enemy_tank near enemy_neighbor.
    let n_hp_before = m.health(enemy_neighbor).unwrap();
    m.deal_damage(enemy_tank, 5000, Some(killer), "AP");
    m.tick_n(4);
    assert!(
        m.health(enemy_neighbor).map_or(true, |hp| hp < n_hp_before),
        "P24 chain detonation damages or kills nearby enemy"
    );

    // P27 also shields full-health tanks for 210 frames. A blocked hit must
    // not trigger G28/P23; deliver the fatal hit once that pulse expires.
    let before = m.health(dying_friend);
    m.deal_damage(dying_friend, 5000, None, "AP");
    assert_eq!(m.health(dying_friend), before);
    m.tick_n(215);
    let mtnk_before = m.count_type(m.human, "MTNK");
    m.deal_damage(dying_friend, 5000, None, "AP");
    m.tick_n(4);
    assert!(!m.is_alive(dying_friend), "G28 requires a death");
    assert!(m.stat_f64(ally1, Stat::Firepower) >= 1.06, "G28 grants vengeance firepower stack");

    // Advance 3165 frames (210 game sec) -> P23 revives the dead MTNK!
    m.tick_n(3165);
    assert!(
        m.count_type(m.human, "MTNK") >= mtnk_before,
        "P23 Time Rewind revives dead MTNK after 3.5 min"
    );
}

#[test]
fn p27_iron_pulse_shields_wounded_unit_and_expires() {
    let mut m = load_match(LaunchCountry::America, LaunchCountry::Russia, MAP_LAND, 311);
    let cells = m.find_free_land_cells(m.base_cell(m.human), 12);
    let wounded = m.spawn("MTNK", m.human, cells[0]);
    let full_apoc = m.spawn("APOC", m.human, cells[1]);
    // Spawn 6 cheap full-HP GIs so total units > 6: wounded MTNK + expensive full-HP APOC must both be picked!
    for i in 0..6 {
        let _ = m.spawn("E1", m.human, cells[2 + i]);
    }
    m.tick_n(2);
    m.set_health(wounded, 40);
    let apoc_hp = m.health(full_apoc).unwrap();

    // Granting P27 shields wounded MTNK first AND fills remaining slots with highest-cost full-HP units (APOC)!
    m.grant_human(id::P27_IRON_PULSE);
    m.deal_damage(wounded, 100, None, "AP");
    assert_eq!(m.health(wounded).unwrap(), 40, "P27 Iron Pulse shields wounded unit");
    m.deal_damage(full_apoc, 100, None, "AP");
    assert_eq!(
        m.health(full_apoc).unwrap(),
        apoc_hp,
        "P27 Iron Pulse also shields full-HP highest-cost combat units when <6 wounded"
    );

    // After 215 frames (> 210f shield duration), shield expires and damage lands normally.
    m.tick_n(215);
    m.deal_damage(wounded, 20, None, "AP");
    assert!(m.health(wounded).unwrap() < 40, "P27 Iron Pulse expires after 14 game sec");
}

#[test]
fn p26_quest_legend_legion_counts_cumulative_promotions_and_rewards() {
    let mut m2 = load_match(LaunchCountry::America, LaunchCountry::Russia, MAP_LAND, 309);
    let c2 = m2.find_free_land_cells(m2.base_cell(m2.human), 12);
    m2.grant_human(id::P26_QUEST_LEGEND_LEGION);

    // Spawn first 4 units, tick once so rookie rank is established, then promote to 3-star!
    let mut elites = Vec::new();
    for i in 0..4 {
        elites.push(m2.spawn("MTNK", m2.human, c2[i]));
    }
    m2.tick_n(2);
    for &u in &elites {
        m2.scene
            .runtime
            .simulation
            .entities_mut_for_test()
            .get_mut(u)
            .expect("unit")
            .veterancy
            .set_elite();
    }
    m2.tick_n(5);
    let (_, _, _, p26_mid, p26_done_mid) =
        unpack_quest_prog_b3(m2.house_var(m2.human_idx, "HexQuestProg"));
    assert_eq!(p26_mid, 4, "P26 counts first 4 promotions immediately via Event::PROMOTED");
    assert!(!p26_done_mid);

    // Kill 2 of those 4 elites so simultaneous count drops to 2.
    m2.deal_damage(elites[0], 5000, None, "AP");
    m2.deal_damage(elites[1], 5000, None, "AP");
    m2.tick_n(5);

    // Promote 4 more units -> cumulative reaches 8/8 even though only 6 are alive simultaneously!
    let mut second_wave = Vec::new();
    for i in 4..8 {
        second_wave.push(m2.spawn("MTNK", m2.human, c2[i]));
    }
    m2.tick_n(2);
    for &u in &second_wave {
        m2.scene
            .runtime
            .simulation
            .entities_mut_for_test()
            .get_mut(u)
            .expect("unit")
            .veterancy
            .set_elite();
        elites.push(u);
    }
    m2.tick_n(5);
    let (_, _, _, p26_peak, p26_done) =
        unpack_quest_prog_b3(m2.house_var(m2.human_idx, "HexQuestProg"));
    assert_eq!(p26_peak, 8, "P26 reaches 8 cumulative combat promotions");
    assert!(p26_done, "P26 completes Legend Legion quest");
    assert_approx(m2.stat_f64(elites[7], Stat::Firepower), 1.20, 0.03, "P26 elite +20% fire");
}

#[test]
fn p28_compound_vault_pays_capped_interest_and_cash_firepower() {
    let mut m = load_match(LaunchCountry::America, LaunchCountry::Russia, MAP_LAND, 312);
    let cells = m.find_free_land_cells(m.base_cell(m.human), 4);
    let tank = m.spawn("MTNK", m.human, cells[0]);
    m.tick_n(2);

    // Hold $40,000 -> cap firepower at +24% (8 tiers) and 45s interest capped at $3000 (not $4000!).
    m.set_credits(m.human, 40_000);
    m.grant_human(id::P28_COMPOUND_VAULT);
    m.tick_n(5);
    assert_approx(m.stat_f64(tank, Stat::Firepower), 1.24, 0.02, "P28 max +24% firepower at >=$16k");

    let before = m.credits(m.human);
    m.tick_n(690); // 45 game sec + margin
    assert_eq!(
        m.credits(m.human) - before,
        3000,
        "P28 pays 10% interest capped at $3000"
    );

    // Spend down to $4,000 -> tier drops to 2 (+6% firepower) after 4s poll.
    m.set_credits(m.human, 4_000);
    m.tick_n(75);
    assert_approx(m.stat_f64(tank, Stat::Firepower), 1.06, 0.02, "P28 drops to +6% at $4000");
}

#[test]
fn p30_force_requisition_defects_enemy_vehicles_at_half_hp() {
    let mut m = load_match(LaunchCountry::America, LaunchCountry::Russia, MAP_LAND, 313);
    let cells = m.find_free_land_cells(m.base_cell(m.human), 28);
    let killer = m.spawn("MTNK", m.human, cells[0]);
    m.grant_human(id::P30_FORCE_REQUISITION);
    m.tick_n(2);

    let mut enemy_tanks = Vec::new();
    for i in 0..24 {
        enemy_tanks.push(m.spawn("HTNK", m.enemy, cells[i + 2]));
    }
    m.tick_n(2);
    let pre_owned = m.count_type(m.human, "HTNK");

    for &t in &enemy_tanks {
        m.deal_damage(t, 5000, Some(killer), "AP");
    }
    m.tick_n(5);
    let captured = m.count_type(m.human, "HTNK") - pre_owned;
    assert!(
        captured >= 1,
        "P30 20% requisition must capture at least 1 of 24 slain enemy HTNKs (got {captured})"
    );
}

#[test]
fn p31_orbital_supply_drops_classic_crates() {
    let mut m = load_match(LaunchCountry::America, LaunchCountry::Russia, MAP_LAND, 314);
    let cells = m.find_free_land_cells(m.base_cell(m.human), 8);
    let mut tanks = Vec::new();
    for i in 0..4 {
        tanks.push(m.spawn("MTNK", m.human, cells[i]));
    }
    m.tick_n(2);
    let pre_cash = m.credits(m.human);
    m.grant_human(id::P31_ORBITAL_SUPPLY);
    m.tick_n(5);

    // At least one of the 3 crate outcomes (rank up, permanent +25% fire/armor, or $2000..$2900) fired!
    let any_promoted = tanks.iter().any(|&u| {
        m.scene
            .runtime
            .simulation
            .entities()
            .get(u)
            .is_some_and(|e| e.veterancy.rank_kind() as u8 >= 1)
    });
    let any_buffed = tanks.iter().any(|&u| m.stat_f64(u, Stat::Firepower) >= 1.23);
    let cash_delta = m.credits(m.human) - pre_cash;
    assert!(
        any_promoted || any_buffed || (2000..=2900).contains(&cash_delta),
        "P31 immediate supply drop must grant rank, perm +25% buff, or $2000..$2900 (promoted={any_promoted}, buffed={any_buffed}, cash_delta={cash_delta})"
    );
    assert!(
        m.house_var(m.human_idx, "HexSupNext") > 0,
        "P31 schedules next 60s orbital supply drop"
    );
}

#[test]
fn econ_scale_adapts_fixed_cash_augments_to_starting_credits() {
    let mut opts = SkirmishLaunchOptions::default();
    opts.starting_credits = 30_000;
    let mut m = load_match_opts(LaunchCountry::America, LaunchCountry::Russia, MAP_LAND, 315, opts);
    assert_eq!(m.global_var("HexEconScale"), 200, "$30k start -> 2.00x damped econ scale");
    let pre = m.credits(m.human);
    m.grant_human(id::S01_WAR_BONDS);
    assert_eq!(
        m.credits(m.human) - pre,
        5000,
        "S01 War Bonds scales from $2500 to $5000 in a $30,000 match"
    );
}

#[test]
fn p29_wheel_of_fate_and_g29_brothers_in_arms() {
    let mut m3 = load_match(LaunchCountry::America, LaunchCountry::Russia, MAP_LAND, 310);
    m3.grant_human(id::P29_WHEEL_OF_FATE);
    let picked = unpack_picked(m3.house_var(m3.human_idx, "HexPicked"));
    assert_ne!(picked[0], 0, "P29 placed 1st rolled augment into slot 0");
    assert_ne!(picked[1], 0, "P29 placed 2nd rolled augment into slot 1");
    assert_ne!(picked[0], id::P29_WHEEL_OF_FATE, "P29 replaces itself with rolled augments");
    assert_ne!(picked[1], id::P29_WHEEL_OF_FATE, "P29 replaces itself with rolled augments");
    assert_ne!(picked[0], picked[1], "P29 rolled 2 distinct augments");
    assert!(
        by_id(picked[0]).is_some() && by_id(picked[1]).is_some(),
        "P29 rolled augments are valid"
    );
    let e0 = by_id(picked[0]).unwrap().excl_mask;
    let e1 = by_id(picked[1]).unwrap().excl_mask;
    assert_eq!(e0 & e1, 0, "P29 rolled augments must never mutually exclude each other");

    // G29 Brothers in Arms: verify clean grant without faulting on non-team match (goes into slot 2).
    m3.grant_human(id::G29_BROTHERS_IN_ARMS);
    let picked_after = unpack_picked(m3.house_var(m3.human_idx, "HexPicked"));
    assert_eq!(picked_after[2], id::G29_BROTHERS_IN_ARMS);
    m3.tick_n(30);
}
