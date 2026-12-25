//! Augment draft scheduler: tier plan roll, weighted 3-card offers, rerolls,
//! human pick validation, timeout fallback and AI auto-picking.

use core::sync::atomic::Ordering::Relaxed;

use hextech_data::{
    AUGMENTS, FREE_REROLLS_PER_ROUND, Faction, Line, MAX_ROUNDS, PICK_WINDOW_FRAMES, ROUND_FRAMES,
    Tier, augment_bit, by_id, pack_offer, pack_tier_plan, tier_name, unpack_offer,
};
use vera20k_sdk::get;
use vera20k_sdk::prelude::*;

use crate::{
    HEX_OFFER, HEX_PICKED, HEX_REROLLED, OFFER_CARDS, OFFER_DEADLINE, OFFER_ROUND, PICKED, REROLLS,
    ROUND, TIER_PLAN, effects, state,
};

/// Rolls the 3-round tier plan once at scenario start:
/// - 25% Silver -> Gold -> Gold
/// - 35% Silver -> Gold -> Prismatic
/// - 20% Gold   -> Gold -> Prismatic
/// - 10% Silver -> Prismatic -> Prismatic
/// - 10% Prismatic -> Prismatic -> Prismatic
pub fn roll_tier_plan() {
    let r = random(0, 99);
    let plan = if r < 25 {
        [Tier::Silver, Tier::Gold, Tier::Gold]
    } else if r < 60 {
        [Tier::Silver, Tier::Gold, Tier::Prismatic]
    } else if r < 80 {
        [Tier::Gold, Tier::Gold, Tier::Prismatic]
    } else if r < 90 {
        [Tier::Silver, Tier::Prismatic, Tier::Prismatic]
    } else {
        [Tier::Prismatic, Tier::Prismatic, Tier::Prismatic]
    };
    let packed = pack_tier_plan(plan);
    state::set_plan(packed);
    let _ = TIER_PLAN.set(packed);

    let mut line = Line::<160>::new();
    line.text("【海克斯协议】本局三轮品质：")
        .text(tier_name(plan[0]))
        .text(" → ")
        .text(tier_name(plan[1]))
        .text(" → ")
        .text(tier_name(plan[2]));
    log(line.as_str());
}

/// Runs once per second (`frame % 15 == 0`) to trigger rounds, AI picks and
/// human timeout fallbacks.
pub fn tick_draft(now: i32) {
    // 1. Check whether the next scheduled round should open.
    let started = state::STARTED_ROUND.load(Relaxed) as usize;
    if started < MAX_ROUNDS && now >= ROUND_FRAMES[started] {
        let next_round = (started + 1) as u8;
        state::STARTED_ROUND.store(u32::from(next_round), Relaxed);
        let _ = ROUND.set(i64::from(next_round));
        open_round(next_round, now);
    }

    // 2. Process pending AI auto-picks and human timeout auto-picks.
    for slot in state::active_slots() {
        let house = slot.house();
        if get(house, Prop::IsDefeated) == Ok(1) {
            continue;
        }
        let pending_round = OFFER_ROUND.get(house).unwrap_or(0);
        if pending_round <= 0 {
            continue;
        }
        if !slot.is_human() {
            let due = slot.ai_pick_frame.load(Relaxed);
            if due > 0 && now >= due {
                slot.ai_pick_frame.store(0, Relaxed);
                let (cards, _) = unpack_offer(OFFER_CARDS.get(house).unwrap_or(0));
                let best_slot = pick_best_for_ai(cards);
                commit_pick(house, pending_round as u8, best_slot, true);
            }
        } else {
            let deadline = OFFER_DEADLINE.get(house).unwrap_or(0) as i32;
            if deadline > 0 && now >= deadline {
                commit_pick(house, pending_round as u8, 0, true);
            }
        }
    }
}

fn open_round(round_num: u8, now: i32) {
    let tier = state::round_tier(round_num);
    let mut announce = Line::<160>::new();
    announce
        .text("【海克斯协议】第 ")
        .num(i64::from(round_num))
        .text(" 轮【")
        .text(tier_name(tier))
        .text("】强化已发放！按 F6 展开/收起，Alt+1/2/3 选择，Alt+R 刷新。");
    log(announce.as_str());

    let deadline = now + PICK_WINDOW_FRAMES;
    for slot in state::active_slots() {
        let house = slot.house();
        if get(house, Prop::IsDefeated) == Ok(1) {
            continue;
        }
        // If a previous round somehow remained open, force-pick slot 0 first.
        let prev = OFFER_ROUND.get(house).unwrap_or(0);
        if prev > 0 {
            commit_pick(house, prev as u8, 0, true);
        }
        let cards = roll_three_cards(
            tier,
            slot.side().to_faction(),
            slot.mask(),
            !slot.is_human(),
            [0, 0, 0],
        );
        let packed = pack_offer(cards, tier);
        let _ = OFFER_CARDS.set(house, packed);
        let _ = OFFER_DEADLINE.set(house, i64::from(deadline));
        let _ = REROLLS.set(house, FREE_REROLLS_PER_ROUND);
        let _ = OFFER_ROUND.set(house, i64::from(round_num));

        if slot.is_human() {
            let payload = [round_num, tier as u8, cards[0], cards[1], cards[2]];
            let _ = HEX_OFFER.send(house, &payload);
        } else {
            // Deterministic 1..2 second delay so AI choices look natural.
            slot.ai_pick_frame.store(now + random(15, 35), Relaxed);
        }
    }
}

/// Validates and applies a player's `OP_PICK` message.
pub fn handle_pick_msg(sender: House, round_num: u8, slot_idx: u8) {
    if slot_idx >= 3 || round_num == 0 || (round_num as usize) > MAX_ROUNDS {
        return;
    }
    if get(sender, Prop::IsDefeated) == Ok(1) {
        return;
    }
    if OFFER_ROUND.get(sender).unwrap_or(0) != i64::from(round_num) {
        return;
    }
    commit_pick(sender, round_num, slot_idx as usize, false);
}

/// Validates and applies a player's `OP_REROLL` message.
pub fn handle_reroll_msg(sender: House, round_num: u8) {
    if round_num == 0 || (round_num as usize) > MAX_ROUNDS {
        return;
    }
    if get(sender, Prop::IsDefeated) == Ok(1) {
        return;
    }
    if OFFER_ROUND.get(sender).unwrap_or(0) != i64::from(round_num) {
        return;
    }
    let left = REROLLS.get(sender).unwrap_or(0);
    if left <= 0 {
        return;
    }
    let Some(slot) = state::slot_of(sender) else {
        return;
    };
    let (prev_cards, tier_opt) = unpack_offer(OFFER_CARDS.get(sender).unwrap_or(0));
    let tier = tier_opt.unwrap_or_else(|| state::round_tier(round_num));
    let cards = roll_three_cards(
        tier,
        slot.side().to_faction(),
        slot.mask(),
        false,
        prev_cards,
    );
    let new_left = left - 1;
    let _ = REROLLS.set(sender, new_left);
    let _ = OFFER_CARDS.set(sender, pack_offer(cards, tier));

    let payload = [
        round_num,
        tier as u8,
        cards[0],
        cards[1],
        cards[2],
        new_left as u8,
    ];
    let _ = HEX_REROLLED.send(sender, &payload);
}

fn commit_pick(house: House, round_num: u8, slot_idx: usize, auto_picked: bool) {
    let Some(slot) = state::slot_of(house) else {
        return;
    };
    let (cards, _) = unpack_offer(OFFER_CARDS.get(house).unwrap_or(0));
    let aug_id = cards.get(slot_idx).copied().unwrap_or(0);
    // Clear the pending offer immediately to prevent any duplicate pick.
    let _ = OFFER_ROUND.set(house, 0);
    let _ = OFFER_CARDS.set(house, 0);
    let _ = OFFER_DEADLINE.set(house, 0);
    let _ = REROLLS.set(house, 0);
    if aug_id == 0 {
        return;
    }
    let round_idx = (round_num.saturating_sub(1) as usize).min(MAX_ROUNDS - 1);
    let packed = slot.record_pick(round_idx, aug_id);
    let _ = PICKED.set(house, packed);
    state::enable_lazy_trigger_for(aug_id);
    effects::on_augment_picked(slot, aug_id);

    if slot.is_human() {
        let payload = [round_num, aug_id, u8::from(auto_picked)];
        let _ = HEX_PICKED.send(house, &payload);
    }

    if let Some(def) = by_id(aug_id) {
        let mut line = Line::<160>::new();
        line.text("【海克斯】");
        if slot.is_human() {
            line.text("玩家");
        } else {
            line.text("电脑");
        }
        line.text("#")
            .num(i64::from(slot.house_index.load(Relaxed) + 1))
            .text(" 选择了【")
            .text(def.name)
            .text("】");
        if auto_picked && slot.is_human() {
            line.text("（超时自动选择）");
        }
        log(line.as_str());
    }
}

fn pick_best_for_ai(cards: [u8; 3]) -> usize {
    let mut best_slot = 0usize;
    let mut best_score = 0u32;
    for (idx, &cid) in cards.iter().enumerate() {
        let w = by_id(cid).map_or(1, |d| u32::from(d.ai_weight));
        // Add a small deterministic jitter so AI variety stays lively.
        let score = w.saturating_mul(10) + (random(0, 99) as u32);
        if score > best_score {
            best_score = score;
            best_slot = idx;
        }
    }
    best_slot
}

/// Rolls 3 distinct augments of `tier` matching `faction`, avoiding already-picked
/// cards, exclusivity-group conflicts, and (when possible) `avoid` cards from a reroll.
fn roll_three_cards(
    tier: Tier,
    faction: Faction,
    owned_mask: u64,
    for_ai: bool,
    avoid: [u8; 3],
) -> [u8; 3] {
    let mut excluded_groups = 0u32;
    for def in &AUGMENTS {
        if (owned_mask & augment_bit(def.id)) != 0 && def.excl_group != 0 {
            excluded_groups |= 1u32 << def.excl_group;
        }
    }

    let mut result = [0u8; 3];
    let mut chosen_mask = owned_mask;
    for slot in &mut result {
        // First pass: also skip `avoid` cards.
        let pick = weighted_pick(tier, faction, chosen_mask, excluded_groups, for_ai, avoid)
            .or_else(|| {
                weighted_pick(tier, faction, chosen_mask, excluded_groups, for_ai, [0, 0, 0])
            });
        if let Some(id) = pick {
            *slot = id;
            chosen_mask |= augment_bit(id);
        }
    }
    result
}

fn weighted_pick(
    tier: Tier,
    faction: Faction,
    chosen_mask: u64,
    excluded_groups: u32,
    for_ai: bool,
    avoid: [u8; 3],
) -> Option<u8> {
    let mut total: i32 = 0;
    for def in &AUGMENTS {
        if def.tier != tier {
            continue;
        }
        if def.faction != Faction::Any && def.faction != faction {
            continue;
        }
        if (chosen_mask & augment_bit(def.id)) != 0 {
            continue;
        }
        if def.excl_group != 0 && (excluded_groups & (1u32 << def.excl_group)) != 0 {
            continue;
        }
        if def.id == avoid[0] || def.id == avoid[1] || def.id == avoid[2] {
            continue;
        }
        let w = if for_ai { def.ai_weight } else { def.weight };
        total += i32::from(w);
    }
    if total <= 0 {
        return None;
    }
    let mut roll = random(0, total - 1);
    for def in &AUGMENTS {
        if def.tier != tier {
            continue;
        }
        if def.faction != Faction::Any && def.faction != faction {
            continue;
        }
        if (chosen_mask & augment_bit(def.id)) != 0 {
            continue;
        }
        if def.excl_group != 0 && (excluded_groups & (1u32 << def.excl_group)) != 0 {
            continue;
        }
        if def.id == avoid[0] || def.id == avoid[1] || def.id == avoid[2] {
            continue;
        }
        let w = i32::from(if for_ai { def.ai_weight } else { def.weight });
        if w <= 0 {
            continue;
        }
        if roll < w {
            return Some(def.id);
        }
        roll -= w;
    }
    None
}
