//! Rules-stage INI setup (`on_rules`) for Hextech Protocol v1.0:
//! - `P09_PSYCHIC_OVERCLOCK`: clones `YURI` -> `YURI2`, `YURIPR` -> `YURIPR2`,
//!   `YAPSYT` -> `YAPSYT2`, `MIND` -> `MIND2` with doubled mind-control capacity
//!   and raises `[CombatDamage] OverloadCount` for clean 6-safe-captive `MIND2`.
//! - `S13_OVERLOAD_GRID`: clones `GAPOWR` -> `GAPOWR2`, `NAPOWR` -> `NAPOWR2`,
//!   `NANRCT` -> `NANRCT2`, `YAPOWR` -> `YAPOWR2` with 1.5x `Power` (and 1.5x
//!   `ExtraPower` for Bio-Reactor) and appends all 4 to `[General] PrerequisitePower`.
//! - Custom warheads: `HexReflectWH` (`G04`), `HexOrbitalWH` (`P04`),
//!   `HexRadDeathWH` (`G02`), `HexChainWH` (`P19`).

use hextech_data::Line;
use vera20k_sdk::ini;
use vera20k_sdk::prelude::*;

pub const YURI2_TYPE: &str = "YURI2";
pub const YURIPR2_TYPE: &str = "YURIPR2";
pub const MIND2_TYPE: &str = "MIND2";
pub const YAPSYT2_TYPE: &str = "YAPSYT2";

/// 1.5x Power Output clones for `S13_OVERLOAD_GRID`.
pub const GAPOWR2_TYPE: &str = "GAPOWR2";
pub const NAPOWR2_TYPE: &str = "NAPOWR2";
pub const NANRCT2_TYPE: &str = "NANRCT2";
pub const YAPOWR2_TYPE: &str = "YAPOWR2";

/// Dedicated reflection warhead for `G04_REACTIVE_ARMOR`.
pub const HEX_REFLECT_WH: &str = "HexReflectWH";
/// Dedicated precision anti-army orbital strike warhead for `P04_ORBITAL_STRIKE`.
pub const HEX_ORBITAL_WH: &str = "HexOrbitalWH";
/// Dedicated enemy-only radiation martyrdom warhead for `G02_RAD_MARTYRDOM`.
pub const HEX_RAD_DEATH_WH: &str = "HexRadDeathWH";
/// Dedicated chain-lightning warhead for `P19_CHAIN_LIGHTNING` (skips crits/reflect/re-chain).
pub const HEX_CHAIN_WH: &str = "HexChainWH";

/// Fast ROF cap for doubled multi-target mind-control weapons.
const FAST_MC_ROF_CAP: i64 = 15;

const INFANTRY_KEYS: &[&str] = &[
    "UIName",
    "Name",
    "Category",
    "Prerequisite",
    "Secondary",
    "EliteSecondary",
    "LeadershipRating",
    "CrushSound",
    "CreateSound",
    "MoveSound",
    "Deployer",
    "DeployFire",
    "DeployFireWeapon",
    "DeployTime",
    "UndeployDelay",
    "DeployedCrushable",
    "DeploySound",
    "UndeploySound",
    "VoiceDeploy",
    "OpenTransportWeapon",
    "IFVMode",
    "CanDisguise",
    "DetectDisguise",
    "C4",
    "Crushable",
    "Strength",
    "Armor",
    "Sight",
    "Speed",
    "SpeedType",
    "Owner",
    "Cost",
    "Soylent",
    "Points",
    "Pip",
    "PipScale",
    "PipWrap",
    "PixelSelectionBracketDelta",
    "VoiceSelect",
    "VoiceMove",
    "VoiceAttack",
    "VoiceFeedback",
    "VoiceSpecialAttack",
    "DieSound",
    "Locomotor",
    "PhysicalSize",
    "Size",
    "MovementZone",
    "ThreatPosed",
    "SpecialThreatValue",
    "TypeImmune",
    "Unnatural",
    "TiberiumProof",
    "ImmuneToVeins",
    "ImmuneToPsionics",
    "ImmuneToPsionicWeapons",
    "ImmuneToRadiation",
    "PsychicDetectionRadius",
    "Fraidycat",
    "Fearless",
    "NotHuman",
    "Bombable",
    "Trainable",
    "SelfHealing",
    "VeteranAbilities",
    "EliteAbilities",
    "AllowedToStartInMultiplayer",
    "Insignificant",
    "BuildLimit",
    "IsSelectableCombatant",
    "Weight",
    "GuardRange",
    "OccupyPip",
    "Occupier",
    "CanPassiveAquire",
    "CanRetaliate",
    "PreventAttackMove",
    "JumpJet",
    "Accelerates",
    "ManualReload",
    "HasStupidGuardMode",
    "Cloakable",
    "Sensors",
    "SensorsSight",
    "LeptonMindControlOffset",
    "MindControlRingOffset",
    "MindControlRangeLimit",
];

const VEHICLE_KEYS: &[&str] = &[
    "UIName",
    "Name",
    "Category",
    "Prerequisite",
    "Secondary",
    "EliteSecondary",
    "Strength",
    "Armor",
    "Sight",
    "Speed",
    "SpeedType",
    "ROT",
    "Turret",
    "TurretSpins",
    "Owner",
    "Cost",
    "Soylent",
    "Points",
    "Pip",
    "PipScale",
    "PipWrap",
    "PixelSelectionBracketDelta",
    "Crusher",
    "Crushable",
    "CrushSound",
    "OmniCrusher",
    "OmniCrushResistant",
    "VoiceSelect",
    "VoiceMove",
    "VoiceAttack",
    "VoiceFeedback",
    "VoiceSpecialAttack",
    "DieSound",
    "MoveSound",
    "CreateSound",
    "Explosion",
    "MaxDebris",
    "MinDebris",
    "DebrisAnims",
    "DamageParticleSystems",
    "DestroyAnim",
    "NaturalParticleSystem",
    "NaturalParticleLocation",
    "Locomotor",
    "PhysicalSize",
    "Size",
    "Weight",
    "MovementZone",
    "ThreatPosed",
    "SpecialThreatValue",
    "ImmuneToVeins",
    "ImmuneToPsionics",
    "ImmuneToPsionicWeapons",
    "ImmuneToRadiation",
    "Bombable",
    "Warpable",
    "Crewed",
    "Bunkerable",
    "Trainable",
    "SelfHealing",
    "VeteranAbilities",
    "EliteAbilities",
    "AllowedToStartInMultiplayer",
    "Insignificant",
    "IsSelectableCombatant",
    "GuardRange",
    "CanPassiveAquire",
    "CanRetaliate",
    "PreventAttackMove",
    "OpportunityFire",
    "Accelerates",
    "ManualReload",
    "HasStupidGuardMode",
    "TooBigToFitUnderBridge",
    "ZFudgeBridge",
    "ZFudgeCliff",
    "ZFudgeColumn",
    "ZFudgeTunnel",
    "Cloakable",
    "Sensors",
    "SensorsSight",
    "DetectDisguise",
    "LeptonMindControlOffset",
    "MindControlRingOffset",
    "MindControlRangeLimit",
    "RadialFireSegments",
];

const BUILDING_KEYS: &[&str] = &[
    "UIName",
    "Name",
    "Category",
    "BuildCat",
    "Prerequisite",
    "Primary",
    "ElitePrimary",
    "Secondary",
    "EliteSecondary",
    "Strength",
    "Armor",
    "Sight",
    "Owner",
    "Cost",
    "Soylent",
    "Points",
    "Power",
    "ExtraPower",
    "Powered",
    "PoweredSpecial",
    "TogglePower",
    "InfantryAbsorb",
    "UnitAbsorb",
    "Passengers",
    "SizeLimit",
    "OccupyPip",
    "BaseNormal",
    "Adjacent",
    "IsBaseDefense",
    "Capturable",
    "Spyable",
    "Repairable",
    "ClickRepairable",
    "Crewed",
    "Unsellable",
    "BuildLimit",
    "Pip",
    "PipScale",
    "PipWrap",
    "PixelSelectionBracketDelta",
    "ThreatPosed",
    "SpecialThreatValue",
    "ImmuneToPsionics",
    "ImmuneToPsionicWeapons",
    "ImmuneToRadiation",
    "ImmuneToVeins",
    "Bombable",
    "CanC4",
    "LeaveRubble",
    "Explodes",
    "DeathWeapon",
    "DeathWeaponDamageModifier",
    "Trainable",
    "SelfHealing",
    "VeteranAbilities",
    "EliteAbilities",
    "CanPassiveAquire",
    "CanRetaliate",
    "GuardRange",
    "HasStupidGuardMode",
    "SensorArray",
    "Sensors",
    "SensorsSight",
    "DetectDisguise",
    "PsychicDetectionRadius",
    "HasRadialIndicator",
    "ConcentricRadialIndicator",
    "Turret",
    "TurretSpins",
    "TurretAnim",
    "TurretAnimIsVoxel",
    "TurretAnimX",
    "TurretAnimY",
    "TurretAnimZAdjust",
    "TurretAnimYSort",
    "ROT",
    "VoiceSelect",
    "DieSound",
    "WorkingSound",
    "NotWorkingSound",
    "Explosion",
    "MaxDebris",
    "MinDebris",
    "DebrisAnims",
    "DamageParticleSystems",
    "DestroyAnim",
    "NaturalParticleSystem",
    "NaturalParticleLocation",
    "DamageSmokeOffset",
    "DestroySmokeOffset",
    "LeptonMindControlOffset",
    "MindControlRingOffset",
    "MindControlRangeLimit",
    "AIBasePlanningSide",
    "AIBuildThis",
    "AIBuildLimit",
    "ProtectWithWall",
    "NumberImpassableRows",
    "Bib",
    "RevealToAll",
    "DamageReducesReadiness",
    "ReadinessReductionMultiplier",
    "Nominal",
    "Insignificant",
    "AllowedToStartInMultiplayer",
    "DeployFire",
    "DeployFireWeapon",
];

const WEAPON_KEYS: &[&str] = &[
    "Damage",
    "ROF",
    "Range",
    "MinimumRange",
    "Projectile",
    "Speed",
    "Report",
    "Warhead",
    "Anim",
    "Burst",
    "Bright",
    "CellRangefinding",
    "FireOnce",
    "InfiniteMindControl",
    "OmniFire",
    "AreaFire",
    "LimboLaunch",
    "DecloakToFire",
    "LaserInnerColor",
    "LaserOuterColor",
    "LaserOuterSpread",
    "LaserDuration",
    "IsLaser",
    "IsElectricBolt",
    "RadLevel",
    "RevealOnFire",
];

pub fn apply_rules_patches() {
    // Patch land anti-stealth Sensors BEFORE cloning YURI/YURIPR/YAPSYT so
    // P09 overclocked clones (`YURI2`, `YURIPR2`, `YAPSYT2`) inherit them cleanly.
    patch_land_anti_stealth();

    clone_mind_control_techno(
        "InfantryTypes",
        INFANTRY_KEYS,
        "YURI",
        YURI2_TYPE,
        "901",
        "HexMC_Yuri2",
        "HexMC_Yuri2E",
        2,
        Some(FAST_MC_ROF_CAP),
    );
    clone_mind_control_techno(
        "InfantryTypes",
        INFANTRY_KEYS,
        "YURIPR",
        YURIPR2_TYPE,
        "902",
        "HexMC_YuriPr2",
        "HexMC_YuriPr2E",
        2,
        Some(FAST_MC_ROF_CAP),
    );
    clone_mind_control_techno(
        "VehicleTypes",
        VEHICLE_KEYS,
        "MIND",
        MIND2_TYPE,
        "901",
        "HexMC_Mind2",
        "HexMC_Mind2E",
        6,
        None,
    );
    clone_mind_control_techno(
        "BuildingTypes",
        BUILDING_KEYS,
        "YAPSYT",
        YAPSYT2_TYPE,
        "901",
        "HexMC_Tower2",
        "HexMC_Tower2E",
        6,
        Some(FAST_MC_ROF_CAP),
    );
    patch_mastermind_overload_table();

    // S13 Overload Grid: 1.5x Power clones + [General] PrerequisitePower registration.
    let mut added_power = [false; 4];
    let power_specs = [
        ("GAPOWR", GAPOWR2_TYPE, "902"),
        ("NAPOWR", NAPOWR2_TYPE, "903"),
        ("NANRCT", NANRCT2_TYPE, "904"),
        ("YAPOWR", YAPOWR2_TYPE, "905"),
    ];
    for (idx, &(src, dst, slot)) in power_specs.iter().enumerate() {
        added_power[idx] = clone_power_plant(src, dst, slot);
    }
    append_prerequisite_power(&power_specs, &added_power);

    register_reflect_warhead();
    register_orbital_warhead();
    register_rad_death_warhead();
    register_chain_warhead();
}

fn clone_power_plant(src: &str, dst: &str, list_slot: &str) -> bool {
    let mut p_buf = [0u8; 32];
    let Ok(power_str) = Rules::get(src, "Power", &mut p_buf) else {
        return false;
    };
    let Some(base_power) = ini::int(power_str) else {
        return false;
    };
    if base_power <= 0 {
        return false;
    }

    let _ = Rules::set("BuildingTypes", list_slot, dst);

    let mut val_buf = [0u8; 160];
    for &key in BUILDING_KEYS {
        if let Ok(val) = Rules::get(src, key, &mut val_buf) {
            let trimmed = val.trim_ascii();
            if !trimmed.is_empty() {
                let _ = Rules::set(dst, key, trimmed);
            }
        }
    }

    let mut img_buf = [0u8; 64];
    let image = Rules::get(src, "Image", &mut img_buf)
        .ok()
        .map(str::trim_ascii)
        .filter(|v| !v.is_empty())
        .unwrap_or(src);
    let _ = Rules::set(dst, "Image", image);
    let _ = Rules::set(dst, "TechLevel", "-1");

    // 1.5x base power output.
    let boosted = ((base_power * 3 + 1) / 2).max(1) as u32;
    let mut num_buf = [0u8; 16];
    let _ = Rules::set(dst, "Power", format_u32(boosted, &mut num_buf));

    // Also scale Bio-Reactor's `ExtraPower=` per absorbed infantry by 1.5x (100 -> 150).
    let mut ep_buf = [0u8; 32];
    if let Ok(ep_str) = Rules::get(src, "ExtraPower", &mut ep_buf) {
        if let Some(ep) = ini::int(ep_str) {
            if ep > 0 {
                let boosted_ep = ((ep * 3 + 1) / 2).max(1) as u32;
                let mut ep_out = [0u8; 16];
                let _ = Rules::set(dst, "ExtraPower", format_u32(boosted_ep, &mut ep_out));
            }
        }
    }
    true
}

fn append_prerequisite_power(specs: &[(&str, &str, &str); 4], added: &[bool; 4]) {
    let mut existing_buf = [0u8; 256];
    let existing = Rules::get("General", "PrerequisitePower", &mut existing_buf)
        .ok()
        .map(str::trim_ascii)
        .unwrap_or("GAPOWR,NAPOWR,YAPOWR");
    let mut line = Line::<384>::new();
    line.text(existing);
    for (idx, &(_, dst, _)) in specs.iter().enumerate() {
        if !added[idx] {
            continue;
        }
        if !line.as_str().is_empty() {
            line.text(",");
        }
        line.text(dst);
    }
    let _ = Rules::set("General", "PrerequisitePower", line.as_str());
}

fn register_rad_death_warhead() {
    let _ = Rules::set("Warheads", "903", HEX_RAD_DEATH_WH);
    let _ = Rules::set(
        HEX_RAD_DEATH_WH,
        "Verses",
        "100%,100%,100%,85%,80%,75%,25%,25%,25%,0%,0%",
    );
    let _ = Rules::set(HEX_RAD_DEATH_WH, "CellSpread", "0");
    let _ = Rules::set(HEX_RAD_DEATH_WH, "AffectsAllies", "no");
}

fn register_reflect_warhead() {
    let _ = Rules::set("Warheads", "901", HEX_REFLECT_WH);
    let _ = Rules::set(
        HEX_REFLECT_WH,
        "Verses",
        "100%,100%,100%,100%,100%,100%,50%,50%,50%,100%,100%",
    );
    let _ = Rules::set(HEX_REFLECT_WH, "CellSpread", "0");
    let _ = Rules::set(HEX_REFLECT_WH, "AffectsAllies", "no");
}

fn register_orbital_warhead() {
    let _ = Rules::set("Warheads", "902", HEX_ORBITAL_WH);
    let _ = Rules::set(
        HEX_ORBITAL_WH,
        "Verses",
        "100%,100%,100%,90%,85%,80%,15%,15%,15%,0%,0%",
    );
    let _ = Rules::set(HEX_ORBITAL_WH, "CellSpread", "1.8");
    let _ = Rules::set(HEX_ORBITAL_WH, "PercentAtMax", "0.35");
    let _ = Rules::set(HEX_ORBITAL_WH, "Wall", "no");
    let _ = Rules::set(HEX_ORBITAL_WH, "Wood", "no");
    let _ = Rules::set(HEX_ORBITAL_WH, "AffectsAllies", "no");
    let _ = Rules::set(HEX_ORBITAL_WH, "Bright", "yes");
    let _ = Rules::set(HEX_ORBITAL_WH, "Sparky", "yes");
    let _ = Rules::set(HEX_ORBITAL_WH, "AnimList", "EXPLOLB,TWLT070,S_BANG48");
}

fn register_chain_warhead() {
    let _ = Rules::set("Warheads", "904", HEX_CHAIN_WH);
    // 100% vs mobile units (damage already pre-scaled to 50%/25%), 50% vs buildings.
    let _ = Rules::set(
        HEX_CHAIN_WH,
        "Verses",
        "100%,100%,100%,100%,100%,100%,50%,50%,50%,100%,100%",
    );
    let _ = Rules::set(HEX_CHAIN_WH, "CellSpread", "0");
    let _ = Rules::set(HEX_CHAIN_WH, "AffectsAllies", "no");
    let _ = Rules::set(HEX_CHAIN_WH, "Sparky", "yes");
    let _ = Rules::set(HEX_CHAIN_WH, "Bright", "yes");
}

#[allow(clippy::too_many_arguments)]
fn clone_mind_control_techno(
    registry_section: &str,
    keys: &[&str],
    src: &str,
    dst: &str,
    list_slot: &str,
    dst_primary: &str,
    dst_elite_primary: &str,
    target_damage: i64,
    rof_cap: Option<i64>,
) {
    let mut primary_buf = [0u8; 64];
    let Ok(src_primary) = Rules::get(src, "Primary", &mut primary_buf) else {
        return;
    };
    let src_primary = src_primary.trim_ascii();
    if src_primary.is_empty() {
        return;
    }

    let _ = Rules::set(registry_section, list_slot, dst);

    let mut val_buf = [0u8; 160];
    for &key in keys {
        if let Ok(val) = Rules::get(src, key, &mut val_buf) {
            let trimmed = val.trim_ascii();
            if !trimmed.is_empty() {
                let _ = Rules::set(dst, key, trimmed);
            }
        }
    }

    let mut img_buf = [0u8; 64];
    let image = Rules::get(src, "Image", &mut img_buf)
        .ok()
        .map(str::trim_ascii)
        .filter(|v| !v.is_empty())
        .unwrap_or(src);
    let _ = Rules::set(dst, "Image", image);
    let _ = Rules::set(dst, "TechLevel", "-1");
    let _ = Rules::set(dst, "PipScale", "MindControl");

    clone_weapon_mc(src_primary, dst_primary, target_damage, rof_cap);
    let _ = Rules::set(dst, "Primary", dst_primary);

    let mut elite_buf = [0u8; 64];
    if let Ok(src_elite) = Rules::get(src, "ElitePrimary", &mut elite_buf) {
        let src_elite = src_elite.trim_ascii();
        if !src_elite.is_empty() {
            clone_weapon_mc(src_elite, dst_elite_primary, target_damage, rof_cap);
            let _ = Rules::set(dst, "ElitePrimary", dst_elite_primary);
        }
    }
}

fn clone_weapon_mc(src_weapon: &str, dst_weapon: &str, target_damage: i64, rof_cap: Option<i64>) {
    let mut val_buf = [0u8; 160];
    for &key in WEAPON_KEYS {
        if let Ok(val) = Rules::get(src_weapon, key, &mut val_buf) {
            let trimmed = val.trim_ascii();
            if !trimmed.is_empty() {
                let _ = Rules::set(dst_weapon, key, trimmed);
            }
        }
    }
    let mut dmg_buf = [0u8; 16];
    let dmg_str = format_u32(target_damage.max(1) as u32, &mut dmg_buf);
    let _ = Rules::set(dst_weapon, "Damage", dmg_str);

    if let Some(cap) = rof_cap {
        let mut rof_buf = [0u8; 32];
        let should_cap = Rules::get(src_weapon, "ROF", &mut rof_buf)
            .ok()
            .and_then(ini::int)
            .map(|r| r > cap)
            .unwrap_or(true);
        if should_cap {
            let mut out = [0u8; 16];
            let rof_str = format_u32(cap.max(1) as u32, &mut out);
            let _ = Rules::set(dst_weapon, "ROF", rof_str);
        }
    }
}

fn format_u32(mut n: u32, buf: &mut [u8; 16]) -> &str {
    let mut i = buf.len();
    if n == 0 {
        i -= 1;
        buf[i] = b'0';
    } else {
        while n > 0 {
            i -= 1;
            buf[i] = b'0' + (n % 10) as u8;
            n /= 10;
        }
    }
    core::str::from_utf8(&buf[i..]).unwrap_or("1")
}

fn patch_land_anti_stealth() {
    // Mobile land detectors (Foot units natively stamp and refresh SensorsSight circles).
    for (unit, sight) in [
        ("ADOG", "6"),
        ("DOG", "6"),
        ("YURI", "6"),
        ("YURIPR", "6"),
    ] {
        let _ = Rules::set(unit, "Sensors", "yes");
        let _ = Rules::set(unit, "SensorsSight", sight);
    }

    // Static land detector buildings (defenses + faction radars).
    // `SensorArray=yes` activates native/FixOriginalBugs/Ares building sensor circles,
    // and `effects_b2::tick_anti_stealth_staggered` mirrors them via `ForceDecloak`
    // so player-built towers/radars still detect stealth in strict vanilla YR mode.
    for (bldg, sight) in [
        ("GAPILL", "6"),
        ("NALASR", "6"),
        ("YAGGUN", "6"),
        ("ATESLA", "7"),
        ("TESLA", "7"),
        ("YAPSYT", "7"),
        ("GAAIRC", "8"),
        ("AMRADR", "8"),
        ("NARADR", "8"),
        ("NAPSIS", "15"),
    ] {
        let _ = Rules::set(bldg, "SensorArray", "yes");
        let _ = Rules::set(bldg, "Sensors", "yes");
        // Preserve any larger pre-existing SensorsSight (e.g. NAPSIS already has 15).
        let mut buf = [0u8; 32];
        let existing = Rules::get(bldg, "SensorsSight", &mut buf)
            .ok()
            .and_then(ini::int)
            .unwrap_or(0);
        let want = ini::int(sight).unwrap_or(6);
        if existing < want {
            let _ = Rules::set(bldg, "SensorsSight", sight);
        }
    }
}

fn patch_mastermind_overload_table() {
    let mut buf = [0u8; 96];
    let is_stock = Rules::get("CombatDamage", "OverloadCount", &mut buf)
        .map(|v| v.trim_ascii().starts_with("3,6"))
        .unwrap_or(false);
    if is_stock {
        let _ = Rules::set("CombatDamage", "OverloadCount", "6,9,13,50");
        let _ = Rules::set("CombatDamage", "OverloadDamage", "0,50,100,500");
        let _ = Rules::set("CombatDamage", "OverloadFrames", "30,60,60,60");
    }
}
