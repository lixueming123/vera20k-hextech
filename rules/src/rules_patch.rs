//! Rules-stage INI setup (`on_rules`) for faction-exclusive mechanics:
//! - Clones `YURI` -> `YURI2` and `YURIPR` -> `YURIPR2` with `Damage=2` mind
//!   control weapons (and responsive ROF so the 2nd target can be captured
//!   immediately without waiting through the retail 100-200 frame single-target
//!   rearm delay), preserving all deploy/art keys (`Deployer`, `UndeployDelay`,
//!   `Image=YURIX`, etc.) and adding `PipScale=MindControl`.
//! - Clones `YAPSYT` -> `YAPSYT2` (Psychic Tower) with doubled mind-control
//!   capacity (`Damage=6`) and responsive ROF.
//! - Clones `MIND` -> `MIND2` (Mastermind) with `Damage=6`, `InfiniteMindControl=yes`
//!   (6 safe pips, overload pip at 7+), and raises `[CombatDamage] OverloadCount`
//!   to `6,9,13,50` / `OverloadDamage=0,50,100,500` so P09 Masterminds produce
//!   zero overload damage, sparks, sound, or rocking at 1..6 captives and overload
//!   natively at 7+ captives (while non-P09 stock `MIND` overloads at 4..6 via
//!   lightweight runtime tracking in `effects.rs`).

use vera20k_sdk::ini;
use vera20k_sdk::prelude::*;

pub const YURI2_TYPE: &str = "YURI2";
pub const YURIPR2_TYPE: &str = "YURIPR2";
pub const MIND2_TYPE: &str = "MIND2";
pub const YAPSYT2_TYPE: &str = "YAPSYT2";
/// Dedicated reflection warhead for `G04_REACTIVE_ARMOR` so two reflective units
/// never trigger an infinite damage-reflection loop.
pub const HEX_REFLECT_WH: &str = "HexReflectWH";
/// Dedicated precision anti-army orbital strike warhead for `P04_ORBITAL_STRIKE`
/// (tight spread, minimal 15% building damage so it can never one-shot a base).
pub const HEX_ORBITAL_WH: &str = "HexOrbitalWH";
/// Dedicated enemy-only radiation martyrdom warhead for `G02_RAD_MARTYRDOM`
/// (solid anti-infantry & anti-vehicle verses, never harms allies).
pub const HEX_RAD_DEATH_WH: &str = "HexRadDeathWH";

/// Fast ROF cap for doubled multi-target mind-control weapons so units can
/// capture consecutive targets smoothly without sitting idle for 7-13 seconds.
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
    "Powered",
    "PoweredSpecial",
    "TogglePower",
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
    "Trainable",
    "SelfHealing",
    "VeteranAbilities",
    "EliteAbilities",
    "CanPassiveAquire",
    "CanRetaliate",
    "GuardRange",
    "HasStupidGuardMode",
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
    register_reflect_warhead();
    register_orbital_warhead();
    register_rad_death_warhead();
}

fn register_rad_death_warhead() {
    let _ = Rules::set("Warheads", "903", HEX_RAD_DEATH_WH);
    // Strong vs infantry and vehicles, modest vs buildings; applied only to enemies in code.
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
    // none, flak, plate, light, medium, heavy, wood, steel, concrete, special_1, special_2
    // Full anti-army power, only 15% against buildings (never snipes ConYards).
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

    // Register cloned type in its type registry ([InfantryTypes] / [VehicleTypes] / [BuildingTypes]).
    let _ = Rules::set(registry_section, list_slot, dst);

    // Copy base keys from src -> dst.
    let mut val_buf = [0u8; 160];
    for &key in keys {
        if let Ok(val) = Rules::get(src, key, &mut val_buf) {
            let trimmed = val.trim_ascii();
            if !trimmed.is_empty() {
                let _ = Rules::set(dst, key, trimmed);
            }
        }
    }

    // Preserve the original unit's explicit `Image=` (e.g. `[YURIPR] Image=YURIX`)
    // and only fall back to `src` when `src` omits `Image=`.
    let mut img_buf = [0u8; 64];
    let image = Rules::get(src, "Image", &mut img_buf)
        .ok()
        .map(str::trim_ascii)
        .filter(|v| !v.is_empty())
        .unwrap_or(src);
    let _ = Rules::set(dst, "Image", image);
    let _ = Rules::set(dst, "TechLevel", "-1");
    // Show live mind-control pips on every overclocked controller.
    let _ = Rules::set(dst, "PipScale", "MindControl");

    // Clone Primary mind-control weapon with upgraded capacity (`Damage=`).
    clone_weapon_mc(src_primary, dst_primary, target_damage, rof_cap);
    let _ = Rules::set(dst, "Primary", dst_primary);

    // Clone ElitePrimary if the unit defines one.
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
    // In Yuri's Revenge, MindControl weapon `Damage=` is the CaptureManager link cap.
    let mut dmg_buf = [0u8; 16];
    let dmg_str = format_u32(target_damage.max(1) as u32, &mut dmg_buf);
    let _ = Rules::set(dst_weapon, "Damage", dmg_str);

    // Cap ROF if requested so multi-target controllers (Yuri, Yuri Prime, Psychic Tower)
    // don't stall for 7-13s between consecutive captures.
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

fn patch_mastermind_overload_table() {
    let mut buf = [0u8; 96];
    let is_stock = Rules::get("CombatDamage", "OverloadCount", &mut buf)
        .map(|v| v.trim_ascii().starts_with("3,6"))
        .unwrap_or(false);
    if is_stock {
        // 0..6 captives -> 0 damage (and zero sparks/sound/rocking/pip for P09 MIND2).
        // 7..9 captives -> 50 damage every 60 frames (native overload starts at 7th!).
        // 10..13        -> 100 damage; 14+ -> 500 damage.
        // Non-P09 stock `MIND` overloads at 4..6 captives via runtime tracking in `effects.rs`.
        let _ = Rules::set("CombatDamage", "OverloadCount", "6,9,13,50");
        let _ = Rules::set("CombatDamage", "OverloadDamage", "0,50,100,500");
        let _ = Rules::set("CombatDamage", "OverloadFrames", "30,60,60,60");
    }
}
