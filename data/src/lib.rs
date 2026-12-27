//! Shared data, protocol, variable names and zero-alloc `Line` builder for
//! Hextech Protocol v1.0 (`rules.wasm` and `ui.wasm`).
#![no_std]

pub mod augments;

pub use augments::{AUGMENTS, AugmentDef, Faction, Tier, by_id, excl, id, tier_name};

/// Number of scheduled augment draft rounds per match.
pub const BASE_ROUNDS: usize = 3;

/// Maximum augment slots a house can hold (3 scheduled rounds + 1 bonus from `P15_ENCORE_DRAFT`).
pub const MAX_ROUNDS: usize = 4;

/// Logic frames at which each scheduled draft round fires (15 frames = 1 game second;
/// 60 frames = 1 real second at 60 TPS fast speed):
/// - Round 1: 0:20 (300 frames / ~5s @ 60 TPS) — right after MCV deploys
/// - Round 2: 4:00 (3600 frames / 60s @ 60 TPS) — right around War Factory completion
/// - Round 3: 10:00 (9000 frames / 150s @ 60 TPS) — right around Battle Lab + Industrial Plant completion
pub const ROUND_FRAMES: [i32; BASE_ROUNDS] = [300, 3600, 9000];

/// Selection window per round in logic frames.
/// 1800 frames = ~30s at fast GameSpeed=1 (~60 fps) or 120s at classic 15 fps.
pub const PICK_WINDOW_FRAMES: i32 = 1800;

/// Free independent rerolls granted per card slot per round (LoL ARAM Mayhem style).
pub const FREE_REROLLS_PER_SLOT: u8 = 1;

/// Extra independent rerolls per card slot granted by `S10_DICE_MANIAC`.
pub const DICE_MANIAC_BONUS_REROLLS: u8 = 2;

/// Quest targets for `S17` (ore bales unloaded) and `G18` (enemy combat kills).
pub const S17_QUEST_TARGET: u16 = 260;
pub const G18_QUEST_TARGET: u16 = 35;

/// Maximum combatant houses tracked in module memory (32 players + headroom).
pub const MAX_HOUSES: usize = 36;

/// Maximum player rows displayed per page in the client All-Players Intel overlay.
pub const MAX_INTEL_ROWS: usize = 8;

/// Client -> Sim message opcodes (kept to 3 bytes).
pub mod msg {
    /// `[OP_PICK, round (1..=4), slot (0..=2)]`
    pub const OP_PICK: u8 = 1;
    /// `[OP_REROLL, round (1..=4), slot (0..=2)]` — rerolls a single card slot (LoL style).
    pub const OP_REROLL: u8 = 2;
    /// `[OP_DEBUG_GRANT, target_house_index, aug_id]` — single-player test grant (ignored in MP).
    pub const OP_DEBUG_GRANT: u8 = 10;
    /// `[OP_DEBUG_TRIGGER_ROUND, tier_override (0=plan, 1..=3), 0]` — single-player instant draft.
    pub const OP_DEBUG_TRIGGER_ROUND: u8 = 11;
}

/// Notification names declared by `rules.wasm` and matched by `ui.wasm`.
pub mod notify {
    /// Payload: `[round, tier, card0, card1, card2]`
    pub const OFFER: &str = "HexOffer";
    /// Payload: `[round, augment_id, auto_picked (0/1/2/3)]`
    pub const PICKED: &str = "HexPicked";
    /// Payload: `[round, tier, card0, card1, card2, slot_idx, slot_rerolls_left]`
    pub const REROLLED: &str = "HexRerolled";
    /// Payload: `[augment_id, count, cell_x_lo, cell_x_hi, cell_y_lo, cell_y_hi]`
    pub const SPAWN: &str = "HexSpawn";
    /// Payload: `[house_index, augment_id]` — broadcast to all human viewers on quest completion.
    pub const QUEST_DONE: &str = "HexQuestDone";
    /// Payload: `[count, obj0_le8, ...]` — batched P18 dodge events for pooled `"MISS"` decorations.
    pub const MISS: &str = "HexMiss";
}

/// 14 distinct LoL-style Hextech emblem archetypes.
#[repr(u8)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum IconKind {
    Econ,
    Offense,
    Defense,
    Tactics,
    Swarm,
    Crit,
    Air,
    Psychic,
    Prism,
    Dice,
    Tech,
    Veteran,
    Naval,
    Quest,
}

pub const fn augment_icon_kind(aug_id: u8) -> IconKind {
    match aug_id {
        id::S01_WAR_BONDS | id::S08_FIELD_SALVAGE | id::S12_VEIN_RESONANCE => IconKind::Econ,
        id::S02_RAPID_ENGINEERING
        | id::S13_OVERLOAD_GRID
        | id::S16_BULK_ORDER
        | id::P08_ARMS_RACE
        | id::P14_SECRET_PROTOCOL
        | id::P16_QUANTUM_CLONE => IconKind::Tech,
        id::S03_ELITE_DRAFT | id::G11_VETERAN_CRADLE | id::P03_SECOND_WIND | id::P12_KILL_FRENZY => {
            IconKind::Veteran
        }
        id::S04_IRON_BASTION
        | id::S11_FIELD_REPAIR
        | id::S14_WAR_INSURANCE
        | id::S15_FORTIFY_POSITION
        | id::G04_REACTIVE_ARMOR
        | id::G06_IRON_SUPPORT
        | id::G20_TESLA_PARALYSIS
        | id::P10_IRON_TIDE
        | id::P17_COLOSSUS_FRAME
        | id::P21_STASIS_FIELD => IconKind::Defense,
        id::S05_RECON_COMMAND
        | id::S06_BLITZ_MARCH
        | id::G15_IRON_CHARGE
        | id::G21_IFV_ARMOR
        | id::P05_CHRONO_VANGUARD
        | id::P18_MICRO_DODGE => IconKind::Tactics,
        id::S07_LONG_BARRELS
        | id::G01_BLOOD_BOUNTY
        | id::G07_OVERCLOCK_LOADER
        | id::G16_LAST_STAND
        | id::P01_GLASS_CANNON
        | id::P02_DOUBLE_SALVO
        | id::P07_BERSERKER_BLOOD
        | id::P22_BACK_TO_BASICS => IconKind::Offense,
        id::S09_JEWELED_ROUNDS | id::G10_GIANT_SLAYER | id::G12_ARMOR_PIERCER | id::P13_THE_COLLECTOR => {
            IconKind::Crit
        }
        id::S10_DICE_MANIAC | id::G17_ALCHEMY_TRANSMUTE | id::P15_ENCORE_DRAFT => IconKind::Dice,
        id::G09_AIR_SUPREMACY => IconKind::Air,
        id::P09_PSYCHIC_OVERCLOCK | id::G14_COUNTER_PROTOCOL | id::G22_BONE_FORGE => {
            IconKind::Psychic
        }
        id::P04_ORBITAL_STRIKE | id::P11_PRISM_MATRIX | id::P19_CHAIN_LIGHTNING => IconKind::Prism,
        id::G19_NAVAL_SUPREMACY => IconKind::Naval,
        id::S17_QUEST_TYCOON | id::G18_QUEST_SLAYER => IconKind::Quest,
        _ => IconKind::Swarm,
    }
}

/// Maps an augment ID to its archetype key (14 distinct LoL-style Hextech icons).
pub const fn augment_icon_key(aug_id: u8) -> &'static str {
    match augment_icon_kind(aug_id) {
        IconKind::Econ => "econ",
        IconKind::Offense => "offense",
        IconKind::Defense => "defense",
        IconKind::Tactics => "tactics",
        IconKind::Swarm => "swarm",
        IconKind::Crit => "crit",
        IconKind::Air => "air",
        IconKind::Psychic => "psychic",
        IconKind::Prism => "prism",
        IconKind::Dice => "dice",
        IconKind::Tech => "tech",
        IconKind::Veteran => "veteran",
        IconKind::Naval => "naval",
        IconKind::Quest => "quest",
    }
}

/// Returns the 60x60 card emblem PNG filename for an augment.
pub const fn augment_icon(aug_id: u8) -> &'static str {
    match augment_icon_kind(aug_id) {
        IconKind::Econ => "hex_ico_econ.png",
        IconKind::Offense => "hex_ico_offense.png",
        IconKind::Defense => "hex_ico_defense.png",
        IconKind::Tactics => "hex_ico_tactics.png",
        IconKind::Swarm => "hex_ico_swarm.png",
        IconKind::Crit => "hex_ico_crit.png",
        IconKind::Air => "hex_ico_air.png",
        IconKind::Psychic => "hex_ico_psychic.png",
        IconKind::Prism => "hex_ico_prism.png",
        IconKind::Dice => "hex_ico_dice.png",
        IconKind::Tech => "hex_ico_tech.png",
        IconKind::Veteran => "hex_ico_veteran.png",
        IconKind::Naval => "hex_ico_naval.png",
        IconKind::Quest => "hex_ico_quest.png",
    }
}

/// Maps an augment ID to its 34x34 mini archetype emblem PNG (HUD hexagonal slots).
pub const fn augment_mini_icon(aug_id: u8) -> &'static str {
    match augment_icon_kind(aug_id) {
        IconKind::Econ => "hex_mini_econ.png",
        IconKind::Offense => "hex_mini_offense.png",
        IconKind::Defense => "hex_mini_defense.png",
        IconKind::Tactics => "hex_mini_tactics.png",
        IconKind::Swarm => "hex_mini_swarm.png",
        IconKind::Crit => "hex_mini_crit.png",
        IconKind::Air => "hex_mini_air.png",
        IconKind::Psychic => "hex_mini_psychic.png",
        IconKind::Prism => "hex_mini_prism.png",
        IconKind::Dice => "hex_mini_dice.png",
        IconKind::Tech => "hex_mini_tech.png",
        IconKind::Veteran => "hex_mini_veteran.png",
        IconKind::Naval => "hex_mini_naval.png",
        IconKind::Quest => "hex_mini_quest.png",
    }
}

/// Maps an augment ID to its 20x20 micro archetype emblem PNG (All-Players Intel rows).
pub const fn augment_micro_icon(aug_id: u8) -> &'static str {
    match augment_icon_kind(aug_id) {
        IconKind::Econ => "hex_micro_econ.png",
        IconKind::Offense => "hex_micro_offense.png",
        IconKind::Defense => "hex_micro_defense.png",
        IconKind::Tactics => "hex_micro_tactics.png",
        IconKind::Swarm => "hex_micro_swarm.png",
        IconKind::Crit => "hex_micro_crit.png",
        IconKind::Air => "hex_micro_air.png",
        IconKind::Psychic => "hex_micro_psychic.png",
        IconKind::Prism => "hex_micro_prism.png",
        IconKind::Dice => "hex_micro_dice.png",
        IconKind::Tech => "hex_micro_tech.png",
        IconKind::Veteran => "hex_micro_veteran.png",
        IconKind::Naval => "hex_micro_naval.png",
        IconKind::Quest => "hex_micro_quest.png",
    }
}

/// Declared variable names (`vera.vars`).
pub mod var {
    /// Global Public: packed 3-round tier plan: `t0 | (t1 << 4) | (t2 << 8)`.
    pub const TIER_PLAN: &str = "HexTierPlan";
    /// Global Public: current scheduled round started (0..=3).
    pub const ROUND: &str = "HexRound";
    /// House Public: picked augments packed: `p0 | (p1 << 8) | (p2 << 16) | (p3 << 24)`.
    pub const PICKED: &str = "HexPicked";
    /// House Private: pending offer round (0 = none, 1..=4 = active).
    pub const OFFER_ROUND: &str = "HexOfferRound";
    /// House Private: packed 3 offered augment IDs: `c0 | (c1 << 8) | (c2 << 16) | (tier << 24)`.
    pub const OFFER_CARDS: &str = "HexOfferCards";
    /// House Private: deadline logic frame for the active offer.
    pub const OFFER_DEADLINE: &str = "HexOfferDeadline";
    /// House Private: packed per-card rerolls: `r0 | (r1 << 8) | (r2 << 16)`.
    pub const REROLLS: &str = "HexRerolls";
    /// House Private: target logic frame for next G06 Iron Curtain recharge (`0` = inactive).
    pub const IRON_NEXT: &str = "HexIronNext";
    /// House Private: target logic frame for next G08 Elite Paradrop (`0` = inactive).
    pub const PARADROP_NEXT: &str = "HexDropNext";
    /// House Private: target logic frame for next P04 Orbital Strike (`0` = inactive).
    pub const ORBITAL_NEXT: &str = "HexOrbNext";
    /// House Private: logic frame when P14 Secret Protocol free-tech expires (`0` = inactive).
    pub const SECRET_UNTIL: &str = "HexSecUntil";
    /// House Public: packed quest progress (`s17 | (s17_done << 16) | (g18 << 24) | (g18_done << 40)`).
    pub const QUEST_PROG: &str = "HexQuestProg";
    /// House Public: 1 while `G16_LAST_STAND` comeback buff is active.
    pub const LAST_STAND_ON: &str = "HexLastStand";
    /// Global Public: total active `ShowTimer=yes` native superweapon timer lines across all houses.
    pub const NATIVE_SW_TIMERS: &str = "HexNativeSw";
    /// Object Private: 0 = unused; > 0 = expiry frame of P03 Second Wind's unkillable window.
    pub const SECOND_WIND_USED: &str = "HexSWUsed";
    /// Object Private: 1 for free bonus/summoned units (never refunded by S08 Field Salvage).
    pub const FREE_UNIT: &str = "HexFreeUnit";
    /// Object Private: 1 once on-map birth hooks (S03/G05/S16/P16/passives) have finalized.
    pub const BIRTH_DONE: &str = "HexBirthDone";
    /// Object Private: Kill Frenzy (P12) stack count (0..=5).
    pub const FRENZY_STACKS: &str = "HexFrenzy";
    /// Object Private: G20 Tesla Paralysis immunity expiry frame.
    pub const EMP_CD: &str = "HexEmpCd";
}

/// Packs 3 scheduled round tiers (each 1..=3) into one `i64`.
pub const fn pack_tier_plan(tiers: [Tier; BASE_ROUNDS]) -> i64 {
    (tiers[0] as i64) | ((tiers[1] as i64) << 4) | ((tiers[2] as i64) << 8)
}

/// Unpacks round `round_idx` (0..3) tier from `HexTierPlan`; slot 3 is the bonus Gold round.
pub const fn unpack_plan_tier(packed: i64, round_idx: usize) -> Option<Tier> {
    if round_idx == 3 {
        return Some(Tier::Gold);
    }
    if round_idx >= BASE_ROUNDS {
        return None;
    }
    Tier::from_u8(((packed >> (round_idx * 4)) & 0xF) as u8)
}

/// Packs up to 4 picked augment IDs (`0` for empty) into one `i64`.
pub const fn pack_picked(picked: [u8; MAX_ROUNDS]) -> i64 {
    (picked[0] as i64)
        | ((picked[1] as i64) << 8)
        | ((picked[2] as i64) << 16)
        | ((picked[3] as i64) << 24)
}

/// Unpacks 4 picked augment IDs from `HexPicked`.
pub const fn unpack_picked(packed: i64) -> [u8; MAX_ROUNDS] {
    [
        (packed & 0xFF) as u8,
        ((packed >> 8) & 0xFF) as u8,
        ((packed >> 16) & 0xFF) as u8,
        ((packed >> 24) & 0xFF) as u8,
    ]
}

/// Packs 3 per-card reroll counts into one `i64`.
pub const fn pack_rerolls(r: [u8; 3]) -> i64 {
    (r[0] as i64) | ((r[1] as i64) << 8) | ((r[2] as i64) << 16)
}

/// Unpacks 3 per-card reroll counts from `HexRerolls`.
pub const fn unpack_rerolls(packed: i64) -> [u8; 3] {
    [
        (packed & 0xFF) as u8,
        ((packed >> 8) & 0xFF) as u8,
        ((packed >> 16) & 0xFF) as u8,
    ]
}

/// Packs 3 offered augment IDs and their tier into one `i64`.
pub const fn pack_offer(cards: [u8; 3], tier: Tier) -> i64 {
    (cards[0] as i64)
        | ((cards[1] as i64) << 8)
        | ((cards[2] as i64) << 16)
        | ((tier as i64) << 24)
}

/// Unpacks `(cards, tier)` from `HexOfferCards`.
pub const fn unpack_offer(packed: i64) -> ([u8; 3], Option<Tier>) {
    let cards = [
        (packed & 0xFF) as u8,
        ((packed >> 8) & 0xFF) as u8,
        ((packed >> 16) & 0xFF) as u8,
    ];
    let tier = Tier::from_u8(((packed >> 24) & 0xFF) as u8);
    (cards, tier)
}

/// Packs `S17` and `G18` quest progress + completion bits into one `i64`.
pub const fn pack_quest_prog(s17: u16, s17_done: bool, g18: u16, g18_done: bool) -> i64 {
    (s17 as i64)
        | ((s17_done as i64) << 16)
        | ((g18 as i64) << 24)
        | ((g18_done as i64) << 40)
}

/// Unpacks `(s17_prog, s17_done, g18_prog, g18_done)` from `HexQuestProg`.
pub const fn unpack_quest_prog(packed: i64) -> (u16, bool, u16, bool) {
    let raw = packed as u64;
    let s17 = (raw & 0xFFFF) as u16;
    let s17_done = ((raw >> 16) & 1) != 0;
    let g18 = ((raw >> 24) & 0xFFFF) as u16;
    let g18_done = ((raw >> 40) & 1) != 0;
    (s17, s17_done, g18, g18_done)
}

/// Returns `(current, target, done)` if `aug_id` is a quest augment.
pub const fn quest_status(aug_id: u8, packed: i64) -> Option<(u16, u16, bool)> {
    let (s17, s17_done, g18, g18_done) = unpack_quest_prog(packed);
    match aug_id {
        id::S17_QUEST_TYCOON => Some((s17, S17_QUEST_TARGET, s17_done)),
        id::G18_QUEST_SLAYER => Some((g18, G18_QUEST_TARGET, g18_done)),
        _ => None,
    }
}

/// Fixed-size cross-platform bitset (`[u64; 2]`, supports augment IDs `1..=127`).
/// Uses native 64-bit words (no `u128` shifts/intrinsics on `wasm32`) and scales
/// trivially to more words if the catalog ever exceeds 127 augments.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct AugmentMask(pub [u64; 2]);

impl AugmentMask {
    pub const EMPTY: Self = Self([0, 0]);

    pub const fn is_empty(self) -> bool {
        (self.0[0] | self.0[1]) == 0
    }

    pub const fn has(self, id: u8) -> bool {
        if id == 0 || id >= 128 {
            return false;
        }
        let word = (id as usize) >> 6;
        let bit = (id as u32) & 63;
        (self.0[word] & (1u64 << bit)) != 0
    }

    pub const fn with(mut self, id: u8) -> Self {
        if id > 0 && id < 128 {
            let word = (id as usize) >> 6;
            let bit = (id as u32) & 63;
            self.0[word] |= 1u64 << bit;
        }
        self
    }

    pub const fn union(self, other: Self) -> Self {
        Self([self.0[0] | other.0[0], self.0[1] | other.0[1]])
    }

    pub const fn from_picked(packed: i64) -> Self {
        let p = unpack_picked(packed);
        Self::EMPTY.with(p[0]).with(p[1]).with(p[2]).with(p[3])
    }
}

/// Builds an [`AugmentMask`] bitset from packed `HexPicked`.
pub const fn mask_from_picked(packed: i64) -> AugmentMask {
    AugmentMask::from_picked(packed)
}

/// Zero-allocation UTF-8 line builder (avoids `core::fmt` which emits an
/// unsupported Wasm encoding in `no_std` builds).
pub struct Line<const N: usize = 256> {
    buf: [u8; N],
    len: usize,
}

impl<const N: usize> Line<N> {
    pub const fn new() -> Self {
        Self {
            buf: [0u8; N],
            len: 0,
        }
    }

    pub fn text(&mut self, s: &str) -> &mut Self {
        let bytes = s.as_bytes();
        let avail = N.saturating_sub(self.len);
        let mut take = bytes.len().min(avail);
        // Never split a multi-byte UTF-8 codepoint.
        while take > 0 && take < bytes.len() && (bytes[take] & 0xC0) == 0x80 {
            take -= 1;
        }
        self.buf[self.len..self.len + take].copy_from_slice(&bytes[..take]);
        self.len += take;
        self
    }

    pub fn num(&mut self, mut n: i64) -> &mut Self {
        if n == 0 {
            return self.text("0");
        }
        if n < 0 {
            self.text("-");
            if n == i64::MIN {
                return self.text("9223372036854775808");
            }
            n = -n;
        }
        let mut digits = [0u8; 20];
        let mut count = 0;
        while n > 0 {
            digits[count] = b'0' + (n % 10) as u8;
            n /= 10;
            count += 1;
        }
        while count > 0 {
            count -= 1;
            if self.len < N {
                self.buf[self.len] = digits[count];
                self.len += 1;
            }
        }
        self
    }

    pub fn as_str(&self) -> &str {
        core::str::from_utf8(&self.buf[..self.len]).unwrap_or("")
    }
}

impl<const N: usize> Default for Line<N> {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_ids_and_lookup_are_unique() {
        assert_eq!(AUGMENTS.len(), 60);
        let mut silver = 0;
        let mut gold = 0;
        let mut prism = 0;
        let mut seen = [false; 64];
        for def in &AUGMENTS {
            assert!(def.id > 0 && (def.id as usize) < seen.len());
            assert!(!seen[def.id as usize], "duplicate augment id {}", def.id);
            seen[def.id as usize] = true;
            let looked = by_id(def.id).expect("by_id must find every augment");
            assert_eq!(looked.id, def.id);
            assert_eq!(looked.name, def.name);
            assert!(!def.name.is_empty());
            assert!(!def.desc_line1.is_empty());
            assert!(!def.desc_line2.is_empty());
            assert!(!def.tag.is_empty());
            assert!(def.weight > 0);
            assert!((1..=3).contains(&def.min_round), "invalid min_round on id {}", def.id);
            match def.tier {
                Tier::Silver => silver += 1,
                Tier::Gold => gold += 1,
                Tier::Prismatic => prism += 1,
            }
        }
        assert_eq!((silver, gold, prism), (17, 21, 22));
        assert!(by_id(0).is_none());
        assert!(by_id(11).is_none()); // retired G03
        assert!(by_id(62).is_none());
    }

    #[test]
    fn all_augments_map_to_valid_14_archetype_icons() {
        let valid_keys = [
            "econ", "offense", "defense", "tactics", "swarm", "crit", "air", "psychic", "prism",
            "dice", "tech", "veteran", "naval", "quest",
        ];
        let mut used = [false; 14];
        for def in &AUGMENTS {
            let key = augment_icon_key(def.id);
            let idx = valid_keys
                .iter()
                .position(|&k| k == key)
                .expect("augment icon key must be one of the 14 archetypes");
            used[idx] = true;
            assert!(augment_icon(def.id).starts_with("hex_ico_"));
            assert!(augment_icon(def.id).ends_with(".png"));
            assert!(augment_mini_icon(def.id).starts_with("hex_mini_"));
            assert!(augment_micro_icon(def.id).starts_with("hex_micro_"));
        }
        assert!(used.iter().all(|&u| u), "every archetype icon should be used");
    }

    #[test]
    fn excl_mask_pairwise_semantics_do_not_cross_conflict() {
        let g06 = by_id(id::G06_IRON_SUPPORT).unwrap().excl_mask;
        let g09 = by_id(id::G09_AIR_SUPREMACY).unwrap().excl_mask;
        let p08 = by_id(id::P08_ARMS_RACE).unwrap().excl_mask;
        let p14 = by_id(id::P14_SECRET_PROTOCOL).unwrap().excl_mask;
        let p22 = by_id(id::P22_BACK_TO_BASICS).unwrap().excl_mask;

        // Each conflicts with P22
        assert_ne!(g06 & p22, 0);
        assert_ne!(g09 & p22, 0);
        assert_ne!(p08 & p22, 0);
        assert_ne!(p14 & p22, 0);
        // None conflicts with one another
        assert_eq!(g06 & g09, 0);
        assert_eq!(g06 & p08, 0);
        assert_eq!(g06 & p14, 0);
        assert_eq!(g09 & p08, 0);
        assert_eq!(g09 & p14, 0);
        assert_eq!(p08 & p14, 0);

        let p17 = by_id(id::P17_COLOSSUS_FRAME).unwrap().excl_mask;
        let p18 = by_id(id::P18_MICRO_DODGE).unwrap().excl_mask;
        assert_ne!(p17 & p18, 0);
        assert_eq!(p17 & p22, 0);
    }

    #[test]
    fn pack_unpack_roundtrips_for_4_slots_quests_and_bitset_mask() {
        let picked = [
            id::S17_QUEST_TYCOON,
            id::G18_QUEST_SLAYER,
            id::P15_ENCORE_DRAFT,
            id::P22_BACK_TO_BASICS,
        ];
        let packed = pack_picked(picked);
        assert_eq!(unpack_picked(packed), picked);
        let mask = mask_from_picked(packed);
        for &a in &picked {
            assert!(mask.has(a));
        }
        assert!(!mask.has(id::S01_WAR_BONDS));
        let high = mask.with(70);
        assert!(high.has(70));
        assert_eq!(high.0[1], 1u64 << 6);

        let qp = pack_quest_prog(145, false, G18_QUEST_TARGET, true);
        assert_eq!(unpack_quest_prog(qp), (145, false, G18_QUEST_TARGET, true));
        assert_eq!(quest_status(id::S17_QUEST_TYCOON, qp), Some((145, S17_QUEST_TARGET, false)));
        assert_eq!(quest_status(id::G18_QUEST_SLAYER, qp), Some((G18_QUEST_TARGET, G18_QUEST_TARGET, true)));
        assert_eq!(quest_status(id::S01_WAR_BONDS, qp), None);

        let rerolls = [3, 1, 0];
        assert_eq!(unpack_rerolls(pack_rerolls(rerolls)), rerolls);

        let offer = [id::P16_QUANTUM_CLONE, id::P19_CHAIN_LIGHTNING, id::P22_BACK_TO_BASICS];
        let (out_cards, out_tier) = unpack_offer(pack_offer(offer, Tier::Prismatic));
        assert_eq!(out_cards, offer);
        assert_eq!(out_tier, Some(Tier::Prismatic));
    }

    #[test]
    fn line_builder_formats_numbers_and_never_splits_utf8() {
        let mut line = Line::<16>::new();
        line.text("海克斯").num(-42).text("测试截断测试");
        let s = line.as_str();
        assert!(s.starts_with("海克斯-42"));
        assert!(s.len() <= 16);

        let mut zero = Line::<8>::new();
        zero.num(0);
        assert_eq!(zero.as_str(), "0");
    }
}
