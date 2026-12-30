//! Real-engine integration tests for all 17 Silver augments (`S01`–`S17`),
//! plus `ui.wasm` module loading & exports verification and draft/reroll checks.

use hextech_data::{
    AUGMENTS, G18_QUEST_TARGET, S17_QUEST_TARGET, Tier, id, msg, unpack_offer, unpack_quest_prog,
    unpack_rerolls,
};
use vera20k_sim::sim::command::{Command, CommandEnvelope};
use vera20k_sim::sim::ext_state::modifiers::Stat;
use vera20k_sim::sim::passenger::add_garrison_occupant;
use vera20k_sim::sim::world::FrameEffects;
use vera20k_skirmish_launch::skirmish_launch::{LaunchCountry, SkirmishLaunchOptions};

use crate::harness::{MAP_LAND, assert_approx, load_match, load_match_opts, mod_dir};

#[test]
fn ui_wasm_loads_and_exports_all_client_hooks() {
    let ui_bytes = std::fs::read(mod_dir().join("ui.wasm")).expect("read mod/ui.wasm");
    let client = vera20k_wasm_ext::ClientModule::load(
        &ui_bytes,
        vera20k_wasm_ext::Limits::MOD,
        vera20k_wasm_ext::client::CLIENT_MAP_FRAME_BUDGET,
    )
    .expect("ui.wasm must load cleanly in ClientModule");
    for export in ["client_on_start", "client_on_render", "client_on_events"] {
        assert!(client.has_export(export), "ui.wasm missing export {export}");
    }
    assert_eq!(AUGMENTS.len(), 102, "expected 102 augments in v3.1");
}

#[test]
fn s01_war_bonds_and_s02_rapid_engineering_and_s05_recon_command() {
    let mut m = load_match(LaunchCountry::America, LaunchCountry::Russia, MAP_LAND, 101);
    m.set_credits(m.human, 1000);

    // S01: +$2500 immediate + +$300 after 900 frames.
    m.grant_human(id::S01_WAR_BONDS);
    assert_eq!(m.credits(m.human), 3500, "S01 immediate $2500");

    // S02: BuildTimeMultiplier ~0.77.
    m.grant_human(id::S02_RAPID_ENGINEERING);
    assert_approx(m.house_build_time(m.human_idx), 0.77, 0.02, "S02 BuildTime");

    // S05: +$800 + 2 free FV scouts + SpyPlaneSpecial.
    let before_money = m.credits(m.human);
    let fv_before = m.count_type(m.human, "FV");
    m.grant_human(id::S05_RECON_COMMAND);
    assert_eq!(m.credits(m.human), before_money + 800, "S05 +$800");
    assert_eq!(m.count_type(m.human, "FV"), fv_before + 2, "S05 spawns 2 FV");
    assert!(
        m.has_superweapon(m.human, "SpyPlaneSpecial"),
        "S05 grants SpyPlaneSpecial"
    );

    // Advance 915 frames for S01 periodic +$300 subsidy.
    let pre_sub = m.credits(m.human);
    m.tick_n(915);
    assert!(
        m.credits(m.human) >= pre_sub + 300,
        "S01 periodic +$300 after 900 frames (was {pre_sub}, now {})",
        m.credits(m.human)
    );
}

#[test]
fn s03_elite_draft_promotes_existing_and_new_infantry_but_skips_yuri_and_slaves() {
    let mut m = load_match(LaunchCountry::Yuri, LaunchCountry::Russia, MAP_LAND, 102);
    let cells = m.find_free_land_cells(m.base_cell(m.human), 6);
    let init1 = m.spawn("INIT", m.human, cells[0]);
    let yuri1 = m.spawn("YURI", m.human, cells[1]);
    let slav1 = m.spawn("SLAV", m.human, cells[2]);
    m.tick();

    m.grant_human(id::S03_ELITE_DRAFT);
    assert_eq!(m.rank(init1), 1, "S03 promotes existing INIT");
    assert_eq!(m.rank(yuri1), 0, "S03 must NOT promote YURI");
    assert_eq!(m.rank(slav1), 0, "S03 must NOT promote SLAV");

    // Newly trained INIT from Barracks also starts Veteran.
    let brck = m.spawn_near("YABRCK", m.human, m.base_cell(m.human));
    m.tick();
    let init2 = m.spawn_from_factory("INIT", m.human, brck);
    assert_eq!(m.rank(init2), 1, "S03 promotes newly trained INIT");
}

#[test]
fn s04_iron_bastion_s06_blitz_march_s07_long_barrels_s11_field_repair() {
    let mut m = load_match(LaunchCountry::America, LaunchCountry::Russia, MAP_LAND, 103);
    let cells = m.find_free_land_cells(m.base_cell(m.human), 6);
    let bldg = m.spawn("GAPOWR", m.human, cells[0]);
    let tank = m.spawn("MTNK", m.human, cells[1]);
    m.tick();

    m.grant_human(id::S04_IRON_BASTION);
    m.grant_human(id::S06_BLITZ_MARCH);
    m.grant_human(id::S07_LONG_BARRELS);
    m.grant_human(id::S11_FIELD_REPAIR);

    assert_approx(m.stat_f64(bldg, Stat::Armor), 1.35, 0.02, "S04 building armor");
    assert_approx(m.stat_f64(tank, Stat::Speed), 1.25, 0.02, "S06 tank speed");
    assert_approx(m.stat_f64(tank, Stat::Rot), 1.35, 0.02, "S06 tank ROT");
    assert_eq!(m.stat_i64(tank, Stat::RangeExtra), 384, "S07 +384 leptons range");

    // Damage both building and tank, advance 135 frames -> both auto-heal!
    m.set_health(bldg, 300);
    m.set_health(tank, 100);
    m.tick_n(135);
    assert!(m.health(bldg).unwrap() > 300, "S04 auto-heals damaged building");
    assert!(m.health(tank).unwrap() > 100, "S11 auto-heals damaged vehicle");
}

#[test]
fn s08_field_salvage_refunds_paid_units_and_skips_free_and_slaves() {
    let mut m = load_match(LaunchCountry::Yuri, LaunchCountry::Russia, MAP_LAND, 104);
    let cells = m.find_free_land_cells(m.base_cell(m.human), 8);
    let paid_tank = m.spawn("LTNK", m.human, cells[0]);
    let slave = m.spawn("SLAV", m.human, cells[1]);
    m.tick();

    m.grant_human(id::S08_FIELD_SALVAGE);
    // Also grant S05 so we get free LTNKs marked `HexFreeUnit`.
    m.grant_human(id::S05_RECON_COMMAND);
    let free_tank = m
        .entities_of_type(m.human, "LTNK")
        .into_iter()
        .find(|&id| id != paid_tank)
        .expect("S05 free LTNK");

    m.set_credits(m.human, 1000);
    // Kill paid LTNK -> should refund 25% of cost (~$175..$200).
    m.deal_damage(paid_tank, 50_000, None, "Super");
    m.tick_n(3);
    assert!(
        m.credits(m.human) >= 1150,
        "S08 refunds paid tank death (credits={})",
        m.credits(m.human)
    );

    // Kill free S05 LTNK -> $0 refund.
    let before_free = m.credits(m.human);
    m.deal_damage(free_tank, 50_000, None, "Super");
    m.tick_n(3);
    assert_eq!(m.credits(m.human), before_free, "S08 must NOT refund HexFreeUnit");

    // Kill SLAV -> $0 refund (even when dead entity is Status::Gone!).
    let before_slave = m.credits(m.human);
    m.deal_damage(slave, 50_000, None, "Super");
    m.tick_n(3);
    assert_eq!(m.credits(m.human), before_slave, "S08 must NOT refund SLAV");
}

#[test]
fn s09_jeweled_rounds_crits_and_s10_dice_maniac_extra_rerolls() {
    let mut m = load_match(LaunchCountry::America, LaunchCountry::Russia, MAP_LAND, 105);
    let cells = m.find_free_land_cells(m.base_cell(m.human), 6);
    let attacker = m.spawn("MTNK", m.human, cells[0]);
    let dummy = m.spawn("APOC", m.enemy, cells[1]);
    m.tick();

    m.grant_human(id::S09_JEWELED_ROUNDS);
    let mut min_dmg = i32::MAX;
    let mut max_dmg = 0;
    for _ in 0..40 {
        m.set_health(dummy, 800);
        m.deal_damage(dummy, 100, Some(attacker), "AP");
        let dealt = 800 - m.health(dummy).unwrap();
        min_dmg = min_dmg.min(dealt);
        max_dmg = max_dmg.max(dealt);
    }
    assert!(
        max_dmg > min_dmg,
        "S09 should trigger 150% crits over 40 hits (min={min_dmg}, max={max_dmg})"
    );

    // S10: +$1000 immediate + next offer has 3 rerolls per slot (`1 + 2`).
    m.set_credits(m.human, 1000);
    m.grant_human(id::S10_DICE_MANIAC);
    assert_eq!(m.credits(m.human), 2000, "S10 immediate +$1000");

    m.trigger_round(Tier::Gold as u8);
    let rerolls = unpack_rerolls(m.house_var(m.human_idx, "HexRerolls"));
    assert_eq!(rerolls, [3, 3, 3], "S10 gives 3 rerolls per slot");

    // Verify OP_REROLL actually swaps slot 0 and decrements only slot 0's counter.
    let (cards_before, _) = unpack_offer(m.house_var(m.human_idx, "HexOfferCards"));
    let round_num = m.house_var(m.human_idx, "HexOfferRound") as u8;
    m.send_mod_msg(&[msg::OP_REROLL, round_num, 0]);
    let rerolls_after = unpack_rerolls(m.house_var(m.human_idx, "HexRerolls"));
    let (cards_after, _) = unpack_offer(m.house_var(m.human_idx, "HexOfferCards"));
    assert_eq!(rerolls_after, [2, 3, 3], "rerolling slot 0 only decrements slot 0");
    assert_ne!(cards_before[0], cards_after[0], "reroll replaces slot 0 card");
    assert_eq!(cards_before[1], cards_after[1], "slot 1 unchanged");
    assert_eq!(cards_before[2], cards_after[2], "slot 2 unchanged");
}

#[test]
fn s12_vein_resonance_and_s17_quest_tycoon_track_miner_unloads() {
    let mut m = load_match(LaunchCountry::America, LaunchCountry::Russia, MAP_LAND, 106);
    let cells = m.find_free_land_cells(m.base_cell(m.human), 6);
    let miner = m.spawn("CMIN", m.human, cells[0]);
    m.tick();

    m.grant_human(id::S12_VEIN_RESONANCE);
    m.grant_human(id::S17_QUEST_TYCOON);
    assert_approx(m.stat_f64(miner, Stat::Armor), 1.30, 0.02, "S12 CMIN armor +30%");

    // Simulate unloading 20 bales -> S12 gives +$140, S17 records 20/260 bales.
    m.set_credits(m.human, 1000);
    m.set_miner_bales(miner, 20);
    m.tick_n(16); // First poll sees 20 bales.
    m.set_miner_bales(miner, 0);
    m.tick_n(16); // Second poll sees 20 -> 0 unload delta = 20.
    assert_eq!(m.credits(m.human), 1000 + 20 * 7, "S12 pays +$7/bale");
    let (bales, s17_done, _, _) = unpack_quest_prog(m.house_var(m.human_idx, "HexQuestProg"));
    assert_eq!(bales, 20, "S17 tracks unloaded bales");
    assert!(!s17_done);

    // Unload remaining 240 bales in 3 chunks of 80 to finish S17 Quest: Tycoon (260 total).
    let _ = m.take_notifies();
    for _ in 0..3 {
        m.set_miner_bales(miner, 80);
        m.tick_n(16);
        m.set_miner_bales(miner, 0);
        m.tick_n(16);
    }
    let (bales_done, done_flag, _, _) = unpack_quest_prog(m.house_var(m.human_idx, "HexQuestProg"));
    assert_eq!(bales_done, S17_QUEST_TARGET, "S17 reaches target 260");
    assert!(done_flag, "S17 marks done");
    assert_approx(m.house_build_time(m.human_idx), 0.80, 0.02, "S17 BuildTime x0.80");

    // Verify 60 game sec (900 frames) periodic +$450 subsidy after quest completion.
    let pre = m.credits(m.human);
    m.tick_n(915);
    assert!(
        m.credits(m.human) >= pre + 450,
        "S17 pays +$450 after 900 frames (was {pre}, now {})",
        m.credits(m.human)
    );
}

#[test]
fn s13_overload_grid_upgrades_power_plants_and_grants_surplus_rof() {
    let mut m = load_match(LaunchCountry::America, LaunchCountry::Russia, MAP_LAND, 107);
    let cells = m.find_free_land_cells(m.base_cell(m.human), 8);
    let _p1 = m.spawn("GAPOWR", m.human, cells[0]);
    let _p2 = m.spawn("GAPOWR", m.human, cells[1]);
    let tank = m.spawn("MTNK", m.human, cells[2]);
    m.tick_n(4);

    let (out_before, _) = m.power_totals(m.human);
    assert!(out_before >= 400, "2 GAPOWR baseline output >= 400 (got {out_before})");

    m.grant_human(id::S13_OVERLOAD_GRID);
    m.tick_n(4);
    assert_eq!(m.count_type(m.human, "GAPOWR"), 0, "S13 replaced GAPOWR");
    assert!(m.count_type(m.human, "GAPOWR2") >= 2, "S13 spawned GAPOWR2 clones");

    let (out_after, drain_after) = m.power_totals(m.human);
    assert!(
        out_after >= (out_before * 3) / 2,
        "S13 boosts PowerOutput by 1.5x (before={out_before}, after={out_after})"
    );
    assert!(out_after - drain_after >= 500, "surplus >= 500 for max tier");
    // Refresh runs every 60 frames (and on pick after upgrade).
    m.tick_n(65);
    assert_approx(
        m.stat_f64(tank, Stat::Rof),
        0.85,
        0.02,
        "S13 surplus >= 500 gives ROF x0.85 (+15% ROF)",
    );
    // Verify [General] PrerequisitePower includes GAPOWR2 so tech tree stays intact.
    let rules = &m.scene.runtime.resources.rules;
    let gapowr2_idx = rules.building_type_index("GAPOWR2").expect("GAPOWR2 registered");
    assert!(
        rules
            .prerequisite_list(vera20k_rules::rules::prerequisite::PrerequisiteGroup::Power)
            .contains(&vera20k_rules::rules::prerequisite::Prerequisite::Building(gapowr2_idx)),
        "PrerequisitePower must include GAPOWR2"
    );
}

#[test]
fn s14_war_insurance_refunds_combat_loss_skips_sell_and_drops_mcv_on_last_conyard() {
    let mut opts = SkirmishLaunchOptions::default();
    opts.unit_count = 0;
    opts.short_game = true;
    let mut m = load_match_opts(
        LaunchCountry::America,
        LaunchCountry::Russia,
        MAP_LAND,
        108,
        opts,
    );
    let base = m.base_cell(m.human);
    let enemy_tank = m.spawn_near("HTNK", m.enemy, base);
    let barracks = m.spawn_near("GAPILE", m.human, base);
    let sell_powr = m.spawn_near("GAPOWR", m.human, base);
    let friendly_tank = m.spawn_near("MTNK", m.human, base);
    let self_powr = m.spawn_near("GAPOWR", m.human, base);
    m.tick_n(3);

    m.grant_human(id::S14_WAR_INSURANCE);

    // 1. Enemy destroys GAPILE ($500) -> 30% = +$150 refund!
    m.set_credits(m.human, 1000);
    m.deal_damage(barracks, 50_000, Some(enemy_tank), "Super");
    m.tick_n(3);
    assert_eq!(
        m.credits(m.human),
        1150,
        "S14 must refund 30% ($150) when enemy destroys GAPILE ($500)"
    );

    // 2. Friendly-fire destruction -> $0 refund.
    let before_ff = m.credits(m.human);
    m.deal_damage(self_powr, 50_000, Some(friendly_tank), "Super");
    m.tick_n(3);
    assert_eq!(m.credits(m.human), before_ff, "S14 skips self-fire");

    // 4. Selling a building -> only standard sell value, NO S14 insurance bonus.
    m.set_credits(m.human, 1000);
    {
        let sim = &mut m.scene.runtime.simulation;
        let rec = sim
            .encode_object_action_record(m.human, &Command::SellBuilding { entity_id: sell_powr })
            .expect("sell building record");
        let tick = sim.session().tick();
        sim.queue_command(CommandEnvelope::synchronized(rec, tick));
    }
    for _ in 0..160 {
        m.tick();
        if !m.is_alive(sell_powr) {
            break;
        }
    }
    assert!(!m.is_alive(sell_powr), "sold building finished selling");
    // GAPOWR costs $800 -> normal sell refund is 50% ($400). S14 must NOT add +$240 on top!
    assert!(
        m.credits(m.human) <= 1450,
        "S14 must NOT pay insurance on Sell (credits={})",
        m.credits(m.human)
    );

    // 5. Destroy sole ConYard (GACNST) with no AMCV -> refunds 30% ($900) AND spawns 1 free AMCV!
    for mcv in m.entities_of_type(m.human, "AMCV") {
        m.scene.runtime.simulation.despawn_entity_for_test(mcv);
    }
    let conyard = m.spawn_near("GACNST", m.human, base);
    m.tick_n(2);
    assert_eq!(m.count_type(m.human, "AMCV"), 0, "no AMCV yet");
    let before_cy = m.credits(m.human);
    m.deal_damage(conyard, 50_000, Some(enemy_tank), "Super");
    m.tick_n(4);
    assert_eq!(
        m.credits(m.human),
        before_cy + 900,
        "S14 refunds 30% ($900) of destroyed ConYard"
    );
    assert_eq!(
        m.count_type(m.human, "AMCV"),
        1,
        "S14 drops 1 emergency AMCV when last ConYard falls"
    );
    assert!(
        !m.scene.sim().houses().get(&m.human).unwrap().is_defeated(),
        "S14 keeps player alive under ShortGame when dropping emergency AMCV"
    );
}

#[test]
fn s15_fortify_position_defense_deployed_gi_and_garrisoned_building() {
    let mut m = load_match(LaunchCountry::America, LaunchCountry::Russia, MAP_LAND, 109);
    let cells = m.find_free_land_cells(m.base_cell(m.human), 8);
    let pillbox = m.spawn("GAPILL", m.human, cells[0]);
    let gi = m.spawn("E1", m.human, cells[1]);
    let occ_gi = m.spawn("E1", m.human, cells[2]);
    // Spawn a garrisonable civilian building (`CABUNK01` or `CATEX01` or find one on map).
    let civ_bldg = m
        .scene
        .sim()
        .entities()
        .iter_sorted()
        .find(|&(id, e)| {
            m.scene.sim().entities().is_object_alive(id)
                && m.scene
                    .sim()
                    .object_type(e.type_ref(), &m.scene.runtime.resources.rules)
                    .is_some_and(|o| o.max_number_occupants > 0)
        })
        .map(|(id, _)| id)
        .expect("retail map XMP03T4 has a garrisonable civilian building");
    m.tick_n(2);

    m.grant_human(id::S15_FORTIFY_POSITION);
    assert_approx(m.stat_f64(pillbox, Stat::Armor), 1.20, 0.02, "S15 defense armor +20%");
    assert_approx(m.stat_f64(gi, Stat::Firepower), 1.00, 0.02, "S15 undeployed GI baseline");

    // Deploy GI via real Deploy command -> Firepower +30%, Armor +30%.
    {
        let sim = &mut m.scene.runtime.simulation;
        let rec = sim.encode_deploy_record(m.human, gi).expect("deploy rec");
        let tick = sim.session().tick();
        sim.queue_command(CommandEnvelope::synchronized(rec, tick));
    }
    m.tick_n(20);
    assert_approx(m.stat_f64(gi, Stat::Firepower), 1.30, 0.02, "S15 deployed GI firepower +30%");
    assert_approx(m.stat_f64(gi, Stat::Armor), 1.30, 0.02, "S15 deployed GI armor +30%");

    // Undeploy GI -> buffs stripped cleanly.
    {
        let sim = &mut m.scene.runtime.simulation;
        let rec = sim.encode_deploy_record(m.human, gi).expect("undeploy rec");
        let tick = sim.session().tick();
        sim.queue_command(CommandEnvelope::synchronized(rec, tick));
    }
    m.tick_n(20);
    assert_approx(m.stat_f64(gi, Stat::Firepower), 1.00, 0.02, "S15 undeployed GI resets firepower");

    // Garrison civilian building -> Armor +50%.
    {
        let runtime = &mut m.scene.runtime;
        let rules = &runtime.resources.rules;
        let ok = add_garrison_occupant(
            &mut runtime.simulation,
            rules,
            occ_gi,
            civ_bldg,
            Some(rules.overlay_registry()),
            &mut FrameEffects::default(),
        )
        .expect("garrison");
        assert!(ok, "GI garrisoned civilian building");
    }
    m.tick_n(4);
    assert_approx(m.stat_f64(civ_bldg, Stat::Armor), 1.50, 0.02, "S15 garrisoned building armor +50%");

    // Evacuate building via Deploy command -> garrison armor removed.
    {
        let sim = &mut m.scene.runtime.simulation;
        let rec = sim.encode_deploy_record(m.human, civ_bldg).expect("evacuate rec");
        let tick = sim.session().tick();
        sim.queue_command(CommandEnvelope::synchronized(rec, tick));
    }
    m.tick_n(8);
    assert_approx(m.stat_f64(civ_bldg, Stat::Armor), 1.00, 0.02, "S15 evacuated building resets armor");
}

#[test]
fn s16_bulk_order_refunds_20_percent_every_6_factory_built_units() {
    let mut m = load_match(LaunchCountry::America, LaunchCountry::Russia, MAP_LAND, 110);
    let wf = m.spawn_near("GAWEAP", m.human, m.base_cell(m.human));
    m.tick();
    m.grant_human(id::S16_BULK_ORDER);
    m.set_credits(m.human, 1000);

    // 5 Grizzly Tanks ($700 each) -> no refund yet.
    for _ in 0..5 {
        let _ = m.spawn_from_factory("MTNK", m.human, wf);
    }
    assert_eq!(m.credits(m.human), 1000, "S16 waits until 6th unit");

    // Harvester (`CMIN`) must NOT count as 6th combat unit.
    let _ = m.spawn_from_factory("CMIN", m.human, wf);
    assert_eq!(m.credits(m.human), 1000, "S16 skips harvesters");

    // Cloning Vat (`NACLON`) free clones must NOT count as paid factory builds either!
    let vat = m.spawn_near("NACLON", m.human, m.base_cell(m.human));
    m.tick();
    let _ = m.spawn_from_factory("E1", m.human, vat);
    assert_eq!(m.credits(m.human), 1000, "S16 skips Cloning Vat clones");

    // 6th Grizzly Tank -> total batch cost = 6 * $700 = $4200 -> 20% = +$840!
    let _ = m.spawn_from_factory("MTNK", m.human, wf);
    assert_eq!(
        m.credits(m.human),
        1000 + 840,
        "S16 refunds 20% ($840) of 6-unit batch cost"
    );
}

#[test]
fn g18_quest_target_sanity() {
    // Keeps import exercised while G18 itself is tested thoroughly in tests_gold.rs.
    assert_eq!(G18_QUEST_TARGET, 35);
}
