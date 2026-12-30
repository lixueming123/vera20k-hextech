//! Real-engine integration tests for all 22 Gold augments (`G01`–`G22`),
//! including thorough coverage of Yuri's faction Gold (`G22_BONE_FORGE`).

use hextech_data::{G18_QUEST_TARGET, Tier, by_id, id, unpack_picked, unpack_quest_prog};
use vera20k_sim::sim::command::{Command, CommandEnvelope};
use vera20k_sim::sim::ext_state::modifiers::Stat;
use vera20k_sim::sim::passenger::{BoardingArm, board_passenger};
use vera20k_sim::sim::world::FrameEffects;
use vera20k_skirmish_launch::skirmish_launch::LaunchCountry;

use crate::harness::{MAP_LAND, MAP_WATER, assert_approx, load_match};

#[test]
fn g01_blood_bounty_and_g11_veteran_cradle() {
    let mut m = load_match(LaunchCountry::America, LaunchCountry::Russia, MAP_LAND, 201);
    let cells = m.find_free_land_cells(m.base_cell(m.human), 8);
    let killer = m.spawn("MTNK", m.human, cells[0]);
    let enemy1 = m.spawn("HTNK", m.enemy, cells[1]);
    let enemy2 = m.spawn("HTNK", m.enemy, cells[2]);
    let enemy3 = m.spawn("HTNK", m.enemy, cells[3]);
    m.tick();

    m.grant_human(id::G01_BLOOD_BOUNTY);
    m.grant_human(id::G11_VETERAN_CRADLE);

    m.set_credits(m.human, 1000);
    m.set_health(killer, 150);
    m.deal_damage(enemy1, 50_000, Some(killer), "Super");
    m.tick_n(3);
    assert!(
        m.credits(m.human) >= 1150,
        "G01 pays 20% kill bounty (credits={})",
        m.credits(m.human)
    );
    assert!(
        m.health(killer).unwrap() > 150,
        "G01 heals killer by 25% max HP"
    );

    // Kill 2 more Rhinos so G11 double XP triggers promotion -> full heal + golden fury (+25% fire / +20% speed).
    m.set_health(killer, 120);
    m.deal_damage(enemy2, 50_000, Some(killer), "Super");
    m.deal_damage(enemy3, 50_000, Some(killer), "Super");
    m.tick_n(4);
    assert!(m.rank(killer) >= 1, "G11 accelerates promotion to Veteran");
    assert_approx(
        m.stat_f64(killer, Stat::Firepower),
        1.25,
        0.02,
        "G11 promotion fury firepower +25%",
    );
    assert_approx(
        m.stat_f64(killer, Stat::Speed),
        1.20,
        0.02,
        "G11 promotion fury speed +20%",
    );
    assert_eq!(m.health(killer).unwrap(), 300, "G11 promotion heals killer to full");
}

#[test]
fn g02_rad_martyrdom_damages_nearby_enemies_only() {
    let mut m = load_match(LaunchCountry::Russia, LaunchCountry::America, MAP_LAND, 202);
    let cells = m.find_free_land_cells(m.base_cell(m.human), 4);
    let c = cells[0];
    let dying_veh = m.spawn("HTNK", m.human, c);
    let nearby_enemy = m.spawn("MTNK", m.enemy, (c.0 + 1, c.1));
    let nearby_ally = m.spawn("MTNK", m.human, (c.0, c.1 + 1));
    m.tick();

    m.grant_human(id::G02_RAD_MARTYRDOM);
    let enemy_hp_before = m.health(nearby_enemy).unwrap();
    let ally_hp_before = m.health(nearby_ally).unwrap();

    m.deal_damage(dying_veh, 50_000, None, "Super");
    m.tick_n(4);
    assert!(
        m.health(nearby_enemy).unwrap() < enemy_hp_before,
        "G02 blasts nearby enemy unit"
    );
    assert_eq!(
        m.health(nearby_ally).unwrap(),
        ally_hp_before,
        "G02 must NEVER harm nearby friendly unit"
    );
}

#[test]
fn g04_reactive_armor_g07_overclock_loader() {
    let mut m = load_match(LaunchCountry::America, LaunchCountry::Russia, MAP_LAND, 203);
    let cells = m.find_free_land_cells(m.base_cell(m.human), 6);
    let tank = m.spawn("MTNK", m.human, cells[0]);
    let enemy_tank = m.spawn("HTNK", m.enemy, cells[1]);
    m.tick();

    m.grant_human(id::G04_REACTIVE_ARMOR);
    m.grant_human(id::G07_OVERCLOCK_LOADER);

    assert_approx(m.stat_f64(tank, Stat::Armor), 1.20, 0.02, "G04 armor +20%");
    assert_approx(m.stat_f64(tank, Stat::Rof), 0.77, 0.02, "G07 ROF x0.77");
    assert_approx(m.stat_f64(tank, Stat::Speed), 0.90, 0.02, "G07 speed x0.90");

    // Enemy hits tank for 100 -> G04 reflects ~25 damage back onto enemy_tank!
    let enemy_hp_before = m.health(enemy_tank).unwrap();
    m.deal_damage(tank, 100, Some(enemy_tank), "AP");
    m.tick_n(3);
    assert!(
        m.health(enemy_tank).unwrap() < enemy_hp_before,
        "G04 reflects damage back to attacker (before={enemy_hp_before}, now={:?})",
        m.health(enemy_tank)
    );
}

#[test]
fn g05_swarm_doctrine_g06_iron_support_g08_elite_paradrop_g09_air_supremacy() {
    let mut m = load_match(LaunchCountry::America, LaunchCountry::Russia, MAP_LAND, 204);
    let cells = m.find_free_land_cells(m.base_cell(m.human), 6);
    let e1_before = m.count_type(m.human, "E1");
    let ggi_before = m.count_type(m.human, "GGI");
    let rocketeer = m.spawn("JUMPJET", m.human, cells[0]);
    let wf = m.spawn_near("GAWEAP", m.human, m.base_cell(m.human));
    m.tick();

    m.grant_human(id::G05_SWARM_DOCTRINE);
    let _ = m.spawn_from_factory("MTNK", m.human, wf);
    assert_eq!(
        m.count_type(m.human, "E1"),
        e1_before + 2,
        "G05 spawns 2 bonus E1 for newly built ground vehicle"
    );

    m.grant_human(id::G06_IRON_SUPPORT);
    assert!(
        m.has_superweapon(m.human, "IronCurtainSpecial"),
        "G06 grants IronCurtainSpecial"
    );
    assert_eq!(
        m.house_var(m.human_idx, "HexIronNext"),
        0,
        "G06 recharge countdown must stay paused (0) while Iron Curtain is unused"
    );
    // Advance 120 frames (8 game sec) without using Iron Curtain: timer MUST stay 0!
    m.tick_n(120);
    assert_eq!(
        m.house_var(m.human_idx, "HexIronNext"),
        0,
        "G06 recharge countdown must NEVER tick while Iron Curtain remains ready/unused"
    );

    // Fire the gifted Iron Curtain onto a friendly vehicle so it is consumed!
    let target_cell = m.base_cell(m.human);
    let sw_id = m
        .scene
        .sim()
        .interner()
        .get("IronCurtainSpecial")
        .expect("IronCurtainSpecial interned");
    let tick_now = m.scene.sim().session().tick();
    m.scene
        .runtime
        .simulation
        .queue_command(CommandEnvelope::new(
            m.human,
            tick_now,
            Command::LaunchSuperWeapon {
                sw_type_id: sw_id,
                target_rx: target_cell.0,
                target_ry: target_cell.1,
            },
        ));
    m.tick_n(20);
    assert!(
        !m.has_superweapon(m.human, "IronCurtainSpecial"),
        "one-time IronCurtainSpecial consumed on launch"
    );
    let iron_next = m.house_var(m.human_idx, "HexIronNext");
    let now_frame = m.scene.sim().session().binary_frame() as i64;
    assert!(
        iron_next > now_frame + 4000,
        "G06 starts 5-minute (4500-frame) recharge ONLY after Iron Curtain is used (now={now_frame}, next={iron_next})"
    );
    // Jump past recharge deadline -> re-grants ready Iron Curtain and pauses countdown again!
    m.scene
        .runtime
        .simulation
        .session_mut_for_test()
        .set_binary_frame_for_test(iron_next as u32);
    m.tick_n(20);
    assert!(
        m.has_superweapon(m.human, "IronCurtainSpecial"),
        "G06 re-grants ready IronCurtainSpecial after 5-minute recharge"
    );
    assert_eq!(
        m.house_var(m.human_idx, "HexIronNext"),
        0,
        "G06 pauses recharge timer again once next Iron Curtain is ready"
    );

    m.grant_human(id::G08_ELITE_PARADROP);
    assert_eq!(
        m.count_type(m.human, "GGI"),
        ggi_before + 5,
        "G08 drops 5 elite GGI"
    );
    let elite_ggis = m
        .entities_of_type(m.human, "GGI")
        .into_iter()
        .filter(|&id| m.rank(id) == 2)
        .count();
    assert!(elite_ggis >= 5, "G08 paradrop infantry are Elite (rank 2)");

    m.grant_human(id::G09_AIR_SUPREMACY);
    assert_approx(m.stat_f64(rocketeer, Stat::Speed), 1.25, 0.02, "G09 air speed +25%");
    assert_approx(m.stat_f64(rocketeer, Stat::Armor), 1.30, 0.02, "G09 air armor +30%");
    assert_approx(m.stat_f64(rocketeer, Stat::Rof), 0.77, 0.02, "G09 air ROF x0.77");
    assert!(
        m.count_type(m.human, "JUMPJET") >= 3,
        "G09 spawns 2 veteran Rocketeer air reinforcements (+1 existing = 3)"
    );
}

#[test]
fn g10_giant_slayer_and_g12_armor_piercer_damage_amplification() {
    let mut m = load_match(LaunchCountry::America, LaunchCountry::Russia, MAP_LAND, 205);
    let cells = m.find_free_land_cells(m.base_cell(m.human), 6);
    let light_att = m.spawn("FV", m.human, cells[0]); // Strength 200 < 400
    let heavy_tgt = m.spawn("HTNK", m.enemy, cells[1]); // Strength 400 >= 400 (Rhino!)
    let light_tgt = m.spawn("MTNK", m.enemy, cells[2]); // Strength 300 < 400
    let bldg_tgt = m.spawn("NAPOWR", m.enemy, cells[3]);
    m.tick();

    // Baseline damage from FV -> HTNK (400 HP) and FV -> MTNK (300 HP).
    m.set_health(heavy_tgt, 400);
    m.deal_damage(heavy_tgt, 100, Some(light_att), "AP");
    let base_vs_heavy = 400 - m.health(heavy_tgt).unwrap();

    m.set_health(light_tgt, 300);
    m.deal_damage(light_tgt, 100, Some(light_att), "AP");
    let base_vs_light = 300 - m.health(light_tgt).unwrap();

    // G10: +40% vs heavy (>=400 HP), unchanged vs light (<400 HP).
    m.grant_human(id::G10_GIANT_SLAYER);
    m.set_health(heavy_tgt, 400);
    m.deal_damage(heavy_tgt, 100, Some(light_att), "AP");
    let g10_vs_heavy = 400 - m.health(heavy_tgt).unwrap();

    m.set_health(light_tgt, 300);
    m.deal_damage(light_tgt, 100, Some(light_att), "AP");
    let g10_vs_light = 300 - m.health(light_tgt).unwrap();

    assert!(
        g10_vs_heavy > base_vs_heavy + 25,
        "G10 amplifies light->heavy (>=400 HP) damage (base={base_vs_heavy}, g10={g10_vs_heavy})"
    );
    assert_eq!(g10_vs_light, base_vs_light, "G10 does NOT amplify vs light targets");

    // G12: Firepower x1.15 + bonus +20% vs buildings/heavy targets.
    m.set_health(bldg_tgt, 750);
    m.deal_damage(bldg_tgt, 100, Some(light_att), "AP");
    let base_vs_bldg = 750 - m.health(bldg_tgt).unwrap();

    m.grant_human(id::G12_ARMOR_PIERCER);
    assert_approx(m.stat_f64(light_att, Stat::Firepower), 1.15, 0.02, "G12 firepower +15%");
    let mut max_vs_bldg = 0;
    for _ in 0..10 {
        m.set_health(bldg_tgt, 750);
        m.deal_damage(bldg_tgt, 100, Some(light_att), "AP");
        max_vs_bldg = max_vs_bldg.max(750 - m.health(bldg_tgt).unwrap());
    }
    assert!(
        max_vs_bldg > base_vs_bldg,
        "G12 amplifies damage vs buildings (base={base_vs_bldg}, g12={max_vs_bldg})"
    );
}

#[test]
fn g13_wolf_pack_buffs_clustered_same_type_only() {
    let mut m = load_match(LaunchCountry::America, LaunchCountry::Russia, MAP_LAND, 206);
    let cells = m.find_free_land_cells(m.base_cell(m.human), 12);
    let anchor = cells[0];
    // Cluster 4 identical Grizzly Tanks within 2 cells of each other.
    let t1 = m.spawn("MTNK", m.human, anchor);
    let _t2 = m.spawn("MTNK", m.human, (anchor.0 + 1, anchor.1));
    let _t3 = m.spawn("MTNK", m.human, (anchor.0, anchor.1 + 1));
    let _t4 = m.spawn("MTNK", m.human, (anchor.0 + 1, anchor.1 + 1));
    // Lone tank far away (> 6 cells from cluster).
    let far = cells
        .iter()
        .copied()
        .find(|&(x, y)| (i32::from(x) - i32::from(anchor.0)).abs() > 6 || (i32::from(y) - i32::from(anchor.1)).abs() > 6)
        .unwrap_or((anchor.0 + 10, anchor.1 + 10));
    let lone = m.spawn("MTNK", m.human, far);
    m.tick();

    m.grant_human(id::G13_WOLF_PACK);
    // Staggered tick runs every 15 frames (2 houses -> at most 30 frames).
    m.tick_n(35);
    assert_approx(
        m.stat_f64(t1, Stat::Firepower),
        1.15,
        0.02,
        "G13 gives +15% firepower with 3 nearby same-type allies (+5% each)",
    );
    assert_approx(
        m.stat_f64(lone, Stat::Firepower),
        1.00,
        0.02,
        "G13 does NOT buff isolated unit",
    );
}

#[test]
fn g14_counter_protocol_immunities_sw_halving_and_5s_mc_break_free() {
    let mut m = load_match(LaunchCountry::America, LaunchCountry::Yuri, MAP_LAND, 207);
    let cells = m.find_free_land_cells(m.base_cell(m.human), 8);
    let light = m.spawn("MTNK", m.human, cells[0]); // Strength 300 < 450
    let heavy = m.spawn("APOC", m.human, cells[1]); // Strength 800 >= 450
    let enemy_yuri = m.spawn("YURI", m.enemy, cells[2]);
    m.tick();

    // Baseline nuke damage on heavy tank.
    m.set_health(heavy, 800);
    m.deal_damage(heavy, 200, None, "NUKE");
    let base_sw_dmg = 800 - m.health(heavy).unwrap();

    m.grant_human(id::G14_COUNTER_PROTOCOL);

    // Light unit: Radiation(1) | Poison(2) | Berserk(6), NOT MindControl(0).
    let light_imm = m.stat_i64(light, Stat::Immunity);
    assert_eq!(light_imm & ((1 << 1) | (1 << 2) | (1 << 6)), (1 << 1) | (1 << 2) | (1 << 6));
    assert_eq!(light_imm & 1, 0, "G14 light unit is NOT immune to MindControl");

    // Heavy unit: ALSO immune to MindControl(0).
    let heavy_imm = m.stat_i64(heavy, Stat::Immunity);
    assert_eq!(heavy_imm & 1, 1, "G14 heavy unit IS immune to MindControl");

    // Superweapon damage halved (-50%).
    m.set_health(heavy, 800);
    m.deal_damage(heavy, 200, None, "NUKE");
    let g14_sw_dmg = 800 - m.health(heavy).unwrap();
    assert!(
        g14_sw_dmg <= (base_sw_dmg / 2) + 2,
        "G14 halves superweapon damage (base={base_sw_dmg}, g14={g14_sw_dmg})"
    );

    // Light unit mind-controlled by enemy Yuri stays controlled past 150 frames and
    // breaks free after 300 frames (5 real sec @ 60 TPS)!
    {
        let runtime = &mut m.scene.runtime;
        let rules = &runtime.resources.rules;
        let captured = runtime.simulation.capture_unit_for_test(
            enemy_yuri,
            light,
            rules,
            Some(rules.overlay_registry()),
            &mut FrameEffects::default(),
        );
        assert!(captured, "enemy YURI captured light MTNK");
    }
    assert_eq!(m.owner(light), Some(m.enemy), "unit belongs to Yuri while controlled");
    m.tick_n(150);
    assert_eq!(
        m.owner(light),
        Some(m.enemy),
        "G14 must NOT break free prematurely before 300 frames"
    );
    m.tick_n(160);
    assert_eq!(
        m.owner(light),
        Some(m.human),
        "G14 frees mind-controlled light unit after 300 frames (5s @ 60 TPS)"
    );
}

#[test]
fn g15_iron_charge_crusher_speed_and_crush_heal_surge() {
    let mut m = load_match(LaunchCountry::America, LaunchCountry::Russia, MAP_LAND, 208);
    let cells = m.find_free_land_cells(m.base_cell(m.human), 6);
    let c = cells[0];
    let tank = m.spawn("MTNK", m.human, c); // Crusher=yes
    let non_crusher = m.spawn("FV", m.human, cells[1]); // Crusher=no
    let victim = m.spawn("E2", m.enemy, (c.0 + 1, c.1));
    m.tick();

    m.grant_human(id::G15_IRON_CHARGE);
    assert_approx(m.stat_f64(tank, Stat::Speed), 1.15, 0.02, "G15 crusher speed +15%");
    assert_approx(m.stat_f64(non_crusher, Stat::Speed), 1.00, 0.02, "G15 non-crusher unchanged");

    // Wound tank and drive it across adjacent enemy Conscript to crush!
    m.set_health(tank, 150);
    {
        let sim = &mut m.scene.runtime.simulation;
        let cmd = Command::MoveToObject {
            entity_id: tank,
            target_id: victim,
        };
        let record = sim
            .encode_megamission_record(m.human, &cmd)
            .expect("crush move order");
        let tick = sim.session().tick();
        sim.queue_command(CommandEnvelope::synchronized(record, tick));
    }
    // Tick until tank crushes the adjacent conscript.
    for _ in 0..80 {
        m.tick();
        if !m.is_alive(victim) {
            break;
        }
    }
    assert!(!m.is_alive(victim), "MTNK crushed enemy E2");
    m.tick_n(2);
    assert!(
        m.health(tank).unwrap() > 150,
        "G15 heals crusher 20% HP on crush (hp={:?})",
        m.health(tank)
    );
    assert!(
        m.stat_f64(tank, Stat::Speed) > 1.35,
        "G15 grants +25% surge speed on top of +15% (speed={:.2})",
        m.stat_f64(tank, Stat::Speed)
    );
    assert_approx(
        m.stat_f64(tank, Stat::Armor),
        1.25,
        0.02,
        "G15 grants +25% surge armor",
    );
}

#[test]
fn g16_last_stand_hysteresis_firepower_build_speed_and_subsidy() {
    let mut m = load_match(LaunchCountry::America, LaunchCountry::Russia, MAP_LAND, 209);
    let cells = m.find_free_land_cells(m.base_cell(m.human), 4);
    let tank = m.spawn("MTNK", m.human, cells[0]);
    m.tick();

    // Put player far behind enemy assets (< 60%).
    m.set_credits(m.human, 0);
    m.set_credits(m.enemy, 30_000);
    m.grant_human(id::G16_LAST_STAND);

    assert_eq!(m.house_var(m.human_idx, "HexLastStand"), 1, "G16 activates when <60%");
    assert_approx(m.house_build_time(m.human_idx), 0.74, 0.02, "G16 BuildTime x0.74");
    assert_approx(m.stat_f64(tank, Stat::Firepower), 1.35, 0.02, "G16 Firepower x1.35");

    // Advance 465 frames -> receives +$400 subsidy.
    let pre = m.credits(m.human);
    m.tick_n(465);
    assert!(
        m.credits(m.human) >= pre + 400,
        "G16 pays +$400 every 30s while active (was {pre}, now {})",
        m.credits(m.human)
    );

    // Raise player credits above 70% of enemy -> hysteresis deactivates cleanly!
    m.set_credits(m.human, 40_000);
    m.tick_n(165);
    assert_eq!(m.house_var(m.human_idx, "HexLastStand"), 0, "G16 deactivates >70%");
    assert_approx(m.house_build_time(m.human_idx), 1.00, 0.02, "G16 clears BuildTime");
    assert_approx(m.stat_f64(tank, Stat::Firepower), 1.00, 0.02, "G16 clears Firepower");
}

#[test]
fn g17_alchemy_transmute_rolls_prismatic_and_locks_out_repeat() {
    let mut m = load_match(LaunchCountry::America, LaunchCountry::Russia, MAP_LAND, 210);
    m.grant_human(id::G17_ALCHEMY_TRANSMUTE);

    let picked = unpack_picked(m.house_var(m.human_idx, "HexPicked"));
    let rolled = picked[0];
    assert_ne!(rolled, 0, "G17 must fill slot 0");
    assert_ne!(rolled, id::G17_ALCHEMY_TRANSMUTE, "G17 must transmute into a Prismatic");
    assert_eq!(
        by_id(rolled).unwrap().tier,
        Tier::Prismatic,
        "G17 rolled augment must be Prismatic (got {rolled})"
    );

    // Granting G17 a second time must be rejected because G17's own bit is set in owned_mask!
    m.grant_human(id::G17_ALCHEMY_TRANSMUTE);
    let picked2 = unpack_picked(m.house_var(m.human_idx, "HexPicked"));
    assert_eq!(picked2[1], 0, "G17 cannot be acquired twice");
}

#[test]
fn g18_quest_slayer_counts_40_enemy_kills_skips_slaves_and_unlocks_reward() {
    let mut m = load_match(LaunchCountry::America, LaunchCountry::Yuri, MAP_LAND, 211);
    let cells = m.find_free_land_cells(m.base_cell(m.human), 8);
    let killer = m.spawn("MTNK", m.human, cells[0]);
    let bystander = m.spawn("E1", m.human, cells[1]);
    m.tick();

    m.grant_human(id::G18_QUEST_SLAYER);

    // Killing enemy SLAV must NOT advance G18 Slayer quest!
    let enemy_slav = m.spawn("SLAV", m.enemy, cells[2]);
    m.tick();
    m.deal_damage(enemy_slav, 50_000, Some(killer), "Super");
    m.tick_n(3);
    let (_, _, kills_after_slav, done) = unpack_quest_prog(m.house_var(m.human_idx, "HexQuestProg"));
    assert_eq!(kills_after_slav, 0, "G18 must NOT count enemy SLAV kills");
    assert!(!done);

    // Kill 40 enemy Initiates -> completes G18 Quest: Slayer!
    let spawn_anchor = m.base_cell(m.human);
    for i in 0..usize::from(G18_QUEST_TARGET) {
        let tgt = m.spawn_near("INIT", m.enemy, spawn_anchor);
        m.deal_damage(tgt, 50_000, Some(killer), "Super");
        if i % 5 == 4 {
            m.tick_n(3);
        }
    }
    m.tick_n(4);
    let (_, _, kills_final, done_final) = unpack_quest_prog(m.house_var(m.human_idx, "HexQuestProg"));
    assert_eq!(kills_final, G18_QUEST_TARGET, "G18 reaches 35 kills");
    assert!(done_final, "G18 marks done");
    assert_approx(m.stat_f64(bystander, Stat::Firepower), 1.25, 0.02, "G18 +25% firepower");
    assert_approx(m.stat_f64(bystander, Stat::Rof), 0.87, 0.02, "G18 +15% ROF");
    assert!(m.rank(bystander) >= 1, "G18 promotes existing combat units +1 rank");
}

#[test]
fn g19_naval_supremacy_buffs_navy_and_spawns_veteran_fleet_in_water() {
    let mut m = load_match(LaunchCountry::America, LaunchCountry::Russia, MAP_WATER, 212);
    let _yard = m.spawn_water_building("GAYARD", m.human);
    m.tick_n(3);

    m.grant_human(id::G19_NAVAL_SUPREMACY);
    let dests = m.entities_of_type(m.human, "DEST");
    assert_eq!(dests.len(), 2, "G19 spawns 2 Allied veteran Destroyers in water");
    for d in dests {
        assert_eq!(m.rank(d), 1, "G19 spawned ship starts Veteran");
        assert_approx(m.stat_f64(d, Stat::Speed), 1.25, 0.02, "G19 naval speed +25%");
        assert_approx(m.stat_f64(d, Stat::Armor), 1.30, 0.02, "G19 naval armor +30%");
        assert_eq!(m.stat_i64(d, Stat::RangeExtra), 256, "G19 naval range +256 leptons");
    }
}

#[test]
fn g20_tesla_paralysis_boosts_tesla_and_stuns_enemy_vehicles_with_cooldown() {
    let mut m = load_match(LaunchCountry::Russia, LaunchCountry::America, MAP_LAND, 213);
    let cells = m.find_free_land_cells(m.base_cell(m.human), 6);
    let tesla_tank = m.spawn("TTNK", m.human, cells[0]);
    let enemy_tank = m.spawn("MTNK", m.enemy, cells[1]);
    let ally_tank = m.spawn("HTNK", m.human, cells[2]);
    m.tick();

    m.grant_human(id::G20_TESLA_PARALYSIS);
    assert_approx(m.stat_f64(tesla_tank, Stat::Firepower), 1.30, 0.02, "G20 TTNK firepower +30%");

    // Tesla Tank damages enemy vehicle -> 45-frame DisableWeapons=1 & SpeedMultiplier=0.
    m.deal_damage(enemy_tank, 40, Some(tesla_tank), "Electric");
    m.tick_n(3);
    assert_eq!(m.stat_i64(enemy_tank, Stat::DisableWeapons), 1, "G20 disables enemy weapons");
    assert_approx(m.stat_f64(enemy_tank, Stat::Speed), 0.0, 0.01, "G20 freezes enemy vehicle");

    // Friendly-fire must NOT stun ally!
    m.deal_damage(ally_tank, 20, Some(tesla_tank), "Electric");
    m.tick_n(3);
    assert_eq!(m.stat_i64(ally_tank, Stat::DisableWeapons), 0, "G20 never stuns allies");

    // After 50 frames stun expires, and hitting again inside 180-frame immunity must NOT re-stun.
    m.tick_n(50);
    assert_eq!(m.stat_i64(enemy_tank, Stat::DisableWeapons), 0, "G20 stun expires after 45 frames");
    m.deal_damage(enemy_tank, 40, Some(tesla_tank), "Electric");
    m.tick_n(3);
    assert_eq!(
        m.stat_i64(enemy_tank, Stat::DisableWeapons),
        0,
        "G20 respects 180-frame per-target stun immunity"
    );
}

#[test]
fn g21_ifv_armor_spawns_veteran_ifvs_and_toggles_buff_on_boarding() {
    let mut m = load_match(LaunchCountry::America, LaunchCountry::Russia, MAP_LAND, 214);
    let cells = m.find_free_land_cells(m.base_cell(m.human), 6);
    let gi = m.spawn("E1", m.human, cells[0]);
    m.tick();

    m.grant_human(id::G21_IFV_ARMOR);
    let fvs = m.entities_of_type(m.human, "FV");
    assert_eq!(fvs.len(), 2, "G21 spawns 2 veteran IFVs");
    let fv = fvs[0];
    assert_eq!(m.rank(fv), 1, "G21 spawned IFV starts Veteran");
    assert_approx(m.stat_f64(fv, Stat::Firepower), 1.00, 0.02, "empty IFV baseline firepower");
    assert_approx(m.stat_f64(fv, Stat::Armor), 1.00, 0.02, "empty IFV baseline armor");

    // Board GI into IFV -> Firepower +40%, Armor +30%!
    {
        let runtime = &mut m.scene.runtime;
        let rules = &runtime.resources.rules;
        let boarded = board_passenger(
            &mut runtime.simulation,
            rules,
            gi,
            fv,
            BoardingArm::InfantryTransport,
            Some(rules.overlay_registry()),
            &mut FrameEffects::default(),
        );
        assert!(boarded, "GI boarded FV");
    }
    m.tick_n(4);
    assert_approx(m.stat_f64(fv, Stat::Firepower), 1.40, 0.02, "G21 loaded IFV firepower +40%");
    assert_approx(m.stat_f64(fv, Stat::Armor), 1.30, 0.02, "G21 loaded IFV armor +30%");

    // Unload IFV via Deploy command -> buffs cleanly removed!
    {
        let sim = &mut m.scene.runtime.simulation;
        let rec = sim.encode_deploy_record(m.human, fv).expect("unload FV");
        let tick = sim.session().tick();
        sim.queue_command(CommandEnvelope::synchronized(rec, tick));
    }
    m.tick_n(12);
    assert_approx(m.stat_f64(fv, Stat::Firepower), 1.00, 0.02, "G21 unloaded IFV resets firepower");
    assert_approx(m.stat_f64(fv, Stat::Armor), 1.00, 0.02, "G21 unloaded IFV resets armor");
}

#[test]
fn g22_bone_forge_yuri_gold_buffs_brutes_and_rises_from_slain_paid_infantry() {
    let mut m = load_match(LaunchCountry::Yuri, LaunchCountry::Russia, MAP_LAND, 215);
    let cells = m.find_free_land_cells(m.base_cell(m.human), 14);
    let existing_brute = m.spawn("BRUTE", m.human, cells[0]);
    m.tick();

    m.grant_human(id::G22_BONE_FORGE);

    // 1. Existing Brute immediately receives Speed +25% & Armor +25%.
    assert_approx(
        m.stat_f64(existing_brute, Stat::Speed),
        1.25,
        0.02,
        "G22 existing BRUTE speed +25%",
    );
    assert_approx(
        m.stat_f64(existing_brute, Stat::Armor),
        1.25,
        0.02,
        "G22 existing BRUTE armor +25%",
    );

    // 2. Kill 32 paid Yuri Initiates via lethal Super/HE damage (immediate `uninit` -> `Status::Gone`!).
    // With 25% chance each, P(0 brutes in 32 deaths) = 0.75^32 < 0.0001!
    let brutes_before = m.count_type(m.human, "BRUTE");
    for i in 0..32 {
        let c = cells[1 + (i % 10)];
        let init = m.spawn("INIT", m.human, c);
        m.deal_damage(init, 50_000, None, "Super");
        m.tick_n(2);
    }
    let brutes_after = m.count_type(m.human, "BRUTE");
    assert!(
        brutes_after > brutes_before,
        "G22 MUST revive Brutes when paid Yuri infantry die (before={brutes_before}, after={brutes_after})"
    );

    // 3. Every risen Brute inherits G22's +25% speed / +25% armor, AND is marked free (no infinite loop!).
    let risen: Vec<u64> = m
        .entities_of_type(m.human, "BRUTE")
        .into_iter()
        .filter(|&id| id != existing_brute)
        .collect();
    assert!(!risen.is_empty());
    for &b in &risen {
        assert_approx(m.stat_f64(b, Stat::Speed), 1.25, 0.02, "G22 risen BRUTE speed +25%");
        assert_approx(m.stat_f64(b, Stat::Armor), 1.25, 0.02, "G22 risen BRUTE armor +25%");
    }

    // Kill all risen (free) Brutes -> NONE of them may spawn another Brute!
    for b in risen {
        m.deal_damage(b, 50_000, None, "Super");
        m.tick_n(2);
    }
    m.tick_n(20);
    assert_eq!(
        m.count_type(m.human, "BRUTE"),
        1,
        "G22 risen free Brutes must NOT recursively spawn more Brutes"
    );

    // 4. Kill 24 Yuri Slaves (`SLAV`) -> ZERO Brutes may spawn!
    for i in 0..24 {
        let slav = m.spawn_near("SLAV", m.human, cells[1 + (i % 6)]);
        m.deal_damage(slav, 50_000, None, "Super");
        m.tick_n(2);
    }
    m.tick_n(20);
    assert_eq!(
        m.count_type(m.human, "BRUTE"),
        1,
        "G22 must NEVER spawn Brutes from dying SLAV slaves"
    );
}

#[test]
fn g36_gattling_overdrive_and_yuri_p05_chrono_vanguard() {
    use vera20k_sim::sim::mission::{MissionId, MissionType};

    let mut m = load_match(LaunchCountry::Yuri, LaunchCountry::Russia, MAP_LAND, 216);
    let cells = m.find_free_land_cells(m.base_cell(m.human), 14);
    let _powr = m.spawn_near("YAPOWR", m.human, cells[0]);
    let yaggun = m.spawn_near("YAGGUN", m.human, cells[1]);
    let ytnk = m.spawn("YTNK", m.human, cells[2]);
    let ltnk = m.spawn("LTNK", m.human, cells[3]);
    m.tick_n(3);
    assert!(m.is_alive(yaggun) && m.is_alive(ytnk) && m.is_alive(ltnk));

    let hold_unit = |m: &mut crate::harness::Match, id: u64| {
        if let Some(miss) = m.scene.runtime.simulation.entities_mut_for_test().mission_mut(id) {
            miss.set_current_for_test(MissionId::from_known(MissionType::Sleep), 0);
        }
    };
    let wake_unit = |m: &mut crate::harness::Match, id: u64| {
        if let Some(miss) = m.scene.runtime.simulation.entities_mut_for_test().mission_mut(id) {
            miss.set_current_for_test(MissionId::from_known(MissionType::Guard), 0);
        }
    };
    hold_unit(&mut m, ytnk);
    hold_unit(&mut m, ltnk);

    let ytnk_before = m.count_type(m.human, "YTNK");
    m.grant_human(id::G36_GATTLING_OVERDRIVE);
    m.tick_n(2);

    // 1. Permanent passives on YTNK and YAGGUN (+2 range = +512, +30% firepower, +30% armor), not on LTNK.
    for (label, u) in [("YTNK", ytnk), ("YAGGUN", yaggun)] {
        assert_eq!(m.stat_i64(u, Stat::RangeExtra), 512, "G36 {label} +2 range");
        assert_approx(m.stat_f64(u, Stat::Firepower), 1.30, 0.02, &format!("G36 {label} +30% fire"));
        assert_approx(m.stat_f64(u, Stat::Armor), 1.30, 0.02, &format!("G36 {label} +30% armor"));
    }
    assert_eq!(m.stat_i64(ltnk, Stat::RangeExtra), 0, "G36 skips LTNK range");
    assert_approx(m.stat_f64(ltnk, Stat::Firepower), 1.0, 0.02, "G36 skips LTNK fire");
    assert_approx(m.stat_f64(ltnk, Stat::Armor), 1.0, 0.02, "G36 skips LTNK armor");

    // 2. Immediately gifts 2 free Veteran YTNKs inheriting G36 passives.
    let ytnks = m.entities_of_type(m.human, "YTNK");
    assert_eq!(ytnks.len(), ytnk_before + 2, "G36 must gift 2 Veteran YTNKs");
    let gifted: Vec<u64> = ytnks.into_iter().filter(|&id| id != ytnk).collect();
    assert_eq!(gifted.len(), 2);
    for &g in &gifted {
        hold_unit(&mut m, g);
        assert_eq!(m.rank(g), 1, "G36 gifted YTNK must be Veteran");
        assert_eq!(m.stat_i64(g, Stat::RangeExtra), 512);
        assert_approx(m.stat_f64(g, Stat::Firepower), 1.30, 0.02, "G36 gifted YTNK fire");
        assert_approx(m.stat_f64(g, Stat::Armor), 1.30, 0.02, "G36 gifted YTNK armor");
    }

    // 3. Sustained firing ramps up ROF (to x0.741, +35% fire rate) & Firepower (to 1.30*1.30 = 1.69),
    //    then cleanly decays back to base 1.0 ROF / 1.30 Firepower after 3s (45 frames) idle.
    let yp = m.scene.sim().entities().get(ytnk).unwrap().position;
    let target = m.spawn_near("APOC", m.enemy, (yp.rx() + 3, yp.ry()));
    hold_unit(&mut m, target);
    wake_unit(&mut m, ytnk);
    let mut best_rof = 1.0f64;
    let mut best_fire = 1.0f64;
    for _ in 0..160 {
        m.tick();
        if m.is_alive(target) {
            m.set_health(target, 800);
        }
        best_rof = best_rof.min(m.stat_f64(ytnk, Stat::Rof));
        best_fire = best_fire.max(m.stat_f64(ytnk, Stat::Firepower));
        if best_rof <= 0.75 && best_fire >= 1.67 {
            break;
        }
    }
    assert_approx(best_rof, 0.741, 0.02, "G36 max ramp-up ROF (+35% fire rate)");
    assert_approx(best_fire, 1.69, 0.03, "G36 max ramp-up firepower (1.30 * 1.30)");

    // Stop firing for > 45 frames -> ramp-up expires back to base.
    hold_unit(&mut m, ytnk);
    m.tick_n(50);
    assert_approx(m.stat_f64(ytnk, Stat::Rof), 1.00, 0.02, "G36 ROF decays after idle");
    assert_approx(m.stat_f64(ytnk, Stat::Firepower), 1.30, 0.02, "G36 firepower decays to base 1.30");

    // 4. Yuri P05 Chrono Vanguard spawns 2 Elite APOC tanks immune to mind control, Chrono & EMP!
    let apoc_pre_p05 = m.entities_of_type(m.human, "APOC");
    let ytnk_pre_p05 = m.count_type(m.human, "YTNK");
    let disk_pre_p05 = m.count_type(m.human, "DISK");
    let tele_pre_p05 = m.count_type(m.human, "TELE");
    m.grant_human(id::P05_CHRONO_VANGUARD);
    m.tick_n(2);

    let new_apocs: Vec<u64> = m
        .entities_of_type(m.human, "APOC")
        .into_iter()
        .filter(|id| !apoc_pre_p05.contains(id))
        .collect();
    assert_eq!(new_apocs.len(), 2, "Yuri P05 must spawn 2 Elite APOC");
    assert_eq!(m.count_type(m.human, "YTNK"), ytnk_pre_p05, "Yuri P05 no longer spawns YTNK");
    assert_eq!(m.count_type(m.human, "DISK"), disk_pre_p05, "Yuri P05 no longer spawns DISK");
    assert_eq!(m.count_type(m.human, "TELE"), tele_pre_p05, "Yuri P05 no longer spawns TELE");
    let want_imm = (1 << 0) | (1 << 4) | (1 << 5);
    for &apoc in &new_apocs {
        assert_eq!(m.rank(apoc), 2, "Yuri P05 APOC must be Elite (3-star)");
        assert_eq!(
            m.stat_i64(apoc, Stat::Immunity) & want_imm,
            want_imm,
            "Yuri P05 APOC must be immune to mind control, Chrono & EMP"
        );
    }
}
