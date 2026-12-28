//! 32-player stress tests for `rules.wasm` (operation budget) and `ui.wasm`
//! (All-Players Intel multi-page house collection & pagination).

use std::collections::HashMap;

use hextech_data::{Tier, id, pack_picked, pack_tier_plan, unpack_picked, unpack_plan_tier};
use vera20k_headless::headless_scenario::load_with_mod_folder;
use vera20k_skirmish_launch::skirmish_launch::{
    AiDifficulty, BATTLE_MODE_ID, LaunchCountry, LaunchHumanRole, LaunchStartPosition, LaunchTeam,
    SkirmishAiSlot, SkirmishHumanSlot, SkirmishLaunchMode, SkirmishLaunchOptions,
    SkirmishLaunchSession, SkirmishLocalSlot,
};
use vera20k_wasm_ext::client::CLIENT_FRAME_BUDGET;
use vera20k_wasm_ext::{
    ActionParams, ClientEvent, ClientHost, ClientModule, FindPage, Invalid, Limits, NAME_COUNTRY,
    NAME_SUPER_WEAPON, NAME_VARIABLE, NodeInit, Order, Query, SCOPE_HOUSES, SCOPE_OBJECTS,
    SCOPE_SUPER_WEAPONS, Source, Status, property_id,
};

use crate::harness::{MAP_LAND, Match, mod_dir, retail_dir};

fn stress_match(map: &str, seed: u32, count: usize, difficulty: AiDifficulty) -> Match {
    let countries = [
        LaunchCountry::America,
        LaunchCountry::Korea,
        LaunchCountry::France,
        LaunchCountry::Germany,
        LaunchCountry::GreatBritain,
        LaunchCountry::Russia,
        LaunchCountry::Cuba,
        LaunchCountry::Libya,
        LaunchCountry::Iraq,
        LaunchCountry::Yuri,
    ];

    let mut ai_slots = Vec::with_capacity(count);
    for i in 0..count {
        ai_slots.push(SkirmishAiSlot {
            raw_slot_index: (i + 1) as u8,
            country: countries[i % countries.len()],
            country_random: false,
            color_index: ((i + 1) % 8) as u8,
            color_random: false,
            start_position: LaunchStartPosition::Auto,
            team: LaunchTeam::None,
            difficulty,
        });
    }

    let mut opts = SkirmishLaunchOptions::default();
    opts.unit_count = 0;

    let session = SkirmishLaunchSession::from_rows(
        SkirmishLaunchMode::stock(BATTLE_MODE_ID).expect("stock Battle row"),
        Some(map.to_string()),
        vec![SkirmishHumanSlot {
            raw_slot_index: Some(0),
            name: "Player".to_string(),
            slot: SkirmishLocalSlot {
                country: LaunchCountry::America,
                country_random: false,
                color_index: 0,
                color_random: false,
                start_position: LaunchStartPosition::Auto,
                team: LaunchTeam::None,
            },
            role: LaunchHumanRole::from_observer(false),
        }],
        0,
        ai_slots,
        opts,
    );

    let mut scene = load_with_mod_folder(&retail_dir(), map, seed, session, &mod_dir())
        .expect("load stress scenario with Hextech mod");
    scene.tick();
    scene.tick();

    let human = scene.sim().interner().get("Player").expect("Player house");
    let enemy = scene.sim().interner().get("Computer1").expect("Computer1 house");
    let human_idx = scene.sim().houses().index_of(human).expect("Player idx");
    let enemy_idx = scene.sim().houses().index_of(enemy).expect("Enemy idx");

    let m = Match {
        scene,
        human,
        human_idx,
        enemy,
        enemy_idx,
    };
    m.assert_no_fault();
    m
}

/// Continuous combat rather than advancing the clock to the draft windows.
/// Use a human seat for the single-player debug grants; this is not a replay.
#[test]
#[ignore = "requires HEXTECH_STRESS_MAP and a long retail simulation"]
fn stress_far_north_30_ai_60000_frames() {
    let map = std::env::var("HEXTECH_STRESS_MAP").expect("path to 30_Far_North_Riches.map");
    let mut m = stress_match(&map, 803711093, 30, AiDifficulty::Hard);
    let start = m.scene.sim().session().binary_frame();
    let pairs = [
        [id::G28_BLOOD_VENGEANCE, id::P34_DELAYED_DAMAGE],
        [id::G31_ARMOR_PLATES, id::P32_ENERGY_SHIELD],
        [id::G34_AMMO_RECOVERY, id::P37_KINETIC_SHELL],
        [id::G30_FOCUS_FIRE, id::P33_DUAL_FIRE_CONTROL],
        [id::G32_SHARED_GLORY, id::P35_FLAGSHIP],
        [id::G33_MOBILIZATION, id::G35_OVERKILL],
    ];
    for i in 1..=30 {
        let sim = m.scene.sim();
        let house = sim.interner().get(&format!("Computer{i}")).unwrap();
        let idx = sim.houses().index_of(house).unwrap();
        let pair = pairs[(i - 1) % pairs.len()];
        for card in pair {
            m.grant(idx, card);
        }
        let picked = unpack_picked(m.house_var(idx, "HexPicked"));
        assert!(pair.iter().all(|c| picked.contains(c)), "AI {i}: {picked:?}");
    }
    // Use the engine's passive benchmark seat after the debug grants. The
    // test driver must not end the skirmish when its unattended MCV dies.
    m.scene
        .runtime
        .simulation
        .houses_mut_for_test()
        .get_mut(&m.human)
        .unwrap()
        .make_multiplay_passive();
    let mut frame = m.scene.sim().session().binary_frame();
    assert_eq!(frame - start, 30 * 2 * 4);
    let mut peak = (0, 0);
    while frame - start < 60_000 {
        m.scene.tick();
        // test-support records every object lifecycle notification. This test
        // reads module faults, not the cumulative native diagnostic trace.
        m.scene.runtime.simulation.clear_lifecycle_test_events_for_test();
        let next = m.scene.sim().session().binary_frame();
        let modules = m.scene.sim().ext_modules();
        let ops = modules.last_frame_ops();
        for ((source, fault), used) in modules.status().into_iter().zip(ops) {
            assert!(fault.is_none(), "{source:?} at frame {next}: {fault:?}");
            if source == vera20k_sim::sim::ext_state::ModuleSource::Mod && used > peak.0 {
                peak = (used, next);
            }
        }
        assert_eq!(next, frame + 1, "simulation stalled at frame {frame}, player defeated: {}, pending outcome: {:?}",
            m.scene.sim().local_player_defeated(), m.scene.sim().pending_outcome_wait());
        frame = next;
        if (frame - start) % 5000 == 0 {
            let sim = m.scene.sim();
            let live = sim.entities().iter_sorted()
                .filter(|(id, _)| sim.entities().is_object_alive(*id)).count();
            let active = sim.houses().values()
                .filter(|h| !h.is_defeated() && !h.multiplay_passive()).count();
            eprintln!(
                "{} frames, round {}, {active} combatants, {live} live objects, peak {} ops at {}",
                frame - start, m.global_var("HexRound"), peak.0, peak.1
            );
        }
    }
    m.assert_no_fault();
    assert!(peak.0 > 0 && peak.0 <= 500_000, "invalid mod frame peak {peak:?}");
    assert_eq!(m.global_var("HexRound"), 4);
}

#[test]
fn stress_32_players_gold_round_and_periodic_never_exceed_budget() {
    // Seed 2 produces Round 2 = Gold.
    let mut m = stress_match(MAP_LAND, 2, 31, AiDifficulty::Easy);

    // Collect all 31 AI house indices.
    let mut ai_houses = Vec::new();
    for i in 1..=31usize {
        let name = format!("Computer{i}");
        if let Some(id) = m.scene.sim().interner().get(&name) {
            if let Some(hidx) = m.scene.sim().houses().index_of(id) {
                ai_houses.push((id, hidx));
            }
        }
    }
    assert_eq!(
        ai_houses.len(),
        31,
        "expected all 31 AI houses in 32-player match"
    );

    // Give each AI real buildings & vehicles away from the human's base so
    // retro-apply, G16 asset scans, G13 Wolf Pack, P21 Stasis Field, S12/S13,
    // and S04/S11 all traverse real on-map entities across all 32 houses without
    // prematurely defeating the human player on the 4-corner map.
    let human_base = m.base_cell(m.human);
    let _ = m.spawn_near("GACNST", m.human, human_base);
    let _ = m.spawn_near("GAPOWR", m.human, human_base);
    for &(hid, _) in &ai_houses {
        let ai_base = m.base_cell(hid);
        let _ = m.spawn_near("GAPOWR", hid, ai_base);
    }
    let far_anchor = (
        if human_base.0 < 50 { 75 } else { 25 },
        if human_base.1 < 50 { 75 } else { 25 },
    );
    let spawn_cells = m.find_free_land_cells(far_anchor, 80);
    for (k, &(hid, _)) in ai_houses.iter().enumerate() {
        let cell_idx = k * 2;
        if cell_idx + 1 < spawn_cells.len() {
            let _ = m.spawn("CMIN", hid, spawn_cells[cell_idx]);
            let _ = m.spawn("MTNK", hid, spawn_cells[cell_idx + 1]);
        }
    }
    m.tick_n(2);

    // Verify Round 2 planned tier is Gold (same scenario that hit budget fault in ra2.log).
    let plan = m.global_var("HexTierPlan");
    assert_eq!(
        unpack_plan_tier(plan, 1),
        Some(Tier::Gold),
        "seed 2 must schedule Gold in Round 2 (plan={plan:#x})"
    );

    // ---- Round 1 (frame 300) ----
    m.scene
        .runtime
        .simulation
        .session_mut_for_test()
        .set_binary_frame_for_test(295);
    m.tick_n(280);
    assert!(
        m.scene.sim().session().binary_frame() >= 530,
        "match must still be advancing after Round 1 (frame={})",
        m.scene.sim().session().binary_frame()
    );

    let mut r1_picked = 0usize;
    let mut living_ai = 0usize;
    for &(hid, hidx) in &ai_houses {
        let defeated = m.scene.sim().houses().get(&hid).is_none_or(|h| h.is_defeated());
        if !defeated {
            living_ai += 1;
            let picked = unpack_picked(m.house_var(hidx, "HexPicked"));
            if picked[0] != 0 {
                r1_picked += 1;
            }
        }
    }
    assert!(living_ai >= 20, "expected living AI houses, got {living_ai}");
    assert_eq!(
        r1_picked, living_ai,
        "every living AI must receive its Round 1 augment via staggered scheduler"
    );

    // Inject the heaviest periodic augments across multiple AIs so every periodic pass
    // (G16 Last Stand, G13 Wolf Pack, P21 Stasis Field, S12, S13, P09, P22, S04, S11)
    // is active simultaneously when Round 2 (Gold) opens!
    let stress_augs = [
        id::G16_LAST_STAND,
        id::G13_WOLF_PACK,
        id::P21_STASIS_FIELD,
        id::S12_VEIN_RESONANCE,
        id::S13_OVERLOAD_GRID,
        id::P09_PSYCHIC_OVERCLOCK,
        id::P22_BACK_TO_BASICS,
        id::S04_IRON_BASTION,
        id::S11_FIELD_REPAIR,
    ];
    for (k, &(hid, hidx)) in ai_houses.iter().take(18).enumerate() {
        if m.scene.sim().houses().get(&hid).is_some_and(|h| !h.is_defeated()) {
            m.grant(hidx, stress_augs[k % stress_augs.len()]);
        }
    }

    // ---- Round 2 (frame 3600, Gold) ----
    m.scene
        .runtime
        .simulation
        .session_mut_for_test()
        .set_binary_frame_for_test(3595);
    m.tick_n(300);

    m.assert_no_fault();
    assert_eq!(m.global_var("HexRound"), 2, "Round 2 must have fired");
    let mut r2_picked = 0usize;
    let mut living_after_r2 = 0usize;
    for &(hid, hidx) in &ai_houses {
        let defeated = m.scene.sim().houses().get(&hid).is_none_or(|h| h.is_defeated());
        if !defeated {
            living_after_r2 += 1;
            let picked = unpack_picked(m.house_var(hidx, "HexPicked"));
            if picked[0] != 0 && picked[1] != 0 {
                r2_picked += 1;
            }
        }
    }
    assert!(living_after_r2 >= 16, "AIs survive into Round 2");
    assert_eq!(
        r2_picked, living_after_r2,
        "every living AI must hold Round 1 + Round 2 augments without budget fault"
    );

    // ---- Round 3 (frame 9000, Prismatic) ----
    m.scene
        .runtime
        .simulation
        .session_mut_for_test()
        .set_binary_frame_for_test(8995);
    m.tick_n(300);

    m.assert_no_fault();
    assert_eq!(m.global_var("HexRound"), 3, "Round 3 must have fired");
    let mut r3_picked = 0usize;
    let mut living_after_r3 = 0usize;
    for &(hid, hidx) in &ai_houses {
        let defeated = m.scene.sim().houses().get(&hid).is_none_or(|h| h.is_defeated());
        if !defeated {
            living_after_r3 += 1;
            let picked = unpack_picked(m.house_var(hidx, "HexPicked"));
            if picked[0] != 0 && picked[1] != 0 && picked[2] != 0 {
                r3_picked += 1;
            }
        }
    }
    assert!(living_after_r3 >= 16, "AIs survive into Round 3");
    assert_eq!(
        r3_picked, living_after_r3,
        "every living AI must hold Round 1 + 2 + 3 augments without budget fault"
    );
}

// ------------------------------------------------------------------ ui.wasm 32-player pagination test

const KIND_HOUSE: i64 = 2 << 48;
const KIND_NODE: i64 = 5 << 48;
const KIND_TYPE: i64 = 3 << 48;

struct MockNode {
    kind: i32,
    label: String,
    art: String,
    visible: bool,
    enabled: bool,
    hold: i64,
    x: i64,
    y: i64,
    backdrop: i64,
}

struct MockHouse {
    handle: i64,
    country_id: i32,
    country_name: &'static str,
    is_human: bool,
    relation: i64, // 0 Ally, 1 Neutral, 2 Enemy
    picked: i64,
}

struct MockClientHost {
    frame: i32,
    viewer: i64,
    is_spectator: bool,
    houses: Vec<MockHouse>,
    /// Simulated `HexNativeSw` global count of active native superweapons across ALL houses.
    global_native_sw_timers: i64,
    /// Simulated native `ShowTimer=yes` superweapon count for bottom-right stacking check.
    native_super_timers: usize,
    /// Simulated `HexIronNext` value for viewer (`0` = ready/paused, `> frame` = recharging).
    iron_next: i64,
    /// Simulated currently selected battlefield unit `(entity_handle, owner_house_handle)`.
    selected_unit: Option<(i64, i64)>,
    /// Intentionally small `find` page size to force multi-page `collect_all_houses`.
    find_page_cap: usize,
    next_node_id: i64,
    nodes: HashMap<i64, MockNode>,
    vars: HashMap<String, i32>,
    p_viewer: i32,
    p_is_spec: i32,
    p_is_human: i32,
    p_country: i32,
    p_relation: i32,
    p_defeated: i32,
    p_index: i32,
    p_type: i32,
    p_owner: i32,
    p_visible: i32,
    p_enabled: i32,
    p_label: i32,
    p_art: i32,
    p_hold: i32,
    p_x: i32,
    p_y: i32,
    p_backdrop: i32,
}

impl MockClientHost {
    fn new(combatant_count: usize) -> Self {
        let mut vars = HashMap::new();
        for (idx, name) in [
            "HexTierPlan",
            "HexRound",
            "HexPicked",
            "HexOfferRound",
            "HexOfferCards",
            "HexOfferDeadline",
            "HexRerolls",
            "HexIronNext",
            "HexParadropNext",
            "HexOrbitalNext",
            "HexSecretUntil",
            "HexQuestProg",
            "HexLastStandOn",
            "HexNativeSw",
        ]
        .iter()
        .enumerate()
        {
            vars.insert((*name).to_string(), (idx + 1) as i32);
        }

        let mut host = Self {
            frame: 400,
            viewer: KIND_HOUSE | 3, // first combatant (after Neutral + Special)
            is_spectator: false,
            houses: Vec::new(),
            global_native_sw_timers: 0,
            native_super_timers: 0,
            iron_next: 0,
            selected_unit: None,
            find_page_cap: 12,
            next_node_id: 1,
            nodes: HashMap::new(),
            vars,
            p_viewer: property_id("Viewer").expect("Viewer prop"),
            p_is_spec: property_id("IsSpectator").expect("IsSpectator prop"),
            p_is_human: property_id("IsHuman").expect("IsHuman prop"),
            p_country: property_id("Country").expect("Country prop"),
            p_relation: property_id("Relation").expect("Relation prop"),
            p_defeated: property_id("IsDefeated").expect("IsDefeated prop"),
            p_index: property_id("Index").expect("Index prop"),
            p_type: property_id("Type").expect("Type prop"),
            p_owner: property_id("Owner").expect("Owner prop"),
            p_visible: property_id("Visible").expect("Visible prop"),
            p_enabled: property_id("Enabled").expect("Enabled prop"),
            p_label: property_id("Label").expect("Label prop"),
            p_art: property_id("Art").expect("Art prop"),
            p_hold: property_id("Hold").expect("Hold prop"),
            p_x: property_id("X").expect("X prop"),
            p_y: property_id("Y").expect("Y prop"),
            p_backdrop: property_id("Backdrop").expect("Backdrop prop"),
        };
        host.set_combatants(combatant_count);
        host
    }

    fn set_combatants(&mut self, combatant_count: usize) {
        self.houses.clear();
        // Put Neutral and Special FIRST to ensure non-combatants occupy page 0 slots!
        self.houses.push(MockHouse {
            handle: KIND_HOUSE | 1,
            country_id: 1,
            country_name: "Neutral",
            is_human: false,
            relation: 1,
            picked: 0,
        });
        self.houses.push(MockHouse {
            handle: KIND_HOUSE | 2,
            country_id: 2,
            country_name: "Special",
            is_human: false,
            relation: 1,
            picked: 0,
        });
        let country_pool = [
            (10, "Americans"),
            (11, "Russians"),
            (12, "YuriCountry"),
            (13, "Alliance"),
        ];
        for i in 0..combatant_count {
            let (cid, cname) = country_pool[i % country_pool.len()];
            self.houses.push(MockHouse {
                handle: KIND_HOUSE | (3 + i as i64),
                country_id: cid,
                country_name: cname,
                is_human: i == 0,
                relation: if i == 0 { 0 } else { 2 },
                picked: pack_picked([id::S01_WAR_BONDS, id::G06_IRON_SUPPORT, 0, 0, 0, 0]),
            });
        }
        self.viewer = KIND_HOUSE | 3;
    }

    fn find_node_by_art(&self, art: &str) -> i64 {
        self.nodes
            .iter()
            .find(|(_, n)| n.art == art)
            .map(|(&h, _)| h)
            .unwrap_or_else(|| panic!("node with art {art} not found"))
    }

    fn find_button_by_label(&self, label: &str) -> i64 {
        self.nodes
            .iter()
            .find(|(_, n)| n.kind == 1 && n.label == label)
            .map(|(&h, _)| h)
            .unwrap_or_else(|| panic!("button with label {label} not found"))
    }

    fn visible_labels(&self) -> Vec<String> {
        let mut out: Vec<String> = self
            .nodes
            .values()
            .filter(|n| n.visible && !n.label.is_empty())
            .map(|n| n.label.clone())
            .collect();
        out.sort();
        out
    }
}

impl ClientHost for MockClientHost {
    fn frame(&mut self) -> i32 {
        self.frame
    }

    fn log(&mut self, _line: &str) {}

    fn has_kind(&mut self, _table: i32, _id: i32) -> bool {
        true
    }

    fn lookup(&mut self, kind: i32, name: &str) -> Result<(i32, Status), Invalid> {
        if kind == NAME_VARIABLE {
            if let Some(&id) = self.vars.get(name) {
                return Ok((id, Status::Ok));
            }
        }
        Ok((1, Status::Ok))
    }

    fn name_of(&mut self, kind: i32, id: i32) -> Result<(String, Status), Invalid> {
        if kind == NAME_COUNTRY {
            if let Some(h) = self.houses.iter().find(|h| h.country_id == id) {
                return Ok((h.country_name.to_string(), Status::Ok));
            }
        } else if kind == NAME_SUPER_WEAPON && id == 77 {
            return Ok(("NukeSpecial".to_string(), Status::Ok));
        }
        Ok((String::new(), Status::NotFound))
    }

    fn get(&mut self, reference: i64, prop: i32) -> Result<(i64, Status), Invalid> {
        if prop == self.p_viewer {
            return Ok((self.viewer, Status::Ok));
        }
        if prop == self.p_is_spec {
            return Ok((i64::from(self.is_spectator), Status::Ok));
        }
        if prop == self.p_type && (reference & 0xFFFF_0000) == 0x0007_0000 {
            return Ok((KIND_TYPE | 77, Status::Ok));
        }
        if prop == self.p_owner {
            if let Some((ent, owner)) = self.selected_unit {
                if reference == ent {
                    return Ok((owner, Status::Ok));
                }
            }
        }
        if let Some((idx, h)) = self
            .houses
            .iter()
            .enumerate()
            .find(|(_, h)| h.handle == reference)
        {
            if prop == self.p_is_human {
                return Ok((i64::from(h.is_human), Status::Ok));
            }
            if prop == self.p_country {
                return Ok((KIND_TYPE | i64::from(h.country_id), Status::Ok));
            }
            if prop == self.p_relation {
                return Ok((h.relation, Status::Ok));
            }
            if prop == self.p_defeated {
                return Ok((0, Status::Ok));
            }
            if prop == self.p_index {
                return Ok((idx as i64, Status::Ok));
            }
        }
        Ok((0, Status::Ok))
    }

    fn find(&mut self, query: &Query, cap: usize) -> Result<(FindPage, Status), Invalid> {
        if query.scope == SCOPE_OBJECTS {
            let found = match self.selected_unit {
                Some((ent, _)) if cap > 0 => vec![(ent, ent)],
                _ => Vec::new(),
            };
            return Ok((
                FindPage {
                    scanned: found.len() as u64,
                    found,
                    resume: None,
                    skipped: 0,
                },
                Status::Ok,
            ));
        }
        if query.scope == SCOPE_SUPER_WEAPONS {
            let found: Vec<(i64, i64)> = (0..self.native_super_timers.min(cap))
                .map(|i| {
                    let h = 0x0007_0000i64 | (i as i64 + 1);
                    (h, h)
                })
                .collect();
            return Ok((
                FindPage {
                    scanned: found.len() as u64,
                    found,
                    resume: None,
                    skipped: 0,
                },
                Status::Ok,
            ));
        }
        if query.scope != SCOPE_HOUSES {
            return Ok((
                FindPage {
                    found: Vec::new(),
                    resume: None,
                    scanned: 0,
                    skipped: 0,
                },
                Status::Ok,
            ));
        }
        let start = if query.after == 0 {
            0
        } else {
            self.houses
                .iter()
                .position(|h| h.handle == query.after)
                .map_or(self.houses.len(), |p| p + 1)
        };
        let take = cap.min(self.find_page_cap);
        let end = (start + take).min(self.houses.len());
        let found: Vec<(i64, i64)> = self.houses[start..end]
            .iter()
            .map(|h| (h.handle, h.handle))
            .collect();
        let resume = if end < self.houses.len() {
            found.last().map(|&(r, _)| r)
        } else {
            None
        };
        Ok((
            FindPage {
                found,
                resume,
                scanned: (end - start) as u64,
                skipped: 0,
            },
            Status::Ok,
        ))
    }

    fn var_get(&mut self, scope: i64, var: i32) -> Result<(i64, Status), Invalid> {
        if var == self.vars["HexTierPlan"] {
            return Ok((
                pack_tier_plan([Tier::Silver, Tier::Gold, Tier::Prismatic, Tier::Prismatic]),
                Status::Ok,
            ));
        }
        if var == self.vars["HexRound"] {
            return Ok((1, Status::Ok));
        }
        if var == self.vars["HexPicked"] {
            if let Some(h) = self.houses.iter().find(|h| h.handle == scope) {
                return Ok((h.picked, Status::Ok));
            }
        }
        if var == self.vars["HexNativeSw"] {
            return Ok((self.global_native_sw_timers, Status::Ok));
        }
        if var == self.vars["HexIronNext"] && scope == self.viewer {
            return Ok((self.iron_next, Status::Ok));
        }
        Ok((0, Status::Ok))
    }

    fn set(&mut self, reference: i64, prop: i32, value: i64) -> Result<Status, Invalid> {
        if let Some(node) = self.nodes.get_mut(&reference) {
            if prop == self.p_visible {
                node.visible = value != 0;
            } else if prop == self.p_enabled {
                node.enabled = value != 0;
            } else if prop == self.p_x {
                node.x = value;
            } else if prop == self.p_y {
                node.y = value;
            } else if prop == self.p_hold {
                node.hold = value;
            } else if prop == self.p_backdrop {
                node.backdrop = value;
            }
        }
        Ok(Status::Ok)
    }

    fn set_bytes(&mut self, reference: i64, prop: i32, bytes: &[u8]) -> Result<Status, Invalid> {
        if let Some(node) = self.nodes.get_mut(&reference) {
            let s = String::from_utf8_lossy(bytes).into_owned();
            if prop == self.p_label {
                node.label = s;
            } else if prop == self.p_art {
                node.art = s;
            }
        }
        Ok(Status::Ok)
    }

    fn node_create(
        &mut self,
        kind: i32,
        _parent: i64,
        init: &[NodeInit],
    ) -> Result<(i64, Status), Invalid> {
        let handle = KIND_NODE | self.next_node_id;
        self.next_node_id += 1;
        let mut visible = true;
        let mut hold = 0i64;
        let mut x = 0i64;
        let mut y = 0i64;
        let mut backdrop = 0i64;
        for prop in init {
            if prop.prop == self.p_visible {
                visible = prop.value != 0;
            } else if prop.prop == self.p_hold {
                hold = prop.value;
            } else if prop.prop == self.p_x {
                x = prop.value;
            } else if prop.prop == self.p_y {
                y = prop.value;
            } else if prop.prop == self.p_backdrop {
                backdrop = prop.value;
            }
        }
        self.nodes.insert(
            handle,
            MockNode {
                kind,
                label: String::new(),
                art: String::new(),
                visible,
                enabled: true,
                hold,
                x,
                y,
                backdrop,
            },
        );
        Ok((handle, Status::Ok))
    }

    fn node_remove(&mut self, node: i64) -> Result<Status, Invalid> {
        self.nodes.remove(&node);
        Ok(Status::Ok)
    }

    fn node_find(&mut self, _name: &str) -> Result<(i64, Status), Invalid> {
        Ok((0, Status::NotFound))
    }

    fn action(
        &mut self,
        _kind: i32,
        _target: i64,
        _params: &ActionParams,
        _text: &str,
        _extra: &[u8],
    ) -> Result<Status, Invalid> {
        Ok(Status::Ok)
    }

    fn send_order(&mut self, _order: &Order) -> Result<Status, Invalid> {
        Ok(Status::Ok)
    }

    fn send_message(&mut self, _data: &[u8]) -> Result<Status, Invalid> {
        Ok(Status::Ok)
    }

    fn storage_read(&mut self, _key: &str) -> Result<(Option<Vec<u8>>, Status), Invalid> {
        Ok((None, Status::NotFound))
    }

    fn storage_write(&mut self, _key: &str, _data: &[u8]) -> Result<Status, Invalid> {
        Ok(Status::Ok)
    }

    fn status_template(&mut self, _text: &str) -> Result<Status, Invalid> {
        Ok(Status::Ok)
    }

    fn rules_get(&mut self, section: &str, key: &str) -> Result<(Option<String>, Status), Invalid> {
        if key == "ShowTimer" {
            let show = section.eq_ignore_ascii_case("NukeSpecial");
            return Ok((Some(if show { "yes" } else { "no" }.to_string()), Status::Ok));
        }
        let passive = section.eq_ignore_ascii_case("Neutral")
            || section.eq_ignore_ascii_case("Special");
        let val = match key {
            "MultiplayPassive" => Some(if passive { "yes" } else { "no" }.to_string()),
            "Multiplay" => Some(if passive { "no" } else { "yes" }.to_string()),
            _ => None,
        };
        let st = if val.is_some() {
            Status::Ok
        } else {
            Status::NotFound
        };
        Ok((val, st))
    }
}

fn click_and_render(module: &mut ClientModule, host: &mut MockClientHost, node: i64) {
    module.begin_frame();
    module
        .events(
            host,
            &[ClientEvent {
                kind: 0, // Click
                source: Source::Mod,
                reference: node,
                id: -1,
                value: -1,
                data: Vec::new(),
            }],
        )
        .expect("client_on_events");
    module.render(host, 1.0 / 60.0, 0.0).expect("client_on_render");
}

#[test]
fn ui_wasm_32_player_intel_pagination_and_8_player_auto_hide() {
    let bytes = std::fs::read(mod_dir().join("ui.wasm")).expect("read compiled ui.wasm");
    let mut module =
        ClientModule::load(&bytes, Limits::MOD, CLIENT_FRAME_BUDGET).expect("load ui.wasm");
    let mut host = MockClientHost::new(32);

    module.init(&mut host).expect("client_init");
    module.start(&mut host).expect("client_on_start");
    module.begin_frame();
    module.render(&mut host, 1.0 / 60.0, 0.0).expect("initial render");

    // Open All-Players Intel panel.
    let intel_btn = host.find_node_by_art("hex_btn_hud.png");
    let prev_btn = host.find_button_by_label("◀ 上页");
    let next_btn = host.find_button_by_label("下页 ▶");

    click_and_render(&mut module, &mut host, intel_btn);
    let labels_p1 = host.visible_labels();
    assert!(
        labels_p1.iter().any(|l| l == "1/4 · 32家"),
        "expected Page 1/4 pager label, got {labels_p1:?}"
    );
    assert!(labels_p1.iter().any(|l| l.starts_with("我·美国")));
    assert!(labels_p1.iter().any(|l| l.starts_with("AI8·")));
    assert!(!labels_p1.iter().any(|l| l.starts_with("AI9·")));
    assert!(host.nodes[&prev_btn].visible && host.nodes[&next_btn].visible);

    // Page 2 (players 9..16).
    click_and_render(&mut module, &mut host, next_btn);
    let labels_p2 = host.visible_labels();
    assert!(labels_p2.iter().any(|l| l == "2/4 · 32家"));
    assert!(labels_p2.iter().any(|l| l.starts_with("AI9·")));
    assert!(labels_p2.iter().any(|l| l.starts_with("AI16·")));

    // Page 3 (players 17..24).
    click_and_render(&mut module, &mut host, next_btn);
    let labels_p3 = host.visible_labels();
    assert!(labels_p3.iter().any(|l| l == "3/4 · 32家"));
    assert!(labels_p3.iter().any(|l| l.starts_with("AI17·")));
    assert!(labels_p3.iter().any(|l| l.starts_with("AI24·")));

    // Page 4 (players 25..32).
    click_and_render(&mut module, &mut host, next_btn);
    let labels_p4 = host.visible_labels();
    assert!(labels_p4.iter().any(|l| l == "4/4 · 32家"));
    assert!(labels_p4.iter().any(|l| l.starts_with("AI25·")));
    assert!(labels_p4.iter().any(|l| l.starts_with("AI32·")));

    // Wrap forward: Page 4 -> Page 1.
    click_and_render(&mut module, &mut host, next_btn);
    assert!(host.visible_labels().iter().any(|l| l == "1/4 · 32家"));

    // Wrap backward: Page 1 -> Page 4.
    click_and_render(&mut module, &mut host, prev_btn);
    assert!(host.visible_labels().iter().any(|l| l == "4/4 · 32家"));

    // Classic <= 8 player match: pager automatically hides!
    host.set_combatants(8);
    module.begin_frame();
    module.render(&mut host, 1.0 / 60.0, 0.0).expect("8-player render");
    assert!(
        !host.nodes[&prev_btn].visible && !host.nodes[&next_btn].visible,
        "pager buttons must auto-hide when <= 8 players"
    );
    let labels_8 = host.visible_labels();
    assert!(labels_8.iter().any(|l| l.starts_with("AI8·")));
    assert!(!labels_8.iter().any(|l| l.contains("/1")));

    // ---- Top-right HUD round countdown + bottom-right augment timer checks ----
    // 1. Next round countdown lives cleanly inside the top-right HUD (`Hold == 2`), NOT bottom-right!
    assert!(
        host.nodes.values().any(|n| n.visible
            && n.hold == 2
            && n.label.starts_with("白银→黄金→棱彩→棱彩 · 第 2 轮 ")),
        "next round countdown must live in top-right HUD, got {:?}",
        host.visible_labels()
    );
    assert!(
        !host
            .nodes
            .values()
            .any(|n| n.visible && n.hold == 8 && n.label.contains("第 2 轮")),
        "next round countdown must NOT appear in bottom-right stack"
    );

    // 2. While G06 Iron Curtain is unused (`iron_next == 0`), NO iron countdown row is shown!
    assert!(
        !host
            .nodes
            .values()
            .any(|n| n.visible && n.label.contains("紧急铁幕")),
        "unused G06 Iron Curtain must NOT show a ticking countdown"
    );

    // 3. Once G06 is used (`iron_next > frame`), `紧急铁幕支援  MM:SS` appears in BottomRight;
    //    and when enemy/allied native superweapon timers exist (reported via `HexNativeSw`),
    //    Hextech augment timers shift cleanly ABOVE them even when `client_find` returns 0!
    host.iron_next = i64::from(host.frame + 3600); // 04:00 remaining
    host.global_native_sw_timers = 0;
    module.begin_frame();
    module.render(&mut host, 1.0 / 60.0, 0.0).expect("base iron render");
    let base_iron_y = host
        .nodes
        .values()
        .find(|n| n.visible && n.hold == 8 && n.backdrop == 1 && n.label == "紧急铁幕支援  04:00")
        .expect("recharging G06 Iron Curtain countdown must render in BottomRight")
        .y;

    host.global_native_sw_timers = 2; // e.g. 2 enemy Iron Curtains/Nukes (invisible to client_find!)
    host.native_super_timers = 0;
    module.begin_frame();
    module.render(&mut host, 1.0 / 60.0, 0.0).expect("timer shift render");

    let shifted_iron = host
        .nodes
        .values()
        .find(|n| n.visible && n.hold == 8 && n.label == "紧急铁幕支援  04:00")
        .expect("recharging G06 Iron Curtain countdown still visible above enemy supers");
    assert_eq!(
        shifted_iron.y,
        base_iron_y + 2 * 19 + 4,
        "Hextech timers must shift cleanly above enemy/allied native superweapons via HexNativeSw"
    );
    assert_eq!(shifted_iron.x, 171, "flush with native superweapon timer right margin");
}

fn send_event_and_render(module: &mut ClientModule, host: &mut MockClientHost, ev: ClientEvent) {
    module.begin_frame();
    module.events(host, &[ev]).expect("client_on_events");
    module.render(host, 1.0 / 60.0, 0.0).expect("client_on_render");
}

#[test]
fn ui_wasm_click_enemy_pops_hex_icons_and_hover_shows_details() {
    let bytes = std::fs::read(mod_dir().join("ui.wasm")).expect("read compiled ui.wasm");
    let mut module =
        ClientModule::load(&bytes, Limits::MOD, CLIENT_FRAME_BUDGET).expect("load ui.wasm");
    let mut host = MockClientHost::new(32);

    // Give AI12 (index 2 + 11 = 13 in host.houses: Neutral, Special, self, AI2..AI12)
    // 3 distinct augments across Silver / Gold / Prismatic.
    let ai12_house = host.houses[2 + 11].handle;
    host.houses[2 + 11].picked = pack_picked([
        id::S01_WAR_BONDS,
        id::G04_REACTIVE_ARMOR,
        id::P10_IRON_TIDE,
        0,
        id::P24_CHAIN_DETONATION,
        0,
    ]);

    module.init(&mut host).expect("client_init");
    module.start(&mut host).expect("client_on_start");
    module.begin_frame();
    module.render(&mut host, 1.0 / 60.0, 0.0).expect("initial render");

    // 1. Nothing selected -> Target Inspector stays hidden.
    assert!(!host.visible_labels().iter().any(|l| l.starts_with("目标 · ")));

    // 2. Selecting own unit -> Target Inspector stays hidden.
    host.selected_unit = Some((1001, host.viewer));
    send_event_and_render(
        &mut module,
        &mut host,
        ClientEvent {
            kind: 5, // SelectionChanged
            source: Source::Mod,
            reference: 0,
            id: -1,
            value: 0,
            data: Vec::new(),
        },
    );
    assert!(!host.visible_labels().iter().any(|l| l.starts_with("目标 · ")));

    // 3. Clicking an AI12 enemy unit -> bottom-center Target Inspector pops up with 4 hex slots!
    host.selected_unit = Some((2002, ai12_house));
    send_event_and_render(
        &mut module,
        &mut host,
        ClientEvent {
            kind: 5, // SelectionChanged
            source: Source::Mod,
            reference: 0,
            id: -1,
            value: 0,
            data: Vec::new(),
        },
    );
    let labels = host.visible_labels();
    assert!(
        labels.iter().any(|l| l.starts_with("目标 · AI12·") && l.ends_with("[敌]")),
        "expected Target Inspector header for AI12, got {labels:?}"
    );
    assert!(labels.iter().any(|l| l == "悬停图标查看海克斯详情"));

    // Locate the 2nd Target Inspector medallion (`Hold == 7`, `x == -84`, Gold frame for G04)
    // and verify the 5th medallion (`x == 84`, Prismatic frame for P24) is also visible.
    assert!(
        host.nodes
            .values()
            .any(|n| n.visible && n.hold == 7 && n.x == 84 && n.art == "hex_slot_prism.png"),
        "Target Inspector 5th medallion (slot 4) must be visible in 6-slot layout"
    );
    let slot1_node = host
        .nodes
        .iter()
        .find(|(_, n)| {
            n.visible && n.hold == 7 && n.x == -84 && n.art == "hex_slot_gold.png"
        })
        .map(|(&h, _)| h)
        .expect("Target Inspector slot 1 Gold medallion must be visible");

    // 4. Hover slot 1 -> Target tooltip pops up right above with full G04 details!
    send_event_and_render(
        &mut module,
        &mut host,
        ClientEvent {
            kind: 1, // Hover enter
            source: Source::Mod,
            reference: slot1_node,
            id: -1,
            value: 1,
            data: Vec::new(),
        },
    );
    let hov_labels = host.visible_labels();
    assert!(
        hov_labels.iter().any(|l| l == "尖刺装甲"),
        "hovering slot 1 must display G04 name, got {hov_labels:?}"
    );
    assert!(
        hov_labels
            .iter()
            .any(|l| l.contains("AI12") && l.contains("黄金") && l.contains("反伤")),
        "hover tooltip tag must include owner, tier and tag: {hov_labels:?}"
    );
    assert!(
        hov_labels
            .iter()
            .any(|l| l.contains("护甲永久 +20%")),
        "hover tooltip must show full description"
    );

    // 5. Mouse leaves slot 1 -> detail tooltip hides while medallions stay visible.
    send_event_and_render(
        &mut module,
        &mut host,
        ClientEvent {
            kind: 1, // Hover leave
            source: Source::Mod,
            reference: slot1_node,
            id: -1,
            value: 0,
            data: Vec::new(),
        },
    );
    assert!(!host.visible_labels().iter().any(|l| l == "尖刺装甲"));
    assert!(host.visible_labels().iter().any(|l| l.starts_with("目标 · AI12·")));

    // 6. Click empty ground (deselect) -> Target Inspector hides cleanly.
    host.selected_unit = None;
    send_event_and_render(
        &mut module,
        &mut host,
        ClientEvent {
            kind: 5, // SelectionChanged
            source: Source::Mod,
            reference: 0,
            id: -1,
            value: 0,
            data: Vec::new(),
        },
    );
    assert!(!host.visible_labels().iter().any(|l| l.starts_with("目标 · ")));
}
