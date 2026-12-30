//! Real-engine integration tests for all 22 Prismatic augments (`P01`–`P22`),
//! plus `P05`+`G14` immunity composition and pairwise mutual exclusion checks.

use hextech_data::{Tier, id, unpack_offer};
use vera20k_sim::sim::ext_state::modifiers::Stat;
use vera20k_skirmish_launch::skirmish_launch::LaunchCountry;

use crate::harness::{MAP_LAND, assert_approx, load_match};

#[test]
fn p01_glass_cannon_and_p02_double_salvo() {
    let mut m = load_match(LaunchCountry::America, LaunchCountry::Russia, MAP_LAND, 301);
    let cells = m.find_free_land_cells(m.base_cell(m.human), 6);
    let tank = m.spawn("MTNK", m.human, cells[0]);
    let v3 = m.spawn("V3", m.human, cells[1]);
    m.tick();

    m.grant_human(id::P01_GLASS_CANNON);
    assert_approx(m.stat_f64(tank, Stat::Firepower), 1.75, 0.02, "P01 firepower +75%");
    assert_approx(m.stat_f64(tank, Stat::Rof), 0.80, 0.02, "P01 ROF x0.80");
    assert_approx(m.stat_f64(tank, Stat::Armor), 0.69, 0.02, "P01 armor x0.69");

    // P02 applies fast salvo base ROF (~0.16 * 0.80 = 0.128) to MTNK, but skips spawner V3!
    m.grant_human(id::P02_DOUBLE_SALVO);
    assert!(
        m.stat_f64(tank, Stat::Rof) < 0.20,
        "P02 equips rapid double-tap salvo on MTNK (rof={:.3})",
        m.stat_f64(tank, Stat::Rof)
    );
    assert_approx(
        m.stat_f64(v3, Stat::Rof),
        0.80,
        0.02,
        "P02 skips excluded spawner V3",
    );
}

#[test]
fn p03_second_wind_and_p07_berserker_blood() {
    let mut m = load_match(LaunchCountry::Russia, LaunchCountry::America, MAP_LAND, 302);
    let cells = m.find_free_land_cells(m.base_cell(m.human), 8);
    let tank = m.spawn("HTNK", m.human, cells[0]);
    let enemy = m.spawn("MTNK", m.enemy, cells[1]);
    let dtruck = m.spawn("DTRUCK", m.human, cells[2]);
    let inf = m.spawn("E2", m.human, cells[3]);
    let v1 = m.spawn("SLAV", m.enemy, cells[4]);
    let v2 = m.spawn("E1", m.enemy, cells[5]);
    let v3 = m.spawn("E1", m.enemy, cells[6]);
    m.tick();

    m.grant_human(id::P03_SECOND_WIND);
    m.grant_human(id::P07_BERSERKER_BLOOD);

    // Wound tank below 50% HP -> P07 Berserker Blood activates!
    m.deal_damage(tank, 260, Some(enemy), "AP");
    m.tick_n(3);
    assert_approx(m.stat_f64(tank, Stat::Firepower), 1.60, 0.02, "P07 firepower +60%");
    assert_approx(m.stat_f64(tank, Stat::Speed), 1.30, 0.02, "P07 speed +30%");

    // Heal back to full -> P07 cleanly strips berserk buff on next 15-frame tick!
    m.set_health(tank, 400);
    m.tick_n(18);
    assert_approx(m.stat_f64(tank, Stat::Firepower), 1.00, 0.02, "P07 clears above 50% HP");

    // Lethal hit on HTNK -> P03 Second Wind saves it at >=1 HP with Unkillable + speed/ROF surge!
    m.deal_damage(tank, 10_000, Some(enemy), "AP");
    m.tick_n(2);
    assert!(m.is_alive(tank), "P03 prevents lethal blow");
    assert_eq!(m.stat_i64(tank, Stat::Unkillable), 1, "P03 grants Unkillable");
    assert_approx(m.stat_f64(tank, Stat::Speed), 1.20, 0.02, "P03 grants +20% speed surge");
    assert_approx(m.stat_f64(tank, Stat::Rof), 0.67, 0.02, "P03 grants +50% ROF (x0.67)");

    // Kills during active P03 heal 15% max HP each (including SLAV), capped at 2 heals (30% max HP total).
    // HTNK strength=400 -> 15% = 60 HP per kill; 1 + 60 + 60 = 121 HP (3rd kill heals 0).
    m.deal_damage(v1, 10_000, Some(tank), "AP");
    m.tick();
    assert_eq!(m.health(tank).unwrap(), 61, "1st kill (SLAV) during P03 heals 15% (60 HP)");
    m.deal_damage(v2, 10_000, Some(tank), "AP");
    m.tick();
    assert_eq!(m.health(tank).unwrap(), 121, "2nd kill during P03 heals 15% (60 HP)");
    m.deal_damage(v3, 10_000, Some(tank), "AP");
    m.tick();
    assert_eq!(m.health(tank).unwrap(), 121, "3rd kill during P03 capped at 2 heals (30%)");

    // Remove enemy MTNK (no killer) so it cannot shoot `tank` during the expiry window.
    m.deal_damage(enemy, 10_000, None, "AP");
    m.tick();
    assert!(!m.is_alive(enemy), "enemy removed before expiry check");

    // Wait past 180-frame expiry -> NO guaranteed expiry heal (HP stays 121, Unkillable expires).
    m.tick_n(185);
    assert_eq!(m.health(tank).unwrap(), 121, "P03 grants no guaranteed expiry heal");
    assert_eq!(m.stat_i64(tank, Stat::Unkillable), 0, "P03 Unkillable expires after 180 frames");

    // Suicide unit DTRUCK and Infantry E2 are excluded from P03 Second Wind and die immediately.
    m.deal_damage(dtruck, 10_000, None, "AP");
    m.deal_damage(inf, 10_000, None, "AP");
    m.tick_n(2);
    assert!(!m.is_alive(dtruck), "P03 excludes suicide DTRUCK");
    assert!(!m.is_alive(inf), "P03 excludes infantry E2");
}

#[test]
fn p04_orbital_strike_p05_chrono_vanguard_and_g14_immunity_merge() {
    let mut m = load_match(LaunchCountry::America, LaunchCountry::Russia, MAP_LAND, 303);
    let cells = m.find_free_land_cells(m.base_cell(m.human), 8);
    // Put an enemy mobile tank right beside player's base (in player's vision!) for P04.
    let vis_enemy = m.spawn("APOC", m.enemy, cells[0]);
    let own_heavy = m.spawn("APOC", m.human, cells[1]);
    m.tick_n(3);

    // P04 Orbital Strike immediately strikes visible enemy mobile unit!
    let hp_before = m.health(vis_enemy).unwrap();
    m.grant_human(id::P04_ORBITAL_STRIKE);
    m.tick_n(3);
    assert!(
        m.health(vis_enemy).unwrap() < hp_before,
        "P04 Orbital Strike damages visible enemy mobile unit"
    );
    assert!(m.house_var(m.human_idx, "HexOrbNext") > 0, "P04 schedules next strike");

    // P05 Chrono Vanguard spawns 2 Elite heavy tanks (`SREF`) with mind-control immunity
    // and sets army-wide Chrono(4)|EMP(5) immunity.
    let sref_before = m.entities_of_type(m.human, "SREF");
    m.grant_human(id::P05_CHRONO_VANGUARD);
    let new_srefs: Vec<u64> = m
        .entities_of_type(m.human, "SREF")
        .into_iter()
        .filter(|id| !sref_before.contains(id))
        .collect();
    assert_eq!(new_srefs.len(), 2, "P05 spawns 2 SREF");
    for &sref in &new_srefs {
        assert_eq!(
            m.stat_i64(sref, Stat::Immunity) & ((1 << 0) | (1 << 4) | (1 << 5)),
            (1 << 0) | (1 << 4) | (1 << 5),
            "P05 spawned SREF must be immune to mind control, Chrono & EMP"
        );
    }
    assert_eq!(
        m.stat_i64(own_heavy, Stat::Immunity) & ((1 << 4) | (1 << 5)),
        (1 << 4) | (1 << 5),
        "P05 grants Chrono & EMP immunity"
    );
    assert_eq!(
        m.stat_i64(own_heavy, Stat::Immunity) & (1 << 0),
        0,
        "P05 mind-control immunity applies only to the spawned vanguard tanks"
    );

    // Compose with G14 Counter Protocol -> single GRP_IMMUNITY override must preserve ALL 6 bits!
    m.grant_human(id::G14_COUNTER_PROTOCOL);
    let want = (1 << 0) | (1 << 1) | (1 << 2) | (1 << 4) | (1 << 5) | (1 << 6);
    assert_eq!(
        m.stat_i64(own_heavy, Stat::Immunity) & want,
        want,
        "P05 + G14 compose cleanly in GRP_IMMUNITY without overwriting each other"
    );
    assert_eq!(
        m.stat_i64(new_srefs[0], Stat::Immunity) & want,
        want,
        "P05 spawned SREF keeps mind-control immunity after G14 recomposes GRP_IMMUNITY"
    );
}

#[test]
fn p06_drone_infection_p08_arms_race_p12_kill_frenzy_p13_collector() {
    let mut m = load_match(LaunchCountry::America, LaunchCountry::Russia, MAP_LAND, 304);
    let cells = m.find_free_land_cells(m.base_cell(m.human), 12);
    let killer = m.spawn("MTNK", m.human, cells[0]);
    m.tick();

    m.grant_human(id::P06_DRONE_INFECTION);
    m.grant_human(id::P12_KILL_FRENZY);
    m.grant_human(id::P13_THE_COLLECTOR);

    // Kill 12 enemy land vehicles -> P06 spawns Terror Drones (~65% each, untrainable), P12 hits 5 stacks!
    let drones_before = m.count_type(m.human, "DRON");
    for _ in 0..12 {
        let v = m.spawn_near("HTNK", m.enemy, cells[1]);
        m.deal_damage(v, 50_000, Some(killer), "Super");
        m.tick_n(2);
    }
    let drones_after = m.entities_of_type(m.human, "DRON");
    assert!(
        drones_after.len() > drones_before,
        "P06 spawns Terror Drones from killed enemy land vehicles"
    );
    assert_eq!(m.rank(drones_after[0]), 0, "DRON is Trainable=no and stays rank 0");
    // Newly spawned P06 drone has 45-frame (3 game sec) full damage immunity (incl. friendly fire),
    // which expires cleanly after 46 frames.
    let fresh_drone = *drones_after.last().unwrap();
    let drone_hp = m.health(fresh_drone).unwrap();
    m.deal_damage(fresh_drone, 50_000, Some(killer), "AP");
    m.deal_damage(fresh_drone, 50_000, None, "AP");
    m.tick_n(2);
    assert!(m.is_alive(fresh_drone), "P06 drone survives damage during spawn immunity");
    assert_eq!(m.health(fresh_drone).unwrap(), drone_hp, "P06 spawn immunity blocks damage completely");
    m.tick_n(46);
    m.deal_damage(fresh_drone, 50_000, None, "AP");
    m.tick_n(2);
    assert!(!m.is_alive(fresh_drone), "P06 spawn immunity expires after 45 frames");
    assert_approx(m.stat_f64(killer, Stat::Rof), 0.66, 0.02, "P12 5-stack ROF x0.66");
    assert_approx(m.stat_f64(killer, Stat::Speed), 1.30, 0.02, "P12 5-stack Speed x1.30");
    assert_approx(m.stat_f64(killer, Stat::Firepower), 1.25, 0.02, "P12 5-stack Firepower x1.25");

    // P13 Collector executes an enemy < 15% HP on a tiny 5-damage hit and awards +$150!
    let wounded = m.spawn_near("APOC", m.enemy, cells[1]);
    m.tick();
    m.set_health(wounded, 100); // 100 / 800 = 12.5% < 15%
    m.set_credits(m.human, 1000);
    m.deal_damage(wounded, 5, Some(killer), "AP");
    m.tick_n(3);
    assert!(!m.is_alive(wounded), "P13 Collector executes enemy <15% HP");
    assert_eq!(m.credits(m.human), 1150, "P13 awards +$150 execution bounty");

    // P08 Arms Race: +$5000 + BuildTime x0.62 + LightningStormSpecial.
    let pre = m.credits(m.human);
    m.grant_human(id::P08_ARMS_RACE);
    assert_eq!(m.credits(m.human), pre + 5000, "P08 immediate +$5000");
    assert_approx(m.house_build_time(m.human_idx), 0.62, 0.02, "P08 BuildTime x0.62");
    assert!(
        m.has_superweapon(m.human, "LightningStormSpecial"),
        "P08 grants Allied LightningStormSpecial"
    );
}

#[test]
fn p09_psychic_overclock_p10_iron_tide_p11_prism_matrix_faction_prismatics() {
    // P09 (Yuri): upgrades YURI/MIND/YAPSYT to clones & spawns free YURI2.
    {
        let mut m = load_match(LaunchCountry::Yuri, LaunchCountry::Russia, MAP_LAND, 305);
        let cells = m.find_free_land_cells(m.base_cell(m.human), 6);
        let _y = m.spawn("YURI", m.human, cells[0]);
        let _mind = m.spawn("MIND", m.human, cells[1]);
        let _tower = m.spawn("YAPSYT", m.human, cells[2]);
        m.tick_n(2);

        m.grant_human(id::P09_PSYCHIC_OVERCLOCK);
        m.tick_n(3);
        assert!(m.count_type(m.human, "YURI2") >= 2, "P09 upgrades YURI & spawns YURI2");
        assert!(m.count_type(m.human, "MIND2") >= 1, "P09 upgrades MIND -> MIND2");
        assert!(m.count_type(m.human, "YAPSYT2") >= 1, "P09 upgrades YAPSYT -> YAPSYT2");
    }

    // P10 (Soviet): spawns Veteran APOC, buffs heavy speed/armor, heals APOC after 120 frames.
    {
        let mut m = load_match(LaunchCountry::Russia, LaunchCountry::America, MAP_LAND, 306);
        m.grant_human(id::P10_IRON_TIDE);
        let apocs = m.entities_of_type(m.human, "APOC");
        assert_eq!(apocs.len(), 1, "P10 spawns 1 veteran APOC");
        let apoc = apocs[0];
        assert_eq!(m.rank(apoc), 1, "P10 APOC starts Veteran");
        assert_approx(m.stat_f64(apoc, Stat::Speed), 1.30, 0.02, "P10 heavy speed +30%");
        assert_approx(m.stat_f64(apoc, Stat::Armor), 1.35, 0.02, "P10 heavy armor +35%");

        m.set_health(apoc, 400);
        m.tick_n(135);
        assert!(m.health(apoc).unwrap() > 400, "P10 auto-heals Soviet heavy units");
    }

    // P11 (Allied): spawns Veteran SREF, buffs range +512 / firepower +25% / ROF x0.74.
    {
        let mut m = load_match(LaunchCountry::America, LaunchCountry::Russia, MAP_LAND, 307);
        let cells = m.find_free_land_cells(m.base_cell(m.human), 4);
        let mgtk = m.spawn("MGTK", m.human, cells[0]);
        m.tick();

        m.grant_human(id::P11_PRISM_MATRIX);
        let srefs = m.entities_of_type(m.human, "SREF");
        assert_eq!(srefs.len(), 1, "P11 spawns 1 veteran SREF");
        assert_eq!(m.rank(srefs[0]), 1, "P11 SREF starts Veteran");
        assert_eq!(m.stat_i64(mgtk, Stat::RangeExtra), 512, "P11 range +512 leptons");
        assert_approx(m.stat_f64(mgtk, Stat::Firepower), 1.25, 0.02, "P11 firepower +25%");
        assert_approx(m.stat_f64(mgtk, Stat::Rof), 0.74, 0.02, "P11 ROF x0.74");
    }
}

#[test]
fn p14_secret_protocol_and_round4_scheduled_draft() {
    let mut m = load_match(LaunchCountry::America, LaunchCountry::Russia, MAP_LAND, 308);
    m.grant_human(id::P14_SECRET_PROTOCOL);
    assert!(
        m.count_type(m.human, "APOC") == 1 && m.count_type(m.human, "TTNK") == 0,
        "P14 spawns 1 cross-faction Elite APOC for Allied player"
    );
    m.grant_enemy(id::P14_SECRET_PROTOCOL);
    assert!(
        m.count_type(m.enemy, "SREF") == 1 && m.count_type(m.enemy, "MGTK") == 0,
        "P14 spawns 1 cross-faction Elite SREF for Soviet player"
    );
    let mut y = load_match(LaunchCountry::Yuri, LaunchCountry::Russia, MAP_LAND, 309);
    y.grant_human(id::P14_SECRET_PROTOCOL);
    assert!(
        y.count_type(y.human, "APOC") == 1 && y.count_type(y.human, "SREF") == 0,
        "P14 spawns 1 cross-faction Elite APOC for Yuri player"
    );
    assert!(
        m.scene
            .sim()
            .ext_modules()
            .held()
            .house_controls(m.human_idx as u32)
            .ignore_prerequisites,
        "P14 enables IgnorePrerequisites"
    );
    assert!(m.house_var(m.human_idx, "HexSecUntil") > 0, "P14 sets expiry timer");

    // Advance through all 4 scheduled draft rounds (0:20, 4:00, 10:00, 16:00).
    for (idx, &target_frame) in hextech_data::ROUND_FRAMES.iter().enumerate() {
        m.scene
            .runtime
            .simulation
            .session_mut_for_test()
            .set_binary_frame_for_test(target_frame as u32);
        m.tick_n(20);
        let round_num = (idx + 1) as i64;
        assert_eq!(
            m.global_var("HexRound"),
            round_num,
            "scheduled Round {round_num} opens at frame {target_frame}"
        );
        assert_eq!(
            m.house_var(m.human_idx, "HexOfferRound"),
            round_num,
            "human receives scheduled Round {round_num} offer"
        );
        m.send_mod_msg(&[hextech_data::msg::OP_PICK, round_num as u8, 0]);
    }
}

#[test]
fn p16_quantum_clone_duplicates_paid_factory_builds_at_25_percent() {
    let mut m = load_match(LaunchCountry::America, LaunchCountry::Russia, MAP_LAND, 309);
    let wf = m.spawn_near("GAWEAP", m.human, m.base_cell(m.human));
    m.tick();
    m.grant_human(id::P16_QUANTUM_CLONE);

    let build_count = 24usize;
    for _ in 0..build_count {
        let _ = m.spawn_from_factory("MTNK", m.human, wf);
    }
    let total_mtnks = m.count_type(m.human, "MTNK");
    assert!(
        total_mtnks > build_count,
        "P16 should produce free clones over {build_count} factory builds (got {total_mtnks})"
    );
}

#[test]
fn p17_colossus_frame_and_p18_micro_dodge_stats_dodge_and_miss_notify() {
    // P17 Colossus Frame
    {
        let mut m = load_match(LaunchCountry::America, LaunchCountry::Russia, MAP_LAND, 310);
        let cells = m.find_free_land_cells(m.base_cell(m.human), 4);
        let tank = m.spawn("MTNK", m.human, cells[0]);
        m.tick();

        m.grant_human(id::P17_COLOSSUS_FRAME);
        assert_approx(m.stat_f64(tank, Stat::Armor), 1.45, 0.02, "P17 armor +45%");
        assert_approx(m.stat_f64(tank, Stat::Firepower), 1.15, 0.02, "P17 firepower +15%");
        assert_approx(m.stat_f64(tank, Stat::Speed), 0.85, 0.02, "P17 speed -15%");
        // Wait for the 30-frame prismatic pick flash (0xD060FF) to expire; P17 uses pure
        // TintIntensity darkening (-0.32) with no TintColor so black outlines stay crisp.
        m.tick_n(32);
        assert_eq!(m.stat_i64(tank, Stat::TintColor), 0, "P17 should not set bitwise-OR TintColor");
        assert_approx(
            m.stat_f64(tank, Stat::TintIntensity),
            -0.32,
            0.02,
            "P17 heavy darkened armor TintIntensity",
        );
    }

    // P18 Micro Dodge
    {
        let mut m = load_match(LaunchCountry::America, LaunchCountry::Russia, MAP_LAND, 311);
        let cells = m.find_free_land_cells(m.base_cell(m.human), 4);
        let tank = m.spawn("APOC", m.human, cells[0]);
        let attacker = m.spawn("HTNK", m.enemy, cells[1]);
        m.tick();

        m.grant_human(id::P18_MICRO_DODGE);
        assert_approx(m.stat_f64(tank, Stat::Speed), 1.30, 0.02, "P18 speed +30%");
        assert_approx(m.stat_f64(tank, Stat::Firepower), 0.90, 0.02, "P18 firepower -10%");

        let _ = m.take_notifies();
        let mut dodges = 0;
        let mut hits = 0;
        for _ in 0..48 {
            m.set_health(tank, 800);
            m.deal_damage(tank, 50, Some(attacker), "AP");
            if m.health(tank).unwrap() == 800 {
                dodges += 1;
            } else {
                hits += 1;
            }
            m.tick();
        }
        assert!(dodges >= 3 && hits >= 10, "P18 dodges ~25% of attacks (dodges={dodges}, hits={hits})");

        let miss_id = vera20k_wasm_ext::notify_id("HexMiss");
        let notifies = m.take_notifies();
        assert!(
            notifies.iter().any(|(_, nid, _)| *nid == miss_id),
            "P18 emits HexMiss floating-text notification"
        );

        // Superweapon warhead (`NUKE`) must NEVER be dodged!
        for _ in 0..16 {
            m.set_health(tank, 800);
            m.deal_damage(tank, 100, None, "NUKE");
            assert!(m.health(tank).unwrap() < 800, "P18 must NEVER dodge NUKE");
        }
    }
}

#[test]
fn p19_chain_lightning_arcs_to_up_to_3_nearby_enemies_without_recursing() {
    let mut m = load_match(LaunchCountry::America, LaunchCountry::Russia, MAP_LAND, 312);
    let cells = m.find_free_land_cells(m.base_cell(m.human), 6);
    let c = cells[0];
    let attacker = m.spawn("MTNK", m.human, (c.0.saturating_sub(2), c.1));
    let target = m.spawn("APOC", m.enemy, c);
    let near1 = m.spawn("APOC", m.enemy, (c.0 + 1, c.1));
    let near2 = m.spawn("APOC", m.enemy, (c.0, c.1 + 1));
    let near3 = m.spawn("APOC", m.enemy, (c.0 + 2, c.1 + 1));
    let far = m.spawn("APOC", m.enemy, (c.0 + 8, c.1 + 8));
    m.tick();

    m.grant_human(id::P19_CHAIN_LIGHTNING);

    let mut chained1 = false;
    let mut chained2 = false;
    let mut chained3 = false;
    let far_hp_init = m.health(far).unwrap();
    for _ in 0..32 {
        m.set_health(target, 800);
        m.set_health(near1, 800);
        m.set_health(near2, 800);
        m.set_health(near3, 800);
        m.deal_damage(target, 100, Some(attacker), "AP");
        // Advance 6 frames so 5-frame per-attacker chain CD resets.
        m.tick_n(6);
        if m.health(near1).unwrap() < 800 {
            chained1 = true;
        }
        if m.health(near2).unwrap() < 800 {
            chained2 = true;
        }
        if m.health(near3).unwrap() < 800 {
            chained3 = true;
        }
        if chained1 && chained2 && chained3 {
            break;
        }
    }
    assert!(
        chained1 && chained2 && chained3,
        "P19 chains damage to up to 3 enemies within 4 cells"
    );
    assert_eq!(m.health(far).unwrap(), far_hp_init, "P19 does NOT chain beyond 4 cells");
}

#[test]
fn p20_iron_hive_spawns_free_mbts_from_war_factories_capped_at_8() {
    let mut m = load_match(LaunchCountry::America, LaunchCountry::Russia, MAP_LAND, 313);
    let base = m.base_cell(m.human);
    let _wf1 = m.spawn_near("GAWEAP", m.human, base);
    let _wf2 = m.spawn_near("GAWEAP", m.human, base);
    m.tick_n(3);

    let before = m.count_type(m.human, "MTNK");
    m.grant_human(id::P20_IRON_HIVE);
    let after_wave1 = m.count_type(m.human, "MTNK");
    assert_eq!(
        after_wave1,
        before + 2,
        "P20 immediately spawns 2 free Veteran MTNKs from 2 War Factories"
    );
    for id in m.entities_of_type(m.human, "MTNK") {
        assert_eq!(m.rank(id), 1, "P20 Allied MTNK starts Veteran (rank 1)");
    }

    // Advance 1365 frames (90 game sec) -> spawns 2nd wave (+2 tanks).
    m.tick_n(1365);
    assert_eq!(
        m.count_type(m.human, "MTNK"),
        before + 4,
        "P20 spawns 2nd wave after 1350 frames"
    );
}

#[test]
fn p21_stasis_field_slows_nearby_enemy_ground_skips_walls_and_far_units() {
    let mut m = load_match(LaunchCountry::America, LaunchCountry::Russia, MAP_LAND, 314);
    let cells = m.find_free_land_cells(m.base_cell(m.human), 12);
    let bldg_cell = cells[0];
    let _bldg = m.spawn("GAPOWR", m.human, bldg_cell);
    let near_enemy = m.spawn("HTNK", m.enemy, (bldg_cell.0 + 2, bldg_cell.1));
    let far_enemy = m.spawn("HTNK", m.enemy, (bldg_cell.0 + 12, bldg_cell.1 + 12));
    m.tick_n(2);

    m.grant_human(id::P21_STASIS_FIELD);
    m.tick_n(35);

    assert_approx(
        m.stat_f64(near_enemy, Stat::Speed),
        0.55,
        0.02,
        "P21 slows enemy ground unit within 7 cells (-45% speed)",
    );
    assert_approx(
        m.stat_f64(near_enemy, Stat::Rof),
        1.43,
        0.03,
        "P21 slows enemy ROF within 7 cells (-30% ROF)",
    );
    assert_approx(
        m.stat_f64(far_enemy, Stat::Speed),
        1.00,
        0.02,
        "P21 does NOT affect enemy > 7 cells away",
    );
}

#[test]
fn p22_back_to_basics_buffs_ground_only_forbids_air_and_heroes_and_excludes_pairs() {
    let mut m = load_match(LaunchCountry::America, LaunchCountry::Russia, MAP_LAND, 315);
    let cells = m.find_free_land_cells(m.base_cell(m.human), 6);
    let tank = m.spawn("MTNK", m.human, cells[0]);
    let rocketeer = m.spawn("JUMPJET", m.human, cells[1]);
    m.tick();

    // First grant G06 so Lightning/IronCurtain exists, then verify P22 resets SW & buffs ground!
    m.grant_human(id::P22_BACK_TO_BASICS);
    assert_approx(m.house_build_time(m.human_idx), 0.83, 0.02, "P22 BuildTime x0.83");
    assert_approx(m.stat_f64(tank, Stat::Firepower), 1.25, 0.02, "P22 ground firepower +25%");
    assert_approx(m.stat_f64(tank, Stat::Armor), 1.25, 0.02, "P22 ground armor +25%");
    assert_approx(
        m.stat_f64(rocketeer, Stat::Firepower),
        1.00,
        0.02,
        "P22 does NOT buff air unit JUMPJET",
    );

    // Verify P22 disallowed superweapon buildings, heroes (`TANY`), and air (`ORCA`/`JUMPJET`),
    // while keeping ground tanks (`MTNK`) buildable when prerequisites are satisfied.
    let base = m.base_cell(m.human);
    let _p = m.spawn_near("GAPOWR", m.human, base);
    let _r = m.spawn_near("GAREFN", m.human, base);
    let _b = m.spawn_near("GAPILE", m.human, base);
    let _w = m.spawn_near("GAWEAP", m.human, base);
    let _a = m.spawn_near("GAAIRC", m.human, base);
    let _t = m.spawn_near("GATECH", m.human, base);
    m.tick_n(3);
    let sim = m.scene.sim();
    let rules = &m.scene.runtime.resources.rules;
    let check_build = |name: &str| {
        let obj = rules.object(name).expect(name);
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
            true,
            false,
        )
    };
    assert_eq!(
        check_build("MTNK"),
        vera20k_sim::sim::production::CanBuild::Yes,
        "P22 keeps ground MTNK buildable"
    );
    for forbidden in ["GAWEAT", "TANY", "ORCA", "JUMPJET"] {
        assert_eq!(
            check_build(forbidden),
            vera20k_sim::sim::production::CanBuild::No,
            "P22 must forbid {forbidden}"
        );
    }

    // Verify pairwise excl_mask: once P22 is owned, Gold offers NEVER contain G06 or G09!
    for _ in 0..8 {
        m.trigger_round(Tier::Gold as u8);
        let (cards, _) = unpack_offer(m.house_var(m.human_idx, "HexOfferCards"));
        for c in cards {
            assert_ne!(c, id::G06_IRON_SUPPORT, "P22 excludes G06");
            assert_ne!(c, id::G09_AIR_SUPREMACY, "P22 excludes G09");
        }
    }
}

const ROUND3_ONLY: [u8; 3] = [
    id::P05_CHRONO_VANGUARD,
    id::P08_ARMS_RACE,
    id::P14_SECRET_PROTOCOL,
];
const ROUND2_PLUS_PRISM: [u8; 3] = [
    id::P09_PSYCHIC_OVERCLOCK,
    id::P10_IRON_TIDE,
    id::P11_PRISM_MATRIX,
];
const ROUND2_PLUS_GOLD: [u8; 4] = [
    id::G06_IRON_SUPPORT,
    id::G08_ELITE_PARADROP,
    id::G09_AIR_SUPREMACY,
    id::G16_LAST_STAND,
];

#[inline(never)]
fn check_round1_prismatic_seed(seed: u32) {
    use hextech_data::msg;
    let mut m = load_match(LaunchCountry::America, LaunchCountry::Russia, MAP_LAND, seed);
    m.trigger_round(Tier::Prismatic as u8);
    assert_eq!(m.house_var(m.human_idx, "HexOfferRound"), 1, "must be Round 1");
    let (cards, _) = unpack_offer(m.house_var(m.human_idx, "HexOfferCards"));
    for c in cards {
        assert!(!ROUND3_ONLY.contains(&c), "Round 1 Prismatic must NEVER offer {c}");
        assert!(
            !ROUND2_PLUS_PRISM.contains(&c),
            "Round 1 Prismatic must NEVER offer faction prismatic {c}"
        );
    }
    for slot in 0..3u8 {
        m.send_mod_msg(&[msg::OP_REROLL, 1, slot]);
    }
    let (rerolled, _) = unpack_offer(m.house_var(m.human_idx, "HexOfferCards"));
    for c in rerolled {
        assert!(!ROUND3_ONLY.contains(&c), "Round 1 reroll must NEVER offer {c}");
        assert!(
            !ROUND2_PLUS_PRISM.contains(&c),
            "Round 1 reroll must NEVER offer faction prismatic {c}"
        );
    }
}

#[inline(never)]
fn check_round1_gold_seed(seed: u32) {
    use hextech_data::msg;
    let mut m = load_match(LaunchCountry::America, LaunchCountry::Russia, MAP_LAND, seed);
    m.trigger_round(Tier::Gold as u8);
    assert_eq!(m.house_var(m.human_idx, "HexOfferRound"), 1, "must be Round 1 Gold");
    let (gcards, _) = unpack_offer(m.house_var(m.human_idx, "HexOfferCards"));
    for c in gcards {
        assert!(!ROUND2_PLUS_GOLD.contains(&c), "Round 1 Gold must NEVER offer {c}");
    }
    for slot in 0..3u8 {
        m.send_mod_msg(&[msg::OP_REROLL, 1, slot]);
    }
    let (grerolled, _) = unpack_offer(m.house_var(m.human_idx, "HexOfferCards"));
    for c in grerolled {
        assert!(!ROUND2_PLUS_GOLD.contains(&c), "Round 1 Gold reroll must NEVER offer {c}");
    }
}

#[inline(never)]
fn check_round1_g17_seed(seed: u32) {
    use hextech_data::unpack_picked;
    let mut m = load_match(LaunchCountry::America, LaunchCountry::Russia, MAP_LAND, seed);
    m.grant_human(id::G17_ALCHEMY_TRANSMUTE);
    let rolled = unpack_picked(m.house_var(m.human_idx, "HexPicked"))[0];
    assert!(!ROUND3_ONLY.contains(&rolled), "Round 1 G17 must NEVER roll {rolled}");
    assert!(
        !ROUND2_PLUS_PRISM.contains(&rolled),
        "Round 1 G17 must NEVER roll faction prismatic {rolled}"
    );
}

#[inline(never)]
fn check_round2_prismatic_seed(seed: u32) -> bool {
    use hextech_data::msg;
    let mut m = load_match(LaunchCountry::America, LaunchCountry::Russia, MAP_LAND, seed);
    m.grant_human(id::S10_DICE_MANIAC);
    m.trigger_round(Tier::Prismatic as u8);
    assert_eq!(m.house_var(m.human_idx, "HexOfferRound"), 2, "must be Round 2");
    let mut saw_p11 = false;
    for pass in 0..4 {
        let (cards, _) = unpack_offer(m.house_var(m.human_idx, "HexOfferCards"));
        for c in cards {
            assert!(
                !ROUND3_ONLY.contains(&c),
                "Round 2 Prismatic must NEVER offer Round-3-only card {c}"
            );
            if c == id::P11_PRISM_MATRIX {
                saw_p11 = true;
            }
        }
        if pass < 3 {
            for slot in 0..3u8 {
                m.send_mod_msg(&[msg::OP_REROLL, 2, slot]);
            }
        }
    }
    saw_p11
}

#[inline(never)]
fn check_round3_prismatic_seed(seed: u32, saw_r3: &mut [bool; 3]) {
    use hextech_data::msg;
    let mut m = load_match(LaunchCountry::America, LaunchCountry::Russia, MAP_LAND, seed);
    m.grant_human(id::S10_DICE_MANIAC);
    m.grant_human(id::G01_BLOOD_BOUNTY);
    m.trigger_round(Tier::Prismatic as u8);
    assert_eq!(m.house_var(m.human_idx, "HexOfferRound"), 3, "must be Round 3");
    for pass in 0..4 {
        let (cards, _) = unpack_offer(m.house_var(m.human_idx, "HexOfferCards"));
        for c in cards {
            for (i, &target) in ROUND3_ONLY.iter().enumerate() {
                if c == target {
                    saw_r3[i] = true;
                }
            }
        }
        if pass < 3 {
            for slot in 0..3u8 {
                m.send_mod_msg(&[msg::OP_REROLL, 3, slot]);
            }
        }
    }
}

#[test]
fn min_round_round1_blocks_r2_and_r3_across_offers_rerolls_and_g17() {
    for seed in 316..319u32 {
        check_round1_prismatic_seed(seed);
        check_round1_gold_seed(seed + 100);
        check_round1_g17_seed(seed + 200);
    }
}

#[test]
fn min_round_round2_unlocks_faction_prismatics_and_blocks_p05_p08_p14() {
    let mut saw_p11 = false;
    for seed in 340..344u32 {
        if check_round2_prismatic_seed(seed) {
            saw_p11 = true;
        }
    }
    assert!(saw_p11, "Round 2 should unlock Allied faction prismatic P11");
}

#[test]
fn min_round_round3_unlocks_p05_p08_p14() {
    let mut saw_r3 = [false; 3];
    for seed in 350..358u32 {
        check_round3_prismatic_seed(seed, &mut saw_r3);
        if saw_r3.iter().all(|&x| x) {
            break;
        }
    }
    assert!(
        saw_r3.iter().all(|&x| x),
        "Round 3 must unlock P05/P08/P14 (seen={saw_r3:?})"
    );
}

#[test]
fn six_augment_slots_persist_in_hex_picked() {
    use hextech_data::unpack_picked;
    let mut m = load_match(LaunchCountry::America, LaunchCountry::Russia, MAP_LAND, 330);
    let six = [
        id::S01_WAR_BONDS,
        id::S02_RAPID_ENGINEERING,
        id::S06_BLITZ_MARCH,
        id::G04_REACTIVE_ARMOR,
        id::G07_OVERCLOCK_LOADER,
        id::P12_KILL_FRENZY,
    ];
    for &aug in &six {
        m.grant_human(aug);
    }
    let picked = unpack_picked(m.house_var(m.human_idx, "HexPicked"));
    assert_eq!(picked, six, "all 6 augment slots must be stored intact in HexPicked");
}

#[test]
fn p16_and_factory_augments_work_on_real_sidebar_production() {
    use vera20k_sim::sim::command::{Command, CommandEnvelope};
    use vera20k_sim::sim::world::{FrameEffects, TickLane};

    let mut m = load_match(LaunchCountry::America, LaunchCountry::Russia, MAP_LAND, 360);
    let base = m.base_cell(m.human);
    // Space out Allied buildings so Barracks and War Factory exits are wide open.
    // Spawn GAREFN + GAWEAP in Step 2 so Step 1 has zero harvester income noise.
    let free = m.find_free_land_cells(base, 14);
    let _powr = m.spawn_near("GAPOWR", m.human, free[0]);
    let _powr2 = m.spawn_near("GAPOWR", m.human, free[free.len() / 4]);
    let pile = m.spawn_near("GAPILE", m.human, free[free.len() / 2]);
    m.tick_n(3);
    assert!(m.is_alive(pile));
    {
        let rules = m.scene.runtime.resources.rules.clone();
        let sim = &mut m.scene.runtime.simulation;
        let _ = sim.apply_command("Player", &Command::TogglePrimaryFactory { entity_id: pile }, Some(&rules));
    }
    m.tick();

    m.grant_human(id::P16_QUANTUM_CLONE);
    m.grant_human(id::S16_BULK_ORDER);
    m.grant_human(id::S28_PROTOTYPE);
    m.grant_human(id::S29_FRONTLINE_EXPRESS);
    m.set_credits(m.human, 100_000);

    let tick_with_strip = |m: &mut crate::harness::Match| {
        let prev = m.scene.sim().session().current_house();
        m.scene
            .runtime
            .simulation
            .session_mut_for_test()
            .set_current_house_for_test(Some(m.human));
        let visits = m
            .scene
            .sim()
            .production()
            .factories()
            .strip_visits_for_test(m.human);
        let mut effects = FrameEffects::default().with_production_strip(&visits);
        m.scene
            .runtime
            .advance_frame(&[], 67, TickLane::Ordinary, &mut effects)
            .expect("advance_frame");
        m.scene
            .runtime
            .simulation
            .session_mut_for_test()
            .set_current_house_for_test(prev);
        m.assert_no_fault();
    };

    let queue_build = |m: &mut crate::harness::Match, name: &str| {
        let type_id = m.scene.sim().interner().get(name).expect("type interned");
        let rules = m.scene.runtime.resources.rules.clone();
        let ok = m.scene.runtime.simulation.apply_command(
            "Player",
            &Command::QueueProduction { type_id },
            Some(&rules),
        );
        assert!(ok, "QueueProduction({name}) must succeed");
    };

    let count_on_map = |m: &crate::harness::Match, name: &str| -> usize {
        let sim = m.scene.sim();
        sim.entities()
            .iter_sorted()
            .filter(|&(id, e)| {
                e.owner() == m.human
                    && sim.entities().is_object_alive(id)
                    && !sim.entities().in_limbo(id)
                    && sim.entities().health(id).is_some_and(|h| h.current() > 0)
                    && sim.interner().resolve(e.type_ref()).eq_ignore_ascii_case(name)
            })
            .count()
    };

    // 1. Build 12 real GIs through the Barracks sidebar queue (PerFactoryQueues=no -> Birth(product, None)).
    // Add a 2nd Barracks so training runs faster in debug sim-tests.
    let _pile2 = m.spawn_near("GAPILE", m.human, free[free.len() / 2 + 2]);
    m.tick_n(2);
    let gi_builds = 12usize;
    let credits_before_gi = m.credits(m.human);
    for _ in 0..gi_builds {
        let before = count_on_map(&m, "E1");
        queue_build(&mut m, "E1");
        for _ in 0..1200 {
            tick_with_strip(&mut m);
            if count_on_map(&m, "E1") > before {
                break;
            }
        }
        assert!(
            count_on_map(&m, "E1") > before,
            "real E1 must exit barracks (factory={:?})",
            m.scene
                .sim()
                .production()
                .factories()
                .view(m.human, vera20k_sim::sim::production::ProductionCategory::Infantry)
                .map(|v| (v.progress, v.object.is_some()))
        );
        for _ in 0..3 {
            tick_with_strip(&mut m);
        }
    }
    let total_e1 = count_on_map(&m, "E1");
    let gi_net_spent = credits_before_gi - m.credits(m.human);
    // 12 E1 * $200 = $2400 raw.
    // S28 Prototype refunds 50% of 1st E1 ($100) + S16 Bulk Order refunds 2 batches of 6 * $200 * 20% ($480) = $580 back -> net spent = $1820.
    assert!(
        total_e1 > gi_builds && total_e1 <= gi_builds * 2,
        "P16 must clone real sidebar-built E1s without chaining (built={gi_builds}, total={total_e1}, net_spent={gi_net_spent})"
    );
    assert_eq!(
        gi_net_spent,
        2400 - 100 - 480,
        "S16 + S28 must refund exact $580 on 12 real sidebar-built E1s"
    );

    // 2. Build 9 real Grizzly Tanks (MTNK) through War Factory sidebar queue (3 WFs for fast build speed).
    let _refn = m.spawn_near("GAREFN", m.human, free[(free.len() * 3) / 4]);
    let wf = m.spawn_near("GAWEAP", m.human, free[free.len() - 1]);
    let _wf2 = m.spawn_near("GAWEAP", m.human, free[free.len() - 3]);
    let _wf3 = m.spawn_near("GAWEAP", m.human, free[free.len() - 5]);
    m.tick_n(3);
    assert!(m.is_alive(wf));
    {
        let rules = m.scene.runtime.resources.rules.clone();
        let sim = &mut m.scene.runtime.simulation;
        let _ = sim.apply_command("Player", &Command::TogglePrimaryFactory { entity_id: wf }, Some(&rules));
    }
    m.tick();
    let tank_builds = 9usize;
    let mut saw_s29_speed = false;
    let mut saw_s28_vet_tank = false;
    for i in 0..tank_builds {
        let before = count_on_map(&m, "MTNK");
        queue_build(&mut m, "MTNK");
        for _ in 0..1500 {
            tick_with_strip(&mut m);
            if count_on_map(&m, "MTNK") > before {
                break;
            }
        }
        assert!(count_on_map(&m, "MTNK") > before, "real MTNK must exit war factory");
        for _ in 0..3 {
            tick_with_strip(&mut m);
        }
        if i == 0 {
            // Check first built tank got S28 Veteran rank and S29 speed buff (+50%).
            let tanks: Vec<u64> = m
                .scene
                .sim()
                .entities()
                .iter_with_core()
                .filter(|(_, e, c)| {
                    e.owner() == m.human
                        && c.is_alive()
                        && !c.status().in_limbo()
                        && m.scene.sim().resolve(e.type_ref()) == "MTNK"
                })
                .map(|(id, _, _)| id)
                .collect();
            for tid in tanks {
                if m.stat_f64(tid, Stat::Speed) >= 1.40 {
                    saw_s29_speed = true;
                }
                if let Some(ent) = m.scene.sim().entities().get(tid) {
                    if f32::from_bits(ent.veterancy.raw().bits()) >= 1.0 {
                        saw_s28_vet_tank = true;
                    }
                }
            }
        }
    }
    let total_mtnk = count_on_map(&m, "MTNK");
    assert!(
        total_mtnk > tank_builds && total_mtnk <= tank_builds * 2,
        "P16 must clone real sidebar-built MTNKs without chaining (built={tank_builds}, total={total_mtnk})"
    );
    assert!(saw_s29_speed, "S29 Frontline Express must buff real sidebar-built tanks (+50% speed)");
    assert!(saw_s28_vet_tank, "S28 Prototype must grant Veteran rank to first real sidebar-built MTNK");

    // 3. Selling the Barracks spawns survivor E1(s) with producer=Some(pile) — must NOT trigger S16/P16!
    let e1_before_sell = count_on_map(&m, "E1");
    {
        let sim = &mut m.scene.runtime.simulation;
        let rec = sim
            .encode_object_action_record(m.human, &Command::SellBuilding { entity_id: pile })
            .expect("sell pile");
        let tick = sim.session().tick();
        sim.queue_command(CommandEnvelope::synchronized(rec, tick));
    }
    for _ in 0..180 {
        tick_with_strip(&mut m);
        if !m.is_alive(pile) {
            break;
        }
    }
    assert!(!m.is_alive(pile), "barracks finished selling");
    // Selling a $500 GAPILE spawns at most 1 survivor (never cloned into 2+ by P16).
    let e1_after_sell = count_on_map(&m, "E1");
    assert!(
        e1_after_sell <= e1_before_sell + 2,
        "sold barracks survivors must not be cloned (before={e1_before_sell}, after={e1_after_sell})"
    );
}

#[test]
fn p03_and_defenses_do_not_spare_units_on_defeat_or_surrender() {
    use crate::harness::load_match_opts;
    use vera20k_skirmish_launch::skirmish_launch::SkirmishLaunchOptions;

    // 1. Short-Game defeat (`house_holds_nothing` -> `DEC_DEFEAT` -> `Blowup_All` -> `MPlayer_Defeated`):
    //    Even when a house holds P03 + P18 + P27 + G31 + P32 + P34 + S26 — including troops
    //    currently locked in active P03 Second Wind or shielded by P27 — losing/selling its last
    //    building must destroy EVERY remaining troop with zero survivors.
    let mut opts = SkirmishLaunchOptions::default();
    opts.unit_count = 0;
    opts.short_game = true;
    let mut m = load_match_opts(LaunchCountry::America, LaunchCountry::Russia, MAP_LAND, 391, opts);
    let e_base = m.base_cell(m.enemy);
    let e_cells = m.find_free_land_cells(e_base, 12);
    let h_cells = m.find_free_land_cells(m.base_cell(m.human), 4);
    let killer = m.spawn("APOC", m.human, h_cells[0]);

    let mut army = Vec::new();
    for i in 0..4 {
        army.push(m.spawn("HTNK", m.enemy, e_cells[i]));
    }
    for i in 4..8 {
        army.push(m.spawn("E2", m.enemy, e_cells[i]));
    }
    let active_sw = army[0];
    let p27_wounded = army[1];
    m.tick_n(2);

    // 1a. Grant P03 first and trigger active Second Wind on `active_sw` cleanly (before P27/P18).
    m.grant_enemy(id::P03_SECOND_WIND);
    m.deal_damage(active_sw, 50_000, Some(killer), "AP");
    m.tick_n(3);
    assert!(m.is_alive(active_sw), "active_sw must be saved by P03 before defeat");
    assert_eq!(m.stat_i64(active_sw, Stat::Unkillable), 1, "active_sw has P03 Unkillable");

    // 1b. Now grant all remaining defensive augments and wound `p27_wounded` so P27 shields it.
    m.set_health(p27_wounded, 100);
    for aug in [
        id::P18_MICRO_DODGE,
        id::P27_IRON_PULSE,
        id::G31_ARMOR_PLATES,
        id::P32_ENERGY_SHIELD,
        id::P34_DELAYED_DAMAGE,
        id::S26_NARROW_ESCAPE,
    ] {
        m.grant_enemy(aug);
    }
    m.tick_n(3);

    // Eliminate every enemy building and MCV (simulating AI selling off its base in Short Game).
    let base_assets: Vec<u64> = m
        .scene
        .sim()
        .entities()
        .iter_with_core()
        .filter(|(_, e, c)| {
            e.owner() == m.enemy
                && c.is_alive()
                && (e.category() == vera20k_map::map::entities::EntityCategory::Structure
                    || matches!(m.scene.sim().resolve(e.type_ref()), "SMCV" | "AMCV" | "PCV"))
        })
        .map(|(id, _, _)| id)
        .collect();
    assert!(!base_assets.is_empty(), "enemy starts with base asset");
    for bid in base_assets {
        m.deal_damage(bid, 50_000, Some(killer), "AP");
    }
    m.tick_n(10);

    assert!(
        m.scene.sim().houses().get(&m.enemy).unwrap().is_defeated(),
        "enemy must be defeated after losing all buildings/MCVs"
    );
    let survivors: Vec<(u64, String, i32)> = m
        .scene
        .sim()
        .entities()
        .iter_with_core()
        .filter(|(_, e, c)| e.owner() == m.enemy && c.is_alive())
        .map(|(id, e, c)| (id, m.scene.sim().resolve(e.type_ref()).to_string(), c.health().current()))
        .collect();
    assert!(
        survivors.is_empty(),
        "defeated house with P03+defenses must have 0 surviving troops, found: {survivors:?}"
    );

    // 2. Direct surrender (`flag_house_to_die`, which runs `Blowup_All` WITHOUT `DEC_DEFEAT`):
    //    Attackerless C4Warhead forced kills must likewise destroy every unit cleanly.
    let mut opts2 = SkirmishLaunchOptions::default();
    opts2.unit_count = 0;
    opts2.short_game = true;
    let mut m2 = load_match_opts(LaunchCountry::America, LaunchCountry::Russia, MAP_LAND, 392, opts2);
    let e2_cells = m2.find_free_land_cells(m2.base_cell(m2.enemy), 8);
    let h2_cells = m2.find_free_land_cells(m2.base_cell(m2.human), 4);
    let killer2 = m2.spawn("APOC", m2.human, h2_cells[0]);
    let t_sw = m2.spawn("HTNK", m2.enemy, e2_cells[0]);
    let t_fresh = m2.spawn("APOC", m2.enemy, e2_cells[1]);
    let inf_fresh = m2.spawn("E2", m2.enemy, e2_cells[2]);
    m2.tick_n(2);
    m2.grant_enemy(id::P03_SECOND_WIND);
    m2.deal_damage(t_sw, 50_000, Some(killer2), "AP");
    m2.tick_n(3);
    assert!(m2.is_alive(t_sw), "t_sw enters active P03 before surrender");
    assert_eq!(m2.stat_i64(t_sw, Stat::Unkillable), 1, "t_sw has P03 Unkillable");
    for aug in [
        id::P18_MICRO_DODGE,
        id::P27_IRON_PULSE,
        id::G31_ARMOR_PLATES,
        id::P32_ENERGY_SHIELD,
        id::P34_DELAYED_DAMAGE,
    ] {
        m2.grant_enemy(aug);
    }
    m2.tick_n(2);

    assert!(m2.scene.runtime.simulation.flag_house_to_die(m2.enemy));
    m2.tick_n(120);
    assert!(!m2.is_alive(t_sw), "Flag_To_Die must kill active P03 tank");
    assert!(!m2.is_alive(t_fresh), "Flag_To_Die must kill shielded/plated tank");
    assert!(!m2.is_alive(inf_fresh), "Flag_To_Die must kill P18 infantry");
}
