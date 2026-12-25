//! Shared data, protocol, variable names and zero-alloc `Line` builder for
//! Hextech Protocol (`rules.wasm` and `ui.wasm`).
#![no_std]

pub mod augments;

pub use augments::{AUGMENTS, AugmentDef, Faction, Tier, by_id, id, tier_name};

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

/// Maximum combatant houses tracked in module memory.
pub const MAX_HOUSES: usize = 32;

/// Maximum player rows displayed in the client All-Players Intel overlay.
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
    /// Payload: `[round, augment_id, auto_picked (0/1)]`
    pub const PICKED: &str = "HexPicked";
    /// Payload: `[round, tier, card0, card1, card2, slot_idx, slot_rerolls_left]`
    pub const REROLLED: &str = "HexRerolled";
    /// Payload: `[augment_id, count, cell_x_lo, cell_x_hi, cell_y_lo, cell_y_hi]`
    pub const SPAWN: &str = "HexSpawn";
}

/// Maps an augment ID to its archetype key (12 distinct LoL-style Hextech icons).
pub const fn augment_icon_key(aug_id: u8) -> &'static str {
    match aug_id {
        id::S01_WAR_BONDS | id::S08_FIELD_SALVAGE => "econ",
        id::S02_RAPID_ENGINEERING | id::P08_ARMS_RACE | id::P14_SECRET_PROTOCOL => "tech",
        id::S03_ELITE_DRAFT | id::G11_VETERAN_CRADLE | id::P03_SECOND_WIND | id::P12_KILL_FRENZY => {
            "veteran"
        }
        id::S04_IRON_BASTION
        | id::S11_FIELD_REPAIR
        | id::G04_REACTIVE_ARMOR
        | id::G06_IRON_SUPPORT
        | id::P10_IRON_TIDE => "defense",
        id::S05_RECON_COMMAND | id::S06_BLITZ_MARCH | id::G03_GHOST_ARMOR | id::P05_CHRONO_VANGUARD => {
            "tactics"
        }
        id::S07_LONG_BARRELS
        | id::G01_BLOOD_BOUNTY
        | id::G07_OVERCLOCK_LOADER
        | id::P01_GLASS_CANNON
        | id::P02_DOUBLE_SALVO
        | id::P07_BERSERKER_BLOOD => "offense",
        id::S09_JEWELED_ROUNDS | id::G10_GIANT_SLAYER | id::G12_ARMOR_PIERCER | id::P13_THE_COLLECTOR => {
            "crit"
        }
        id::S10_DICE_MANIAC | id::P15_ENCORE_DRAFT => "dice",
        id::G09_AIR_SUPREMACY => "air",
        id::P09_PSYCHIC_OVERCLOCK => "psychic",
        id::P04_ORBITAL_STRIKE | id::P11_PRISM_MATRIX => "prism",
        _ => "swarm",
    }
}

/// Returns the 64x64 card emblem PNG filename for an augment.
pub const fn augment_icon(aug_id: u8) -> &'static str {
    match augment_icon_key(aug_id).as_bytes()[0] {
        b'e' => "hex_ico_econ.png",
        b'o' => "hex_ico_offense.png",
        b'd' => match augment_icon_key(aug_id).as_bytes()[1] {
            b'i' => "hex_ico_dice.png",
            _ => "hex_ico_defense.png",
        },
        b't' => match augment_icon_key(aug_id).as_bytes()[1] {
            b'e' => "hex_ico_tech.png",
            _ => "hex_ico_tactics.png",
        },
        b'c' => "hex_ico_crit.png",
        b'a' => "hex_ico_air.png",
        b'p' => match augment_icon_key(aug_id).as_bytes()[1] {
            b's' => "hex_ico_psychic.png",
            _ => "hex_ico_prism.png",
        },
        b'v' => "hex_ico_veteran.png",
        _ => "hex_ico_swarm.png",
    }
}

/// Maps an augment ID to its 36x36 mini archetype emblem PNG (HUD hexagonal slots).
pub const fn augment_mini_icon(aug_id: u8) -> &'static str {
    match augment_icon_key(aug_id).as_bytes()[0] {
        b'e' => "hex_mini_econ.png",
        b'o' => "hex_mini_offense.png",
        b'd' => match augment_icon_key(aug_id).as_bytes()[1] {
            b'i' => "hex_mini_dice.png",
            _ => "hex_mini_defense.png",
        },
        b't' => match augment_icon_key(aug_id).as_bytes()[1] {
            b'e' => "hex_mini_tech.png",
            _ => "hex_mini_tactics.png",
        },
        b'c' => "hex_mini_crit.png",
        b'a' => "hex_mini_air.png",
        b'p' => match augment_icon_key(aug_id).as_bytes()[1] {
            b's' => "hex_mini_psychic.png",
            _ => "hex_mini_prism.png",
        },
        b'v' => "hex_mini_veteran.png",
        _ => "hex_mini_swarm.png",
    }
}

/// Maps an augment ID to its 22x22 micro archetype emblem PNG (All-Players Intel rows).
pub const fn augment_micro_icon(aug_id: u8) -> &'static str {
    match augment_icon_key(aug_id).as_bytes()[0] {
        b'e' => "hex_micro_econ.png",
        b'o' => "hex_micro_offense.png",
        b'd' => match augment_icon_key(aug_id).as_bytes()[1] {
            b'i' => "hex_micro_dice.png",
            _ => "hex_micro_defense.png",
        },
        b't' => match augment_icon_key(aug_id).as_bytes()[1] {
            b'e' => "hex_micro_tech.png",
            _ => "hex_micro_tactics.png",
        },
        b'c' => "hex_micro_crit.png",
        b'a' => "hex_micro_air.png",
        b'p' => match augment_icon_key(aug_id).as_bytes()[1] {
            b's' => "hex_micro_psychic.png",
            _ => "hex_micro_prism.png",
        },
        b'v' => "hex_micro_veteran.png",
        _ => "hex_micro_swarm.png",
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
    /// Object Private: 0 = unused; > 0 = expiry frame of P03 Second Wind's 4-second unkillable window.
    pub const SECOND_WIND_USED: &str = "HexSWUsed";
    /// Object Private: 1 for free bonus/summoned units (never refunded by S08 Field Salvage).
    pub const FREE_UNIT: &str = "HexFreeUnit";
    /// Object Private: 1 once on-map birth hooks (S03/G05/passives) have finalized for this object.
    pub const BIRTH_DONE: &str = "HexBirthDone";
    /// Object Private: Kill Frenzy (P12) stack count (0..=5).
    pub const FRENZY_STACKS: &str = "HexFrenzy";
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

/// Bit mask corresponding to augment `id` (`1..=63`).
pub const fn augment_bit(id: u8) -> u64 {
    if id == 0 || id >= 64 {
        0
    } else {
        1u64 << id
    }
}

/// Builds a `u64` augment mask from packed `HexPicked`.
pub const fn mask_from_picked(packed: i64) -> u64 {
    let p = unpack_picked(packed);
    augment_bit(p[0]) | augment_bit(p[1]) | augment_bit(p[2]) | augment_bit(p[3])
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
    fn catalog_ids_and_lookup_are_contiguous_and_unique() {
        assert_eq!(AUGMENTS.len(), 38);
        let mut silver = 0;
        let mut gold = 0;
        let mut prism = 0;
        for (i, def) in AUGMENTS.iter().enumerate() {
            let expected_id = (i + 1) as u8;
            assert_eq!(def.id, expected_id, "augment at index {i} has wrong id");
            let looked = by_id(expected_id).expect("by_id must find every augment");
            assert_eq!(looked.id, def.id);
            assert_eq!(looked.name, def.name);
            assert!(!def.name.is_empty());
            assert!(!def.desc_line1.is_empty());
            assert!(!def.desc_line2.is_empty());
            assert!(!def.tag.is_empty());
            assert!(def.weight > 0);
            match def.tier {
                Tier::Silver => silver += 1,
                Tier::Gold => gold += 1,
                Tier::Prismatic => prism += 1,
            }
        }
        assert_eq!((silver, gold, prism), (11, 12, 15));
        assert!(by_id(0).is_none());
        assert!(by_id(39).is_none());
    }

    #[test]
    fn all_augments_map_to_valid_12_archetype_icons() {
        let valid_keys = [
            "econ", "offense", "defense", "tactics", "swarm", "crit", "air", "psychic", "prism",
            "dice", "tech", "veteran",
        ];
        let mut used = [false; 12];
        for def in &AUGMENTS {
            let key = augment_icon_key(def.id);
            let idx = valid_keys
                .iter()
                .position(|&k| k == key)
                .expect("augment icon key must be one of the 12 archetypes");
            used[idx] = true;
            assert!(augment_icon(def.id).starts_with("hex_ico_"));
            assert!(augment_icon(def.id).ends_with(".png"));
            assert!(augment_mini_icon(def.id).starts_with("hex_mini_"));
            assert!(augment_micro_icon(def.id).starts_with("hex_micro_"));
        }
        assert!(used.iter().all(|&u| u), "every archetype icon should be used");
    }

    #[test]
    fn pack_unpack_roundtrips_for_4_slots_and_per_card_rerolls() {
        let picked = [
            id::S10_DICE_MANIAC,
            id::G09_AIR_SUPREMACY,
            id::P15_ENCORE_DRAFT,
            id::G12_ARMOR_PIERCER,
        ];
        let packed = pack_picked(picked);
        assert_eq!(unpack_picked(packed), picked);
        let mask = mask_from_picked(packed);
        for &a in &picked {
            assert_ne!(mask & augment_bit(a), 0);
        }
        assert_eq!(mask & augment_bit(id::S01_WAR_BONDS), 0);

        let rerolls = [3, 1, 0];
        assert_eq!(unpack_rerolls(pack_rerolls(rerolls)), rerolls);

        let offer = [id::P12_KILL_FRENZY, id::P13_THE_COLLECTOR, id::P14_SECRET_PROTOCOL];
        let (out_cards, out_tier) = unpack_offer(pack_offer(offer, Tier::Prismatic));
        assert_eq!(out_cards, offer);
        assert_eq!(out_tier, Some(Tier::Prismatic));

        let plan = pack_tier_plan([Tier::Silver, Tier::Gold, Tier::Prismatic]);
        assert_eq!(unpack_plan_tier(plan, 0), Some(Tier::Silver));
        assert_eq!(unpack_plan_tier(plan, 1), Some(Tier::Gold));
        assert_eq!(unpack_plan_tier(plan, 2), Some(Tier::Prismatic));
        assert_eq!(unpack_plan_tier(plan, 3), Some(Tier::Gold));
        assert_eq!(unpack_plan_tier(plan, 4), None);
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
