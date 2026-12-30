//! Complete 102-card Hextech Augment catalog v3.0 (31 Silver, 35 Gold, 36 Prismatic).

#[repr(u8)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tier {
    Silver = 1,
    Gold = 2,
    Prismatic = 3,
}

impl Tier {
    pub const fn from_u8(v: u8) -> Option<Self> {
        match v {
            1 => Some(Self::Silver),
            2 => Some(Self::Gold),
            3 => Some(Self::Prismatic),
            _ => None,
        }
    }
}

pub const fn tier_name(tier: Tier) -> &'static str {
    match tier {
        Tier::Silver => "白银",
        Tier::Gold => "黄金",
        Tier::Prismatic => "棱彩",
    }
}

/// Pairwise mutual-exclusion bits (`excl_mask: u16`).
/// Each independent incompatible pair gets its own bit so cards that both
/// conflict with `P22` (e.g. `G06` and `P08`) never accidentally exclude
/// each other.
pub mod excl {
    pub const NONE: u16 = 0;
    /// `G07 Overclock Loader` <-> `P01 Glass Cannon`
    pub const OVERCLOCK_GLASS: u16 = 1 << 0;
    /// `P17 Colossus Frame` <-> `P18 Micro Dodge`
    pub const COLOSSUS_DODGE: u16 = 1 << 1;
    /// `P22 Back to Basics` <-> `G06 Iron Support`
    pub const BASICS_IRON: u16 = 1 << 2;
    /// `P22 Back to Basics` <-> `G09 Air Supremacy`
    pub const BASICS_AIR: u16 = 1 << 3;
    /// `P22 Back to Basics` <-> `P08 Arms Race`
    pub const BASICS_ARMS: u16 = 1 << 4;
    /// `P22 Back to Basics` <-> `P14 Secret Protocol`
    pub const BASICS_SECRET: u16 = 1 << 5;
    /// `P22 Back to Basics` <-> `G24 Superweapon Overload`
    pub const BASICS_SW_OVERLOAD: u16 = 1 << 6;
    /// `P02 Double Salvo` <-> `P33 Dual Fire Control`
    pub const SALVO_DUAL_FIRE: u16 = 1 << 7;
    pub const BACK_TO_BASICS_ALL: u16 =
        BASICS_IRON | BASICS_AIR | BASICS_ARMS | BASICS_SECRET | BASICS_SW_OVERLOAD;
}

/// Stable numeric IDs for all 102 augments (`1..=104`; IDs 11 and 38 retired).
/// IDs `1..=61` are preserved verbatim for backward compatibility with v1.0 saves.
pub mod id {
    // Batch 1 Silver (1..=8, 28..=30)
    pub const S01_WAR_BONDS: u8 = 1;
    pub const S02_RAPID_ENGINEERING: u8 = 2;
    pub const S03_ELITE_DRAFT: u8 = 3;
    pub const S04_IRON_BASTION: u8 = 4;
    pub const S05_RECON_COMMAND: u8 = 5;
    pub const S06_BLITZ_MARCH: u8 = 6;
    pub const S07_LONG_BARRELS: u8 = 7;
    pub const S08_FIELD_SALVAGE: u8 = 8;

    // Batch 1 Gold (9..=16, 31..=34; ID 11 retired)
    pub const G01_BLOOD_BOUNTY: u8 = 9;
    pub const G02_RAD_MARTYRDOM: u8 = 10;
    pub const G04_REACTIVE_ARMOR: u8 = 12;
    pub const G05_SWARM_DOCTRINE: u8 = 13;
    pub const G06_IRON_SUPPORT: u8 = 14;
    pub const G07_OVERCLOCK_LOADER: u8 = 15;
    pub const G08_ELITE_PARADROP: u8 = 16;

    // Batch 1 Prismatic (17..=27, 35..=38)
    pub const P01_GLASS_CANNON: u8 = 17;
    pub const P02_DOUBLE_SALVO: u8 = 18;
    pub const P03_SECOND_WIND: u8 = 19;
    pub const P04_ORBITAL_STRIKE: u8 = 20;
    pub const P05_CHRONO_VANGUARD: u8 = 21;
    pub const P06_DRONE_INFECTION: u8 = 22;
    pub const P07_BERSERKER_BLOOD: u8 = 23;
    pub const P08_ARMS_RACE: u8 = 24;
    // Faction-exclusive Prismatic (25..=27)
    pub const P09_PSYCHIC_OVERCLOCK: u8 = 25;
    pub const P10_IRON_TIDE: u8 = 26;
    pub const P11_PRISM_MATRIX: u8 = 27;

    // Batch 1.5 Silver (28..=30)
    pub const S09_JEWELED_ROUNDS: u8 = 28;
    pub const S10_DICE_MANIAC: u8 = 29;
    pub const S11_FIELD_REPAIR: u8 = 30;

    // Batch 1.5 Gold (31..=34)
    pub const G09_AIR_SUPREMACY: u8 = 31;
    pub const G10_GIANT_SLAYER: u8 = 32;
    pub const G11_VETERAN_CRADLE: u8 = 33;
    pub const G12_ARMOR_PIERCER: u8 = 34;

    // Batch 1.5 Prismatic (35..=38)
    pub const P12_KILL_FRENZY: u8 = 35;
    pub const P13_THE_COLLECTOR: u8 = 36;
    pub const P14_SECRET_PROTOCOL: u8 = 37;
    // ID 38 retired (formerly P15 Encore Draft, replaced by 4-round 6-slot system).

    // Batch 2 Silver (39..=44)
    pub const S12_VEIN_RESONANCE: u8 = 39;
    pub const S13_OVERLOAD_GRID: u8 = 40;
    pub const S14_WAR_INSURANCE: u8 = 41;
    pub const S15_FORTIFY_POSITION: u8 = 42;
    pub const S16_BULK_ORDER: u8 = 43;
    pub const S17_QUEST_TYCOON: u8 = 44;

    // Batch 2 Gold (45..=51)
    pub const G13_WOLF_PACK: u8 = 45;
    pub const G14_COUNTER_PROTOCOL: u8 = 46;
    pub const G15_IRON_CHARGE: u8 = 47;
    pub const G16_LAST_STAND: u8 = 48;
    pub const G17_ALCHEMY_TRANSMUTE: u8 = 49;
    pub const G18_QUEST_SLAYER: u8 = 50;
    pub const G19_NAVAL_SUPREMACY: u8 = 51;

    // Batch 2 Faction-exclusive Gold (52..=54)
    pub const G20_TESLA_PARALYSIS: u8 = 52;
    pub const G21_IFV_ARMOR: u8 = 53;
    pub const G22_BONE_FORGE: u8 = 54;

    // Batch 2 Prismatic (55..=61)
    pub const P16_QUANTUM_CLONE: u8 = 55;
    pub const P17_COLOSSUS_FRAME: u8 = 56;
    pub const P18_MICRO_DODGE: u8 = 57;
    pub const P19_CHAIN_LIGHTNING: u8 = 58;
    pub const P20_IRON_HIVE: u8 = 59;
    pub const P21_STASIS_FIELD: u8 = 60;
    pub const P22_BACK_TO_BASICS: u8 = 61;

    // Batch 3 Silver (62..=66)
    pub const S18_INFILTRATION_EXPERT: u8 = 62;
    pub const S19_OIL_TYCOON: u8 = 63;
    pub const S20_FLAK_NETWORK: u8 = 64;
    pub const S21_FIELD_MEDIC: u8 = 65;
    pub const S22_WAR_LOAN: u8 = 66;

    // Batch 3 Faction-exclusive Silver (67..=69)
    pub const S23_PEOPLES_MOBILIZATION: u8 = 67;
    pub const S24_ALLIED_COALITION: u8 = 68;
    pub const S25_SLAVE_CONTRACT: u8 = 69;

    // Batch 3 Gold (70..=76)
    pub const G23_MOBILE_ASSAULT: u8 = 70;
    pub const G24_SUPERWEAPON_OVERLOAD: u8 = 71;
    pub const G25_SHARPSHOOTER: u8 = 72;
    pub const G26_FORTRESS_WORKS: u8 = 73;
    pub const G27_QUEST_DEMOLITION: u8 = 74;
    pub const G28_BLOOD_VENGEANCE: u8 = 75;
    pub const G29_BROTHERS_IN_ARMS: u8 = 76;

    // Batch 3 Prismatic (77..=85)
    pub const P23_TIME_REWIND: u8 = 77;
    pub const P24_CHAIN_DETONATION: u8 = 78;
    pub const P25_LIFE_LEECH: u8 = 79;
    pub const P26_QUEST_LEGEND_LEGION: u8 = 80;
    pub const P27_IRON_PULSE: u8 = 81;
    pub const P28_COMPOUND_VAULT: u8 = 82;
    pub const P29_WHEEL_OF_FATE: u8 = 83;
    pub const P30_FORCE_REQUISITION: u8 = 84;
    pub const P31_ORBITAL_SUPPLY: u8 = 85;

    // Batch 4 (86..=103)
    pub const S26_NARROW_ESCAPE: u8 = 86;
    pub const S27_FIRST_STRIKE: u8 = 87;
    pub const S28_PROTOTYPE: u8 = 88;
    pub const S29_FRONTLINE_EXPRESS: u8 = 89;
    pub const S30_SPARE_PARTS: u8 = 90;
    pub const S31_CLOSE_QUARTERS: u8 = 91;
    pub const G30_FOCUS_FIRE: u8 = 92;
    pub const G31_ARMOR_PLATES: u8 = 93;
    pub const G32_SHARED_GLORY: u8 = 94;
    pub const G33_MOBILIZATION: u8 = 95;
    pub const G34_AMMO_RECOVERY: u8 = 96;
    pub const G35_OVERKILL: u8 = 97;
    pub const P32_ENERGY_SHIELD: u8 = 98;
    pub const P33_DUAL_FIRE_CONTROL: u8 = 99;
    pub const P34_DELAYED_DAMAGE: u8 = 100;
    pub const P35_FLAGSHIP: u8 = 101;
    pub const P36_GOLDEN_AGE: u8 = 102;
    pub const P37_KINETIC_SHELL: u8 = 103;
    pub const G36_GATTLING_OVERDRIVE: u8 = 104;
}

/// Faction restriction for an augment (`Any` = all factions).
#[repr(u8)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Faction {
    Any = 0,
    Allied = 1,
    Soviet = 2,
    Yuri = 3,
}

/// Static definition of one Hextech Augment.
#[derive(Clone, Copy)]
pub struct AugmentDef {
    pub id: u8,
    pub tier: Tier,
    pub faction: Faction,
    /// Earliest scheduled draft round (`1..=3`) in which this augment may enter the draft/reroll/G17 pool.
    pub min_round: u8,
    pub name: &'static str,
    /// Two concise lines for the card body (`ui.wasm` displays them cleanly).
    pub desc_line1: &'static str,
    pub desc_line2: &'static str,
    pub tag: &'static str,
    /// Draft weight for human players.
    pub weight: u16,
    /// Base draft weight when an AI house auto-picks (dynamic overrides apply for G14/G16).
    pub ai_weight: u16,
    /// Pairwise exclusion bitmask: two augments sharing any bit cannot both be picked.
    pub excl_mask: u16,
}

pub const AUGMENTS: [AugmentDef; 102] = [
    // ======================== SILVER (1..=8) ========================
    AugmentDef {
        id: id::S01_WAR_BONDS,
        tier: Tier::Silver,
        faction: Faction::Any,
        min_round: 1,
        name: "战时拨款",
        desc_line1: "立即获得 $2500 资金",
        desc_line2: "每 60 秒额外补贴 $300",
        tag: "经济",
        weight: 100,
        ai_weight: 120,
        excl_mask: excl::NONE,
    },
    AugmentDef {
        id: id::S02_RAPID_ENGINEERING,
        tier: Tier::Silver,
        faction: Faction::Any,
        min_round: 1,
        name: "极速工兵团",
        desc_line1: "全阵营建筑与单位",
        desc_line2: "建造速度永久 +30%",
        tag: "运营",
        weight: 100,
        ai_weight: 110,
        excl_mask: excl::NONE,
    },
    AugmentDef {
        id: id::S03_ELITE_DRAFT,
        tier: Tier::Silver,
        faction: Faction::Any,
        min_round: 1,
        name: "精锐征召",
        desc_line1: "现有最多 6 个战斗单位晋升",
        desc_line2: "新造步兵出生即老兵",
        tag: "步兵",
        weight: 100,
        ai_weight: 100,
        excl_mask: excl::NONE,
    },
    AugmentDef {
        id: id::S04_IRON_BASTION,
        tier: Tier::Silver,
        faction: Faction::Any,
        min_round: 1,
        name: "钢铁防线",
        desc_line1: "己方所有建筑护甲 +35%",
        desc_line2: "每 8 秒自动回复 3% 生命",
        tag: "防御",
        weight: 100,
        ai_weight: 100,
        excl_mask: excl::NONE,
    },
    AugmentDef {
        id: id::S05_RECON_COMMAND,
        tier: Tier::Silver,
        faction: Faction::Any,
        min_round: 1,
        name: "前线侦察令",
        desc_line1: "获得 1 次免费间谍侦察机",
        desc_line2: "空降 2 辆快速侦察载具+$800",
        tag: "侦察",
        weight: 90,
        ai_weight: 70,
        excl_mask: excl::NONE,
    },
    AugmentDef {
        id: id::S06_BLITZ_MARCH,
        tier: Tier::Silver,
        faction: Faction::Any,
        min_round: 1,
        name: "闪电行军",
        desc_line1: "步兵与地面载具移速 +25%",
        desc_line2: "车身转向速度 +35%",
        tag: "机动",
        weight: 100,
        ai_weight: 100,
        excl_mask: excl::NONE,
    },
    AugmentDef {
        id: id::S07_LONG_BARRELS,
        tier: Tier::Silver,
        faction: Faction::Any,
        min_round: 1,
        name: "精密射控",
        desc_line1: "全军战斗单位与防御塔",
        desc_line2: "武器射程永久 +1.5 格",
        tag: "射程",
        weight: 100,
        ai_weight: 110,
        excl_mask: excl::NONE,
    },
    AugmentDef {
        id: id::S08_FIELD_SALVAGE,
        tier: Tier::Silver,
        faction: Faction::Any,
        min_round: 1,
        name: "战地回收",
        desc_line1: "己方战斗单位被摧毁时",
        desc_line2: "立即返还 25% 造价资金",
        tag: "经济",
        weight: 100,
        ai_weight: 100,
        excl_mask: excl::NONE,
    },
    // ======================== GOLD (9..=16) ========================
    AugmentDef {
        id: id::G01_BLOOD_BOUNTY,
        tier: Tier::Gold,
        faction: Faction::Any,
        min_round: 1,
        name: "以战养战",
        desc_line1: "击杀敌军回复自身 25% 血量",
        desc_line2: "并获得目标 20% 造价赏金",
        tag: "续航",
        weight: 100,
        ai_weight: 120,
        excl_mask: excl::NONE,
    },
    AugmentDef {
        id: id::G02_RAD_MARTYRDOM,
        tier: Tier::Gold,
        faction: Faction::Any,
        min_round: 1,
        name: "辐射亡语",
        desc_line1: "己方载具阵亡时在原地引爆",
        desc_line2: "高能爆炸波重创周围敌军",
        tag: "亡语",
        weight: 100,
        ai_weight: 100,
        excl_mask: excl::NONE,
    },
    AugmentDef {
        id: id::G04_REACTIVE_ARMOR,
        tier: Tier::Gold,
        faction: Faction::Any,
        min_round: 1,
        name: "尖刺装甲",
        desc_line1: "全军战斗单位护甲永久 +20%",
        desc_line2: "并反弹 25% 承受伤害给攻击者",
        tag: "反伤",
        weight: 100,
        ai_weight: 105,
        excl_mask: excl::NONE,
    },
    AugmentDef {
        id: id::G05_SWARM_DOCTRINE,
        tier: Tier::Gold,
        faction: Faction::Any,
        min_round: 1,
        name: "虫海战术",
        desc_line1: "每建造 1 辆地面载具",
        desc_line2: "工厂旁免费附赠 2 名步兵",
        tag: "暴兵",
        weight: 100,
        ai_weight: 110,
        excl_mask: excl::NONE,
    },
    AugmentDef {
        id: id::G06_IRON_SUPPORT,
        tier: Tier::Gold,
        faction: Faction::Any,
        min_round: 2,
        name: "紧急铁幕支援",
        desc_line1: "立即获得 1 次免费铁幕装置",
        desc_line2: "使用后每 5 分钟自动补充 1 次",
        tag: "超武",
        weight: 95,
        ai_weight: 60,
        excl_mask: excl::BASICS_IRON,
    },
    AugmentDef {
        id: id::G07_OVERCLOCK_LOADER,
        tier: Tier::Gold,
        faction: Faction::Any,
        min_round: 1,
        name: "超频装填",
        desc_line1: "全军武器射速提升 +30%",
        desc_line2: "代价：单位移速降低 10%",
        tag: "火力",
        weight: 100,
        ai_weight: 105,
        excl_mask: excl::OVERCLOCK_GLASS,
    },
    AugmentDef {
        id: id::G08_ELITE_PARADROP,
        tier: Tier::Gold,
        faction: Faction::Any,
        min_round: 2,
        name: "精英伞兵营",
        desc_line1: "立即并在之后每 4 分钟",
        desc_line2: "在基地空降 5 名三星精锐步兵",
        tag: "召唤",
        weight: 100,
        ai_weight: 110,
        excl_mask: excl::NONE,
    },
    // ======================== PRISMATIC (17..=24) ========================
    AugmentDef {
        id: id::P01_GLASS_CANNON,
        tier: Tier::Prismatic,
        faction: Faction::Any,
        min_round: 1,
        name: "玻璃大炮",
        desc_line1: "全军火力 +75%、射速 +25%",
        desc_line2: "代价：承受伤害 +45%",
        tag: "极限输出",
        weight: 100,
        ai_weight: 95,
        excl_mask: excl::OVERCLOCK_GLASS,
    },
    AugmentDef {
        id: id::P02_DOUBLE_SALVO,
        tier: Tier::Prismatic,
        faction: Faction::Any,
        min_round: 1,
        name: "双重齐射",
        desc_line1: "己方地面载具每次开火触发",
        desc_line2: "急速二连发齐射(可叠三连发)",
        tag: "规则改写",
        weight: 100,
        ai_weight: 115,
        excl_mask: excl::SALVO_DUAL_FIRE,
    },
    AugmentDef {
        id: id::P03_SECOND_WIND,
        tier: Tier::Prismatic,
        faction: Faction::Any,
        min_round: 2,
        name: "回光返照",
        desc_line1: "载具/空军致命伤锁血12秒，射速+50%移速+20%",
        desc_line2: "仅击杀回15%血(最多2次)，冷却6分钟",
        tag: "规则改写",
        weight: 100,
        ai_weight: 115,
        excl_mask: excl::NONE,
    },
    AugmentDef {
        id: id::P04_ORBITAL_STRIKE,
        tier: Tier::Prismatic,
        faction: Faction::Any,
        min_round: 1,
        name: "天基打击",
        desc_line1: "每2分钟对视野内敌方野战部队重轰",
        desc_line2: "至多锁定4个分散目标(不锁定建筑)",
        tag: "支援打击",
        weight: 100,
        ai_weight: 100,
        excl_mask: excl::NONE,
    },
    AugmentDef {
        id: id::P05_CHRONO_VANGUARD,
        tier: Tier::Prismatic,
        faction: Faction::Any,
        min_round: 3,
        name: "超时空奇袭",
        desc_line1: "前沿召唤2辆免心控三星重坦(尤里双天启)",
        desc_line2: "且全军永久免疫超时空与 EMP",
        tag: "奇袭",
        weight: 100,
        ai_weight: 110,
        excl_mask: excl::NONE,
    },
    AugmentDef {
        id: id::P06_DRONE_INFECTION,
        tier: Tier::Prismatic,
        faction: Faction::Any,
        min_round: 1,
        name: "恐怖感染",
        desc_line1: "击杀敌方载具时有 65% 概率在残骸处",
        desc_line2: "生成 1 只恐怖机器人(落地无敌3秒)",
        tag: "机制联动",
        weight: 100,
        ai_weight: 105,
        excl_mask: excl::NONE,
    },
    AugmentDef {
        id: id::P07_BERSERKER_BLOOD,
        tier: Tier::Prismatic,
        faction: Faction::Any,
        min_round: 1,
        name: "狂战血统",
        desc_line1: "生命低于 50% 时进入红光狂暴",
        desc_line2: "火力 +60%、射速 +40%、移速 +30%",
        tag: "狂暴",
        weight: 100,
        ai_weight: 115,
        excl_mask: excl::NONE,
    },
    AugmentDef {
        id: id::P08_ARMS_RACE,
        tier: Tier::Prismatic,
        faction: Faction::Any,
        min_round: 3,
        name: "终极军备竞赛",
        desc_line1: "立即获得 $5000 + 建造速度 +60%",
        desc_line2: "并授予 1 次免费终极超武",
        tag: "终局运营",
        weight: 95,
        ai_weight: 90,
        excl_mask: excl::BASICS_ARMS,
    },
    // ======================== FACTION PRISMATIC (25..=27) ========================
    AugmentDef {
        id: id::P09_PSYCHIC_OVERCLOCK,
        tier: Tier::Prismatic,
        faction: Faction::Yuri,
        min_round: 2,
        name: "心灵超频",
        desc_line1: "复制人/尤里X/心控塔双倍心控",
        desc_line2: "脑车超6个单位才过载，赠复制人",
        tag: "尤里专属",
        weight: 160,
        ai_weight: 140,
        excl_mask: excl::NONE,
    },
    AugmentDef {
        id: id::P10_IRON_TIDE,
        tier: Tier::Prismatic,
        faction: Faction::Soviet,
        min_round: 2,
        name: "钢铁洪流",
        desc_line1: "重坦与基洛夫移速+30%/护甲+35%",
        desc_line2: "天启/基洛夫双倍齐射+自愈，赠天启",
        tag: "苏军专属",
        weight: 160,
        ai_weight: 140,
        excl_mask: excl::NONE,
    },
    AugmentDef {
        id: id::P11_PRISM_MATRIX,
        tier: Tier::Prismatic,
        faction: Faction::Allied,
        min_round: 2,
        name: "光棱矩阵",
        desc_line1: "光棱/幻影/超时空射程+2/火力+25%",
        desc_line2: "射速+35%/双光束折射，赠光棱",
        tag: "盟军专属",
        weight: 160,
        ai_weight: 140,
        excl_mask: excl::NONE,
    },
    // ======================== BATCH 1.5 SILVER (28..=30) ========================
    AugmentDef {
        id: id::S09_JEWELED_ROUNDS,
        tier: Tier::Silver,
        faction: Faction::Any,
        min_round: 1,
        name: "珠光弹头",
        desc_line1: "全军所有单位攻击获得 20% 暴击率",
        desc_line2: "暴击命中时造成 150% 伤害",
        tag: "暴击",
        weight: 100,
        ai_weight: 110,
        excl_mask: excl::NONE,
    },
    AugmentDef {
        id: id::S10_DICE_MANIAC,
        tier: Tier::Silver,
        faction: Faction::Any,
        min_round: 1,
        name: "掷骰狂人",
        desc_line1: "立即获得 $1000 军费补助",
        desc_line2: "之后每轮每张卡 +2 次独立刷新",
        tag: "刷新",
        weight: 95,
        ai_weight: 40,
        excl_mask: excl::NONE,
    },
    AugmentDef {
        id: id::S11_FIELD_REPAIR,
        tier: Tier::Silver,
        faction: Faction::Any,
        min_round: 1,
        name: "战地急修",
        desc_line1: "己方所有受损地面载具每 8 秒",
        desc_line2: "自动修复 4% 最大生命值",
        tag: "续航",
        weight: 100,
        ai_weight: 110,
        excl_mask: excl::NONE,
    },
    // ======================== BATCH 1.5 GOLD (31..=34) ========================
    AugmentDef {
        id: id::G09_AIR_SUPREMACY,
        tier: Tier::Gold,
        faction: Faction::Any,
        min_round: 2,
        name: "制空霸权",
        desc_line1: "空军移速+25%/甲+30%/射速+30%",
        desc_line2: "立即获赠老兵主力空中单位增援",
        tag: "空军",
        weight: 95,
        ai_weight: 90,
        excl_mask: excl::BASICS_AIR,
    },
    AugmentDef {
        id: id::G10_GIANT_SLAYER,
        tier: Tier::Gold,
        faction: Faction::Any,
        min_round: 1,
        name: "巨人杀手",
        desc_line1: "己方步兵与轻型载具(生命<400)",
        desc_line2: "攻击重型载具(>=400)造成 +40% 伤害",
        tag: "反重甲",
        weight: 100,
        ai_weight: 105,
        excl_mask: excl::NONE,
    },
    AugmentDef {
        id: id::G11_VETERAN_CRADLE,
        tier: Tier::Gold,
        faction: Faction::Any,
        min_round: 1,
        name: "老兵摇篮",
        desc_line1: "全军击杀获取双倍晋升经验",
        desc_line2: "升星立即回满血并获 24 秒金光狂暴",
        tag: "晋升",
        weight: 100,
        ai_weight: 110,
        excl_mask: excl::NONE,
    },
    AugmentDef {
        id: id::G12_ARMOR_PIERCER,
        tier: Tier::Gold,
        faction: Faction::Any,
        min_round: 1,
        name: "破盾穿甲",
        desc_line1: "全军火力 +15%、暴击率 +15%",
        desc_line2: "对建筑与重型目标额外 +20% 伤害",
        tag: "穿甲",
        weight: 100,
        ai_weight: 115,
        excl_mask: excl::NONE,
    },
    // ======================== BATCH 1.5 PRISMATIC (35..=38) ========================
    AugmentDef {
        id: id::P12_KILL_FRENZY,
        tier: Tier::Prismatic,
        faction: Faction::Any,
        min_round: 1,
        name: "海牛狂热",
        desc_line1: "每次击杀叠 1 层狂热(上限 5 层)",
        desc_line2: "满层射速+50%/移速+30%/火力+25%",
        tag: "连杀",
        weight: 100,
        ai_weight: 115,
        excl_mask: excl::NONE,
    },
    AugmentDef {
        id: id::P13_THE_COLLECTOR,
        tier: Tier::Prismatic,
        faction: Faction::Any,
        min_round: 1,
        name: "收集者处决",
        desc_line1: "全军暴击率 +30%(暴击伤害 175%)",
        desc_line2: "直接处决 <15% 血敌军并赏 $150",
        tag: "处决",
        weight: 100,
        ai_weight: 115,
        excl_mask: excl::NONE,
    },
    AugmentDef {
        id: id::P14_SECRET_PROTOCOL,
        tier: Tier::Prismatic,
        faction: Faction::Any,
        min_round: 3,
        name: "秘密科技协议",
        desc_line1: "立即召唤 1 辆跨阵营三星顶级重坦",
        desc_line2: "8 分钟内全阵营正常科技无前提直造",
        tag: "黑科技",
        weight: 95,
        ai_weight: 105,
        excl_mask: excl::BASICS_SECRET,
    },
    // ======================== BATCH 2 SILVER (39..=44) ========================
    AugmentDef {
        id: id::S12_VEIN_RESONANCE,
        tier: Tier::Silver,
        faction: Faction::Any,
        min_round: 1,
        name: "矿脉共鸣",
        desc_line1: "矿车与奴隶每次卸矿额外 +$7/捆",
        desc_line2: "矿车与奴隶矿场护甲 +30%",
        tag: "经济",
        weight: 100,
        ai_weight: 105,
        excl_mask: excl::NONE,
    },
    AugmentDef {
        id: id::S13_OVERLOAD_GRID,
        tier: Tier::Silver,
        faction: Faction::Any,
        min_round: 1,
        name: "超载电网",
        desc_line1: "电厂发电量 +50%",
        desc_line2: "电力每盈余 100，全军射速+3%(上限15%)",
        tag: "电力",
        weight: 100,
        ai_weight: 105,
        excl_mask: excl::NONE,
    },
    AugmentDef {
        id: id::S14_WAR_INSURANCE,
        tier: Tier::Silver,
        faction: Faction::Any,
        min_round: 1,
        name: "战争保险",
        desc_line1: "建筑被敌摧毁返还 30% 造价",
        desc_line2: "首次失去全部建造场时空投 1 辆基地车",
        tag: "保险",
        weight: 100,
        ai_weight: 95,
        excl_mask: excl::NONE,
    },
    AugmentDef {
        id: id::S15_FORTIFY_POSITION,
        tier: Tier::Silver,
        faction: Faction::Any,
        min_round: 1,
        name: "固守阵地",
        desc_line1: "部署单位火力与护甲 +30%",
        desc_line2: "驻军建筑护甲 +50%，防御塔护甲 +20%",
        tag: "阵地",
        weight: 100,
        ai_weight: 95,
        excl_mask: excl::NONE,
    },
    AugmentDef {
        id: id::S16_BULK_ORDER,
        tier: Tier::Silver,
        faction: Faction::Any,
        min_round: 1,
        name: "批量订单",
        desc_line1: "每生产 6 个常规战斗单位",
        desc_line2: "返还这批单位总造价的 20%",
        tag: "生产",
        weight: 100,
        ai_weight: 105,
        excl_mask: excl::NONE,
    },
    AugmentDef {
        id: id::S17_QUEST_TYCOON,
        tier: Tier::Silver,
        faction: Faction::Any,
        min_round: 1,
        name: "任务：资本家",
        desc_line1: "任务：累计卸载 260 捆矿石",
        desc_line2: "奖励：建造速度+25%、每60秒+$450",
        tag: "任务",
        weight: 100,
        ai_weight: 100,
        excl_mask: excl::NONE,
    },
    // ======================== BATCH 2 GOLD (45..=51) ========================
    AugmentDef {
        id: id::G13_WOLF_PACK,
        tier: Tier::Gold,
        faction: Faction::Any,
        min_round: 1,
        name: "群狼战术",
        desc_line1: "4 格内每有 1 个同型友军",
        desc_line2: "火力 +5%(上限 +30%)",
        tag: "协同",
        weight: 100,
        ai_weight: 105,
        excl_mask: excl::NONE,
    },
    AugmentDef {
        id: id::G14_COUNTER_PROTOCOL,
        tier: Tier::Gold,
        faction: Faction::Any,
        min_round: 1,
        name: "反制协议",
        desc_line1: "免辐射毒气，重型免心控/轻中20秒挣脱",
        desc_line2: "受到超级武器伤害 -50%",
        tag: "反制",
        weight: 95,
        ai_weight: 85,
        excl_mask: excl::NONE,
    },
    AugmentDef {
        id: id::G15_IRON_CHARGE,
        tier: Tier::Gold,
        faction: Faction::Any,
        min_round: 1,
        name: "钢铁冲锋",
        desc_line1: "碾压敌军回 20% 血并获 4 秒加速护甲",
        desc_line2: "原生可碾压地面载具移速 +15%",
        tag: "碾压",
        weight: 100,
        ai_weight: 100,
        excl_mask: excl::NONE,
    },
    AugmentDef {
        id: id::G16_LAST_STAND,
        tier: Tier::Gold,
        faction: Faction::Any,
        min_round: 2,
        name: "绝境反击",
        desc_line1: "总资产低于敌方均值 60% 时",
        desc_line2: "火力+35%、造速+35%、每30秒+$400",
        tag: "翻盘",
        weight: 90,
        ai_weight: 80,
        excl_mask: excl::NONE,
    },
    AugmentDef {
        id: id::G17_ALCHEMY_TRANSMUTE,
        tier: Tier::Gold,
        faction: Faction::Any,
        min_round: 1,
        name: "炼金转化",
        desc_line1: "放弃本卡，随机获 1 张可用棱彩",
        desc_line2: "每局仅可转化一次(含代价卡)",
        tag: "赌博",
        weight: 85,
        ai_weight: 40,
        excl_mask: excl::NONE,
    },
    AugmentDef {
        id: id::G18_QUEST_SLAYER,
        tier: Tier::Gold,
        faction: Faction::Any,
        min_round: 1,
        name: "任务：百人斩",
        desc_line1: "任务：全军累计击杀 35 个敌军",
        desc_line2: "奖励：火力+25%/射速+15%，全军升1级",
        tag: "任务",
        weight: 100,
        ai_weight: 105,
        excl_mask: excl::NONE,
    },
    AugmentDef {
        id: id::G19_NAVAL_SUPREMACY,
        tier: Tier::Gold,
        faction: Faction::Any,
        min_round: 1,
        name: "海上霸主",
        desc_line1: "海军移速+25%、护甲+30%、射程+1格",
        desc_line2: "立即在船坞旁赠送老兵主力舰队",
        tag: "海军",
        weight: 110,
        ai_weight: 120,
        excl_mask: excl::NONE,
    },
    // ======================== BATCH 2 FACTION GOLD (52..=54) ========================
    AugmentDef {
        id: id::G20_TESLA_PARALYSIS,
        tier: Tier::Gold,
        faction: Faction::Soviet,
        min_round: 1,
        name: "电磁麻痹",
        desc_line1: "磁暴线圈/步兵/磁能坦克火力 +30%",
        desc_line2: "命中敌方地面载具使其瘫痪 3 秒",
        tag: "苏军专属",
        weight: 130,
        ai_weight: 120,
        excl_mask: excl::NONE,
    },
    AugmentDef {
        id: id::G21_IFV_ARMOR,
        tier: Tier::Gold,
        faction: Faction::Allied,
        min_round: 1,
        name: "多功能装甲",
        desc_line1: "多功能车有乘员时火力+40%/护甲+30%",
        desc_line2: "立即赠送 2 辆老兵多功能步兵车",
        tag: "盟军专属",
        weight: 130,
        ai_weight: 120,
        excl_mask: excl::NONE,
    },
    AugmentDef {
        id: id::G22_BONE_FORGE,
        tier: Tier::Gold,
        faction: Faction::Yuri,
        min_round: 1,
        name: "碎骨熔炉",
        desc_line1: "己方步兵阵亡 25% 概率复生狂兽人",
        desc_line2: "全军狂兽人移速 +25%、护甲 +25%",
        tag: "尤里专属",
        weight: 130,
        ai_weight: 120,
        excl_mask: excl::NONE,
    },
    // ======================== BATCH 2 PRISMATIC (55..=61) ========================
    AugmentDef {
        id: id::P16_QUANTUM_CLONE,
        tier: Tier::Prismatic,
        faction: Faction::Any,
        min_round: 1,
        name: "量子复制",
        desc_line1: "生产常规战斗单位时 33% 概率",
        desc_line2: "额外生成 1 个免费复制体",
        tag: "复制",
        weight: 100,
        ai_weight: 110,
        excl_mask: excl::NONE,
    },
    AugmentDef {
        id: id::P17_COLOSSUS_FRAME,
        tier: Tier::Prismatic,
        faction: Faction::Any,
        min_round: 1,
        name: "巨像体质",
        desc_line1: "全军耐久 +45%、火力 +15%",
        desc_line2: "代价：移速 -15%",
        tag: "体型",
        weight: 100,
        ai_weight: 105,
        excl_mask: excl::COLOSSUS_DODGE,
    },
    AugmentDef {
        id: id::P18_MICRO_DODGE,
        tier: Tier::Prismatic,
        faction: Faction::Any,
        min_round: 1,
        name: "微型闪避",
        desc_line1: "全军 25% 概率闪避攻击、移速 +30%",
        desc_line2: "代价：火力 -10%",
        tag: "体型",
        weight: 100,
        ai_weight: 100,
        excl_mask: excl::COLOSSUS_DODGE,
    },
    AugmentDef {
        id: id::P19_CHAIN_LIGHTNING,
        tier: Tier::Prismatic,
        faction: Faction::Any,
        min_round: 1,
        name: "连锁闪电",
        desc_line1: "攻击命中 35% 概率连锁弹射",
        desc_line2: "对4格内至多3敌造成60/40/25%伤",
        tag: "弹射",
        weight: 100,
        ai_weight: 110,
        excl_mask: excl::NONE,
    },
    AugmentDef {
        id: id::P20_IRON_HIVE,
        tier: Tier::Prismatic,
        faction: Faction::Any,
        min_round: 1,
        name: "钢铁母巢",
        desc_line1: "每90秒至多2座重工各免费产1辆主战坦克",
        desc_line2: "存活上限 8 辆(盟/尤出生即老兵)",
        tag: "召唤",
        weight: 100,
        ai_weight: 110,
        excl_mask: excl::NONE,
    },
    AugmentDef {
        id: id::P21_STASIS_FIELD,
        tier: Tier::Prismatic,
        faction: Faction::Any,
        min_round: 1,
        name: "时空凝滞力场",
        desc_line1: "敌方地面单位进入己方建筑 7 格内",
        desc_line2: "移速 -45%、射速 -30%",
        tag: "领域",
        weight: 100,
        ai_weight: 100,
        excl_mask: excl::NONE,
    },
    AugmentDef {
        id: id::P22_BACK_TO_BASICS,
        tier: Tier::Prismatic,
        faction: Faction::Any,
        min_round: 1,
        name: "返璞归真",
        desc_line1: "永久禁用超武、英雄与全部空军",
        desc_line2: "陆海全军攻防 +25%、造速 +20%",
        tag: "取舍",
        weight: 90,
        ai_weight: 65,
        excl_mask: excl::BACK_TO_BASICS_ALL,
    },
    // ======================== BATCH 3 SILVER (62..=66) ========================
    AugmentDef {
        id: id::S18_INFILTRATION_EXPERT,
        tier: Tier::Silver,
        faction: Faction::Any,
        min_round: 1,
        name: "渗透专家",
        desc_line1: "工程师与间谍生命 +100%、移速 +30%",
        desc_line2: "占领与渗透额外获资金，赠 1 名工程师",
        tag: "渗透",
        weight: 100,
        ai_weight: 90,
        excl_mask: excl::NONE,
    },
    AugmentDef {
        id: id::S19_OIL_TYCOON,
        tier: Tier::Silver,
        faction: Faction::Any,
        min_round: 1,
        name: "油田大亨",
        desc_line1: "科技油井收益翻倍，科技建筑护甲 +50%",
        desc_line2: "首次占领每座科技建筑立即 +$750",
        tag: "经济",
        weight: 100,
        ai_weight: 75,
        excl_mask: excl::NONE,
    },
    AugmentDef {
        id: id::S20_FLAK_NETWORK,
        tier: Tier::Silver,
        faction: Faction::Any,
        min_round: 1,
        name: "防空火网",
        desc_line1: "纯防空单位与防空塔射程 +2 格",
        desc_line2: "全军对空中单位伤害 +35%",
        tag: "防空",
        weight: 100,
        ai_weight: 90,
        excl_mask: excl::NONE,
    },
    AugmentDef {
        id: id::S21_FIELD_MEDIC,
        tier: Tier::Silver,
        faction: Faction::Any,
        min_round: 1,
        name: "战地医疗",
        desc_line1: "己方受损步兵每 8 秒回复 5% 生命",
        desc_line2: "驻军与载员步兵回血翻倍",
        tag: "续航",
        weight: 100,
        ai_weight: 100,
        excl_mask: excl::NONE,
    },
    AugmentDef {
        id: id::S22_WAR_LOAN,
        tier: Tier::Silver,
        faction: Faction::Any,
        min_round: 1,
        name: "战争债券",
        desc_line1: "立即借入 $3500 启动资金",
        desc_line2: "60秒后每45秒还款$500(共8期)",
        tag: "借贷",
        weight: 90,
        ai_weight: 45,
        excl_mask: excl::NONE,
    },
    // ======================== BATCH 3 FACTION SILVER (67..=69) ========================
    AugmentDef {
        id: id::S23_PEOPLES_MOBILIZATION,
        tier: Tier::Silver,
        faction: Faction::Soviet,
        min_round: 1,
        name: "人民动员令",
        desc_line1: "动员兵与防空步兵甲 +25%、返现 15%",
        desc_line2: "每产 5 名步兵附赠 1 名老兵动员兵",
        tag: "苏军专属",
        weight: 120,
        ai_weight: 110,
        excl_mask: excl::NONE,
    },
    AugmentDef {
        id: id::S24_ALLIED_COALITION,
        tier: Tier::Silver,
        faction: Faction::Allied,
        min_round: 1,
        name: "多国联合指挥部",
        desc_line1: "解锁全部盟军国家特色单位",
        desc_line2: "全部盟军国家特色单位攻防 +10%",
        tag: "盟军专属",
        weight: 120,
        ai_weight: 110,
        excl_mask: excl::NONE,
    },
    AugmentDef {
        id: id::S25_SLAVE_CONTRACT,
        tier: Tier::Silver,
        faction: Faction::Yuri,
        min_round: 1,
        name: "奴隶主契约",
        desc_line1: "奴隶生命 +100%、移速 +25%",
        desc_line2: "奴隶卸矿 +$5/捆，矿场被毁返 50%",
        tag: "尤里专属",
        weight: 120,
        ai_weight: 110,
        excl_mask: excl::NONE,
    },
    // ======================== BATCH 3 GOLD (70..=76) ========================
    AugmentDef {
        id: id::G23_MOBILE_ASSAULT,
        tier: Tier::Gold,
        faction: Faction::Any,
        min_round: 1,
        name: "机动运兵",
        desc_line1: "运输载具移速 +25%、护甲 +30%",
        desc_line2: "舱内回血，乘员下车 10 秒火力 +30%",
        tag: "运输",
        weight: 100,
        ai_weight: 85,
        excl_mask: excl::NONE,
    },
    AugmentDef {
        id: id::G24_SUPERWEAPON_OVERLOAD,
        tier: Tier::Gold,
        faction: Faction::Any,
        min_round: 2,
        name: "超武过载",
        desc_line1: "超武每轮起步直接获得 26% 充能",
        desc_line2: "发射超武 +$800，超武建筑护甲 +40%",
        tag: "超武",
        weight: 100,
        ai_weight: 100,
        excl_mask: excl::BASICS_SW_OVERLOAD,
    },
    AugmentDef {
        id: id::G25_SHARPSHOOTER,
        tier: Tier::Gold,
        faction: Faction::Any,
        min_round: 1,
        name: "神射手",
        desc_line1: "步兵对步兵伤害 +50%，精锐射程 +1",
        desc_line2: "攻击半血以下非英雄步兵 20% 斩杀",
        tag: "反步兵",
        weight: 100,
        ai_weight: 100,
        excl_mask: excl::NONE,
    },
    AugmentDef {
        id: id::G26_FORTRESS_WORKS,
        tier: Tier::Gold,
        faction: Faction::Any,
        min_round: 1,
        name: "要塞工事",
        desc_line1: "防御建筑护甲 +30%、每 6 秒自愈 4%",
        desc_line2: "防御建筑首次完工返还 25% 造价",
        tag: "工事",
        weight: 100,
        ai_weight: 100,
        excl_mask: excl::NONE,
    },
    AugmentDef {
        id: id::G27_QUEST_DEMOLITION,
        tier: Tier::Gold,
        faction: Faction::Any,
        min_round: 2,
        name: "任务：拆迁大队",
        desc_line1: "任务：摧毁 10 座敌方建筑",
        desc_line2: "奖励：拆建伤害 +35%、赏金 25%",
        tag: "任务",
        weight: 100,
        ai_weight: 100,
        excl_mask: excl::NONE,
    },
    AugmentDef {
        id: id::G28_BLOOD_VENGEANCE,
        tier: Tier::Gold,
        faction: Faction::Any,
        min_round: 1,
        name: "血债血偿",
        desc_line1: "非免费友军阵亡时周围友军获复仇怒火",
        desc_line2: "每层火力 +7%、射速 +4%，可叠 3 层",
        tag: "复仇",
        weight: 100,
        ai_weight: 100,
        excl_mask: excl::NONE,
    },
    AugmentDef {
        id: id::G29_BROTHERS_IN_ARMS,
        tier: Tier::Gold,
        faction: Faction::Any,
        min_round: 1,
        name: "并肩作战",
        desc_line1: "向存活盟友平分 $1500 军费",
        desc_line2: "与盟军相邻时双方火力 +18%",
        tag: "同盟",
        weight: 110,
        ai_weight: 130,
        excl_mask: excl::NONE,
    },
    // ======================== BATCH 3 PRISMATIC (77..=83) ========================
    AugmentDef {
        id: id::P23_TIME_REWIND,
        tier: Tier::Prismatic,
        faction: Faction::Any,
        min_round: 2,
        name: "时间回溯",
        desc_line1: "每 3.5 分钟复活最贵 2 个阵亡单位",
        desc_line2: "保留至多 1 级老兵，不重复回溯",
        tag: "复活",
        weight: 90,
        ai_weight: 100,
        excl_mask: excl::NONE,
    },
    AugmentDef {
        id: id::P24_CHAIN_DETONATION,
        tier: Tier::Prismatic,
        faction: Faction::Any,
        min_round: 1,
        name: "殉爆连锁",
        desc_line1: "击杀敌军时目标原地殉爆",
        desc_line2: "对2格内敌军造成目标最大生命30%伤",
        tag: "殉爆",
        weight: 100,
        ai_weight: 100,
        excl_mask: excl::NONE,
    },
    AugmentDef {
        id: id::P25_LIFE_LEECH,
        tier: Tier::Prismatic,
        faction: Faction::Any,
        min_round: 1,
        name: "生命汲取",
        desc_line1: "全军造成伤害的 15% 转化为生命",
        desc_line2: "步兵吸血提升至 25%",
        tag: "吸血",
        weight: 90,
        ai_weight: 110,
        excl_mask: excl::NONE,
    },
    AugmentDef {
        id: id::P26_QUEST_LEGEND_LEGION,
        tier: Tier::Prismatic,
        faction: Faction::Any,
        min_round: 1,
        name: "任务：传奇军团",
        desc_line1: "任务：累计 8 个单位战斗晋升至三星",
        desc_line2: "奖励：新造单位老兵(35%三星)，三星攻防+20%",
        tag: "任务",
        weight: 100,
        ai_weight: 100,
        excl_mask: excl::NONE,
    },
    AugmentDef {
        id: id::P27_IRON_PULSE,
        tier: Tier::Prismatic,
        faction: Faction::Any,
        min_round: 1,
        name: "铁幕脉冲",
        desc_line1: "每 60 秒为 6 个单位施加 14 秒无敌护盾",
        desc_line2: "优先受伤最重单位，满血则优先主力高价单位",
        tag: "无敌",
        weight: 100,
        ai_weight: 100,
        excl_mask: excl::NONE,
    },
    AugmentDef {
        id: id::P28_COMPOUND_VAULT,
        tier: Tier::Prismatic,
        faction: Faction::Any,
        min_round: 1,
        name: "复利金库",
        desc_line1: "每 45 秒按存款发 10% 利息(上限 $3000)",
        desc_line2: "每持有 $2000 现金全军火力 +3%(上限 +24%)",
        tag: "经济",
        weight: 95,
        ai_weight: 90,
        excl_mask: excl::NONE,
    },
    AugmentDef {
        id: id::P29_WHEEL_OF_FATE,
        tier: Tier::Prismatic,
        faction: Faction::Any,
        min_round: 1,
        name: "命运之轮",
        desc_line1: "立即随机获得 2 张任意品质海克斯",
        desc_line2: "白银/黄金/棱彩均可，直接落入独立槽位",
        tag: "赌博",
        weight: 90,
        ai_weight: 80,
        excl_mask: excl::NONE,
    },
    AugmentDef {
        id: id::P30_FORCE_REQUISITION,
        tier: Tier::Prismatic,
        faction: Faction::Any,
        min_round: 2,
        name: "强行征用",
        desc_line1: "击杀敌方载具时有 20% 概率直接征用",
        desc_line2: "倒戈归己方并恢复 50% 生命(含重装与基地车)",
        tag: "征用",
        weight: 95,
        ai_weight: 95,
        excl_mask: excl::NONE,
    },
    AugmentDef {
        id: id::P31_ORBITAL_SUPPLY,
        tier: Tier::Prismatic,
        faction: Faction::Any,
        min_round: 1,
        name: "轨道补给",
        desc_line1: "每 60 秒向前线空投 1 次原版风味补给",
        desc_line2: "3单位升1级 / 6单位永久攻防+25% / $2000~2900",
        tag: "补给",
        weight: 100,
        ai_weight: 100,
        excl_mask: excl::NONE,
    },
    // ======================== BATCH 4 (86..=103) ========================
    AugmentDef {
        id: id::S26_NARROW_ESCAPE,
        tier: Tier::Silver,
        faction: Faction::Any,
        min_round: 1,
        name: "死里逃生",
        desc_line1: "战车生命跌破 35% 时恢复 10%",
        desc_line2: "移速 +50% 持续 12 秒，冷却 60 秒",
        tag: "续航",
        weight: 100,
        ai_weight: 100,
        excl_mask: excl::NONE,
    },
    AugmentDef {
        id: id::S27_FIRST_STRIKE,
        tier: Tier::Silver,
        faction: Faction::Any,
        min_round: 1,
        name: "首发优势",
        desc_line1: "攻击满血敌方战斗单位",
        desc_line2: "额外造成 8% 最大生命伤害(最多100)",
        tag: "火力",
        weight: 100,
        ai_weight: 100,
        excl_mask: excl::NONE,
    },
    AugmentDef {
        id: id::S28_PROTOTYPE,
        tier: Tier::Silver,
        faction: Faction::Any,
        min_round: 1,
        name: "试验原型",
        desc_line1: "每种常规战斗单位首次生产",
        desc_line2: "返还 50% 造价并晋升为老兵",
        tag: "生产",
        weight: 100,
        ai_weight: 100,
        excl_mask: excl::NONE,
    },
    AugmentDef {
        id: id::S29_FRONTLINE_EXPRESS,
        tier: Tier::Silver,
        faction: Faction::Any,
        min_round: 1,
        name: "前线速递",
        desc_line1: "新出厂战车移速 +50%",
        desc_line2: "护甲 +25%，持续 30 秒",
        tag: "机动",
        weight: 100,
        ai_weight: 100,
        excl_mask: excl::NONE,
    },
    AugmentDef {
        id: id::S30_SPARE_PARTS,
        tier: Tier::Silver,
        faction: Faction::Any,
        min_round: 1,
        name: "备用零件",
        desc_line1: "战车生命低于 60% 且 12 秒未受伤",
        desc_line2: "自动恢复 35% 最大生命，每车一次",
        tag: "续航",
        weight: 100,
        ai_weight: 100,
        excl_mask: excl::NONE,
    },
    AugmentDef {
        id: id::S31_CLOSE_QUARTERS,
        tier: Tier::Silver,
        faction: Faction::Any,
        min_round: 1,
        name: "狭路相逢",
        desc_line1: "己方战车攻击 3 格内的敌人",
        desc_line2: "伤害 +25%，对建筑同样生效",
        tag: "火力",
        weight: 100,
        ai_weight: 100,
        excl_mask: excl::NONE,
    },
    AugmentDef {
        id: id::G30_FOCUS_FIRE,
        tier: Tier::Gold,
        faction: Faction::Any,
        min_round: 1,
        name: "集火协议",
        desc_line1: "6 秒内两个不同单位命中同一敌人",
        desc_line2: "己方对其伤害 +30%，持续 10 秒",
        tag: "协同",
        weight: 100,
        ai_weight: 100,
        excl_mask: excl::NONE,
    },
    AugmentDef {
        id: id::G31_ARMOR_PLATES,
        tier: Tier::Gold,
        faction: Faction::Any,
        min_round: 1,
        name: "反应装甲",
        desc_line1: "每辆战车 2 块装甲，抵消 70% 重击",
        desc_line2: "每 10 秒补充 1 块(单次伤害≥40)",
        tag: "防御",
        weight: 100,
        ai_weight: 100,
        excl_mask: excl::NONE,
    },
    AugmentDef {
        id: id::G32_SHARED_GLORY,
        tier: Tier::Gold,
        faction: Faction::Any,
        min_round: 1,
        name: "战功共享",
        desc_line1: "击杀时附近最多 5 个友军",
        desc_line2: "各获得目标造价 40% 的经验",
        tag: "晋升",
        weight: 100,
        ai_weight: 100,
        excl_mask: excl::NONE,
    },
    AugmentDef {
        id: id::G33_MOBILIZATION,
        tier: Tier::Gold,
        faction: Faction::Any,
        min_round: 1,
        name: "战时总动员",
        desc_line1: "每损失 $2000 战斗单位",
        desc_line2: "建造速度 +80%，持续 30 秒",
        tag: "运营",
        weight: 100,
        ai_weight: 100,
        excl_mask: excl::NONE,
    },
    AugmentDef {
        id: id::G34_AMMO_RECOVERY,
        tier: Tier::Gold,
        faction: Faction::Any,
        min_round: 1,
        name: "弹药回收",
        desc_line1: "战车击杀敌军后下次攻击 125% 伤害",
        desc_line2: "该次攻击后装填缩短 60%",
        tag: "火力",
        weight: 100,
        ai_weight: 100,
        excl_mask: excl::NONE,
    },
    AugmentDef {
        id: id::G35_OVERKILL,
        tier: Tier::Gold,
        faction: Faction::Any,
        min_round: 1,
        name: "伤害溢出",
        desc_line1: "击杀时溢出伤害转移给附近敌军",
        desc_line2: "4 格内最近目标，最多转移 300 点",
        tag: "火力",
        weight: 100,
        ai_weight: 100,
        excl_mask: excl::NONE,
    },
    AugmentDef {
        id: id::P32_ENERGY_SHIELD,
        tier: Tier::Prismatic,
        faction: Faction::Any,
        min_round: 1,
        name: "能量护盾",
        desc_line1: "移动战斗单位获得 35% 生命的护盾",
        desc_line2: "连续 20 秒未受伤后每秒恢复 5%",
        tag: "防御",
        weight: 100,
        ai_weight: 100,
        excl_mask: excl::NONE,
    },
    AugmentDef {
        id: id::P33_DUAL_FIRE_CONTROL,
        tier: Tier::Prismatic,
        faction: Faction::Any,
        min_round: 1,
        name: "双重火控",
        desc_line1: "地面战车向附近另一敌人追加 75% 攻击",
        desc_line2: "无副目标时主目标额外受到 25%",
        tag: "规则改写",
        weight: 100,
        ai_weight: 100,
        excl_mask: excl::SALVO_DUAL_FIRE,
    },
    AugmentDef {
        id: id::P34_DELAYED_DAMAGE,
        tier: Tier::Prismatic,
        faction: Faction::Any,
        min_round: 2,
        name: "延迟结算",
        desc_line1: "移动战斗单位所受伤害减半立即结算",
        desc_line2: "其余 12 秒内结算，击杀清除欠伤",
        tag: "规则改写",
        weight: 100,
        ai_weight: 100,
        excl_mask: excl::NONE,
    },
    AugmentDef {
        id: id::P35_FLAGSHIP,
        tier: Tier::Prismatic,
        faction: Faction::Any,
        min_round: 2,
        name: "旗舰座驾",
        desc_line1: "最贵战车成为旗舰：耐久+150% 火力+50%",
        desc_line2: "6 格内友军火力与护甲 +20%",
        tag: "光环",
        weight: 100,
        ai_weight: 100,
        excl_mask: excl::NONE,
    },
    AugmentDef {
        id: id::P36_GOLDEN_AGE,
        tier: Tier::Prismatic,
        faction: Faction::Any,
        min_round: 1,
        name: "黄金时代",
        desc_line1: "从 5 张随机黄金海克斯中",
        desc_line2: "自由选择 2 张，各占一个独立槽位",
        tag: "规则改写",
        weight: 100,
        ai_weight: 100,
        excl_mask: excl::NONE,
    },
    AugmentDef {
        id: id::P37_KINETIC_SHELL,
        tier: Tier::Prismatic,
        faction: Faction::Any,
        min_round: 1,
        name: "动能炮弹",
        desc_line1: "战车每移动 3 格储存 1 次动能(最多2)",
        desc_line2: "消耗后伤害 +150% 并造成 75% 主炮溅射",
        tag: "机动",
        weight: 100,
        ai_weight: 100,
        excl_mask: excl::NONE,
    },
    AugmentDef {
        id: id::G36_GATTLING_OVERDRIVE,
        tier: Tier::Gold,
        faction: Faction::Yuri,
        min_round: 1,
        name: "盖特超频",
        desc_line1: "盖特坦克/机炮射程+2、攻防+30%",
        desc_line2: "连射再叠35%射速/30%火力，赠2老兵盖特",
        tag: "尤里专属",
        weight: 130,
        ai_weight: 130,
        excl_mask: excl::NONE,
    },
];

const ID_LUT: [u8; 128] = {
    let mut lut = [u8::MAX; 128];
    let mut i = 0;
    while i < AUGMENTS.len() {
        lut[AUGMENTS[i].id as usize] = i as u8;
        i += 1;
    }
    lut
};

pub fn by_id(aug_id: u8) -> Option<&'static AugmentDef> {
    let idx = *ID_LUT.get(aug_id as usize)? as usize;
    AUGMENTS.get(idx)
}
