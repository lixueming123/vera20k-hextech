//! Complete 38-card Hextech Augment catalog (11 Silver, 12 Gold, 15 Prismatic).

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

/// Stable numeric IDs for all 38 augments (`1..=38`).
pub mod id {
    // Silver (1..=8, 28..=30)
    pub const S01_WAR_BONDS: u8 = 1;
    pub const S02_RAPID_ENGINEERING: u8 = 2;
    pub const S03_ELITE_DRAFT: u8 = 3;
    pub const S04_IRON_BASTION: u8 = 4;
    pub const S05_RECON_COMMAND: u8 = 5;
    pub const S06_BLITZ_MARCH: u8 = 6;
    pub const S07_LONG_BARRELS: u8 = 7;
    pub const S08_FIELD_SALVAGE: u8 = 8;

    // Gold (9..=16, 31..=34)
    pub const G01_BLOOD_BOUNTY: u8 = 9;
    pub const G02_RAD_MARTYRDOM: u8 = 10;
    pub const G03_GHOST_ARMOR: u8 = 11;
    pub const G04_REACTIVE_ARMOR: u8 = 12;
    pub const G05_SWARM_DOCTRINE: u8 = 13;
    pub const G06_IRON_SUPPORT: u8 = 14;
    pub const G07_OVERCLOCK_LOADER: u8 = 15;
    pub const G08_ELITE_PARADROP: u8 = 16;

    // Prismatic (17..=27, 35..=38)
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

    // New Silver (28..=30)
    pub const S09_JEWELED_ROUNDS: u8 = 28;
    pub const S10_DICE_MANIAC: u8 = 29;
    pub const S11_FIELD_REPAIR: u8 = 30;

    // New Gold (31..=34)
    pub const G09_AIR_SUPREMACY: u8 = 31;
    pub const G10_GIANT_SLAYER: u8 = 32;
    pub const G11_VETERAN_CRADLE: u8 = 33;
    pub const G12_ARMOR_PIERCER: u8 = 34;

    // New Prismatic (35..=38)
    pub const P12_KILL_FRENZY: u8 = 35;
    pub const P13_THE_COLLECTOR: u8 = 36;
    pub const P14_SECRET_PROTOCOL: u8 = 37;
    pub const P15_ENCORE_DRAFT: u8 = 38;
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
    pub name: &'static str,
    /// Two concise lines for the card body (`ui.wasm` displays them cleanly).
    pub desc_line1: &'static str,
    pub desc_line2: &'static str,
    pub tag: &'static str,
    /// Draft weight for human players.
    pub weight: u16,
    /// Draft weight when an AI house auto-picks (0 = never pick for AI).
    pub ai_weight: u16,
    /// Non-zero exclusivity group: two augments sharing a group cannot both be picked.
    pub excl_group: u8,
}

pub const AUGMENTS: [AugmentDef; 38] = [
    // ======================== SILVER (8) ========================
    AugmentDef {
        id: id::S01_WAR_BONDS,
        tier: Tier::Silver,
        faction: Faction::Any,
        name: "战时拨款",
        desc_line1: "立即获得 $2500 资金",
        desc_line2: "每 60 秒额外补贴 $300",
        tag: "经济",
        weight: 100,
        ai_weight: 120,
        excl_group: 0,
    },
    AugmentDef {
        id: id::S02_RAPID_ENGINEERING,
        tier: Tier::Silver,
        faction: Faction::Any,
        name: "极速工兵团",
        desc_line1: "全阵营建筑与单位",
        desc_line2: "建造速度永久 +30%",
        tag: "运营",
        weight: 100,
        ai_weight: 110,
        excl_group: 0,
    },
    AugmentDef {
        id: id::S03_ELITE_DRAFT,
        tier: Tier::Silver,
        faction: Faction::Any,
        name: "精锐征召",
        desc_line1: "现有最多 6 个战斗单位晋升",
        desc_line2: "新造步兵出生即老兵",
        tag: "步兵",
        weight: 100,
        ai_weight: 100,
        excl_group: 0,
    },
    AugmentDef {
        id: id::S04_IRON_BASTION,
        tier: Tier::Silver,
        faction: Faction::Any,
        name: "钢铁防线",
        desc_line1: "己方所有建筑护甲 +35%",
        desc_line2: "每 8 秒自动回复 3% 生命",
        tag: "防御",
        weight: 100,
        ai_weight: 100,
        excl_group: 0,
    },
    AugmentDef {
        id: id::S05_RECON_COMMAND,
        tier: Tier::Silver,
        faction: Faction::Any,
        name: "前线侦察令",
        desc_line1: "获得 1 次免费间谍侦察机",
        desc_line2: "空降 2 辆快速侦察载具+$800",
        tag: "侦察",
        weight: 90,
        ai_weight: 70,
        excl_group: 0,
    },
    AugmentDef {
        id: id::S06_BLITZ_MARCH,
        tier: Tier::Silver,
        faction: Faction::Any,
        name: "闪电行军",
        desc_line1: "步兵与地面载具移速 +25%",
        desc_line2: "车身转向速度 +35%",
        tag: "机动",
        weight: 100,
        ai_weight: 100,
        excl_group: 0,
    },
    AugmentDef {
        id: id::S07_LONG_BARRELS,
        tier: Tier::Silver,
        faction: Faction::Any,
        name: "精密射控",
        desc_line1: "全军战斗单位与防御塔",
        desc_line2: "武器射程永久 +1.5 格",
        tag: "射程",
        weight: 100,
        ai_weight: 110,
        excl_group: 0,
    },
    AugmentDef {
        id: id::S08_FIELD_SALVAGE,
        tier: Tier::Silver,
        faction: Faction::Any,
        name: "战地回收",
        desc_line1: "己方战斗单位被摧毁时",
        desc_line2: "立即返还 25% 造价资金",
        tag: "经济",
        weight: 100,
        ai_weight: 100,
        excl_group: 0,
    },
    // ======================== GOLD (8) ========================
    AugmentDef {
        id: id::G01_BLOOD_BOUNTY,
        tier: Tier::Gold,
        faction: Faction::Any,
        name: "以战养战",
        desc_line1: "击杀敌军回复自身 25% 血量",
        desc_line2: "并获得目标 20% 造价赏金",
        tag: "续航",
        weight: 100,
        ai_weight: 120,
        excl_group: 0,
    },
    AugmentDef {
        id: id::G02_RAD_MARTYRDOM,
        tier: Tier::Gold,
        faction: Faction::Any,
        name: "辐射亡语",
        desc_line1: "己方载具阵亡时在原地引爆",
        desc_line2: "高能爆炸波重创周围敌军",
        tag: "亡语",
        weight: 100,
        ai_weight: 100,
        excl_group: 0,
    },
    AugmentDef {
        id: id::G03_GHOST_ARMOR,
        tier: Tier::Gold,
        faction: Faction::Any,
        name: "幽灵装甲",
        desc_line1: "所有己方载具获得永久潜行",
        desc_line2: "开火或遇反隐单位时显形",
        tag: "突袭",
        weight: 95,
        ai_weight: 85,
        excl_group: 0,
    },
    AugmentDef {
        id: id::G04_REACTIVE_ARMOR,
        tier: Tier::Gold,
        faction: Faction::Any,
        name: "尖刺装甲",
        desc_line1: "全军战斗单位护甲永久 +20%",
        desc_line2: "并反弹 25% 承受伤害给攻击者",
        tag: "反伤",
        weight: 100,
        ai_weight: 105,
        excl_group: 0,
    },
    AugmentDef {
        id: id::G05_SWARM_DOCTRINE,
        tier: Tier::Gold,
        faction: Faction::Any,
        name: "虫海战术",
        desc_line1: "每建造 1 辆地面载具",
        desc_line2: "工厂旁免费附赠 2 名步兵",
        tag: "暴兵",
        weight: 100,
        ai_weight: 110,
        excl_group: 0,
    },
    AugmentDef {
        id: id::G06_IRON_SUPPORT,
        tier: Tier::Gold,
        faction: Faction::Any,
        name: "紧急铁幕支援",
        desc_line1: "立即获得 1 次免费铁幕装置",
        desc_line2: "之后每 5 分钟自动补充 1 次",
        tag: "超武",
        weight: 95,
        ai_weight: 60,
        excl_group: 0,
    },
    AugmentDef {
        id: id::G07_OVERCLOCK_LOADER,
        tier: Tier::Gold,
        faction: Faction::Any,
        name: "超频装填",
        desc_line1: "全军武器射速提升 +30%",
        desc_line2: "代价：单位移速降低 10%",
        tag: "火力",
        weight: 100,
        ai_weight: 105,
        excl_group: 1,
    },
    AugmentDef {
        id: id::G08_ELITE_PARADROP,
        tier: Tier::Gold,
        faction: Faction::Any,
        name: "精英伞兵营",
        desc_line1: "立即并在之后每 4 分钟",
        desc_line2: "在基地空降 5 名三星精锐步兵",
        tag: "召唤",
        weight: 100,
        ai_weight: 110,
        excl_group: 0,
    },
    // ======================== PRISMATIC (8) ========================
    AugmentDef {
        id: id::P01_GLASS_CANNON,
        tier: Tier::Prismatic,
        faction: Faction::Any,
        name: "玻璃大炮",
        desc_line1: "全军火力 +75%、射速 +25%",
        desc_line2: "代价：承受伤害 +45%",
        tag: "极限输出",
        weight: 100,
        ai_weight: 95,
        excl_group: 1,
    },
    AugmentDef {
        id: id::P02_DOUBLE_SALVO,
        tier: Tier::Prismatic,
        faction: Faction::Any,
        name: "双重齐射",
        desc_line1: "己方地面载具每次开火触发",
        desc_line2: "急速二连发齐射(可叠三连发)",
        tag: "规则改写",
        weight: 100,
        ai_weight: 115,
        excl_group: 0,
    },
    AugmentDef {
        id: id::P03_SECOND_WIND,
        tier: Tier::Prismatic,
        faction: Faction::Any,
        name: "回光返照",
        desc_line1: "全军受致命伤锁血，射速翻倍移速+30%",
        desc_line2: "击杀回30%血/结束回25%，冷却4分钟",
        tag: "规则改写",
        weight: 100,
        ai_weight: 115,
        excl_group: 0,
    },
    AugmentDef {
        id: id::P04_ORBITAL_STRIKE,
        tier: Tier::Prismatic,
        faction: Faction::Any,
        name: "天基打击",
        desc_line1: "每3分钟对视野内敌方野战部队轰炸",
        desc_line2: "至多锁定3个分散目标(不锁定建筑)",
        tag: "支援打击",
        weight: 100,
        ai_weight: 100,
        excl_group: 0,
    },
    AugmentDef {
        id: id::P05_CHRONO_VANGUARD,
        tier: Tier::Prismatic,
        faction: Faction::Any,
        name: "超时空奇袭",
        desc_line1: "在部队前沿召唤 2 辆三星重坦",
        desc_line2: "且全军永久免疫超时空与 EMP",
        tag: "奇袭",
        weight: 100,
        ai_weight: 110,
        excl_group: 0,
    },
    AugmentDef {
        id: id::P06_DRONE_INFECTION,
        tier: Tier::Prismatic,
        faction: Faction::Any,
        name: "恐怖感染",
        desc_line1: "击杀敌方载具时有 50% 概率",
        desc_line2: "在残骸处生成 1 只恐怖机器人",
        tag: "机制联动",
        weight: 100,
        ai_weight: 105,
        excl_group: 0,
    },
    AugmentDef {
        id: id::P07_BERSERKER_BLOOD,
        tier: Tier::Prismatic,
        faction: Faction::Any,
        name: "狂战血统",
        desc_line1: "生命低于 50% 时进入红光狂暴",
        desc_line2: "火力 +60%、射速 +40%、移速 +30%",
        tag: "狂暴",
        weight: 100,
        ai_weight: 115,
        excl_group: 0,
    },
    AugmentDef {
        id: id::P08_ARMS_RACE,
        tier: Tier::Prismatic,
        faction: Faction::Any,
        name: "终极军备竞赛",
        desc_line1: "立即获得 $5000 + 建造速度 +60%",
        desc_line2: "并授予 1 次免费终极超武",
        tag: "终局运营",
        weight: 95,
        ai_weight: 90,
        excl_group: 0,
    },
    // ======================== FACTION PRISMATIC (3) ========================
    AugmentDef {
        id: id::P09_PSYCHIC_OVERCLOCK,
        tier: Tier::Prismatic,
        faction: Faction::Yuri,
        name: "心灵超频",
        desc_line1: "复制人/尤里X/心控塔双倍心控",
        desc_line2: "脑车超6个单位才过载，赠复制人",
        tag: "尤里专属",
        weight: 160,
        ai_weight: 140,
        excl_group: 0,
    },
    AugmentDef {
        id: id::P10_IRON_TIDE,
        tier: Tier::Prismatic,
        faction: Faction::Soviet,
        name: "钢铁洪流",
        desc_line1: "重坦与基洛夫移速+30%/护甲+35%",
        desc_line2: "天启/基洛夫双倍齐射+自愈，赠天启",
        tag: "苏军专属",
        weight: 160,
        ai_weight: 140,
        excl_group: 0,
    },
    AugmentDef {
        id: id::P11_PRISM_MATRIX,
        tier: Tier::Prismatic,
        faction: Faction::Allied,
        name: "光棱矩阵",
        desc_line1: "光棱/幻影/超时空射程+2/火力+25%",
        desc_line2: "射速+35%/双光束折射，赠光棱",
        tag: "盟军专属",
        weight: 160,
        ai_weight: 140,
        excl_group: 0,
    },
    // ======================== NEW SILVER (3) ========================
    AugmentDef {
        id: id::S09_JEWELED_ROUNDS,
        tier: Tier::Silver,
        faction: Faction::Any,
        name: "珠光弹头",
        desc_line1: "全军所有单位攻击获得 20% 暴击率",
        desc_line2: "暴击命中时造成 150% 伤害",
        tag: "暴击",
        weight: 100,
        ai_weight: 110,
        excl_group: 0,
    },
    AugmentDef {
        id: id::S10_DICE_MANIAC,
        tier: Tier::Silver,
        faction: Faction::Any,
        name: "掷骰狂人",
        desc_line1: "立即获得 $1000 军费补助",
        desc_line2: "之后每轮每张卡 +2 次独立刷新",
        tag: "刷新",
        weight: 95,
        ai_weight: 40,
        excl_group: 0,
    },
    AugmentDef {
        id: id::S11_FIELD_REPAIR,
        tier: Tier::Silver,
        faction: Faction::Any,
        name: "战地急修",
        desc_line1: "己方所有受损地面载具每 8 秒",
        desc_line2: "自动修复 3% 最大生命值",
        tag: "续航",
        weight: 100,
        ai_weight: 110,
        excl_group: 0,
    },
    // ======================== NEW GOLD (4) ========================
    AugmentDef {
        id: id::G09_AIR_SUPREMACY,
        tier: Tier::Gold,
        faction: Faction::Any,
        name: "制空霸权",
        desc_line1: "空军移速+25%/甲+30%/射速+30%",
        desc_line2: "立即获赠老兵主力空中单位增援",
        tag: "空军",
        weight: 95,
        ai_weight: 90,
        excl_group: 0,
    },
    AugmentDef {
        id: id::G10_GIANT_SLAYER,
        tier: Tier::Gold,
        faction: Faction::Any,
        name: "巨人杀手",
        desc_line1: "己方步兵与轻型载具(生命<450)",
        desc_line2: "攻击重型载具时造成 +35% 额外伤害",
        tag: "反重甲",
        weight: 100,
        ai_weight: 105,
        excl_group: 0,
    },
    AugmentDef {
        id: id::G11_VETERAN_CRADLE,
        tier: Tier::Gold,
        faction: Faction::Any,
        name: "老兵摇篮",
        desc_line1: "全军击杀获取双倍晋升经验",
        desc_line2: "升星立即回满血并获 24 秒金光狂暴",
        tag: "晋升",
        weight: 100,
        ai_weight: 110,
        excl_group: 0,
    },
    AugmentDef {
        id: id::G12_ARMOR_PIERCER,
        tier: Tier::Gold,
        faction: Faction::Any,
        name: "破盾穿甲",
        desc_line1: "全军火力 +15%、暴击率 +15%",
        desc_line2: "对建筑与重型目标额外 +20% 伤害",
        tag: "穿甲",
        weight: 100,
        ai_weight: 115,
        excl_group: 0,
    },
    // ======================== NEW PRISMATIC (4) ========================
    AugmentDef {
        id: id::P12_KILL_FRENZY,
        tier: Tier::Prismatic,
        faction: Faction::Any,
        name: "海牛狂热",
        desc_line1: "每次击杀叠 1 层狂热(上限 5 层)",
        desc_line2: "满层获得射速 +50% 与移速 +30%",
        tag: "连杀",
        weight: 100,
        ai_weight: 115,
        excl_group: 0,
    },
    AugmentDef {
        id: id::P13_THE_COLLECTOR,
        tier: Tier::Prismatic,
        faction: Faction::Any,
        name: "收集者处决",
        desc_line1: "全军暴击率 +30%(暴击伤害 175%)",
        desc_line2: "直接处决 <15% 血敌军并赏 $150",
        tag: "处决",
        weight: 100,
        ai_weight: 115,
        excl_group: 0,
    },
    AugmentDef {
        id: id::P14_SECRET_PROTOCOL,
        tier: Tier::Prismatic,
        faction: Faction::Any,
        name: "秘密科技协议",
        desc_line1: "立即召唤 2 辆跨阵营三星顶级重坦",
        desc_line2: "8 分钟内全阵营正常科技无前提直造",
        tag: "黑科技",
        weight: 95,
        ai_weight: 105,
        excl_group: 0,
    },
    AugmentDef {
        id: id::P15_ENCORE_DRAFT,
        tier: Tier::Prismatic,
        faction: Faction::Any,
        name: "再接再厉",
        desc_line1: "立即获得 $1200 并额外开启",
        desc_line2: "1 轮黄金级海克斯三选一(共 4 槽)",
        tag: "额外强化",
        weight: 90,
        ai_weight: 100,
        excl_group: 0,
    },
];

pub fn by_id(aug_id: u8) -> Option<&'static AugmentDef> {
    if aug_id == 0 {
        return None;
    }
    let idx = (aug_id - 1) as usize;
    AUGMENTS.get(idx).filter(|a| a.id == aug_id)
}
