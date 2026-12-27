//! Shared real-engine test harness for Hextech Protocol v1.0.
//!
//! Runs the compiled `mod/rules.wasm` inside `vera20k-headless` against retail
//! Red Alert 2: Yuri's Revenge rules and maps (no mocks, no stubs).

#![allow(dead_code)]

use std::path::{Path, PathBuf};

use hextech_data::msg;
use vera20k_headless::headless_scenario::{HeadlessScenario, load_with_mod_folder};
use vera20k_map::rules::tiberium_type::TiberiumTypeId;
use vera20k_rules::rules::terrain_rules::LandType;
use vera20k_sim::sim::combat::{EntityDamageEvent, RAD_NO_ATTACKER, ReceiverCallFlags};
use vera20k_sim::sim::command::CommandEnvelope;
use vera20k_sim::sim::ext_state::{ModuleEvent, ModuleSource};
use vera20k_sim::sim::ext_state::client_outbox::take_client_outbox;
use vera20k_sim::sim::ext_state::modifiers::{ModifierStore, Stat};
use vera20k_sim::sim::ext_state::vars::Holder;
use vera20k_sim::sim::intern::InternedId;
use vera20k_sim::sim::miner::{CargoBale, ResourceType};
use vera20k_sim::sim::world::FrameEffects;
use vera20k_skirmish_launch::skirmish_launch::{
    AiDifficulty, BATTLE_MODE_ID, LaunchCountry, LaunchHumanRole, LaunchStartPosition, LaunchTeam,
    SkirmishAiSlot, SkirmishHumanSlot, SkirmishLaunchMode, SkirmishLaunchOptions,
    SkirmishLaunchSession, SkirmishLocalSlot,
};

pub const MAP_LAND: &str = "XMP03T4.MAP";
pub const MAP_WATER: &str = "XMP02T2.MAP";
pub const FIXED_ONE: i64 = 65536;

pub fn retail_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("RA2_DIR") {
        let p = PathBuf::from(dir);
        if p.exists() {
            return p;
        }
    }
    PathBuf::from("/Users/lixueming/Desktop/Ra2Game412")
}

pub fn mod_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../mod")
}

pub struct Match {
    pub scene: HeadlessScenario,
    pub human: InternedId,
    pub human_idx: usize,
    pub enemy: InternedId,
    pub enemy_idx: usize,
}

pub fn load_match(human_country: LaunchCountry, enemy_country: LaunchCountry, map: &str, seed: u32) -> Match {
    let mut opts = SkirmishLaunchOptions::default();
    opts.unit_count = 0;
    load_match_opts(human_country, enemy_country, map, seed, opts)
}

pub fn load_match_opts(
    human_country: LaunchCountry,
    enemy_country: LaunchCountry,
    map: &str,
    seed: u32,
    opts: SkirmishLaunchOptions,
) -> Match {
    let session = SkirmishLaunchSession::from_rows(
        SkirmishLaunchMode::stock(BATTLE_MODE_ID).expect("stock Battle row"),
        Some(map.to_string()),
        vec![SkirmishHumanSlot {
            raw_slot_index: Some(0),
            name: "Player".to_string(),
            slot: SkirmishLocalSlot {
                country: human_country,
                country_random: false,
                color_index: 0,
                color_random: false,
                start_position: LaunchStartPosition::Auto,
                team: LaunchTeam::None,
            },
            role: LaunchHumanRole::from_observer(false),
        }],
        0,
        vec![SkirmishAiSlot {
            raw_slot_index: 1,
            country: enemy_country,
            country_random: false,
            color_index: 1,
            color_random: false,
            start_position: LaunchStartPosition::Auto,
            team: LaunchTeam::None,
            difficulty: AiDifficulty::Easy,
        }],
        opts,
    );

    let mut scene = load_with_mod_folder(&retail_dir(), map, seed, session, &mod_dir())
        .expect("load retail scenario with Hextech mod");

    // Advance 2 ticks so `on_scenario_start` runs and initializes houses/triggers.
    scene.tick();
    scene.tick();

    let human = scene.sim().interner().get("Player").expect("Player house");
    let enemy = scene.sim().interner().get("Computer1").expect("Computer1 house");
    let human_idx = scene.sim().houses().index_of(human).expect("Player index");
    let enemy_idx = scene.sim().houses().index_of(enemy).expect("Enemy index");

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

impl Match {
    pub fn tick(&mut self) {
        self.scene.tick();
        self.assert_no_fault();
    }

    pub fn tick_n(&mut self, n: usize) {
        for _ in 0..n {
            self.scene.tick();
        }
        self.assert_no_fault();
    }

    pub fn assert_no_fault(&self) {
        let status = self.scene.sim().ext_modules().status();
        assert!(!status.is_empty(), "Hextech rules.wasm must be installed");
        for (source, fault) in status {
            assert!(
                fault.is_none(),
                "ext module {source:?} faulted: {fault:?}"
            );
        }
    }

    pub fn send_mod_msg(&mut self, payload: &[u8]) {
        let sim = &mut self.scene.runtime.simulation;
        let record = sim
            .encode_module_message_record(self.human, 0, payload)
            .expect("encode mod message");
        let tick = sim.session().tick();
        sim.queue_command(CommandEnvelope::synchronized(record, tick));
        // Advance enough frames for command latency + delivery + same-frame flush.
        self.tick_n(4);
    }

    /// Grants `aug_id` directly to `target_house_idx` via single-player `OP_DEBUG_GRANT`.
    pub fn grant(&mut self, target_house_idx: usize, aug_id: u8) {
        self.send_mod_msg(&[msg::OP_DEBUG_GRANT, target_house_idx as u8, aug_id]);
    }

    pub fn grant_human(&mut self, aug_id: u8) {
        self.grant(self.human_idx, aug_id);
    }

    pub fn grant_enemy(&mut self, aug_id: u8) {
        self.grant(self.enemy_idx, aug_id);
    }

    pub fn trigger_round(&mut self, tier_override: u8) {
        self.send_mod_msg(&[msg::OP_DEBUG_TRIGGER_ROUND, tier_override, 0]);
    }

    pub fn credits(&self, house: InternedId) -> i32 {
        self.scene
            .sim()
            .houses()
            .get(&house)
            .expect("house")
            .economy()
            .available_money()
    }

    pub fn set_credits(&mut self, house: InternedId, amount: i32) {
        self.scene
            .runtime
            .simulation
            .houses_mut_for_test()
            .get_mut(&house)
            .expect("house")
            .economy_mut()
            .set_credits_for_test(amount);
    }

    pub fn house_build_time(&self, house_idx: usize) -> f64 {
        ModifierStore::house_build_time(self.scene.sim().houses(), house_idx) as f64 / FIXED_ONE as f64
    }

    pub fn power_totals(&self, house: InternedId) -> (i32, i32) {
        self.scene
            .sim()
            .power_states()
            .get(&house)
            .map_or((0, 0), |p| p.effective_totals())
    }

    pub fn house_var(&self, house_idx: usize, name: &str) -> i64 {
        let vars = self.scene.sim().ext_modules().vars();
        let var_id = vars
            .find(ModuleSource::Mod, name)
            .unwrap_or_else(|| panic!("declared HouseVar {name} not found"));
        vars.read(var_id, Some(Holder::House(house_idx as u32))).0
    }

    pub fn global_var(&self, name: &str) -> i64 {
        let vars = self.scene.sim().ext_modules().vars();
        let var_id = vars
            .find(ModuleSource::Mod, name)
            .unwrap_or_else(|| panic!("declared GlobalVar {name} not found"));
        vars.read(var_id, Some(Holder::Global)).0
    }

    pub fn stat_f64(&self, id: u64, stat: Stat) -> f64 {
        self.scene
            .sim()
            .entities()
            .get(id)
            .expect("entity alive")
            .effective_stat(stat) as f64
            / FIXED_ONE as f64
    }

    pub fn stat_i64(&self, id: u64, stat: Stat) -> i64 {
        self.scene
            .sim()
            .entities()
            .get(id)
            .expect("entity alive")
            .effective_stat(stat)
    }

    pub fn health(&self, id: u64) -> Option<i32> {
        self.scene.sim().entities().health(id).map(|h| h.current())
    }

    pub fn is_alive(&self, id: u64) -> bool {
        self.scene.sim().entities().is_object_alive(id)
            && self
                .scene
                .sim()
                .entities()
                .health(id)
                .is_some_and(|h| h.current() > 0)
    }

    pub fn set_health(&mut self, id: u64, hp: i32) {
        self.scene
            .runtime
            .simulation
            .entities_mut_for_test()
            .health_mut_for_test(id)
            .expect("entity health")
            .set_for_test(hp);
    }

    pub fn rank(&self, id: u64) -> u8 {
        let e = self.scene.sim().entities().get(id).expect("entity");
        match e.veterancy.rank_kind() {
            vera20k_sim::sim::combat::veterancy::VeterancyRank::Rookie => 0,
            vera20k_sim::sim::combat::veterancy::VeterancyRank::Veteran => 1,
            vera20k_sim::sim::combat::veterancy::VeterancyRank::Elite => 2,
        }
    }

    pub fn owner(&self, id: u64) -> Option<InternedId> {
        self.scene.sim().entities().get(id).map(|e| e.owner())
    }

    pub fn type_name(&self, id: u64) -> Option<String> {
        let sim = self.scene.sim();
        let e = sim.entities().get(id)?;
        Some(sim.interner().resolve(e.type_ref()).to_string())
    }

    pub fn count_type(&self, house: InternedId, type_id: &str) -> usize {
        let sim = self.scene.sim();
        sim.entities()
            .iter_sorted()
            .filter(|&(id, e)| {
                e.owner() == house
                    && sim.entities().is_object_alive(id)
                    && sim.entities().health(id).is_some_and(|h| h.current() > 0)
                    && sim.interner().resolve(e.type_ref()).eq_ignore_ascii_case(type_id)
            })
            .count()
    }

    pub fn entities_of_type(&self, house: InternedId, type_id: &str) -> Vec<u64> {
        let sim = self.scene.sim();
        sim.entities()
            .iter_sorted()
            .filter(|&(id, e)| {
                e.owner() == house
                    && sim.entities().is_object_alive(id)
                    && sim.entities().health(id).is_some_and(|h| h.current() > 0)
                    && sim.interner().resolve(e.type_ref()).eq_ignore_ascii_case(type_id)
            })
            .map(|(id, _)| id)
            .collect()
    }

    pub fn base_cell(&self, house: InternedId) -> (u16, u16) {
        let sim = self.scene.sim();
        for (id, e) in sim.entities().iter_sorted() {
            if e.owner() == house && sim.entities().is_object_alive(id) {
                return (e.position.rx(), e.position.ry());
            }
        }
        (40, 40)
    }

    /// Finds `count` distinct clear, unoccupied land cells near `center` (within ring `2..=18`).
    pub fn find_free_land_cells(&self, center: (u16, u16), count: usize) -> Vec<(u16, u16)> {
        let sim = self.scene.sim();
        let terrain = sim.resolved_terrain().expect("resolved terrain");
        let mut out = Vec::new();
        for r in 2..=22i32 {
            for dx in -r..=r {
                for dy in -r..=r {
                    if dx.abs() != r && dy.abs() != r {
                        continue;
                    }
                    let nx = i32::from(center.0) + dx;
                    let ny = i32::from(center.1) + dy;
                    if nx < 4 || ny < 4 || nx >= terrain.width() as i32 - 4 || ny >= terrain.height() as i32 - 4 {
                        continue;
                    }
                    let (ux, uy) = (nx as u16, ny as u16);
                    let Some(cell) = terrain.cell(ux, uy) else { continue };
                    if cell.land_type != LandType::Clear.as_index() && cell.land_type != LandType::Road.as_index() {
                        continue;
                    }
                    if sim.terrain_objects().cell_index().contains_key(&(ux, uy)) {
                        continue;
                    }
                    let occupied = sim.entities().iter_sorted().any(|(id, e)| {
                        sim.entities().is_object_alive(id)
                            && (i32::from(e.position.rx()) - nx).abs() <= 1
                            && (i32::from(e.position.ry()) - ny).abs() <= 1
                    });
                    if occupied {
                        continue;
                    }
                    if out.iter().any(|&(ox, oy): &(u16, u16)| {
                        (i32::from(ox) - nx).abs() <= 1 && (i32::from(oy) - ny).abs() <= 1
                    }) {
                        continue;
                    }
                    out.push((ux, uy));
                    if out.len() >= count {
                        return out;
                    }
                }
            }
        }
        out
    }

    /// Finds an open water patch (at least 4x4 water cells) on the map for shipyard/naval tests.
    pub fn find_water_patch(&self) -> Option<(u16, u16)> {
        let sim = self.scene.sim();
        let terrain = sim.resolved_terrain()?;
        let w = terrain.width();
        let h = terrain.height();
        for y in 8..h.saturating_sub(8) {
            for x in 8..w.saturating_sub(8) {
                let mut all_water = true;
                for dy in -2i32..=3 {
                    for dx in -2i32..=3 {
                        let cx = (i32::from(x) + dx) as u16;
                        let cy = (i32::from(y) + dy) as u16;
                        let is_w = terrain
                            .cell(cx, cy)
                            .is_some_and(|c| c.land_type == LandType::Water.as_index());
                        if !is_w {
                            all_water = false;
                            break;
                        }
                    }
                    if !all_water {
                        break;
                    }
                }
                if all_water {
                    return Some((x, y));
                }
            }
        }
        None
    }

    pub fn spawn(&mut self, type_id: &str, owner: InternedId, cell: (u16, u16)) -> u64 {
        let owner_name = self.scene.sim().interner().resolve(owner).to_string();
        let runtime = &mut self.scene.runtime;
        let rules = &runtime.resources.rules;
        runtime
            .simulation
            .spawn_object(type_id, owner_name.as_str(), cell.0, cell.1, 0, rules)
            .unwrap_or_else(|| panic!("failed to spawn {type_id} at {cell:?}"))
    }

    /// Spawns `type_id` on the nearest engine-accepted cell around `center` (works for
    /// 1x1 units as well as large multi-cell buildings like `GAWEAP` 5x3 / `GAREFN` 4x3).
    pub fn spawn_near(&mut self, type_id: &str, owner: InternedId, center: (u16, u16)) -> u64 {
        let owner_name = self.scene.sim().interner().resolve(owner).to_string();
        let (w, h) = {
            let t = self.scene.sim().resolved_terrain().expect("terrain");
            (t.width() as i32, t.height() as i32)
        };
        let runtime = &mut self.scene.runtime;
        let rules = &runtime.resources.rules;
        for r in 0..=32i32 {
            for dx in -r..=r {
                for dy in -r..=r {
                    if r > 0 && dx.abs() != r && dy.abs() != r {
                        continue;
                    }
                    let nx = i32::from(center.0) + dx;
                    let ny = i32::from(center.1) + dy;
                    if nx < 4 || ny < 4 || nx >= w - 4 || ny >= h - 4 {
                        continue;
                    }
                    if let Some(id) = runtime.simulation.spawn_object(
                        type_id,
                        owner_name.as_str(),
                        nx as u16,
                        ny as u16,
                        0,
                        rules,
                    ) {
                        return id;
                    }
                }
            }
        }
        panic!("failed to spawn {type_id} anywhere near {center:?}");
    }

    /// Spawns a naval building (e.g. `GAYARD`/`NAYARD`/`YAYARD`) on the first open water
    /// footprint accepted by the engine on the current map.
    pub fn spawn_water_building(&mut self, type_id: &str, owner: InternedId) -> u64 {
        let owner_name = self.scene.sim().interner().resolve(owner).to_string();
        let water_cells: Vec<(u16, u16)> = {
            let sim = self.scene.sim();
            let terrain = sim.resolved_terrain().expect("terrain");
            let mut v = Vec::new();
            for y in 6..terrain.height().saturating_sub(6) {
                for x in 6..terrain.width().saturating_sub(6) {
                    if terrain
                        .cell(x, y)
                        .is_some_and(|c| c.land_type == LandType::Water.as_index())
                    {
                        v.push((x, y));
                    }
                }
            }
            v
        };
        let runtime = &mut self.scene.runtime;
        let rules = &runtime.resources.rules;
        for (x, y) in water_cells {
            if let Some(id) = runtime
                .simulation
                .spawn_object(type_id, owner_name.as_str(), x, y, 0, rules)
            {
                return id;
            }
        }
        panic!("failed to spawn water building {type_id} on map");
    }

    /// Spawns a unit as if exited from `factory_id` (emits real `ModuleEvent::birth(id, Some(factory_id))`
    /// identically to VERA20k's `factory_ai.rs` / `per_factory.rs` production exit!).
    pub fn spawn_from_factory(&mut self, type_id: &str, owner: InternedId, factory_id: u64) -> u64 {
        let center = self
            .scene
            .sim()
            .entities()
            .get(factory_id)
            .map(|e| (e.position.rx(), e.position.ry()))
            .unwrap_or_else(|| self.base_cell(owner));
        let id = self.spawn_near(type_id, owner, center);
        {
            let runtime = &mut self.scene.runtime;
            let rules = &runtime.resources.rules;
            runtime.simulation.raise_module_event(
                rules,
                &mut FrameEffects::default(),
                ModuleEvent::birth(id, Some(factory_id)),
            );
        }
        self.tick_n(3);
        id
    }

    pub fn deal_damage(
        &mut self,
        target: u64,
        damage: i32,
        attacker: Option<u64>,
        warhead: &str,
    ) {
        let runtime = &mut self.scene.runtime;
        let rules = &runtime.resources.rules;
        let wh = runtime.simulation.interner_mut_for_test().intern(warhead);
        let attacker_owner = attacker.and_then(|a| runtime.simulation.entities().get(a).map(|e| e.owner()));
        let event = EntityDamageEvent::direct_receiver(
            target,
            damage,
            0,
            attacker.unwrap_or(RAD_NO_ATTACKER),
            attacker_owner,
            wh,
            ReceiverCallFlags {
                ignore_defenses: false,
                arg6: false,
            },
        );
        runtime.simulation.commit_direct_damage_receiver(
            rules,
            Some(rules.overlay_registry()),
            event,
            &mut FrameEffects::default(),
        );
    }

    pub fn set_miner_bales(&mut self, miner_id: u64, count: usize) {
        let miner = self
            .scene
            .runtime
            .simulation
            .miner_record_mut_for_test(miner_id)
            .expect("miner record");
        let bale = CargoBale {
            tiberium_type: TiberiumTypeId(0),
            resource_type: ResourceType::Ore,
            value: 25,
        };
        miner.set_cargo_for_test(vec![bale; count]);
    }

    pub fn set_slave_bales(&mut self, slave_id: u64, count: usize) {
        let bale = CargoBale {
            tiberium_type: TiberiumTypeId(0),
            resource_type: ResourceType::Ore,
            value: 25,
        };
        let entity = self
            .scene
            .runtime
            .simulation
            .entities_mut_for_test()
            .get_mut(slave_id)
            .expect("slave entity");
        let owner = entity.seldom.slave.owner();
        entity.set_slave_for_test(vera20k_sim::sim::slave_manager::SlaveLink::for_test(
            owner,
            vec![bale; count],
        ));
    }

    pub fn take_notifies(&mut self) -> Vec<(i64, i32, Vec<u8>)> {
        let outbox = take_client_outbox(self.scene.runtime.simulation.ext_modules_mut());
        outbox
            .notifies
            .into_iter()
            .map(|n| (n.to, n.id, n.data))
            .collect()
    }

    pub fn has_superweapon(&self, house: InternedId, sw_name: &str) -> bool {
        let sim = self.scene.sim();
        let Some(sw_id) = sim.interner().get(sw_name) else {
            return false;
        };
        sim.super_weapon_store()
            .get(&house)
            .and_then(|map| map.get(&sw_id))
            .is_some_and(|inst| inst.is_active())
    }

    pub fn superweapon_charge_ticks(&self, house: InternedId, sw_name: &str) -> i32 {
        let sim = self.scene.sim();
        let Some(sw_id) = sim.interner().get(sw_name) else {
            return 0;
        };
        sim.super_weapon_store()
            .get(&house)
            .and_then(|map| map.get(&sw_id))
            .map_or(0, |inst| inst.charge_remaining(sim.session().binary_frame() as i32))
    }
}

pub fn assert_approx(actual: f64, expected: f64, tol: f64, label: &str) {
    assert!(
        (actual - expected).abs() <= tol,
        "{label}: expected ~{expected:.3} (±{tol:.3}), got {actual:.3}"
    );
}
