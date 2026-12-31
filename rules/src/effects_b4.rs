//! Batch 4 (v3.0) Hextech augments (`S26`–`S31`, `G30`–`G35`, `P32`–`P37`).
//!
//! Decision handlers may only change module memory. World writes and display
//! variables are flushed on the following frame. Timers run only when due;
//! ongoing work uses rotating cursors over live entries.

use core::cell::Cell;
use core::sync::atomic::{AtomicI32, AtomicI64, Ordering::Relaxed};

use hextech_data::{AugmentMask, MAX_HOUSES, id};
use vera20k_sdk::prelude::*;
use vera20k_sdk::{HouseTransferredEvent, NO_HANDLE, get, lookup, set};

use crate::effects::{
    ModDmgKind, collect_living_related_houses, deal_mod_damage, first_anim, is_free_slave_unit,
    is_free_unit, is_trainable, object_category,
};
use crate::effects_b2::{HERO_TYPES, has_build_limit, is_enemy_house, is_paid_factory_birth};
use crate::rules_patch::{HEX_B4_DELAY_WH, HEX_B4_OVERFLOW_WH};
use crate::state::{self, HouseSlot};
use crate::{
    B4_DELAYED, B4_FLAGSHIP, B4_FLAGSHIP_HUD, B4_FLAGSHIP_OBJ, B4_KINETIC, B4_KINETIC_ON,
    B4_MOBILIZATION, B4_PLATES, B4_PLATES_ON, B4_SHIELD, B4_SHIELD_MAX,
};

const GRP_S26_SPEED: i32 = 700;
const GRP_S29_SPEED: i32 = 701;
const GRP_S29_ARMOR: i32 = 702;
const GRP_G33_BUILD: i32 = 703;
const GRP_G34_ROF: i32 = 704;
const GRP_P35_ARMOR: i32 = 705;
const GRP_P35_FIRE: i32 = 706;
const GRP_P35_AURA_FIRE: i32 = 708;
const GRP_P35_AURA_ARMOR: i32 = 709;

const T_TANK: u32 = 1;
const T_COMBAT: u32 = 2;
const T_ARMED: u32 = 4;
const T_HERO: u32 = 8;
const T_AIR: u32 = 16;
const T_SUICIDE: u32 = 32;

const F_PLATES: u16 = 1;
const F_SHIELD: u16 = 2;
const F_REPAIR: u16 = 4;
const F_DIRTY: u16 = 8;
const F_G34: u16 = 16;
const F_G34_RELOAD: u16 = 32;
const F_KINETIC: u16 = 64;

const SHOT_KINETIC: u8 = 1;
const SHOT_RECOVERED: u8 = 2;
const SHOT_SECONDARY: u8 = 4;
const SHOT_MAIN_BONUS: u8 = 8;

const W_AA: u16 = 1;
const W_AG: u16 = 2;
const W_SPECIAL: u16 = 4;

// A skirmish rarely fields more combat units than this. The table is the
// no_std store for decision-time state; scans use the live list only.
const UNITS_N: usize = 2048;
const TYPES_N: usize = 512;
const WEAPONS_N: usize = 512;
const MARKS_N: usize = 512;
const SHOTS_N: usize = 512;
const DEBTS_N: usize = 1024;
const ACTS_N: usize = 256;
const DIRTY_N: usize = UNITS_N;

struct Global<T>(core::cell::UnsafeCell<T>);
unsafe impl<T> Sync for Global<T> {}

impl<T> Global<T> {
    const fn new(v: T) -> Self {
        Self(core::cell::UnsafeCell::new(v))
    }
    fn get(&self) -> &T {
        unsafe { &*self.0.get() }
    }
}

trait Keyed: Copy {
    const EMPTY: Self;
    fn key(&self) -> i64;
}

struct Table<T: Keyed, const N: usize> {
    entries: [Cell<T>; N],
    // Bidirectional indices let a death remove its live slot without a walk.
    live: [Cell<u16>; N],
    index: [Cell<u16>; N],
    live_len: Cell<usize>,
    cursor: Cell<usize>,
}

impl<T: Keyed, const N: usize> Table<T, N> {
    const fn new() -> Self {
        assert!(N.is_power_of_two() && N <= u16::MAX as usize);
        Self {
            entries: [const { Cell::new(T::EMPTY) }; N],
            live: [const { Cell::new(0) }; N],
            index: [const { Cell::new(0) }; N],
            live_len: Cell::new(0),
            cursor: Cell::new(0),
        }
    }

    fn live_len(&self) -> usize {
        self.live_len.get()
    }

    fn next_live(&self) -> Option<T> {
        let len = self.live_len();
        if len == 0 {
            return None;
        }
        let i = self.cursor.get() % len;
        self.cursor.set(i + 1);
        Some(self.entries[self.live[i].get() as usize].get())
    }

    fn hash(k: i64) -> usize {
        let mut x = (k as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        x ^= x >> 29;
        x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
        x ^= x >> 32;
        (x as usize) & (N - 1)
    }

    fn find(&self, k: i64) -> Option<usize> {
        if k == 0 {
            return None;
        }
        let mut i = Self::hash(k);
        for _ in 0..N {
            let ek = self.entries[i].get().key();
            if ek == 0 {
                return None;
            }
            if ek == k {
                return Some(i);
            }
            i = (i + 1) & (N - 1);
        }
        None
    }

    fn get(&self, k: i64) -> Option<T> {
        self.find(k).map(|i| self.entries[i].get())
    }

    fn put(&self, v: T) -> bool {
        let k = v.key();
        if k == 0 {
            return false;
        }
        if let Some(i) = self.find(k) {
            self.entries[i].set(v);
            return true;
        }
        if self.live_len.get() >= N * 3 / 4 {
            return false;
        }
        let mut i = Self::hash(k);
        while self.entries[i].get().key() != 0 {
            i = (i + 1) & (N - 1);
        }
        self.entries[i].set(v);
        let n = self.live_len.get();
        self.live[n].set(i as u16);
        self.index[i].set(n as u16);
        self.live_len.set(n + 1);
        true
    }

    fn remove(&self, k: i64) {
        let Some(start) = self.find(k) else { return };
        let last = self.live_len.get() - 1;
        let tail = self.live[last].get();
        let removed = self.index[start].get();
        self.live[removed as usize].set(tail);
        self.index[tail as usize].set(removed);
        self.live_len.set(last);
        let mask = N - 1;
        let mut hole = start;
        let mut j = start;
        loop {
            j = (j + 1) & mask;
            let e = self.entries[j].get();
            let ek = e.key();
            if ek == 0 {
                break;
            }
            let home = Self::hash(ek);
            if (hole.wrapping_sub(home) & mask) < (j.wrapping_sub(home) & mask) {
                self.entries[hole].set(e);
                let pos = self.index[j].get();
                self.index[hole].set(pos);
                self.live[pos as usize].set(hole as u16);
                hole = j;
            }
        }
        self.entries[hole].set(T::EMPTY);
    }
}

#[derive(Clone, Copy)]
struct Unit {
    id: i64,
    owner: i64,
    ty: i64,
    flags: u16,
    plates: u8,
    kinetic: u8,
    plate_next: i32,
    shield: i32,
    shield_max: i32,
    shield_next: i32,
    last_combat: i32,
    s26_ready: i32,
    x: i32,
    y: i32,
    pos_frame: i32,
    pos_valid: bool,
    kinetic_dist: i32,
    g34_ready: i32,
    cycle_step: u8,
    cycle_last: i32,
    cycle_weapon: i32,
    cycle_flags: u8,
    pending: u8,
    debt: i32,
    debt_gen: i64,
}

impl Unit {
    const EMPTY: Self = Self {
        id: 0,
        owner: 0,
        ty: 0,
        flags: 0,
        plates: 0,
        kinetic: 0,
        plate_next: 0,
        shield: 0,
        shield_max: 0,
        shield_next: 0,
        last_combat: 0,
        s26_ready: 0,
        x: 0,
        y: 0,
        pos_frame: 0,
        pos_valid: false,
        kinetic_dist: 0,
        g34_ready: 0,
        cycle_step: 0,
        cycle_last: 0,
        cycle_weapon: -1,
        cycle_flags: 0,
        pending: 0,
        debt: 0,
        debt_gen: 0,
    };
}
impl Keyed for Unit {
    const EMPTY: Self = Unit::EMPTY;
    fn key(&self) -> i64 {
        self.id
    }
}

#[derive(Clone, Copy)]
struct TypeInfo {
    ty: i64,
    flags: u32,
    cost: i32,
}
impl Keyed for TypeInfo {
    const EMPTY: Self = Self {
        ty: 0,
        flags: 0,
        cost: 0,
    };
    fn key(&self) -> i64 {
        self.ty
    }
}

#[derive(Clone, Copy)]
struct WeaponInfo {
    id: i64,
    range: i32,
    min_range: i32,
    damage: i32,
    warhead: i32,
    flags: u16,
    verses: [u8; 11],
}
impl Keyed for WeaponInfo {
    const EMPTY: Self = Self {
        id: 0,
        range: 0,
        min_range: 0,
        damage: 0,
        warhead: -1,
        flags: 0,
        verses: [100; 11],
    };
    fn key(&self) -> i64 {
        self.id
    }
}

#[derive(Clone, Copy)]
struct Mark {
    key: i64,
    first: i64,
    first_at: i32,
    until: i32,
    strike_until: i32,
}
impl Keyed for Mark {
    const EMPTY: Self = Self {
        key: 0,
        first: 0,
        first_at: 0,
        until: 0,
        strike_until: 0,
    };
    fn key(&self) -> i64 {
        self.key
    }
}

#[derive(Clone, Copy)]
struct Shot {
    target: i64,
    at: i32,
    flags: u8,
    warhead: i32,
    splash_damage: i32,
}
impl Shot {
    const EMPTY: Self = Self {
        target: 0,
        at: 0,
        flags: 0,
        warhead: -1,
        splash_damage: 0,
    };
}

#[derive(Clone, Copy)]
struct ShotList {
    attacker: i64,
    len: u8,
    list: [Shot; 8],
}
impl Keyed for ShotList {
    const EMPTY: Self = Self {
        attacker: 0,
        len: 0,
        list: [Shot::EMPTY; 8],
    };
    fn key(&self) -> i64 {
        self.attacker
    }
}

#[derive(Clone, Copy)]
struct Debt {
    victim: i64,
    source: i64,
    generation: i64,
    total: i32,
    paid: i32,
    start: i32,
}
impl Blank for Debt {
    const BLANK: Self = Self {
        victim: 0,
        source: 0,
        generation: 0,
        total: 0,
        paid: 0,
        start: 0,
    };
}

impl Keyed for i64 {
    const EMPTY: Self = 0;
    fn key(&self) -> i64 {
        *self
    }
}

// Earliest deadline first. Sequence breaks ties in insertion order, including
// when multiple attackers' packets would kill the same unit on the same frame.
struct Timers<T: Blank, const N: usize> {
    items: [Cell<((i32, i64), T)>; N],
    len: Cell<usize>,
}
impl<T: Blank, const N: usize> Timers<T, N> {
    const fn new() -> Self {
        Self {
            items: [const { Cell::new(((0, 0), T::BLANK)) }; N],
            len: Cell::new(0),
        }
    }

    fn schedule(&self, due: i32, value: T) -> bool {
        let mut i = self.len.get();
        if i == N {
            return false;
        }
        let key = (due, next_seq());
        self.len.set(i + 1);
        while i > 0 {
            let parent = (i - 1) / 2;
            let item = self.items[parent].get();
            if item.0 <= key {
                break;
            }
            self.items[i].set(item);
            i = parent;
        }
        self.items[i].set((key, value));
        true
    }

    fn pop_due(&self, now: i32) -> Option<(i32, T)> {
        let n = self.len.get().checked_sub(1)?;
        let ((due, _), value) = self.items[0].get();
        if due > now {
            return None;
        }
        self.len.set(n);
        let last = self.items[n].get();
        let mut i = 0;
        while i * 2 + 1 < n {
            let mut child = i * 2 + 1;
            if child + 1 < n && self.items[child + 1].get().0 < self.items[child].get().0 {
                child += 1;
            }
            let item = self.items[child].get();
            if item.0 >= last.0 {
                break;
            }
            self.items[i].set(item);
            i = child;
        }
        self.items[i].set(last);
        Some((due, value))
    }
}

#[derive(Clone, Copy)]
struct HouseB4 {
    prototypes: [i64; 64],
    prototype_len: u8,
    losses: i32,
    build_until: i32,
    flagship: i64,
    flagship_ready: i32,
    flagship_combat: i32,
    search_after: i64,
    best: Option<Candidate>,
}
impl HouseB4 {
    const EMPTY: Self = Self {
        prototypes: [0; 64],
        prototype_len: 0,
        losses: 0,
        build_until: 0,
        flagship: 0,
        flagship_ready: 0,
        flagship_combat: 0,
        search_after: 0,
        best: None,
    };
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ActKind {
    None,
    Heal,
    Plate,
    Shield,
    Overflow,
    Splash,
    Death,
}

#[derive(Clone, Copy)]
struct Act {
    kind: ActKind,
    target: i64,
    source: i64,
    house: i64,
    source_house: i64,
    amount: i32,
    warhead: i32,
    x: i32,
    y: i32,
    flags: u32,
}
impl Act {
    const EMPTY: Self = Self {
        kind: ActKind::None,
        target: 0,
        source: 0,
        house: 0,
        source_house: 0,
        amount: 0,
        warhead: -1,
        x: 0,
        y: 0,
        flags: 0,
    };
    fn new(kind: ActKind, target: i64) -> Self {
        Self {
            kind,
            target,
            ..Self::EMPTY
        }
    }
}

trait Blank: Copy {
    const BLANK: Self;
}
impl Blank for i64 {
    const BLANK: Self = 0;
}
impl Blank for Act {
    const BLANK: Self = Act::EMPTY;
}
impl Blank for (i64, i64, i32) {
    const BLANK: Self = (0, 0, 0);
}
impl Blank for (i64, i64, i32, u8) {
    const BLANK: Self = (0, 0, 0, 0);
}

struct Queue<T: Blank, const N: usize> {
    items: [Cell<T>; N],
    head: Cell<usize>,
    len: Cell<usize>,
}
impl<T: Blank, const N: usize> Queue<T, N> {
    const fn new() -> Self {
        Self {
            items: [const { Cell::new(T::BLANK) }; N],
            head: Cell::new(0),
            len: Cell::new(0),
        }
    }
    fn push(&self, v: T) -> bool {
        let n = self.len.get();
        if n >= N {
            return false;
        }
        self.items[(self.head.get() + n) % N].set(v);
        self.len.set(n + 1);
        true
    }
    fn pop(&self) -> Option<T> {
        let n = self.len.get();
        if n == 0 {
            return None;
        }
        let h = self.head.get();
        let v = self.items[h].get();
        self.head.set((h + 1) % N);
        self.len.set(n - 1);
        Some(v)
    }
}

static UNITS: Global<Table<Unit, UNITS_N>> = Global::new(Table::new());
static TYPES: Global<Table<TypeInfo, TYPES_N>> = Global::new(Table::new());
static WEAPONS: Global<Table<WeaponInfo, WEAPONS_N>> = Global::new(Table::new());
static MARKS: Global<Table<Mark, MARKS_N>> = Global::new(Table::new());
static SHOTS: Global<Table<ShotList, SHOTS_N>> = Global::new(Table::new());
static DEBTS: Global<Timers<Debt, DEBTS_N>> = Global::new(Timers::new());
static PLATES: Global<Timers<i64, UNITS_N>> = Global::new(Timers::new());
static KINETIC: Global<Table<i64, UNITS_N>> = Global::new(Table::new());
static HOUSES: Global<[Cell<HouseB4>; MAX_HOUSES]> =
    Global::new([const { Cell::new(HouseB4::EMPTY) }; MAX_HOUSES]);
static ACTS: Global<Queue<Act, ACTS_N>> = Global::new(Queue::new());
static DIRTY: Global<Queue<i64, DIRTY_N>> = Global::new(Queue::new());

static SEQ: AtomicI64 = AtomicI64::new(1);
static ANY_B4: AtomicI32 = AtomicI32::new(0);
static ANY_FLAGSHIP: AtomicI32 = AtomicI32::new(0);
static WH_DELAY: AtomicI32 = AtomicI32::new(-2);
static WH_OVERFLOW: AtomicI32 = AtomicI32::new(-3);
static EXACT_VICTIM: AtomicI64 = AtomicI64::new(0);
static EXACT_AMOUNT: AtomicI32 = AtomicI32::new(0);

pub static TRIG_FIRE_DECIDE: AtomicI64 = AtomicI64::new(NO_HANDLE);
pub static TRIG_FIRE_EVENT: AtomicI64 = AtomicI64::new(NO_HANDLE);

fn units() -> &'static Table<Unit, UNITS_N> {
    UNITS.get()
}
fn marks() -> &'static Table<Mark, MARKS_N> {
    MARKS.get()
}
fn shots() -> &'static Table<ShotList, SHOTS_N> {
    SHOTS.get()
}

fn mark_key(target: i64, house: i64) -> i64 {
    target ^ house.rotate_left(17) ^ 0x51
}

fn next_seq() -> i64 {
    SEQ.fetch_add(1, Relaxed).max(1)
}

fn house_index(house: House) -> Option<usize> {
    state::active_slots()
        .iter()
        .position(|s| s.is_active() && s.house() == house)
}

fn hs(house: House) -> HouseB4 {
    house_index(house).map_or(HouseB4::EMPTY, |i| HOUSES.get()[i].get())
}

fn edit_hs(house: House, f: impl FnOnce(&mut HouseB4)) {
    if let Some(i) = house_index(house) {
        let mut h = HOUSES.get()[i].get();
        f(&mut h);
        HOUSES.get()[i].set(h);
    }
}

fn queue(a: Act) {
    if !ACTS.get().push(a) {
        let _ = ACTS.get().pop();
        let _ = ACTS.get().push(a);
    }
}

fn save_unit(mut u: Unit) {
    let old = units().get(u.id).unwrap_or(Unit::EMPTY);
    let changed = (old.flags ^ u.flags) & (F_SHIELD | F_PLATES | F_KINETIC) != 0
        || old.shield != u.shield
        || old.shield_max != u.shield_max
        || old.plates != u.plates
        || old.kinetic != u.kinetic
        || old.debt != u.debt;
    if changed && old.flags & F_DIRTY == 0 {
        u.flags |= F_DIRTY;
        let _ = DIRTY.get().push(u.id);
    }
    let _ = units().put(u);
}

fn truthy(s: &str) -> bool {
    matches!(
        s.trim_ascii().as_bytes().first(),
        Some(b'y' | b'Y' | b't' | b'T' | b'1')
    )
}

fn rule_yes(section: &str, key: &str) -> bool {
    let mut b = [0u8; 64];
    Rules::get(section, key, &mut b).is_ok_and(truthy)
}

fn rule_present(section: &str, key: &str) -> bool {
    let mut b = [0u8; 96];
    Rules::get(section, key, &mut b).is_ok_and(|v| {
        let v = v.trim_ascii();
        !v.is_empty() && !v.eq_ignore_ascii_case("none")
    })
}

fn classify(ty: TypeRef) -> TypeInfo {
    if let Some(t) = TYPES.get().get(ty.0) {
        return t;
    }
    let cat = get(ty, Prop::Category).unwrap_or(-1);
    let cost = get(ty, Prop::Cost).unwrap_or(0).max(0) as i32;
    let mut flags = 0u32;
    let mut nb = [0u8; 64];
    if let Ok(name) = vera20k_sdk::name_of(NameKind::TechnoType, ty.id(), &mut nb) {
        let named = |list: &[&str]| list.iter().any(|n| n.eq_ignore_ascii_case(name));
        // Multi-turret/WeaponCount units (notably `SREF` Prism Tank with `Weapon1=Comet`)
        // omit `Primary=`/`Secondary=` in stock rulesmd.ini, so check `Weapon1`/`Weapon2`,
        // `OpenTopped`, and `Spawns` alongside them.
        let armed = rule_present(name, "Primary")
            || rule_present(name, "Secondary")
            || rule_present(name, "Weapon1")
            || rule_present(name, "Weapon2")
            || rule_yes(name, "OpenTopped")
            || rule_present(name, "Spawns")
            || named(&["FV", "CARRIER", "DEST", "BFRT", "ASSH", "HORNET"]);
        let air = cat == 2
            || named(&[
                "ZEP", "DISK", "SCHP", "JUMPJET", "SHAD", "BEAG", "ORCA", "PDPLANE",
            ])
            || rule_yes(name, "JumpJet")
            || rule_yes(name, "BalloonHover");
        let naval = cat == 1 && rule_yes(name, "Naval");
        let utility = rule_yes(name, "Harvester")
            || rule_yes(name, "ResourceGatherer")
            || rule_present(name, "DeploysInto")
            || rule_yes(name, "Slaved")
            || rule_yes(name, "Civilian")
            || rule_yes(name, "Engineer")
            || named(&[
                "ENGINEER",
                "SENGINEER",
                "YENGINEER",
                "SPY",
                "SLAV",
                "HARV",
                "CMIN",
                "SMIN",
                "AMCV",
                "SMCV",
                "PCV",
                "YMCV",
            ]);
        if armed {
            flags |= T_ARMED;
        }
        if air {
            flags |= T_AIR;
        }
        if named(HERO_TYPES) {
            flags |= T_HERO;
        }
        if named(&["DTRUCK", "TERROR", "DRON"]) {
            flags |= T_SUICIDE;
        }
        if matches!(cat, 0..=2) && !utility && armed && cost > 0 {
            flags |= T_COMBAT;
        }
        if cat == 1
            && !naval
            && !air
            && !utility
            && cost > 0
            && (armed || named(&["SAPC", "LCRF", "YHVR"]))
        {
            flags |= T_TANK;
        }
    }
    let info = TypeInfo {
        ty: ty.0,
        flags,
        cost,
    };
    let _ = TYPES.get().put(info);
    info
}

fn type_info(obj: Techno) -> TypeInfo {
    obj.type_ref().map(classify).unwrap_or(TypeInfo::EMPTY)
}

fn is_tank(o: Techno) -> bool {
    type_info(o).flags & T_TANK != 0
}
fn is_combat(o: Techno) -> bool {
    type_info(o).flags & T_COMBAT != 0
}
fn alive(o: Techno) -> bool {
    !o.is_none() && get(o, Prop::Health).is_ok_and(|h| h > 0)
}
fn on_map(o: Techno) -> bool {
    alive(o) && get(o, Prop::OnMap) == Ok(1)
}
fn pos(o: Techno) -> Option<(i64, i64)> {
    Some((get(o, Prop::X).ok()?, get(o, Prop::Y).ok()?))
}
fn d2(a: (i64, i64), b: (i64, i64)) -> i64 {
    let dx = a.0 - b.0;
    let dy = a.1 - b.1;
    dx * dx + dy * dy
}
fn cell_of(p: (i64, i64)) -> vera20k_sdk::Cell {
    vera20k_sdk::Cell::at(
        (p.0 / 256).clamp(1, 511) as u16,
        (p.1 / 256).clamp(1, 511) as u16,
    )
}
fn airborne(o: Techno) -> bool {
    matches!(get(o, Prop::Layer), Ok(x) if x == Layer::Air as i64 || x == Layer::Top as i64)
}
fn isqrt(v: u64) -> u64 {
    if v == 0 {
        return 0;
    }
    let mut x = v;
    let mut y = (x + 1) / 2;
    while y < x {
        x = y;
        y = (x + v / x) / 2;
    }
    x
}
fn pct(v: i64, p: i64) -> i64 {
    ((v * p + 50) / 100).max(1)
}
fn modify(target: impl Ref, prop: Prop, factor: f64, frames: i32, group: i32) {
    let _ = Modifier::new(
        target,
        prop,
        ModifierOp::Multiply,
        fixed(factor),
        frames,
        0,
        group,
    );
}
fn anim(at: impl Ref, names: &[&str]) {
    if let Some(a) = first_anim(names) {
        let _ = Action::spawn_anim(at, a);
    }
}

fn nearby_owned(
    house: House,
    center: (i64, i64),
    radius: i32,
    reserve: i32,
    mut f: impl FnMut(Techno, i64) -> bool,
) {
    let mut q = Find::objects()
        .owned_by(house)
        .near(cell_of(center), radius + 256)
        .where_prop(Prop::OnMap, Op::Eq, 1);
    let mut buf = [0i64; 24];
    let mut after = 0;
    let r2 = i64::from(radius) * i64::from(radius);
    for _ in 0..4 {
        if budget_left() < reserve {
            break;
        }
        let Ok((n, next)) = q.page(&mut buf, after) else {
            break;
        };
        for &raw in &buf[..n] {
            if budget_left() < reserve {
                return;
            }
            let o = Techno(raw);
            let Some(p) = pos(o) else { continue };
            let dist = d2(center, p);
            if dist <= r2 && alive(o) && !f(o, dist) {
                return;
            }
        }
        if next == 0 {
            break;
        }
        after = next;
    }
}

fn parse_leading_int(s: &str) -> Option<i64> {
    let s = s.trim_ascii();
    let mut v = 0i64;
    let mut any = false;
    for b in s.bytes() {
        if b.is_ascii_digit() {
            v = v.saturating_mul(10).saturating_add(i64::from(b - b'0'));
            any = true;
        } else {
            break;
        }
    }
    any.then_some(v)
}

fn cache_weapon(id: i32) -> WeaponInfo {
    let key = i64::from(id) + 1;
    if let Some(w) = WEAPONS.get().get(key) {
        return w;
    }
    let mut info = WeaponInfo {
        id: key,
        ..WeaponInfo::EMPTY
    };
    let w = TypeRef::new(NameKind::Weapon, id);
    info.range = get(w, Prop::Range).unwrap_or(0) as i32;
    info.min_range = get(w, Prop::MinimumRange).unwrap_or(0).max(0) as i32;
    info.damage = get(w, Prop::Damage).unwrap_or(0) as i32;
    let mut nb = [0u8; 96];
    if let Ok(name) = vera20k_sdk::name_of(NameKind::Weapon, id, &mut nb) {
        let mut pb = [0u8; 96];
        if let Ok(projectile) = Rules::get(name, "Projectile", &mut pb) {
            let projectile = projectile.trim_ascii();
            let mut b = [0u8; 64];
            if Rules::get(projectile, "AA", &mut b).is_ok_and(truthy) {
                info.flags |= W_AA;
            }
            if Rules::get(projectile, "AG", &mut b).map_or(true, truthy) {
                info.flags |= W_AG;
            }
        } else {
            info.flags |= W_AG;
        }
        let mut wb = [0u8; 96];
        if let Ok(wh) = Rules::get(name, "Warhead", &mut wb) {
            let wh = wh.trim_ascii();
            info.warhead = lookup(NameKind::Warhead, wh).unwrap_or(-1);
            if rule_yes(wh, "MindControl") || rule_yes(wh, "Temporal") || rule_yes(wh, "Parasite") {
                info.flags |= W_SPECIAL;
            }
            let mut vb = [0u8; 256];
            if let Ok(v) = Rules::get(wh, "Verses", &mut vb) {
                for (i, part) in v.split(',').take(11).enumerate() {
                    info.verses[i] = parse_leading_int(part).unwrap_or(100).clamp(0, 255) as u8;
                }
            }
        }
    } else {
        info.flags |= W_AG;
    }
    let _ = WEAPONS.get().put(info);
    info
}

fn cache_weapons() {
    let mut buf = [0i64; 32];
    let mut after = 0;
    for _ in 0..16 {
        let Ok((n, next)) = Find::types(TypeRef::any(NameKind::Weapon)).page(&mut buf, after)
        else {
            break;
        };
        for &raw in &buf[..n] {
            cache_weapon(TypeRef(raw).id());
        }
        if next == 0 {
            break;
        }
        after = next;
    }
}

pub fn any_active() -> bool {
    ANY_B4.load(Relaxed) != 0
}

pub fn is_b4(aug: u8) -> bool {
    (id::S26_NARROW_ESCAPE..=id::P37_KINETIC_SHELL).contains(&aug)
}

fn tracks_units(mask: AugmentMask) -> bool {
    [
        id::S26_NARROW_ESCAPE,
        id::S30_SPARE_PARTS,
        id::G31_ARMOR_PLATES,
        id::G34_AMMO_RECOVERY,
        id::P32_ENERGY_SHIELD,
        id::P33_DUAL_FIRE_CONTROL,
        id::P34_DELAYED_DAMAGE,
        id::P37_KINETIC_SHELL,
    ]
    .iter()
    .any(|&a| mask.has(a))
}

pub fn init() {
    WH_DELAY.store(
        lookup(NameKind::Warhead, HEX_B4_DELAY_WH).unwrap_or(-2),
        Relaxed,
    );
    WH_OVERFLOW.store(
        lookup(NameKind::Warhead, HEX_B4_OVERFLOW_WH).unwrap_or(-3),
        Relaxed,
    );
    cache_weapons();
}

pub fn is_b4_warhead(wh: i32) -> bool {
    wh >= 0 && (wh == WH_DELAY.load(Relaxed) || wh == WH_OVERFLOW.load(Relaxed))
}

pub fn enable_triggers(aug: u8) {
    if !is_b4(aug) {
        return;
    }
    ANY_B4.store(1, Relaxed);
    let enable = |h: &AtomicI64| {
        let v = h.load(Relaxed);
        if v != NO_HANDLE {
            let _ = TriggerRef(v).set_enabled(true);
        }
    };
    match aug {
        id::S26_NARROW_ESCAPE
        | id::S27_FIRST_STRIKE
        | id::S30_SPARE_PARTS
        | id::S31_CLOSE_QUARTERS
        | id::G30_FOCUS_FIRE
        | id::G31_ARMOR_PLATES
        | id::G34_AMMO_RECOVERY
        | id::G35_OVERKILL
        | id::P32_ENERGY_SHIELD
        | id::P33_DUAL_FIRE_CONTROL
        | id::P34_DELAYED_DAMAGE
        | id::P35_FLAGSHIP
        | id::P37_KINETIC_SHELL => enable(&state::TRIG_DAMAGE_DECIDE),
        _ => {}
    }
    match aug {
        id::G32_SHARED_GLORY
        | id::G33_MOBILIZATION
        | id::G34_AMMO_RECOVERY
        | id::P34_DELAYED_DAMAGE
        | id::P35_FLAGSHIP => enable(&state::TRIG_FATAL_UNIT),
        _ => {}
    }
    match aug {
        id::G34_AMMO_RECOVERY | id::P33_DUAL_FIRE_CONTROL | id::P37_KINETIC_SHELL => {
            enable(&TRIG_FIRE_DECIDE);
            enable(&TRIG_FIRE_EVENT);
            if aug == id::P37_KINETIC_SHELL {
                enable(&state::TRIG_TRANSPORT_EXIT);
            }
        }
        id::P35_FLAGSHIP => enable(&state::TRIG_MIND_TRANSFER),
        _ => {}
    }
}

fn init_resources(u: &mut Unit, obj: Techno, info: TypeInfo, mask: AugmentMask) {
    if mask.has(id::G31_ARMOR_PLATES) && info.flags & T_TANK != 0 {
        if u.flags & F_PLATES == 0 {
            u.flags |= F_PLATES;
            u.plates = 2;
            u.plate_next = 0;
        }
    } else {
        u.flags &= !F_PLATES;
        u.plates = 0;
        u.plate_next = 0;
    }
    if mask.has(id::P32_ENERGY_SHIELD) && info.flags & T_COMBAT != 0 {
        let max = (get(obj, Prop::Strength).unwrap_or(0) * 35 / 100).max(1) as i32;
        if u.flags & F_SHIELD == 0 {
            u.flags |= F_SHIELD;
            u.shield = max;
        }
        u.shield_max = max;
        u.shield = u.shield.min(max);
    } else {
        u.flags &= !F_SHIELD;
        u.shield = 0;
        u.shield_max = 0;
    }
    if mask.has(id::P37_KINETIC_SHELL) && info.flags & T_TANK != 0 {
        u.flags |= F_KINETIC;
        let _ = KINETIC.get().put(obj.0);
        if !u.pos_valid {
            sample_movement(u, frame());
        }
    } else if u.flags & F_KINETIC != 0 {
        u.flags &= !F_KINETIC;
        KINETIC.get().remove(obj.0);
    }
}

pub fn track(obj: Techno, cat: Category, owner: House, mask: AugmentMask) {
    if !matches!(
        cat,
        Category::Infantry | Category::Vehicle | Category::Aircraft
    ) || !tracks_units(mask)
    {
        return;
    }
    let info = type_info(obj);
    if info.flags & (T_COMBAT | T_TANK) == 0 {
        return;
    }
    let now = frame();
    if let Some(u) = units().get(obj.0) {
        if u.owner != owner.0 {
            transfer_unit(obj, owner);
            return;
        }
    }
    let mut u = units().get(obj.0).unwrap_or_else(|| {
        let mut u = Unit::EMPTY;
        u.id = obj.0;
        u.owner = owner.0;
        u.last_combat = now;
        u.debt_gen = next_seq();
        u
    });
    u.ty = info.ty;
    init_resources(&mut u, obj, info, mask);
    save_unit(u);
}

pub fn on_picked(slot: &HouseSlot, aug: u8) {
    if !is_b4(aug) {
        return;
    }
    ANY_B4.store(1, Relaxed);
    if aug == id::P35_FLAGSHIP {
        ANY_FLAGSHIP.store(1, Relaxed);
        let house = slot.house();
        edit_hs(house, |h| {
            h.flagship = 0;
            h.flagship_ready = 0;
        });
        if budget_left() >= 150_000 {
            update_flagship(house, frame());
        }
    }
}

pub fn capped_prototype_refund(cost: i32, mask: AugmentMask, s23_applies: bool) -> i32 {
    let mut other = 0;
    if mask.has(id::S16_BULK_ORDER) {
        other += cost * 20 / 100;
    }
    if s23_applies && mask.has(id::S23_PEOPLES_MOBILIZATION) {
        other += cost * 15 / 100;
    }
    (cost * 50 / 100).min((cost - other).max(0)).max(0)
}

pub fn on_entered_map(
    obj: Techno,
    cat: Category,
    slot: &HouseSlot,
    mask: AugmentMask,
    producer: Techno,
    from_limbo: bool,
) {
    if !mask.has(id::S28_PROTOTYPE) && !mask.has(id::S29_FRONTLINE_EXPRESS) {
        return;
    }
    if !is_paid_factory_birth(producer, cat, from_limbo)
        || !matches!(
            cat,
            Category::Infantry | Category::Vehicle | Category::Aircraft
        )
        || is_free_unit(obj)
        || is_free_slave_unit(obj)
    {
        return;
    }
    let info = type_info(obj);
    if mask.has(id::S29_FRONTLINE_EXPRESS) && info.flags & T_TANK != 0 {
        modify(obj, Prop::SpeedMultiplier, 1.50, 450, GRP_S29_SPEED);
        modify(obj, Prop::ArmorMultiplier, 1.25, 450, GRP_S29_ARMOR);
    }
    if mask.has(id::S28_PROTOTYPE)
        && info.flags & T_COMBAT != 0
        && info.flags & T_HERO == 0
        && !has_build_limit(obj)
    {
        let house = slot.house();
        let mut first = false;
        edit_hs(house, |h| {
            let n = h.prototype_len as usize;
            if !h.prototypes[..n].contains(&info.ty) && n < h.prototypes.len() {
                h.prototypes[n] = info.ty;
                h.prototype_len += 1;
                first = true;
            }
        });
        if first {
            let s23 = crate::effects::matches_any_type(obj, &["E2", "FLAKT"]);
            let refund = capped_prototype_refund(info.cost, mask, s23);
            if refund > 0 {
                let _ = Action::add_money(house, refund);
            }
            if is_trainable(obj) && get(obj, Prop::Rank).unwrap_or(0) < 1 {
                let _ = set(obj, Prop::Rank, 1);
            }
        }
    }
}

fn sample_movement(u: &mut Unit, now: i32) {
    let obj = Techno(u.id);
    if get(obj, Prop::OnMap) != Ok(1) || get(obj, Prop::Transport).unwrap_or(0) != 0 {
        u.pos_valid = false;
        return;
    }
    let Some((x, y)) = pos(obj) else {
        u.pos_valid = false;
        return;
    };
    if u.pos_valid {
        let elapsed = now - u.pos_frame;
        let dist = isqrt(d2((x, y), (i64::from(u.x), i64::from(u.y))) as u64) as i64;
        let limit = if elapsed <= 0 {
            64
        } else {
            (i64::from(elapsed) * 64 + 32).min(640)
        };
        if dist <= limit && u.kinetic < 2 {
            u.kinetic_dist += dist as i32;
            while u.kinetic_dist >= 768 && u.kinetic < 2 {
                u.kinetic_dist -= 768;
                u.kinetic += 1;
            }
            if u.kinetic >= 2 {
                u.kinetic_dist = 0;
            }
        }
    }
    u.x = x as i32;
    u.y = y as i32;
    u.pos_frame = now;
    u.pos_valid = true;
}

pub fn on_transport_exit(obj: Techno) {
    if let Some(mut u) = units().get(obj.0) {
        u.pos_valid = false;
        save_unit(u);
    }
}

fn kinetic_splash_damage(shooter: Techno, info: Option<WeaponInfo>) -> i32 {
    let Some(info) = info else {
        return 0;
    };
    if info.damage <= 0 || info.warhead < 0 || info.flags & W_SPECIAL != 0 {
        return 0;
    }
    let fp = get(shooter, Prop::FirepowerMultiplier).unwrap_or(FIXED_ONE);
    let fp = if fp > 0 { fp } else { FIXED_ONE };
    let raw = (i64::from(info.damage) * fp + FIXED_ONE / 2) / FIXED_ONE;
    pct(raw, 75) as i32
}

fn add_shot(
    attacker: Techno,
    target: Techno,
    flags: u8,
    warhead: i32,
    splash_damage: i32,
    now: i32,
) {
    let mut list = shots().get(attacker.0).unwrap_or(ShotList {
        attacker: attacker.0,
        len: 0,
        list: [Shot::EMPTY; 8],
    });
    let mut n = 0usize;
    for i in 0..list.len as usize {
        if now - list.list[i].at <= 450 {
            list.list[n] = list.list[i];
            n += 1;
        }
    }
    if n == 8 {
        for i in 1..8 {
            list.list[i - 1] = list.list[i];
        }
        n = 7;
    }
    list.list[n] = Shot {
        target: target.0,
        at: now,
        flags,
        warhead,
        splash_damage,
    };
    list.len = (n + 1) as u8;
    let _ = shots().put(list);
}

fn take_shot(attacker: Techno, victim: Techno, wh: i32, now: i32) -> Option<Shot> {
    let mut list = shots().get(attacker.0)?;
    let n = list.len as usize;
    let mut found = None;
    for i in 0..n {
        let s = list.list[i];
        if now - s.at > 450 {
            continue;
        }
        if s.warhead >= 0 && wh >= 0 && s.warhead != wh {
            continue;
        }
        if s.target == victim.0 || s.target == 0 {
            found = Some(i);
            break;
        }
    }
    let i = found?;
    let shot = list.list[i];
    for j in i + 1..n {
        list.list[j - 1] = list.list[j];
    }
    list.len -= 1;
    if list.len == 0 {
        shots().remove(attacker.0);
    } else {
        let _ = shots().put(list);
    }
    Some(shot)
}

fn secondary_target(
    shooter: Techno,
    house: House,
    main: Techno,
    primary: House,
    weapon: i32,
) -> Option<Techno> {
    // Leave room to commit both shots, even if the last candidate is rejected.
    const RESERVE: i32 = 7_000;
    if weapon < 0
        || main.is_none()
        || budget_left() < RESERVE + 2_000
        || !is_enemy_house(house, primary)
    {
        return None;
    }
    let info = cache_or_peek_weapon(weapon)?;
    if info.damage <= 0 || info.flags & W_SPECIAL != 0 {
        return None;
    }
    let sp = pos(shooter)?;
    let mp = pos(main)?;
    let range_mult = get(shooter, Prop::WeaponRangeMultiplier).unwrap_or(FIXED_ONE);
    let range_mult = if range_mult > 0 {
        range_mult
    } else {
        FIXED_ONE
    };
    let range = i64::from(info.range) * range_mult / FIXED_ONE
        + get(shooter, Prop::WeaponRangeExtra).unwrap_or(0);
    let min_range = i64::from(info.min_range);
    let main_building = object_category(main) == Some(Category::Building);

    let mut best: Option<(i64, i64)> = None;
    // The host indexes by owner. Start with the primary target's army instead
    // of spending most of the fire decision enumerating unrelated houses.
    let mut search = |eh| {
        nearby_owned(eh, mp, 3 * 256, RESERVE, |o, dist| {
            if o == main {
                return true;
            }
            let Some(cat) = object_category(o) else {
                return true;
            };
            if cat == Category::Building {
                if !main_building || crate::effects_b2::is_wall_building(o) {
                    return true;
                }
            } else if !is_combat(o) {
                return true;
            }
            if get(o, Prop::Cloaked).unwrap_or(0) != 0 {
                return true;
            }
            let air = airborne(o);
            if (air && info.flags & W_AA == 0) || (!air && info.flags & W_AG == 0) {
                return true;
            }
            let Some(p) = pos(o) else { return true };
            let from = d2(sp, p);
            if from > range * range || from < min_range * min_range {
                return true;
            }
            let armor = get(o, Prop::Armor).unwrap_or(-1);
            if (0..11).contains(&armor) && info.verses[armor as usize] == 0 {
                return true;
            }
            let cand = (dist, o.0);
            if best.is_none_or(|b| cand < b) {
                best = Some(cand);
            }
            true
        });
    };
    search(primary);
    if budget_left() > RESERVE + 2_000 {
        let mut enemies = [NO_HANDLE; MAX_HOUSES];
        if let Ok((n, _)) = Find::houses()
            .seen_by(house)
            .where_prop(Prop::Relation, Op::Eq, Relation::Enemy as i64)
            .page(&mut enemies, 0)
        {
            for &eh in &enemies[..n] {
                if budget_left() < RESERVE {
                    break;
                }
                if eh != primary.0 {
                    search(House(eh));
                }
            }
        }
    }
    best.map(|b| Techno(b.1))
}

fn cache_or_peek_weapon(id: i32) -> Option<WeaponInfo> {
    let key = i64::from(id) + 1;
    if let Some(w) = WEAPONS.get().get(key) {
        return Some(w);
    }
    if budget_left() < 8_000 {
        return None;
    }
    Some(cache_weapon(id))
}

struct FireBits {
    flags: u8,
}

fn register_fire(
    shooter: Techno,
    house: House,
    mask: AugmentMask,
    weapon: i32,
) -> Option<FireBits> {
    let now = frame();
    let mut u = units().get(shooter.0)?;
    if u.owner != house.0 {
        return None;
    }
    let burst = if weapon >= 0 {
        (get(TypeRef::new(NameKind::Weapon, weapon), Prop::Burst).unwrap_or(1) as i32).clamp(1, 8)
    } else {
        1
    };
    let extra = i32::from(crate::effects::salvo_extra_shots_b4(shooter, mask));
    let total = burst * (1 + extra);
    let continuing = u.cycle_step > 0
        && i32::from(u.cycle_step) < total
        && u.cycle_weapon == weapon
        && now - u.cycle_last <= 48;
    let step = if continuing {
        i32::from(u.cycle_step)
    } else {
        0
    };
    if !continuing {
        let mut flags = 0u8;
        if u.flags & F_KINETIC != 0 {
            sample_movement(&mut u, now);
            if u.kinetic > 0 {
                u.kinetic -= 1;
                flags |= SHOT_KINETIC;
            }
        }
        if mask.has(id::G34_AMMO_RECOVERY) && u.flags & F_G34 != 0 {
            u.flags &= !F_G34;
            flags |= SHOT_RECOVERED;
        }
        u.cycle_flags = flags;
        u.cycle_weapon = weapon;
    }
    let flags = if step < burst { u.cycle_flags } else { 0 };
    let next = step + 1;
    u.cycle_last = now;
    u.cycle_step = if next >= total { 0 } else { next as u8 };
    save_unit(u);
    if mask.has(id::P35_FLAGSHIP) && hs(house).flagship == shooter.0 {
        edit_hs(house, |h| h.flagship_combat = now);
    }
    Some(FireBits { flags })
}

pub fn decide_fire(mut d: FireDecision) {
    let shooter = d.shooter();
    let Ok(house) = shooter.owner() else { return };
    let mask = state::house_mask(house);
    if !mask.has(id::G34_AMMO_RECOVERY)
        && !mask.has(id::P33_DUAL_FIRE_CONTROL)
        && !mask.has(id::P37_KINETIC_SHELL)
    {
        return;
    }
    if !is_tank(shooter) {
        return;
    }
    let weapon = d.weapon();
    let target = d.target();
    let now = frame();
    let Some(bits) = register_fire(shooter, house, mask, weapon) else {
        return;
    };
    let mut dual = 0u8;
    let mut secondary = None;
    if mask.has(id::P33_DUAL_FIRE_CONTROL) && !target.is_none() {
        if let Ok(th) = target.owner() {
            if th != house {
                secondary = secondary_target(shooter, house, target, th, weapon);
                dual = SHOT_MAIN_BONUS;
            }
        }
    }
    if let Some(mut u) = units().get(shooter.0) {
        u.pending = u.pending.saturating_add(1);
        let _ = units().put(u);
    }
    let mut flags = bits.flags | dual;
    let winfo = cache_or_peek_weapon(weapon);
    let wh = winfo.map_or(-1, |w| w.warhead);
    let splash_dmg = if bits.flags & SHOT_KINETIC != 0 {
        kinetic_splash_damage(shooter, winfo)
    } else {
        0
    };
    if let Some(sec) = secondary {
        if let Some(native) = d.previous_entry(0) {
            let mut extra = native;
            extra.target = sec.0;
            extra.data[..8].copy_from_slice(&1i64.to_le_bytes());
            if d.set_plan(&[native, extra]) {
                flags &= !SHOT_MAIN_BONUS;
                add_shot(
                    shooter,
                    sec,
                    bits.flags & !SHOT_KINETIC | SHOT_SECONDARY,
                    wh,
                    0,
                    now,
                );
            }
        }
    }
    add_shot(shooter, target, flags, wh, splash_dmg, now);
}

pub fn on_fire(event: FireEvent) {
    if budget_left() < 80_000 {
        return;
    }
    let shooter = event.shooter();
    let Some(mut u) = units().get(shooter.0) else {
        return;
    };
    let Ok(house) = shooter.owner() else { return };
    let mask = state::house_mask(house);
    if event.weapon() >= 0 {
        let _ = cache_weapon(event.weapon());
    }
    if u.pending > 0 {
        u.pending -= 1;
        let _ = units().put(u);
    } else if (mask.has(id::G34_AMMO_RECOVERY) || mask.has(id::P37_KINETIC_SHELL))
        && is_tank(shooter)
    {
        if let Some(bits) = register_fire(shooter, house, mask, event.weapon()) {
            let winfo = cache_weapon(event.weapon());
            let splash_dmg = if bits.flags & SHOT_KINETIC != 0 {
                kinetic_splash_damage(shooter, Some(winfo))
            } else {
                0
            };
            add_shot(shooter, event.target(), bits.flags, winfo.warhead, splash_dmg, frame());
        }
        let Some(updated) = units().get(shooter.0) else {
            return;
        };
        u = updated;
    }
    if u.flags & F_G34_RELOAD != 0 && u.cycle_step == 0 && u.flags & F_G34 == 0 {
        let _ = Action::remove_modifiers(shooter, GRP_G34_ROF, None);
        u.flags &= !F_G34_RELOAD;
        let _ = units().put(u);
    }
}

#[derive(Clone, Copy)]
pub struct Hit {
    pub active: bool,
    pub secondary: bool,
    pub delayed: bool,
    pub execute: bool,
    attacker: i64,
    victim: i64,
    att_house: i64,
    victim_house: i64,
    am: AugmentMask,
    vm: AugmentMask,
    hostile: bool,
    kinetic: bool,
    splash_wh: i32,
    splash_damage: i32,
    attack_damage: i64,
}

impl Hit {
    pub const NONE: Self = Self {
        active: false,
        secondary: false,
        delayed: false,
        execute: false,
        attacker: 0,
        victim: 0,
        att_house: 0,
        victim_house: 0,
        am: AugmentMask::EMPTY,
        vm: AugmentMask::EMPTY,
        hostile: false,
        kinetic: false,
        splash_wh: -1,
        splash_damage: 0,
        attack_damage: 0,
    };
}

pub fn begin_hit(
    victim: Techno,
    vh: House,
    vm: AugmentMask,
    attacker: Techno,
    ah: House,
    am: AugmentMask,
    wh: i32,
    exempt: bool,
) -> Hit {
    if ANY_B4.load(Relaxed) == 0 {
        return Hit::NONE;
    }
    let mut h = Hit::NONE;
    h.active = true;
    h.victim = victim.0;
    h.attacker = attacker.0;
    h.victim_house = vh.0;
    h.att_house = ah.0;
    h.am = am;
    h.vm = vm;
    h.delayed = wh >= 0 && wh == WH_DELAY.load(Relaxed);
    h.secondary = exempt;
    h
}

pub fn exact_delayed(victim: Techno, wh: i32) -> Option<i64> {
    if wh >= 0 && wh == WH_DELAY.load(Relaxed) && EXACT_VICTIM.load(Relaxed) == victim.0 {
        Some(i64::from(EXACT_AMOUNT.load(Relaxed)))
    } else {
        None
    }
}

fn get_mark(target: i64, house: i64) -> Mark {
    let key = mark_key(target, house);
    let _ = (target, house);
    marks().get(key).unwrap_or(Mark { key, ..Mark::EMPTY })
}

pub fn attack(h: &mut Hit, mut dmg: i64, wh: i32) -> i64 {
    let mask = h.am;
    if !h.active
        || h.secondary
        || !(mask.has(id::P35_FLAGSHIP)
            || mask.has(id::G34_AMMO_RECOVERY)
            || mask.has(id::P33_DUAL_FIRE_CONTROL)
            || mask.has(id::P37_KINETIC_SHELL)
            || mask.has(id::S31_CLOSE_QUARTERS)
            || mask.has(id::G30_FOCUS_FIRE)
            || mask.has(id::S27_FIRST_STRIKE)
            || mask.has(id::G35_OVERKILL))
    {
        return dmg;
    }
    let victim = Techno(h.victim);
    let attacker = Techno(h.attacker);
    let ah = House(h.att_house);
    let vh = House(h.victim_house);
    if attacker.is_none() || ah.is_none() || ah == vh || !is_enemy_house(ah, vh) {
        return dmg;
    }
    h.hostile = true;
    if mask.has(id::P35_FLAGSHIP) && hs(ah).flagship == attacker.0 {
        edit_hs(ah, |x| x.flagship_combat = frame());
    }
    let now = frame();
    if mask.has(id::G34_AMMO_RECOVERY)
        || mask.has(id::P33_DUAL_FIRE_CONTROL)
        || mask.has(id::P37_KINETIC_SHELL)
    {
        if let Some(s) = take_shot(attacker, victim, wh, now) {
            if s.flags & SHOT_SECONDARY != 0 {
                dmg = pct(dmg, 75);
                h.secondary = true;
            }
            if s.flags & SHOT_MAIN_BONUS != 0 {
                dmg = pct(dmg, 125);
            }
            if s.flags & SHOT_RECOVERED != 0 {
                dmg = pct(dmg, 125);
            }
            if s.flags & SHOT_KINETIC != 0 {
                dmg = pct(dmg, 250);
                let swh = if wh >= 0 { wh } else { s.warhead };
                if swh >= 0 && s.splash_damage > 0 {
                    h.kinetic = true;
                    h.splash_wh = swh;
                    h.splash_damage = s.splash_damage;
                }
            }
        }
    }
    if h.secondary {
        h.attack_damage = dmg;
        return dmg;
    }
    if mask.has(id::S31_CLOSE_QUARTERS) && is_tank(attacker) {
        if let (Some(a), Some(v)) = (pos(attacker), pos(victim)) {
            if d2(a, v) <= 768 * 768 {
                dmg = pct(dmg, 125);
            }
        }
    }
    let building = (mask.has(id::G30_FOCUS_FIRE) || mask.has(id::S27_FIRST_STRIKE))
        && object_category(victim) == Some(Category::Building);
    if mask.has(id::G30_FOCUS_FIRE) {
        let mut m = get_mark(victim.0, ah.0);
        if m.until > now {
            dmg = pct(dmg, if building { 115 } else { 130 });
            m.until = now + 150;
            let _ = marks().put(m);
        } else if is_combat(attacker) {
            if m.first != 0 && m.first != attacker.0 && now - m.first_at <= 90 {
                m.until = now + 150;
                m.first = 0;
            } else {
                m.first = attacker.0;
                m.first_at = now;
            }
            let _ = marks().put(m);
        }
    }
    if mask.has(id::S27_FIRST_STRIKE) && !building && is_combat(victim) {
        let hp = get(victim, Prop::Health).unwrap_or(0);
        let strength = get(victim, Prop::Strength).unwrap_or(0);
        if strength > 0 && hp >= strength {
            let mut m = get_mark(victim.0, 0);
            if m.strike_until <= now {
                dmg += (strength * 8 / 100).clamp(1, 100);
                m.strike_until = now + 450;
                let _ = marks().put(m);
            }
        }
    }
    h.attack_damage = dmg;
    dmg
}

pub fn defend(h: &mut Hit, mut dmg: i64, is_sw: bool) -> i64 {
    if !h.active || dmg <= 0 || h.delayed {
        return dmg;
    }
    let victim = Techno(h.victim);
    let vh = House(h.victim_house);
    let mask = h.vm;
    let now = frame();
    if mask.has(id::P35_FLAGSHIP) && hs(vh).flagship == victim.0 {
        edit_hs(vh, |x| x.flagship_combat = now);
    }
    if !(mask.has(id::G31_ARMOR_PLATES)
        || mask.has(id::P32_ENERGY_SHIELD)
        || mask.has(id::P34_DELAYED_DAMAGE)
        || mask.has(id::S30_SPARE_PARTS))
    {
        return dmg;
    }
    let Some(mut u) = units().get(victim.0) else {
        return dmg;
    };
    if u.owner != vh.0 {
        return dmg;
    }
    u.last_combat = now;
    u.shield_next = now + 300;
    if !h.execute {
        if u.flags & F_PLATES != 0 && mask.has(id::G31_ARMOR_PLATES) && u.plates > 0 && dmg >= 40 {
            if u.plates == 2 {
                u.plate_next = now + 150;
                let _ = PLATES.get().schedule(u.plate_next, u.id);
            }
            u.plates -= 1;
            dmg = ((dmg * 30 + 50) / 100).max(1);
            queue(Act::new(ActKind::Plate, victim.0));
        }
        if u.flags & F_SHIELD != 0 && mask.has(id::P32_ENERGY_SHIELD) && u.shield > 0 {
            let absorbed = dmg.min(i64::from(u.shield));
            u.shield -= absorbed as i32;
            dmg -= absorbed;
            if u.shield == 0 {
                queue(Act::new(ActKind::Shield, victim.0));
            }
        }
        if mask.has(id::P34_DELAYED_DAMAGE) && dmg > 1 && is_combat(victim) && !is_sw {
            let delayed = dmg / 2;
            let debt = Debt {
                victim: victim.0,
                source: h.attacker,
                generation: u.debt_gen,
                total: delayed as i32,
                paid: 0,
                start: now,
            };
            if DEBTS.get().schedule(debt.next_due(), debt) {
                u.debt = u.debt.saturating_add(delayed as i32);
                dmg -= delayed;
            }
        }
    }
    save_unit(u);
    dmg
}

pub fn finish_hit(h: &Hit, dmg: i64, locked: bool) {
    if !h.active
        || (!h.vm.has(id::S26_NARROW_ESCAPE)
            && !h.kinetic
            && !(h.hostile && h.am.has(id::G35_OVERKILL)))
    {
        return;
    }
    let victim = Techno(h.victim);
    let now = frame();
    let hp = get(victim, Prop::Health).unwrap_or(0);
    let strength = get(victim, Prop::Strength).unwrap_or(0);
    let vh = House(h.victim_house);
    let mask = h.vm;
    if dmg > 0 && hp > 0 && strength > 0 && mask.has(id::S26_NARROW_ESCAPE) {
        let after = hp - dmg;
        if after > 0 && hp * 100 >= strength * 35 && after * 100 < strength * 35 {
            if let Some(mut u) = units().get(victim.0) {
                if u.owner == vh.0 && now >= u.s26_ready && is_tank(victim) {
                    u.s26_ready = now + 900;
                    save_unit(u);
                    let mut a = Act::new(ActKind::Heal, victim.0);
                    a.amount = (strength * 10 / 100).max(1) as i32;
                    queue(a);
                }
            }
        }
    }
    if !h.hostile || (!h.kinetic && !h.am.has(id::G35_OVERKILL)) {
        return;
    }
    let ah = House(h.att_house);
    let am = h.am;
    let p = pos(victim).unwrap_or((0, 0));
    if h.kinetic && h.splash_wh >= 0 && h.splash_damage > 0 {
        let mut a = Act::new(ActKind::Splash, victim.0);
        a.source = h.attacker;
        a.source_house = ah.0;
        a.house = vh.0;
        a.amount = h.splash_damage;
        a.warhead = h.splash_wh;
        a.x = p.0 as i32;
        a.y = p.1 as i32;
        a.flags = u32::from(airborne(victim));
        queue(a);
    }
    if am.has(id::G35_OVERKILL)
        && !h.secondary
        && !h.delayed
        && !h.execute
        && !locked
        && hp > 0
        && dmg > hp
        && object_category(victim) != Some(Category::Building)
        && get(victim, Prop::Unkillable).unwrap_or(0) == 0
    {
        let mut a = Act::new(ActKind::Overflow, victim.0);
        a.source = h.attacker;
        a.source_house = ah.0;
        a.house = vh.0;
        a.amount = (dmg - hp).min(300) as i32;
        a.x = p.0 as i32;
        a.y = p.1 as i32;
        queue(a);
    }
}

static SECONDARY_HITS: Global<Queue<(i64, i64, i32), 64>> = Global::new(Queue::new());
static SPLASH_HITS: Global<Queue<(i64, i64, i32, u8), 64>> = Global::new(Queue::new());

pub(crate) fn record_splash_hit(attacker: Techno, victim: Techno) {
    if attacker.is_none() || victim.is_none() {
        return;
    }
    let q = SPLASH_HITS.get();
    // bit 0 (1): skip on_hit_damage (G20/P19/P25); bit 1 (2): skip on_take_damage_reflect (G04).
    let entry = (attacker.0, victim.0, frame(), 0b11);
    if !q.push(entry) {
        let _ = q.pop();
        let _ = q.push(entry);
    }
}

pub fn consume_splash_hit(attacker: Techno, victim: Techno, bit: u8) -> bool {
    if ANY_B4.load(Relaxed) == 0 {
        return false;
    }
    let q = SPLASH_HITS.get();
    let n = q.len.get();
    if n == 0 {
        return false;
    }
    let now = frame();
    let mut found = false;
    for _ in 0..n {
        let Some(mut e) = q.pop() else { break };
        if !found && e.0 == attacker.0 && e.1 == victim.0 && (e.3 & bit) != 0 {
            found = true;
            e.3 &= !bit;
            if e.3 != 0 && now - e.2 <= 30 {
                let _ = q.push(e);
            }
            continue;
        }
        if now - e.2 <= 30 && e.3 != 0 {
            let _ = q.push(e);
        }
    }
    found
}

pub fn record_secondary(h: &Hit) {
    if h.active && h.secondary {
        let q = SECONDARY_HITS.get();
        if !q.push((h.attacker, h.victim, frame())) {
            let _ = q.pop();
            let _ = q.push((h.attacker, h.victim, frame()));
        }
    }
}

pub fn consume_secondary(attacker: Techno, victim: Techno) -> bool {
    let q = SECONDARY_HITS.get();
    let n = q.len.get();
    let now = frame();
    let mut found = false;
    for _ in 0..n {
        let Some(e) = q.pop() else { break };
        if !found && e.0 == attacker.0 && e.1 == victim.0 {
            found = true;
            continue;
        }
        if now - e.2 <= 30 {
            let _ = q.push(e);
        }
    }
    found
}

pub fn forget_unit(victim: Techno, vh: House, mask: AugmentMask) {
    if mask.has(id::P35_FLAGSHIP) && hs(vh).flagship == victim.0 {
        lose_flagship_state(vh, frame());
    }
    if tracks_units(mask) {
        remove_unit(victim.0);
    }
}

fn remove_unit(id: i64) {
    units().remove(id);
    shots().remove(id);
    KINETIC.get().remove(id);
}

pub fn queue_death(ty: TypeRef, vh: House, killer: Techno, kh: House, cost: i32, free: bool) {
    // The type handle survives the victim, unlike its object handle.
    let mut a = Act::new(ActKind::Death, ty.0);
    a.source = killer.0;
    a.house = vh.0;
    a.source_house = kh.0;
    a.amount = cost;
    a.flags = u32::from(free);
    queue(a);
}

fn bump_debt_gen(victim: Techno) {
    if let Some(mut u) = units().get(victim.0) {
        u.debt_gen = next_seq();
        u.debt = 0;
        save_unit(u);
    }
}

fn lose_flagship_state(house: House, now: i32) {
    edit_hs(house, |h| {
        h.flagship = 0;
        h.flagship_ready = now + 900;
        h.search_after = 0;
        h.best = None;
    });
}

fn remove_flagship_mods(obj: Techno) {
    if alive(obj) {
        let _ = Action::remove_modifiers(obj, GRP_P35_ARMOR, None);
        let _ = Action::remove_modifiers(obj, GRP_P35_FIRE, None);
        let _ = B4_FLAGSHIP.set(obj, 0);
    }
}

fn lose_flagship(house: House, now: i32) {
    let f = hs(house).flagship;
    if f != 0 {
        remove_flagship_mods(Techno(f));
        lose_flagship_state(house, now);
        sync_flagship_hud(house, now);
    }
}

pub fn transfer_unit(obj: Techno, new_owner: House) {
    let now = frame();
    for slot in state::active_slots() {
        if slot.is_active() && slot.mask().has(id::P35_FLAGSHIP) {
            let house = slot.house();
            if house != new_owner && hs(house).flagship == obj.0 {
                lose_flagship(house, now);
            }
        }
    }
    bump_debt_gen(obj);
    if alive(obj) {
        let _ = Action::remove_modifiers(obj, GRP_G34_ROF, None);
        let _ = Action::remove_modifiers(obj, GRP_P35_AURA_FIRE, None);
        let _ = Action::remove_modifiers(obj, GRP_P35_AURA_ARMOR, None);
    }
    let mask = state::house_mask(new_owner);
    let info = type_info(obj);
    if !tracks_units(mask) || info.flags & (T_COMBAT | T_TANK) == 0 {
        if units().get(obj.0).is_some() {
            clear_display(obj);
            remove_unit(obj.0);
        }
        return;
    }
    let mut u = units().get(obj.0).unwrap_or(Unit::EMPTY);
    u.id = obj.0;
    u.owner = new_owner.0;
    u.ty = info.ty;
    u.flags &= !(F_G34 | F_G34_RELOAD | F_REPAIR);
    u.cycle_step = 0;
    u.pos_valid = false;
    u.kinetic = 0;
    u.kinetic_dist = 0;
    u.debt = 0;
    u.debt_gen = next_seq();
    u.last_combat = now;
    u.flags &= !(F_PLATES | F_SHIELD);
    init_resources(&mut u, obj, info, mask);
    save_unit(u);
}

pub fn on_transfer(event: HouseTransferredEvent) {
    if ANY_B4.load(Relaxed) == 0 {
        return;
    }
    let obj = event.object();
    if let Ok(owner) = obj.owner() {
        if units().get(obj.0).is_some()
            || hs(event.old_house()).flagship == obj.0
            || tracks_units(state::house_mask(owner))
        {
            transfer_unit(obj, owner);
        }
    }
}

fn process_death(a: Act) {
    let vh = House(a.house);
    let kh = House(a.source_house);
    let killer = Techno(a.source);
    if !is_enemy_house(kh, vh) {
        return;
    }
    let now = frame();
    let vm = state::house_mask(vh);
    let km = state::house_mask(kh);
    if vm.has(id::G33_MOBILIZATION)
        && a.flags == 0
        && a.amount > 0
        && classify(TypeRef(a.target)).flags & T_COMBAT != 0
    {
        let threshold = state::scale_cash(2000).max(1);
        let mut triggers = 0;
        let mut remainder = 0;
        let mut until = 0;
        edit_hs(vh, |h| {
            h.losses = h.losses.saturating_add(a.amount);
            triggers = h.losses / threshold;
            h.losses %= threshold;
            remainder = h.losses;
            if triggers > 0 {
                let remaining = (h.build_until - now).max(0);
                h.build_until = now + (remaining + 450 * triggers).min(1350);
                until = h.build_until;
            }
        });
        let _ = B4_MOBILIZATION.set(vh, i64::from(remainder));
        if triggers > 0 {
            modify(
                vh,
                Prop::BuildTimeMultiplier,
                1.0 / 1.8,
                until - now,
                GRP_G33_BUILD,
            );
        }
    }
    if !alive(killer) {
        return;
    }
    if km.has(id::P34_DELAYED_DAMAGE) {
        bump_debt_gen(killer);
    }
    if km.has(id::G34_AMMO_RECOVERY) && is_tank(killer) {
        if let Some(mut u) = units().get(killer.0) {
            if now >= u.g34_ready && u.flags & F_G34 == 0 {
                u.flags |= F_G34 | F_G34_RELOAD;
                u.g34_ready = now + 90;
                save_unit(u);
                modify(killer, Prop::ROFMultiplier, 0.40, -1, GRP_G34_ROF);
            }
        }
    }
    if km.has(id::G32_SHARED_GLORY) && is_combat(killer) && a.amount > 0 {
        let xp = a.amount * 40 / 100;
        if xp <= 0 {
            return;
        }
        let Some(center) = pos(killer) else { return };
        let mut best = [(i64::MAX, 0i64); 5];
        nearby_owned(kh, center, 5 * 256, 65_000, |o, dist| {
            if o == killer || !is_combat(o) || !is_trainable(o) {
                return true;
            }
            if get(o, Prop::Rank).unwrap_or(2) >= 2 {
                return true;
            }
            let cand = (dist, o.0);
            if let Some(i) = best.iter().position(|&b| cand < b) {
                for j in (i + 1..5).rev() {
                    best[j] = best[j - 1];
                }
                best[i] = cand;
            }
            true
        });
        for (_, raw) in best {
            if raw != 0 {
                let _ = Action::add_experience(Techno(raw), xp);
            }
        }
    }
}

fn set_display(var: &ObjectVar, obj: Techno, value: i64) {
    if var.get(obj).ok() != Some(value) {
        let _ = var.set(obj, value);
    }
}

fn clear_display(obj: Techno) {
    if get(obj, Prop::Health).is_err() {
        return;
    }
    for v in [
        &B4_SHIELD,
        &B4_SHIELD_MAX,
        &B4_PLATES,
        &B4_PLATES_ON,
        &B4_KINETIC,
        &B4_KINETIC_ON,
        &B4_DELAYED,
        &B4_FLAGSHIP,
    ] {
        set_display(v, obj, 0);
    }
}

fn sync_display(id: i64) {
    let Some(mut u) = units().get(id) else { return };
    if u.flags & F_DIRTY == 0 {
        return;
    }
    u.flags &= !F_DIRTY;
    let _ = units().put(u);
    let obj = Techno(id);
    if !alive(obj) {
        return;
    }
    if u.flags & F_SHIELD != 0 {
        set_display(&B4_SHIELD_MAX, obj, i64::from(u.shield_max));
        set_display(&B4_SHIELD, obj, i64::from(u.shield));
    } else {
        set_display(&B4_SHIELD, obj, 0);
        set_display(&B4_SHIELD_MAX, obj, 0);
    }
    let plates_on = u.flags & F_PLATES != 0;
    set_display(&B4_PLATES_ON, obj, i64::from(plates_on));
    set_display(
        &B4_PLATES,
        obj,
        if plates_on { i64::from(u.plates) } else { 0 },
    );
    let kinetic_on = u.flags & F_KINETIC != 0;
    set_display(&B4_KINETIC_ON, obj, i64::from(kinetic_on));
    set_display(
        &B4_KINETIC,
        obj,
        if kinetic_on { i64::from(u.kinetic) } else { 0 },
    );
    set_display(&B4_DELAYED, obj, i64::from(u.debt.max(0)));
}

fn source_or_none(raw: i64) -> Techno {
    let t = Techno(raw);
    if alive(t) { t } else { Techno(NO_HANDLE) }
}

fn flush_actions() {
    let mut processed = 0;
    while processed < ACTS_N && budget_left() >= 130_000 {
        let Some(a) = ACTS.get().pop() else { break };
        processed += 1;
        let target = Techno(a.target);
        match a.kind {
            ActKind::None => {}
            ActKind::Heal => {
                if alive(target) {
                    let _ = Action::heal(target, a.amount);
                    modify(target, Prop::SpeedMultiplier, 1.50, 180, GRP_S26_SPEED);
                }
            }
            ActKind::Plate => {
                if on_map(target) {
                    anim(target, &["S_BANG16", "S_BANG24", "TWLT036"]);
                }
            }
            ActKind::Shield => {
                if on_map(target) {
                    anim(target, &["TWLT036", "IRONFX", "S_BANG16"]);
                }
            }
            ActKind::Death => process_death(a),
            ActKind::Overflow => {
                if alive(target) {
                    continue;
                }
                let center = (i64::from(a.x), i64::from(a.y));
                let mut best: Option<(i64, i64)> = None;
                let mut enemies = [House(NO_HANDLE); MAX_HOUSES];
                let n = collect_living_related_houses(
                    House(a.source_house),
                    Relation::Enemy,
                    &mut enemies,
                );
                for &eh in &enemies[..n] {
                    if budget_left() < 70_000 {
                        break;
                    }
                    nearby_owned(eh, center, 4 * 256, 70_000, |o, dist| {
                        if o != target && is_combat(o) {
                            let cand = (dist, o.0);
                            if best.is_none_or(|b| cand < b) {
                                best = Some(cand);
                            }
                        }
                        true
                    });
                }
                if let (Some((_, raw)), Ok(wh)) = (best, TypeRef::warhead(HEX_B4_OVERFLOW_WH)) {
                    deal_mod_damage(
                        Techno(raw),
                        a.amount,
                        wh,
                        source_or_none(a.source),
                        House(a.source_house),
                        ModDmgKind::Normal,
                    );
                }
            }
            ActKind::Splash => {
                let center = (i64::from(a.x), i64::from(a.y));
                anim(cell_of(center), &["TWLT070", "S_BANG48", "S_BANG24"]);
                let mut list = [0i64; 16];
                let mut n = 0usize;
                let mut enemies = [House(NO_HANDLE); MAX_HOUSES];
                let count = collect_living_related_houses(
                    House(a.source_house),
                    Relation::Enemy,
                    &mut enemies,
                );
                for &eh in &enemies[..count] {
                    if n == list.len() || budget_left() < 70_000 {
                        break;
                    }
                    nearby_owned(eh, center, 384, 70_000, |o, _| {
                        if o != target
                            && is_combat(o)
                            && airborne(o) == (a.flags != 0)
                            && n < list.len()
                        {
                            list[n] = o.0;
                            n += 1;
                        }
                        n < list.len()
                    });
                }
                if a.warhead >= 0 && a.amount > 0 {
                    let wh = TypeRef::new(NameKind::Warhead, a.warhead);
                    let src = source_or_none(a.source);
                    let src_house = House(a.source_house);
                    for &raw in &list[..n] {
                        deal_mod_damage(
                            Techno(raw),
                            a.amount,
                            wh,
                            src,
                            src_house,
                            ModDmgKind::KineticSplash,
                        );
                    }
                }
            }
        }
    }
}

fn flush_display() {
    let mut n = 0;
    while n < DIRTY_N && budget_left() > 15_000 {
        let Some(id) = DIRTY.get().pop() else { break };
        n += 1;
        sync_display(id);
    }
}

#[derive(Clone, Copy)]
struct Candidate {
    cost: i32,
    rank: i64,
    hp: i64,
    handle: i64,
}

fn better(a: Candidate, b: Candidate) -> bool {
    (a.cost, a.rank, a.hp, core::cmp::Reverse(a.handle))
        > (b.cost, b.rank, b.hp, core::cmp::Reverse(b.handle))
}

fn candidate(o: Techno, house: House) -> Option<Candidate> {
    if !on_map(o) || o.owner() != Ok(house) {
        return None;
    }
    let info = type_info(o);
    if info.flags & T_TANK == 0 || info.flags & T_ARMED == 0 || info.flags & T_SUICIDE != 0 {
        return None;
    }
    Some(Candidate {
        cost: info.cost,
        rank: get(o, Prop::Rank).unwrap_or(0),
        hp: get(o, Prop::Health).unwrap_or(0),
        handle: o.0,
    })
}

fn appoint(house: House, obj: Techno, now: i32) {
    edit_hs(house, |h| {
        h.flagship = obj.0;
        h.flagship_ready = 0;
        h.flagship_combat = now;
    });
    let _ = Action::remove_modifiers(obj, GRP_P35_AURA_FIRE, None);
    let _ = Action::remove_modifiers(obj, GRP_P35_AURA_ARMOR, None);
    modify(obj, Prop::ArmorMultiplier, 2.50, -1, GRP_P35_ARMOR);
    modify(obj, Prop::FirepowerMultiplier, 1.50, -1, GRP_P35_FIRE);
    let _ = B4_FLAGSHIP.set(obj, 1);
    let _ = B4_FLAGSHIP_OBJ.set(house, obj.0);
    anim(obj, &["RING1", "WARPAWAY"]);
}

fn update_flagship(house: House, now: i32) {
    let current = Techno(hs(house).flagship);
    if !current.is_none() && (!alive(current) || current.owner() != Ok(house)) {
        lose_flagship(house, now);
    }
    let h = hs(house);
    let current = Techno(h.flagship);
    if current.is_none() && now < h.flagship_ready {
        sync_flagship_hud(house, now);
        return;
    }
    let can_transfer = current.is_none() || now - h.flagship_combat >= 150;
    if can_transfer {
        // Scan a page of vehicles per refresh. Birth/retro hooks already
        // initialize unit resources; a search must never reinitialize them.
        let mut best = h.best;
        let mut q = Find::objects()
            .owned_by(house)
            .where_prop(Prop::Category, Op::Eq, Category::Vehicle as i64)
            .where_prop(Prop::OnMap, Op::Eq, 1);
        let mut buf = [0i64; 16];
        if let Ok((n, next)) = q.page(&mut buf, h.search_after) {
            for &raw in &buf[..n] {
                let obj = Techno(raw);
                if let Some(c) = candidate(obj, house) {
                    if best.is_none_or(|b| better(c, b)) {
                        best = Some(c);
                    }
                }
            }
            edit_hs(house, |s| {
                s.search_after = next;
                s.best = if next == 0 { None } else { best };
            });
            if next == 0 {
                if let Some(b) = best.and_then(|b| candidate(Techno(b.handle), house)) {
                    if current.is_none() || b.cost > type_info(current).cost {
                        remove_flagship_mods(current);
                        appoint(house, Techno(b.handle), now);
                    }
                }
            }
        }
    }
    let f = Techno(hs(house).flagship);
    if on_map(f) {
        if let Some(center) = pos(f) {
            let mut houses = [House(NO_HANDLE); MAX_HOUSES];
            let mut n = collect_living_related_houses(house, Relation::Ally, &mut houses);
            if n < MAX_HOUSES {
                houses[n] = house;
                n += 1;
            }
            // Group replacement refreshes the TTL, without clearing another
            // house's aura when its flagship is updated on a different frame.
            for &hh in &houses[..n] {
                if budget_left() < 50_000 {
                    break;
                }
                nearby_owned(hh, center, 6 * 256, 50_000, |o, _| {
                    if o != f && is_combat(o) {
                        modify(o, Prop::FirepowerMultiplier, 1.20, 32, GRP_P35_AURA_FIRE);
                        modify(o, Prop::ArmorMultiplier, 1.20, 32, GRP_P35_AURA_ARMOR);
                    }
                    true
                });
            }
        }
    }
    sync_flagship_hud(house, now);
}

fn sync_flagship_hud(house: House, now: i32) {
    let h = hs(house);
    let value = if h.flagship != 0 {
        Techno(h.flagship).type_ref().map_or(0, |t| t.0)
    } else if h.flagship_ready > now {
        -i64::from((h.flagship_ready - now + 14) / 15)
    } else {
        0
    };
    if B4_FLAGSHIP_HUD.get(house).ok() != Some(value) {
        let _ = B4_FLAGSHIP_HUD.set(house, value);
    }
    let obj_val = if h.flagship != 0 { h.flagship } else { 0 };
    if B4_FLAGSHIP_OBJ.get(house).ok() != Some(obj_val) {
        let _ = B4_FLAGSHIP_OBJ.set(house, obj_val);
    }
}

impl Debt {
    fn next_due(&self) -> i32 {
        // First frame on which floor(total * elapsed / 180) exceeds paid.
        let total = i64::from(self.total);
        self.start + (((i64::from(self.paid) + 1) * 180 + total - 1) / total) as i32
    }
}

fn tick_debts(now: i32) {
    while budget_left() >= 65_000 {
        let Some((_, mut d)) = DEBTS.get().pop_due(now) else {
            break;
        };
        let Some(mut u) = units().get(d.victim) else {
            continue;
        };
        let victim = Techno(u.id);
        if d.generation != u.debt_gen || !alive(victim) {
            continue;
        }
        let elapsed = (now - d.start).clamp(0, 180);
        let due = (i64::from(d.total) * i64::from(elapsed) / 180) as i32;
        let amount = due - d.paid;
        d.paid = due;
        if due < d.total {
            DEBTS.get().schedule(d.next_due(), d);
        }
        u.debt = (u.debt - amount).max(0);
        save_unit(u);
        let wh = TypeRef::new(NameKind::Warhead, WH_DELAY.load(Relaxed));
        EXACT_VICTIM.store(victim.0, Relaxed);
        EXACT_AMOUNT.store(amount, Relaxed);
        deal_mod_damage(
            victim,
            amount,
            wh,
            source_or_none(d.source),
            House(NO_HANDLE),
            ModDmgKind::DelayedDebt,
        );
        EXACT_VICTIM.store(0, Relaxed);
        EXACT_AMOUNT.store(0, Relaxed);
    }
}

fn restore_plates(now: i32) {
    while budget_left() >= 45_000 {
        let Some((due, id)) = PLATES.get().pop_due(now) else {
            break;
        };
        let Some(mut u) = units().get(id) else {
            continue;
        };
        if u.plate_next != due || u.flags & F_PLATES == 0 {
            continue;
        }
        u.plates += 1;
        u.plate_next = if u.plates < 2 { due + 150 } else { 0 };
        if u.plate_next != 0 {
            PLATES.get().schedule(u.plate_next, id);
        }
        save_unit(u);
    }
}

fn upkeep(now: i32) {
    for _ in 0..units().live_len().div_ceil(15) {
        if budget_left() < 40_000 {
            break;
        }
        let Some(mut u) = units().next_live() else {
            break;
        };
        let obj = Techno(u.id);
        let Ok(hp) = get(obj, Prop::Health) else {
            remove_unit(u.id);
            continue;
        };
        if hp <= 0 {
            continue;
        }
        let owner = obj.owner().unwrap_or(House(NO_HANDLE));
        if owner.0 != u.owner {
            transfer_unit(obj, owner);
            continue;
        }
        if u.flags & F_SHIELD != 0 && u.shield < u.shield_max && now >= u.shield_next {
            let strength = get(obj, Prop::Strength).unwrap_or(0);
            let regen = ((strength * 5 + 99) / 100).max(1) as i32;
            let steps = 1 + (now - u.shield_next) / 15;
            u.shield = (u.shield + regen * steps).min(u.shield_max);
            u.shield_next += steps * 15;
            save_unit(u);
        }
        if u.flags & F_REPAIR == 0
            && now - u.last_combat >= 180
            && state::house_mask(owner).has(id::S30_SPARE_PARTS)
            && is_tank(obj)
        {
            let strength = get(obj, Prop::Strength).unwrap_or(0);
            if strength > 0 && hp * 100 < strength * 60 && get(obj, Prop::OnMap) == Ok(1) {
                u.flags |= F_REPAIR;
                save_unit(u);
                let _ = Action::heal(obj, (strength * 35 / 100).max(1) as i32);
                anim(obj, &["TWLT036", "S_BANG16"]);
            }
        }
    }
    for _ in 0..marks().live_len().div_ceil(15) {
        if budget_left() < 30_000 {
            break;
        }
        let Some(m) = marks().next_live() else { break };
        if m.until <= now && m.strike_until <= now && now - m.first_at > 90 {
            marks().remove(m.key);
        }
    }
    for _ in 0..shots().live_len().div_ceil(15) {
        if budget_left() < 30_000 {
            break;
        }
        let Some(list) = shots().next_live() else {
            break;
        };
        if list.len == 0 || now - list.list[list.len as usize - 1].at > 450 {
            shots().remove(list.attacker);
        }
    }
}

pub fn tick(now: i32) {
    if !any_active() || budget_left() < 20_000 {
        return;
    }
    flush_actions();
    tick_debts(now);
    restore_plates(now);
    let tanks = KINETIC.get();
    for _ in 0..tanks.live_len().div_ceil(3) {
        if budget_left() < 45_000 {
            break;
        }
        let Some(id) = tanks.next_live() else { break };
        if let Some(mut u) = units().get(id) {
            sample_movement(&mut u, now);
            save_unit(u);
        } else {
            tanks.remove(id);
        }
    }
    if ANY_FLAGSHIP.load(Relaxed) != 0 {
        for (i, slot) in state::active_slots().iter().enumerate() {
            if budget_left() < 30_000 {
                break;
            }
            if !slot.is_active() || !slot.mask().has(id::P35_FLAGSHIP) {
                continue;
            }
            let house = slot.house();
            let h = HOUSES.get()[i].get();
            let f = Techno(h.flagship);
            if !f.is_none() && (!alive(f) || f.owner() != Ok(house)) {
                lose_flagship(house, now);
            } else if h.flagship_ready > now && h.flagship_ready - now >= 898 {
                sync_flagship_hud(house, now);
            } else if i % 15 == now as usize % 15
                && budget_left() >= 150_000
                && get(house, Prop::IsDefeated) != Ok(1)
            {
                update_flagship(house, now);
            }
        }
    }
    upkeep(now);
    flush_display();
}
