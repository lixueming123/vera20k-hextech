//! `P36_GOLDEN_AGE`: choose two compatible gold augments out of five.

use core::sync::atomic::Ordering::Relaxed;

use hextech_data::{
    AUGMENTS, BASE_ROUNDS, Faction, Line, MAX_ROUNDS, PICK_WINDOW_FRAMES, Tier, by_id, id,
    pack_offer, unpack_golden,
};
use vera20k_sdk::prelude::*;

use crate::draft::{DraftCtx, effective_weight, excluded_bits_of};
use crate::state::{self, HouseSlot};
use crate::{GOLDEN_CARDS, GOLDEN_STATE, HEX_PICKED, OFFER_CARDS, OFFER_DEADLINE, OFFER_ROUND, PICKED, REROLLS, effects};

const NO_SLOT: u8 = 255;

#[derive(Clone, Copy)]
struct Golden {
    stage: u8,
    round: u8,
    primary: u8,
    secondary: u8,
    disabled: u8,
    first: u8,
}

impl Golden {
    fn load(house: House) -> Option<Self> {
        let v = GOLDEN_STATE.get(house).unwrap_or(0);
        let stage = (v & 0xFF) as u8;
        if stage == 0 {
            return None;
        }
        Some(Self {
            stage,
            round: (v >> 8) as u8,
            primary: (v >> 16) as u8,
            secondary: (v >> 24) as u8,
            disabled: (v >> 32) as u8,
            first: (v >> 40) as u8,
        })
    }

    fn save(&self, house: House) {
        let v = i64::from(self.stage)
            | (i64::from(self.round) << 8)
            | (i64::from(self.primary) << 16)
            | (i64::from(self.secondary) << 24)
            | (i64::from(self.disabled) << 32)
            | (i64::from(self.first) << 40);
        let _ = GOLDEN_STATE.set(house, v);
    }
}

pub fn active(house: House) -> bool {
    GOLDEN_STATE.get(house).unwrap_or(0) & 0xFF != 0
}

/// The second card must go into an extra slot so future rounds keep their slots.
pub fn available(slot: &HouseSlot) -> bool {
    let p = slot.picked();
    (BASE_ROUNDS..MAX_ROUNDS).any(|i| p[i] == 0) && p.iter().filter(|&&c| c == 0).count() >= 2
}

fn compatible(slot: &HouseSlot, card: u8) -> bool {
    let Some(def) = by_id(card) else {
        return false;
    };
    let owned = slot.mask();
    !owned.has(card) && def.excl_mask & excluded_bits_of(owned) == 0
}

fn pair_compatible(a: u8, b: u8) -> bool {
    match (by_id(a), by_id(b)) {
        (Some(x), Some(y)) => {
            a != b && (x.excl_mask & y.excl_mask) == 0
        }
        _ => false,
    }
}

fn candidates(slot: &HouseSlot, round: u8) -> ([u8; 64], [i32; 64], usize) {
    let ctx = DraftCtx::compute(Tier::Gold, round, slot, false);
    let faction = slot.side().to_faction();
    let mut ids = [0u8; 64];
    let mut weights = [0i32; 64];
    let mut n = 0;
    for def in &AUGMENTS {
        if n == ids.len() {
            break;
        }
        if def.tier != Tier::Gold
            || def.id == id::G17_ALCHEMY_TRANSMUTE
            || (def.faction != Faction::Any && def.faction != faction)
            || !compatible(slot, def.id)
            || !crate::draft::eligible(def, &ctx)
        {
            continue;
        }
        let w = i32::from(def.weight);
        if w > 0 {
            ids[n] = def.id;
            weights[n] = w;
            n += 1;
        }
    }
    (ids, weights, n)
}

fn publish(slot: &HouseSlot, g: &mut Golden, cards: [u8; 5]) {
    let house = slot.house();
    g.disabled = 0;
    let mut any_pair = false;
    if g.stage == 1 {
        for i in 0..5 {
            for j in i + 1..5 {
                if cards[i] != 0 && cards[j] != 0 && pair_compatible(cards[i], cards[j]) {
                    any_pair = true;
                }
            }
        }
    }
    for i in 0..5 {
        let c = cards[i];
        let mut ok = c != 0 && compatible(slot, c);
        if ok && g.stage == 1 && any_pair {
            ok = (0..5).any(|j| j != i && cards[j] != 0 && pair_compatible(c, cards[j]));
        }
        if !ok {
            g.disabled |= 1 << i;
        }
    }
    let mut packed = 0i64;
    for (i, &c) in cards.iter().enumerate() {
        packed |= i64::from(c) << (8 * i);
    }
    g.save(house);
    let _ = GOLDEN_CARDS.set(house, packed);
    let _ = OFFER_CARDS.set(house, pack_offer([cards[0], cards[1], cards[2]], Tier::Gold));
    let _ = REROLLS.set(house, 0);
    let now = frame();
    let _ = OFFER_DEADLINE.set(house, i64::from(now + PICK_WINDOW_FRAMES));
    let _ = OFFER_ROUND.set(house, i64::from(g.round));
    if !slot.is_human() {
        crate::draft::schedule_ai_pick(slot, now);
    }
}

fn close(house: House) {
    let _ = GOLDEN_STATE.set(house, 0);
    let _ = GOLDEN_CARDS.set(house, 0);
    let _ = OFFER_ROUND.set(house, 0);
    let _ = OFFER_CARDS.set(house, 0);
    let _ = OFFER_DEADLINE.set(house, 0);
    let _ = REROLLS.set(house, 0);
}

pub fn open(slot: &HouseSlot, round: u8, primary: usize) {
    let house = slot.house();
    slot.add_mask_bit(id::P36_GOLDEN_AGE);
    let (mut ids, mut weights, mut n) = candidates(slot, round);
    let mut cards = [0u8; 5];
    let mut count = 0;
    while count < 5 && n > 0 {
        let total: i32 = weights[..n].iter().sum();
        let mut roll = random(0, total - 1);
        let mut chosen = n - 1;
        for i in 0..n {
            if roll < weights[i] {
                chosen = i;
                break;
            }
            roll -= weights[i];
        }
        cards[count] = ids[chosen];
        count += 1;
        ids[chosen] = ids[n - 1];
        weights[chosen] = weights[n - 1];
        n -= 1;
    }

    // If the drawn cards happen to be mutually incompatible, replace the last
    // one with a compatible remaining candidate when possible.
    if count >= 2 {
        let mut has_pair = false;
        for i in 0..count {
            for j in i + 1..count {
                has_pair |= pair_compatible(cards[i], cards[j]);
            }
        }
        if !has_pair {
            if let Some(&c) = ids[..n]
                .iter()
                .find(|&&c| cards[..count - 1].iter().any(|&x| pair_compatible(x, c)))
            {
                cards[count - 1] = c;
            }
        }
    }

    if count == 0 {
        let _ = Action::add_money(house, state::scale_cash(4000));
        close(house);
        return;
    }

    let existing = slot.picked();
    let primary = if primary < MAX_ROUNDS && existing[primary] == 0 {
        primary
    } else {
        match existing.iter().position(|&p| p == 0) {
            Some(i) => i,
            None => {
                let _ = Action::add_money(house, state::scale_cash(4000));
                close(house);
                return;
            }
        }
    };
    let secondary = (BASE_ROUNDS..MAX_ROUNDS)
        .find(|&i| i != primary && existing[i] == 0)
        .map_or(NO_SLOT, |i| i as u8);

    let mut g = Golden {
        stage: 1,
        round: round.max(1),
        primary: primary as u8,
        secondary,
        disabled: 0,
        first: 0,
    };
    publish(slot, &mut g, cards);
}

pub fn handle_pick(sender: House, round: u8, idx: u8, stage: u8) {
    if get_defeated(sender) {
        return;
    }
    let Some(g) = Golden::load(sender) else {
        return;
    };
    if g.round != round || g.stage != stage {
        return;
    }
    choose(sender, idx as usize, false);
}

fn get_defeated(house: House) -> bool {
    vera20k_sdk::get(house, Prop::IsDefeated) == Ok(1)
}

fn free_slot(slot: &HouseSlot, preferred: u8) -> Option<usize> {
    let p = slot.picked();
    let i = preferred as usize;
    if i < MAX_ROUNDS && p[i] == 0 {
        return Some(i);
    }
    (BASE_ROUNDS..MAX_ROUNDS).find(|&j| p[j] == 0)
}

fn choose(house: House, idx: usize, auto: bool) {
    let Some(slot) = state::slot_of(house) else {
        return;
    };
    let Some(mut g) = Golden::load(house) else {
        return;
    };
    let mut cards = unpack_golden(GOLDEN_CARDS.get(house).unwrap_or(0));
    if idx >= 5 || cards[idx] == 0 || g.disabled & (1 << idx) != 0 {
        return;
    }
    let card = cards[idx];
    if !compatible(slot, card) {
        return;
    }
    let preferred = if g.stage == 1 { g.primary } else { g.secondary };
    if let Some(target) = free_slot(slot, preferred) {
        let packed = slot.record_pick(target, card);
        let _ = PICKED.set(house, packed);
        state::enable_lazy_trigger_for(card);
        effects::on_augment_picked(slot, card);
        if slot.is_human() {
            let _ = HEX_PICKED.send(house, &[g.round, card, u8::from(auto), 0, 0]);
        }
        if let Some(def) = by_id(card) {
            let mut line = Line::<160>::new();
            line.text("【黄金时代】")
                .text(if slot.is_human() { "玩家#" } else { "电脑#" })
                .num(i64::from(slot.house_index.load(Relaxed) + 1))
                .text(" 获得【")
                .text(def.name)
                .text("】");
            log(line.as_str());
        }
    } else {
        let _ = Action::add_money(house, state::scale_cash(2000));
    }
    cards[idx] = 0;

    if g.stage == 1 {
        let remaining = cards.iter().any(|&c| c != 0 && compatible(slot, c));
        if remaining && free_slot(slot, g.secondary).is_some() {
            g.stage = 2;
            g.first = card;
            publish(slot, &mut g, cards);
            return;
        }
        let _ = Action::add_money(house, state::scale_cash(2000));
    }
    close(house);
    slot.ai_pick_frame.store(0, Relaxed);
}

/// Timeout selects the first available card; AI selects by its draft weights.
pub fn auto_pick(house: House) {
    let Some(slot) = state::slot_of(house) else {
        return;
    };
    let Some(g) = Golden::load(house) else {
        return;
    };
    let cards = unpack_golden(GOLDEN_CARDS.get(house).unwrap_or(0));
    let mut best: Option<(u32, usize)> = None;
    if slot.is_human() {
        best = (0..5)
            .find(|&i| cards[i] != 0 && g.disabled & (1 << i) == 0)
            .map(|i| (1, i));
    } else {
        let ctx = DraftCtx::compute(Tier::Gold, g.round, slot, true);
        for i in 0..5 {
            if cards[i] == 0 || g.disabled & (1 << i) != 0 {
                continue;
            }
            if let Some(def) = by_id(cards[i]) {
                let score = u32::from(effective_weight(def, slot, &ctx, true))
                    .saturating_mul(10)
                    + random(0, 99) as u32;
                if best.is_none_or(|b| score > b.0) {
                    best = Some((score, i));
                }
            }
        }
    }
    match best {
        Some((_, i)) => {
            // A debug grant may have changed compatibility since publication.
            if !compatible(slot, cards[i]) {
                let mut updated = g;
                publish(slot, &mut updated, cards);
                if (0..5).all(|j| updated.disabled & (1 << j) != 0) {
                    let _ = Action::add_money(house, state::scale_cash(2000));
                    close(house);
                }
            } else {
                choose(house, i, true);
            }
        }
        None => {
            let _ = Action::add_money(house, state::scale_cash(2000));
            close(house);
        }
    }
}

pub fn finish_all(house: House) {
    for _ in 0..3 {
        if !active(house) {
            break;
        }
        auto_pick(house);
    }
    if active(house) {
        close(house);
    }
}
