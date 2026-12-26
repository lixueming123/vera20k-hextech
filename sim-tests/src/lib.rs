//! End-to-end VERA20k engine integration tests for Hextech Protocol v1.0.
//!
//! Loads the real compiled `mod/rules.wasm` and `mod/ui.wasm` into VERA20k's
//! deterministic headless simulation engine against retail Red Alert 2: Yuri's Revenge
//! rules/maps and verifies every single one of the 61 augments (`S01`–`S17`,
//! `G01`–`G22`, `P01`–`P22`).

#[cfg(test)]
mod harness;
#[cfg(test)]
mod tests_silver;
#[cfg(test)]
mod tests_gold;
#[cfg(test)]
mod tests_prismatic;
#[cfg(test)]
mod tests_stress;

#[cfg(test)]
#[test]
fn all_61_augments_are_accounted_for_in_sim_test_suite() {
    use hextech_data::{AUGMENTS, id};
    const COVERED: &[u8] = &[
        // Silver (17)
        id::S01_WAR_BONDS,
        id::S02_RAPID_ENGINEERING,
        id::S03_ELITE_DRAFT,
        id::S04_IRON_BASTION,
        id::S05_RECON_COMMAND,
        id::S06_BLITZ_MARCH,
        id::S07_LONG_BARRELS,
        id::S08_FIELD_SALVAGE,
        id::S09_JEWELED_ROUNDS,
        id::S10_DICE_MANIAC,
        id::S11_FIELD_REPAIR,
        id::S12_VEIN_RESONANCE,
        id::S13_OVERLOAD_GRID,
        id::S14_WAR_INSURANCE,
        id::S15_FORTIFY_POSITION,
        id::S16_BULK_ORDER,
        id::S17_QUEST_TYCOON,
        // Gold (22)
        id::G01_BLOOD_BOUNTY,
        id::G02_RAD_MARTYRDOM,
        id::G03_GHOST_ARMOR,
        id::G04_REACTIVE_ARMOR,
        id::G05_SWARM_DOCTRINE,
        id::G06_IRON_SUPPORT,
        id::G07_OVERCLOCK_LOADER,
        id::G08_ELITE_PARADROP,
        id::G09_AIR_SUPREMACY,
        id::G10_GIANT_SLAYER,
        id::G11_VETERAN_CRADLE,
        id::G12_ARMOR_PIERCER,
        id::G13_WOLF_PACK,
        id::G14_COUNTER_PROTOCOL,
        id::G15_IRON_CHARGE,
        id::G16_LAST_STAND,
        id::G17_ALCHEMY_TRANSMUTE,
        id::G18_QUEST_SLAYER,
        id::G19_NAVAL_SUPREMACY,
        id::G20_TESLA_PARALYSIS,
        id::G21_IFV_ARMOR,
        id::G22_BONE_FORGE,
        // Prismatic (22)
        id::P01_GLASS_CANNON,
        id::P02_DOUBLE_SALVO,
        id::P03_SECOND_WIND,
        id::P04_ORBITAL_STRIKE,
        id::P05_CHRONO_VANGUARD,
        id::P06_DRONE_INFECTION,
        id::P07_BERSERKER_BLOOD,
        id::P08_ARMS_RACE,
        id::P09_PSYCHIC_OVERCLOCK,
        id::P10_IRON_TIDE,
        id::P11_PRISM_MATRIX,
        id::P12_KILL_FRENZY,
        id::P13_THE_COLLECTOR,
        id::P14_SECRET_PROTOCOL,
        id::P15_ENCORE_DRAFT,
        id::P16_QUANTUM_CLONE,
        id::P17_COLOSSUS_FRAME,
        id::P18_MICRO_DODGE,
        id::P19_CHAIN_LIGHTNING,
        id::P20_IRON_HIVE,
        id::P21_STASIS_FIELD,
        id::P22_BACK_TO_BASICS,
    ];
    assert_eq!(COVERED.len(), AUGMENTS.len(), "every augment must be in sim-tests");
    for def in &AUGMENTS {
        assert!(
            COVERED.contains(&def.id),
            "augment #{} ({}) missing from sim-tests coverage list",
            def.id,
            def.name
        );
    }
}
