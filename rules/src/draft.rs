//! Augment draft scheduler: tier plan roll, weighted 3-card offers, LoL-style
//! per-card independent rerolls, bonus 4th-round encore, human pick validation,
//! timeout fallback and AI auto-picking.

use core::sync::atomic::Ordering::Relaxed;

use hextech_data::{
    AUGMENTS, BASE_ROUNDS, DICE_MANIAC_BONUS_REROLLS, FREE_REROLLS_PER_SLOT, Faction, Line,
    MAX_ROUNDS, PICK_WINDOW_FRAMES, ROUND_FRAMES, Tier, augment_bit, by_id, id, pack_offer,
    pack_rerolls, pack_tier_plan, tier_name, unpack_offer, unpack_rerolls,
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

/// Runs once per second (`frame % 15 == 0`) to trigger rounds, bonus encore
/// drafts (`P15_ENCORE_DRAFT`), AI picks and human timeout fallbacks.
pub fn tick_draft(now: i32) {
    // 1. Check whether the next scheduled round (1..=3) should open.
    let started = state::STARTED_ROUND.load(Relaxed) as usize;
    if started < BASE_ROUNDS && now >= ROUND_FRAMES[started] {
        let next_round = (started + 1) as u8;
        state::STARTED_ROUND.store(u32::from(next_round), Relaxed);
        let _ = ROUND.set(i64::from(next_round));
        open_round(next_round, now);
    }

    // 2. Open bonus Round 4 (Gold) for any house that picked `P15_ENCORE_DRAFT`
    // and currently has no open offer.
    for slot in state::active_slots() {
        let house = slot.house();
        if get(house, Prop::IsDefeated) == Ok(1) {
            continue;
        }
        if slot.encore_pending.load(Relaxed) != 0 && OFFER_ROUND.get(house).unwrap_or(0) <= 0 {
            slot.encore_pending.store(0, Relaxed);
            open_offer_for_slot(slot, 4, Tier::Gold, now);
        }
    }

    // 3. Process pending AI auto-picks and human timeout auto-picks.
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

fn per_slot_rerolls_for(mask: u64) -> [u8; 3] {
    let base = if (mask & augment_bit(id::S10_DICE_MANIAC)) != 0 {
        FREE_REROLLS_PER_SLOT + DICE_MANIAC_BONUS_REROLLS
    } else {
        FREE_REROLLS_PER_SLOT
    };
    [base, base, base]
}

fn open_offer_for_slot(slot: &state::HouseSlot, round_num: u8, tier: Tier, now: i32) {
    let house = slot.house();
    let deadline = now + PICK_WINDOW_FRAMES;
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
    let _ = REROLLS.set(house, pack_rerolls(per_slot_rerolls_for(slot.mask())));
    let _ = OFFER_ROUND.set(house, i64::from(round_num));

    if slot.is_human() {
        let payload = [round_num, tier as u8, cards[0], cards[1], cards[2]];
        let _ = HEX_OFFER.send(house, &payload);
    } else {
        // Deterministic 1..2 second delay so AI choices look natural.
        slot.ai_pick_frame.store(now + random(15, 35), Relaxed);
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
        .text("】强化已发放！点击卡片选择，点卡下骰子单卡刷新，F6 收起/展开。");
    log(announce.as_str());

    for slot in state::active_slots() {
        let house = slot.house();
        if get(house, Prop::IsDefeated) == Ok(1) {
            continue;
        }
        open_offer_for_slot(slot, round_num, tier, now);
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

/// Validates and applies a player's `OP_REROLL` message for a single card slot
/// (`slot_idx` in `0..3`, LoL ARAM Mayhem style).
pub fn handle_reroll_msg(sender: House, round_num: u8, slot_idx: u8) {
    if slot_idx >= 3 || round_num == 0 || (round_num as usize) > MAX_ROUNDS {
        return;
    }
    if get(sender, Prop::IsDefeated) == Ok(1) {
        return;
    }
    if OFFER_ROUND.get(sender).unwrap_or(0) != i64::from(round_num) {
        return;
    }
    let mut rerolls = unpack_rerolls(REROLLS.get(sender).unwrap_or(0));
    let s = slot_idx as usize;
    if rerolls[s] == 0 {
        return;
    }
    let Some(slot) = state::slot_of(sender) else {
        return;
    };
    let (mut cards, tier_opt) = unpack_offer(OFFER_CARDS.get(sender).unwrap_or(0));
    let tier = tier_opt.unwrap_or_else(|| state::round_tier(round_num));

    let excluded_groups = excluded_groups_of(slot.mask());
    // Never duplicate the other two currently shown cards, and prefer not rolling the same card.
    let mut taken_mask = slot.mask();
    for (i, &cid) in cards.iter().enumerate() {
        if i != s && cid != 0 {
            taken_mask |= augment_bit(cid);
        }
    }
    let old_card = cards[s];
    let replacement = weighted_pick(
        tier,
        slot.side().to_faction(),
        taken_mask,
        excluded_groups,
        false,
        [old_card, 0, 0],
    )
    .or_else(|| {
        weighted_pick(
            tier,
            slot.side().to_faction(),
            taken_mask,
            excluded_groups,
            false,
            [0, 0, 0],
        )
    });

    if let Some(new_id) = replacement {
        cards[s] = new_id;
    }
    rerolls[s] -= 1;
    let _ = REROLLS.set(sender, pack_rerolls(rerolls));
    let _ = OFFER_CARDS.set(sender, pack_offer(cards, tier));

    let payload = [
        round_num,
        tier as u8,
        cards[0],
        cards[1],
        cards[2],
        slot_idx,
        rerolls[s],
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
    let preferred = (round_num.saturating_sub(1) as usize).min(MAX_ROUNDS - 1);
    let existing = slot.picked();
    let round_idx = if existing[preferred] == 0 {
        preferred
    } else {
        existing.iter().position(|&p| p == 0).unwrap_or(preferred)
    };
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

/// Single-player debug/sandbox helper: grants `aug_id` immediately to the house
/// at `target_house_idx`. Refused in any multiplayer match (`human_count != 1`).
pub fn handle_debug_grant(sender: House, target_house_idx: u8, aug_id: u8) {
    if !state::is_single_player() {
        return;
    }
    if !state::slot_of(sender).is_some_and(|s| s.is_human()) {
        return;
    }
    let Some(def) = by_id(aug_id) else {
        return;
    };
    let Some(target) = state::slot_by_house_index(target_house_idx) else {
        return;
    };
    let target_house = target.house();
    if get(target_house, Prop::IsDefeated) == Ok(1) {
        return;
    }
    if (target.mask() & augment_bit(aug_id)) != 0 {
        return;
    }

    let existing = target.picked();
    let slot_idx = existing
        .iter()
        .position(|&p| p == 0)
        .unwrap_or(MAX_ROUNDS - 1);
    let packed = target.record_pick(slot_idx, aug_id);
    let _ = PICKED.set(target_house, packed);
    state::enable_lazy_trigger_for(aug_id);
    effects::on_augment_picked(target, aug_id);

    let mode_tag = if target_house == sender { 2 } else { 3 };
    let payload = [(slot_idx + 1) as u8, aug_id, mode_tag];
    let _ = HEX_PICKED.send(sender, &payload);

    let mut line = Line::<160>::new();
    line.text("【海克斯测试】已为");
    if target.is_human() {
        line.text("玩家#");
    } else {
        line.text("电脑#");
    }
    line.num(i64::from(target.house_index.load(Relaxed) + 1))
        .text(" 注入【")
        .text(def.name)
        .text("】");
    log(line.as_str());
}

/// Single-player debug/sandbox helper: opens a 3-card draft offer immediately
/// for the local human player (`tier_override`: 0 = next planned tier, 1..=3 = Silver/Gold/Prismatic).
pub fn handle_debug_trigger_round(sender: House, tier_override: u8) {
    if !state::is_single_player() {
        return;
    }
    let Some(slot) = state::slot_of(sender) else {
        return;
    };
    if !slot.is_human() || get(sender, Prop::IsDefeated) == Ok(1) {
        return;
    }
    let existing = slot.picked();
    let round_idx = existing.iter().position(|&p| p == 0).unwrap_or(0);
    let round_num = (round_idx + 1).min(MAX_ROUNDS) as u8;
    let tier = Tier::from_u8(tier_override).unwrap_or_else(|| state::round_tier(round_num));
    open_offer_for_slot(slot, round_num, tier, frame());
}

fn pick_best_for_ai(cards: [u8; 3]) -> usize {
    let mut best_slot = 0usize;
    let mut best_score = 0u32;
    for (idx, &cid) in cards.iter().enumerate() {
        let w = by_id(cid).map_or(1, |d| u32::from(d.ai_weight));
        let score = w.saturating_mul(10) + (random(0, 99) as u32);
        if score > best_score {
            best_score = score;
            best_slot = idx;
        }
    }
    best_slot
}

fn excluded_groups_of(owned_mask: u64) -> u32 {
    let mut excluded_groups = 0u32;
    for def in &AUGMENTS {
        if (owned_mask & augment_bit(def.id)) != 0 && def.excl_group != 0 {
            excluded_groups |= 1u32 << def.excl_group;
        }
    }
    excluded_groups
}

/// Rolls 3 distinct augments of `tier` matching `faction`, avoiding already-picked
/// cards, exclusivity-group conflicts, and (when possible) `avoid` cards.
fn roll_three_cards(
    tier: Tier,
    faction: Faction,
    owned_mask: u64,
    for_ai: bool,
    avoid: [u8; 3],
) -> [u8; 3] {
    let excluded_groups = excluded_groups_of(owned_mask);

    let mut result = [0u8; 3];
    let mut chosen_mask = owned_mask;
    for slot in &mut result {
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
