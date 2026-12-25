//! Shared data, protocol, variable names and zero-alloc `Line` builder for
//! Hextech Protocol (`rules.wasm` and `ui.wasm`).
#![no_std]

pub mod augments;

pub use augments::{AUGMENTS, AugmentDef, Faction, Tier, by_id, id, tier_name};

/// Number of augment draft rounds per match.
pub const MAX_ROUNDS: usize = 3;

/// Logic frames at which each draft round fires (15 frames = 1 game second).
/// - Round 1: 0:20 (300 frames)
/// - Round 2: 3:00 (2700 frames)
/// - Round 3: 6:30 (5850 frames)
pub const ROUND_FRAMES: [i32; MAX_ROUNDS] = [300, 2700, 5850];

/// Selection window per round in logic frames.
/// 1800 frames = ~30s at fast GameSpeed=1 (~60 fps) or 120s at classic 15 fps.
pub const PICK_WINDOW_FRAMES: i32 = 1800;

/// Free rerolls granted per player per round.
pub const FREE_REROLLS_PER_ROUND: i64 = 1;

/// Maximum combatant houses tracked in module memory.
pub const MAX_HOUSES: usize = 32;

/// Client -> Sim message opcodes (kept to 2-3 bytes).
pub mod msg {
    /// `[OP_PICK, round (1..=3), slot (0..=2)]`
    pub const OP_PICK: u8 = 1;
    /// `[OP_REROLL, round (1..=3)]`
    pub const OP_REROLL: u8 = 2;
}

/// Notification names declared by `rules.wasm` and matched by `ui.wasm`.
pub mod notify {
    /// Payload: `[round, tier, card0, card1, card2]`
    pub const OFFER: &str = "HexOffer";
    /// Payload: `[round, augment_id, auto_picked (0/1)]`
    pub const PICKED: &str = "HexPicked";
    /// Payload: `[round, tier, card0, card1, card2, rerolls_left]`
    pub const REROLLED: &str = "HexRerolled";
    /// Payload: `[augment_id, count, cell_x_lo, cell_x_hi, cell_y_lo, cell_y_hi]`
    pub const SPAWN: &str = "HexSpawn";
}

/// Returns the PNG emblem filename for an augment's visual archetype.
pub const fn augment_icon(aug_id: u8) -> &'static str {
    match aug_id {
        id::S01_WAR_BONDS
        | id::S02_RAPID_ENGINEERING
        | id::S08_FIELD_SALVAGE
        | id::P08_ARMS_RACE => "hex_ico_econ.png",

        id::S07_LONG_BARRELS
        | id::G01_BLOOD_BOUNTY
        | id::G07_OVERCLOCK_LOADER
        | id::P01_GLASS_CANNON
        | id::P02_DOUBLE_SALVO
        | id::P04_ORBITAL_STRIKE
        | id::P07_BERSERKER_BLOOD
        | id::P11_PRISM_MATRIX => "hex_ico_offense.png",

        id::S04_IRON_BASTION
        | id::G04_REACTIVE_ARMOR
        | id::G06_IRON_SUPPORT
        | id::P03_SECOND_WIND
        | id::P10_IRON_TIDE => "hex_ico_defense.png",

        id::S05_RECON_COMMAND
        | id::S06_BLITZ_MARCH
        | id::G03_GHOST_ARMOR
        | id::P05_CHRONO_VANGUARD
        | id::P09_PSYCHIC_OVERCLOCK => "hex_ico_tactics.png",

        _ => "hex_ico_swarm.png",
    }
}

/// Maps an augment ID to its 36x36 mini archetype emblem PNG (HUD medallions).
pub const fn augment_mini_icon(aug_id: u8) -> &'static str {
    match aug_id {
        id::S01_WAR_BONDS
        | id::S02_RAPID_ENGINEERING
        | id::S08_FIELD_SALVAGE
        | id::P08_ARMS_RACE => "hex_mini_econ.png",

        id::S07_LONG_BARRELS
        | id::G01_BLOOD_BOUNTY
        | id::G07_OVERCLOCK_LOADER
        | id::P01_GLASS_CANNON
        | id::P02_DOUBLE_SALVO
        | id::P04_ORBITAL_STRIKE
        | id::P07_BERSERKER_BLOOD
        | id::P11_PRISM_MATRIX => "hex_mini_offense.png",

        id::S04_IRON_BASTION
        | id::G04_REACTIVE_ARMOR
        | id::G06_IRON_SUPPORT
        | id::P03_SECOND_WIND
        | id::P10_IRON_TIDE => "hex_mini_defense.png",

        id::S05_RECON_COMMAND
        | id::S06_BLITZ_MARCH
        | id::G03_GHOST_ARMOR
        | id::P05_CHRONO_VANGUARD
        | id::P09_PSYCHIC_OVERCLOCK => "hex_mini_tactics.png",

        _ => "hex_mini_swarm.png",
    }
}

/// Maps an augment ID to its 22x22 micro archetype emblem PNG (All-Players Intel rows).
pub const fn augment_micro_icon(aug_id: u8) -> &'static str {
    match aug_id {
        id::S01_WAR_BONDS
        | id::S02_RAPID_ENGINEERING
        | id::S08_FIELD_SALVAGE
        | id::P08_ARMS_RACE => "hex_micro_econ.png",

        id::S07_LONG_BARRELS
        | id::G01_BLOOD_BOUNTY
        | id::G07_OVERCLOCK_LOADER
        | id::P01_GLASS_CANNON
        | id::P02_DOUBLE_SALVO
        | id::P04_ORBITAL_STRIKE
        | id::P07_BERSERKER_BLOOD
        | id::P11_PRISM_MATRIX => "hex_micro_offense.png",

        id::S04_IRON_BASTION
        | id::G04_REACTIVE_ARMOR
        | id::G06_IRON_SUPPORT
        | id::P03_SECOND_WIND
        | id::P10_IRON_TIDE => "hex_micro_defense.png",

        id::S05_RECON_COMMAND
        | id::S06_BLITZ_MARCH
        | id::G03_GHOST_ARMOR
        | id::P05_CHRONO_VANGUARD
        | id::P09_PSYCHIC_OVERCLOCK => "hex_micro_tactics.png",

        _ => "hex_micro_swarm.png",
    }
}

/// Declared variable names (`vera.vars`).
pub mod var {
    /// Global Public: packed 3-round tier plan: `t0 | (t1 << 4) | (t2 << 8)`.
    pub const TIER_PLAN: &str = "HexTierPlan";
    /// Global Public: current round started (0..=3).
    pub const ROUND: &str = "HexRound";
    /// House Public: picked augments packed: `p1 | (p2 << 8) | (p3 << 16)`.
    pub const PICKED: &str = "HexPicked";
    /// House Private: pending offer round (0 = none, 1..=3 = active).
    pub const OFFER_ROUND: &str = "HexOfferRound";
    /// House Private: packed 3 offered augment IDs: `c0 | (c1 << 8) | (c2 << 16) | (tier << 24)`.
    pub const OFFER_CARDS: &str = "HexOfferCards";
    /// House Private: deadline logic frame for the active offer.
    pub const OFFER_DEADLINE: &str = "HexOfferDeadline";
    /// House Private: remaining rerolls for the active offer.
    pub const REROLLS: &str = "HexRerolls";
    /// Object Private: 1 once Second Wind (P03) has triggered on this unit.
    pub const SECOND_WIND_USED: &str = "HexSWUsed";
}

/// Packs 3 round tiers (each 1..=3) into one `i64`.
pub const fn pack_tier_plan(tiers: [Tier; MAX_ROUNDS]) -> i64 {
    (tiers[0] as i64) | ((tiers[1] as i64) << 4) | ((tiers[2] as i64) << 8)
}

/// Unpacks round `round_idx` (0..3) tier from `HexTierPlan`.
pub const fn unpack_plan_tier(packed: i64, round_idx: usize) -> Option<Tier> {
    if round_idx >= MAX_ROUNDS {
        return None;
    }
    Tier::from_u8(((packed >> (round_idx * 4)) & 0xF) as u8)
}

/// Packs up to 3 picked augment IDs (`0` for empty) into one `i64`.
pub const fn pack_picked(picked: [u8; MAX_ROUNDS]) -> i64 {
    (picked[0] as i64) | ((picked[1] as i64) << 8) | ((picked[2] as i64) << 16)
}

/// Unpacks 3 picked augment IDs from `HexPicked`.
pub const fn unpack_picked(packed: i64) -> [u8; MAX_ROUNDS] {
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

/// Bit mask corresponding to augment `id` (`1..=24`).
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
    augment_bit(p[0]) | augment_bit(p[1]) | augment_bit(p[2])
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
