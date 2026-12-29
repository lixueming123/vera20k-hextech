//! Augment draft scheduler v2.5: 4-round tier plan roll, weighted 3-card offers,
//! conditional eligibility (`S19`/`G19`/`G24`/`G29`), bitwise pairwise mutual exclusion
//! (`excl_mask`), `G17` Alchemy Transmute, `P29` Wheel of Fate (2 random any-tier augments
//! placed directly into independent slots), dynamic AI weights (`S20`/`G14`/`G16`/`G24`),
//! per-card independent rerolls, and timeout fallback.

use core::sync::atomic::Ordering::Relaxed;

use hextech_data::{
    AUGMENTS, AugmentDef, AugmentMask, BASE_ROUNDS, DICE_MANIAC_BONUS_REROLLS,
    FREE_REROLLS_PER_SLOT, Faction, Line, MAX_ROUNDS, PICK_WINDOW_FRAMES, ROUND_FRAMES, Tier,
    by_id, id, pack_offer, pack_rerolls, pack_tier_plan, tier_name, unpack_offer, unpack_rerolls,
};
use vera20k_sdk::get;
use vera20k_sdk::prelude::*;

use crate::state::{self, HouseSlot, Side};
use crate::{
    HEX_OFFER, HEX_PICKED, HEX_REROLLED, OFFER_CARDS, OFFER_DEADLINE, OFFER_ROUND, PICKED,
    REROLLS, ROUND, TIER_PLAN, effects, effects_b3,
};

/// Rolls the 4-round tier plan once at scenario start:
/// - 20% Silver -> Gold -> Gold -> Gold
/// - 30% Silver -> Gold -> Gold -> Prismatic
/// - 20% Silver -> Gold -> Prismatic -> Prismatic
/// - 15% Gold   -> Gold -> Prismatic -> Prismatic
/// - 10% Silver -> Prismatic -> Prismatic -> Prismatic
/// -  5% Prismatic -> Prismatic -> Prismatic -> Prismatic
pub fn roll_tier_plan() {
    let r = random(0, 99);
    let plan = if r < 20 {
        [Tier::Silver, Tier::Gold, Tier::Gold, Tier::Gold]
    } else if r < 50 {
        [Tier::Silver, Tier::Gold, Tier::Gold, Tier::Prismatic]
    } else if r < 70 {
        [Tier::Silver, Tier::Gold, Tier::Prismatic, Tier::Prismatic]
    } else if r < 85 {
        [Tier::Gold, Tier::Gold, Tier::Prismatic, Tier::Prismatic]
    } else if r < 95 {
        [Tier::Silver, Tier::Prismatic, Tier::Prismatic, Tier::Prismatic]
    } else {
        [Tier::Prismatic, Tier::Prismatic, Tier::Prismatic, Tier::Prismatic]
    };
    let packed = pack_tier_plan(plan);
    state::set_plan(packed);
    let _ = TIER_PLAN.set(packed);

    let mut line = Line::<160>::new();
    line.text("【海克斯协议 v2.5】本局四轮品质：")
        .text(tier_name(plan[0]))
        .text(" → ")
        .text(tier_name(plan[1]))
        .text(" → ")
        .text(tier_name(plan[2]))
        .text(" → ")
        .text(tier_name(plan[3]));
    log(line.as_str());
}

/// Runs every 5 frames (`now % 5 == 0`) to smoothly stagger AI draft offers and AI picks
/// across ticks so 32-player matches never spike past the 500K per-frame operation budget.
pub fn tick_draft_staggered(now: i32) {
    // 1. Open queued AI offers (up to 4 per 5-frame tick).
    let mut opened = 0usize;
    for slot in state::active_slots() {
        if opened >= 4 || budget_left() < 180_000 {
            break;
        }
        let round_num = slot.pending_offer_round.load(Relaxed);
        if round_num == 0 {
            continue;
        }
        slot.pending_offer_round.store(0, Relaxed);
        let tier = Tier::from_u8(slot.pending_offer_tier.load(Relaxed) as u8)
            .unwrap_or_else(|| state::round_tier(round_num as u8));
        if get(slot.house(), Prop::IsDefeated) == Ok(1) {
            continue;
        }
        open_offer_for_slot(slot, round_num as u8, tier, now);
        opened += 1;
    }

    // 2. Process due AI auto-picks (capped at 2 per 5-frame tick so 30 AI retro-apply
    // loops never collide in a single frame) and all due human timeout picks.
    let mut ai_committed = 0usize;
    for slot in state::active_slots() {
        let house = slot.house();
        if get(house, Prop::IsDefeated) == Ok(1) {
            continue;
        }
        let pending_round = OFFER_ROUND.get(house).unwrap_or(0);
        if pending_round <= 0 {
            continue;
        }
        if crate::golden::active(house) {
            if !slot.is_human() {
                let due = slot.ai_pick_frame.load(Relaxed);
                if due > 0 && now >= due {
                    if ai_committed >= 2 || budget_left() < 200_000 {
                        continue;
                    }
                    slot.ai_pick_frame.store(0, Relaxed);
                    crate::golden::auto_pick(house);
                    ai_committed += 1;
                }
            } else {
                let deadline = OFFER_DEADLINE.get(house).unwrap_or(0) as i32;
                if deadline > 0 && now >= deadline {
                    crate::golden::auto_pick(house);
                }
            }
            continue;
        }
        if !slot.is_human() {
            let due = slot.ai_pick_frame.load(Relaxed);
            if due > 0 && now >= due {
                if ai_committed >= 2 || budget_left() < 200_000 {
                    continue;
                }
                slot.ai_pick_frame.store(0, Relaxed);
                let (cards, tier_opt) = unpack_offer(OFFER_CARDS.get(house).unwrap_or(0));
                let offer_tier = tier_opt.unwrap_or_else(|| state::round_tier(pending_round as u8));
                let ctx = DraftCtx::compute(offer_tier, pending_round as u8, slot, true);
                let best_slot = pick_best_for_ai(cards, slot, &ctx);
                commit_pick(house, pending_round as u8, best_slot, true);
                ai_committed += 1;
            }
        } else {
            let deadline = OFFER_DEADLINE.get(house).unwrap_or(0) as i32;
            if deadline > 0 && now >= deadline {
                commit_pick(house, pending_round as u8, 0, true);
            }
        }
    }
}

/// Runs once per second (`frame % 15 == 0`) to trigger scheduled rounds (`1..=4`).
pub fn tick_draft(now: i32) {
    let started = state::STARTED_ROUND.load(Relaxed) as usize;
    if started < BASE_ROUNDS && now >= ROUND_FRAMES[started] {
        let next_round = (started + 1) as u8;
        state::STARTED_ROUND.store(u32::from(next_round), Relaxed);
        let _ = ROUND.set(i64::from(next_round));
        open_round(next_round, now);
    }
}

/// AI auto-pick delay after an offer opens: random 1–5 game seconds.
/// 15 logic frames = 1 game second.
pub(crate) fn schedule_ai_pick(slot: &HouseSlot, now: i32) {
    slot.ai_pick_frame.store(now + random(15, 75), Relaxed);
}

fn per_slot_rerolls_for(mask: AugmentMask) -> [u8; 3] {
    let base = if mask.has(id::S10_DICE_MANIAC) {
        FREE_REROLLS_PER_SLOT + DICE_MANIAC_BONUS_REROLLS
    } else {
        FREE_REROLLS_PER_SLOT
    };
    [base, base, base]
}

fn open_offer_for_slot(slot: &HouseSlot, round_num: u8, tier: Tier, now: i32) {
    let house = slot.house();
    let deadline = now + PICK_WINDOW_FRAMES;
    let prev = OFFER_ROUND.get(house).unwrap_or(0);
    if prev > 0 {
        commit_pick(house, prev as u8, 0, true);
        crate::golden::finish_all(house);
    }
    let cards = roll_three_cards(tier, round_num, slot, !slot.is_human(), [0, 0, 0]);
    let packed = pack_offer(cards, tier);
    let _ = OFFER_CARDS.set(house, packed);
    let _ = OFFER_DEADLINE.set(house, i64::from(deadline));
    let _ = REROLLS.set(house, pack_rerolls(per_slot_rerolls_for(slot.mask())));
    let _ = OFFER_ROUND.set(house, i64::from(round_num));

    if slot.is_human() {
        let payload = [round_num, tier as u8, cards[0], cards[1], cards[2]];
        let _ = HEX_OFFER.send(house, &payload);
    } else {
        schedule_ai_pick(slot, now);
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

    // Open immediately for all human houses; stagger AI houses across 5-frame ticks
    // so 32-player matches never spike the per-frame operation budget.
    let mut ai_opened = 0usize;
    for slot in state::active_slots() {
        let house = slot.house();
        if get(house, Prop::IsDefeated) == Ok(1) {
            continue;
        }
        if slot.is_human() {
            open_offer_for_slot(slot, round_num, tier, now);
        } else if ai_opened < 4 && budget_left() >= 220_000 {
            open_offer_for_slot(slot, round_num, tier, now);
            ai_opened += 1;
        } else {
            slot.pending_offer_tier.store(tier as u32, Relaxed);
            slot.pending_offer_round.store(u32::from(round_num), Relaxed);
        }
    }
}

/// Validates and applies a player's `OP_PICK` message.
pub fn handle_pick_msg(sender: House, round_num: u8, slot_idx: u8) {
    if crate::golden::active(sender) {
        return;
    }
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

/// Validates and applies a player's `OP_REROLL` message for a single card slot.
pub fn handle_reroll_msg(sender: House, round_num: u8, slot_idx: u8) {
    if crate::golden::active(sender) {
        return;
    }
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

    let excluded_bits = excluded_bits_of(slot.mask());
    let mut taken_mask = slot.mask();
    for (i, &cid) in cards.iter().enumerate() {
        if i != s && cid != 0 {
            taken_mask = taken_mask.with(cid);
        }
    }
    let old_card = cards[s];
    let ctx = DraftCtx::compute(tier, round_num, slot, false);
    let replacement = weighted_pick(
        tier,
        slot,
        &ctx,
        taken_mask,
        excluded_bits,
        false,
        [old_card, 0, 0],
    )
    .or_else(|| weighted_pick(tier, slot, &ctx, taken_mask, excluded_bits, false, [0, 0, 0]));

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

/// Resolves `G17_ALCHEMY_TRANSMUTE` into a random available Prismatic augment.
/// Sets BOTH `G17` and the rolled Prismatic in `owned_mask` so `G17` can never
/// appear again in subsequent Gold rounds or Round 4. Respects `min_round` so
/// early-round transmutation cannot smuggle Round 3 endgame Prismatics.
fn resolve_alchemy_transmute(slot: &HouseSlot, round_num: u8) -> (u8, bool) {
    slot.add_mask_bit(id::G17_ALCHEMY_TRANSMUTE);
    let owned = slot.mask();
    let excluded = excluded_bits_of(owned);
    let ctx = DraftCtx::compute(Tier::Prismatic, round_num, slot, !slot.is_human());
    if let Some(rolled) = weighted_pick(
        Tier::Prismatic,
        slot,
        &ctx,
        owned,
        excluded,
        !slot.is_human(),
        [0, 0, 0],
    ) {
        (rolled, true)
    } else {
        // Pool exhausted fallback compensation (scaled).
        let _ = Action::add_money(slot.house(), state::scale_cash(2500));
        (id::G17_ALCHEMY_TRANSMUTE, false)
    }
}

/// Resolves `P29_WHEEL_OF_FATE` into 2 random augments of ANY tier (Silver / Gold / Prismatic)
/// placed directly into independent slots (replacing `P29` itself, while keeping `P29` marked
/// in `slot.mask()` so it can never be offered again).
///
/// When `prefer_extra_slot` is true (scheduled rounds 1..=4), `sub0` fills `primary_idx`
/// and `sub1` prefers an extra slot (`BASE_ROUNDS..MAX_ROUNDS`, i.e., slots 5–6) so upcoming
/// scheduled round previews stay cleanly aligned.
fn apply_wheel_of_fate(
    slot: &HouseSlot,
    primary_idx: usize,
    round_num: u8,
    prefer_extra_slot: bool,
) -> [u8; 2] {
    let house = slot.house();
    slot.add_mask_bit(id::P29_WHEEL_OF_FATE);
    let for_ai = !slot.is_human();
    let ctx = DraftCtx::compute_all_tiers(round_num, slot, for_ai);
    let mut subs = [0u8; 2];

    for sub in &mut subs {
        let owned = slot.mask();
        let excluded = excluded_bits_of(owned);
        if let Some(rolled) = weighted_pick_any_tier(slot, &ctx, owned, excluded, for_ai) {
            *sub = rolled;
            slot.add_mask_bit(rolled);
        } else {
            let _ = Action::add_money(house, state::scale_cash(2000));
        }
    }

    let packed = if subs[0] == 0 && subs[1] == 0 {
        slot.record_pick(primary_idx, id::P29_WHEEL_OF_FATE)
    } else {
        let first = if subs[0] != 0 { subs[0] } else { subs[1] };
        let second = if subs[0] != 0 { subs[1] } else { 0 };
        let mut p = slot.record_pick(primary_idx, first);
        if second != 0 {
            let existing = slot.picked();
            let second_idx = if prefer_extra_slot {
                (BASE_ROUNDS..MAX_ROUNDS)
                    .find(|&i| existing[i] == 0)
                    .or_else(|| existing.iter().position(|&id_val| id_val == 0))
                    .unwrap_or(MAX_ROUNDS - 1)
            } else {
                existing
                    .iter()
                    .position(|&id_val| id_val == 0)
                    .unwrap_or(MAX_ROUNDS - 1)
            };
            p = slot.record_pick(second_idx, second);
        }
        p
    };
    let _ = PICKED.set(house, packed);

    for &sub_id in &subs {
        if sub_id != 0 {
            state::enable_lazy_trigger_for(sub_id);
            effects::on_augment_picked(slot, sub_id);
        }
    }

    let mut line = Line::<192>::new();
    line.text("【命运之轮】");
    if slot.is_human() {
        line.text("玩家#");
    } else {
        line.text("电脑#");
    }
    line.num(i64::from(slot.house_index.load(Relaxed) + 1))
        .text(" 随机激活：");
    let mut any = false;
    for &sub_id in &subs {
        if let Some(def) = by_id(sub_id) {
            if any {
                line.text(" + ");
            }
            line.text("[")
                .text(tier_name(def.tier))
                .text("]")
                .text(def.name);
            any = true;
        }
    }
    if !any {
        line.text("卡池耗尽补贴 $4000");
    }
    log(line.as_str());
    subs
}

fn is_excluded_from_wheel_of_fate(aug_id: u8, round: u8) -> bool {
    matches!(
        aug_id,
        id::S17_QUEST_TYCOON
            | id::G18_QUEST_SLAYER
            | id::G27_QUEST_DEMOLITION
            | id::P26_QUEST_LEGEND_LEGION
            | id::S22_WAR_LOAN
            | id::G17_ALCHEMY_TRANSMUTE
            | id::P29_WHEEL_OF_FATE
            | id::P36_GOLDEN_AGE
    ) || (round >= BASE_ROUNDS as u8 && aug_id == id::S10_DICE_MANIAC)
}

fn weighted_pick_any_tier(
    slot: &HouseSlot,
    ctx: &DraftCtx,
    chosen_mask: AugmentMask,
    excluded_bits: u16,
    for_ai: bool,
) -> Option<u8> {
    let faction = slot.side().to_faction();
    let mut total: i32 = 0;
    for def in &AUGMENTS {
        if def.faction != Faction::Any && def.faction != faction {
            continue;
        }
        if chosen_mask.has(def.id) {
            continue;
        }
        if (def.excl_mask & excluded_bits) != 0 {
            continue;
        }
        if is_excluded_from_wheel_of_fate(def.id, ctx.round) {
            continue;
        }
        if !eligible(def, ctx) {
            continue;
        }
        total += i32::from(effective_weight(def, slot, ctx, for_ai));
    }
    if total <= 0 {
        return None;
    }
    let mut roll = random(0, total - 1);
    for def in &AUGMENTS {
        if def.faction != Faction::Any && def.faction != faction {
            continue;
        }
        if chosen_mask.has(def.id) {
            continue;
        }
        if (def.excl_mask & excluded_bits) != 0 {
            continue;
        }
        if is_excluded_from_wheel_of_fate(def.id, ctx.round) {
            continue;
        }
        if !eligible(def, ctx) {
            continue;
        }
        let w = i32::from(effective_weight(def, slot, ctx, for_ai));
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

fn commit_pick(house: House, round_num: u8, slot_idx: usize, auto_picked: bool) {
    let Some(slot) = state::slot_of(house) else {
        return;
    };
    if crate::golden::active(house) {
        crate::golden::finish_all(house);
        return;
    }
    let (cards, _) = unpack_offer(OFFER_CARDS.get(house).unwrap_or(0));
    let picked_id = cards.get(slot_idx).copied().unwrap_or(0);
    let _ = OFFER_ROUND.set(house, 0);
    let _ = OFFER_CARDS.set(house, 0);
    let _ = OFFER_DEADLINE.set(house, 0);
    let _ = REROLLS.set(house, 0);
    if picked_id == 0 {
        return;
    }

    let (aug_id, transmuted) = if picked_id == id::G17_ALCHEMY_TRANSMUTE {
        resolve_alchemy_transmute(slot, round_num)
    } else {
        (picked_id, false)
    };

    let preferred = (round_num.saturating_sub(1) as usize).min(MAX_ROUNDS - 1);
    let existing = slot.picked();
    let round_idx = if existing[preferred] == 0 {
        preferred
    } else {
        existing.iter().position(|&p| p == 0).unwrap_or(preferred)
    };
    let fate_subs = if aug_id == id::P36_GOLDEN_AGE {
        crate::golden::open(slot, round_num, round_idx);
        [0, 0]
    } else if aug_id == id::P29_WHEEL_OF_FATE {
        apply_wheel_of_fate(slot, round_idx, round_num, true)
    } else {
        let packed = slot.record_pick(round_idx, aug_id);
        let _ = PICKED.set(house, packed);
        state::enable_lazy_trigger_for(aug_id);
        effects::on_augment_picked(slot, aug_id);
        [0, 0]
    };

    if slot.is_human() {
        let payload = [
            round_num,
            aug_id,
            u8::from(auto_picked),
            fate_subs[0],
            fate_subs[1],
        ];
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
            .num(i64::from(slot.house_index.load(Relaxed) + 1));
        if transmuted {
            line.text(" 炼金转化获得了【").text(def.name).text("】");
        } else {
            line.text(" 选择了【").text(def.name).text("】");
        }
        if auto_picked && slot.is_human() {
            line.text("（超时自动选择）");
        }
        log(line.as_str());
    }
}

/// Single-player debug/sandbox helper: grants `aug_id` immediately to `target_house_idx`.
/// Refused in multiplayer (`human_count != 1`).
pub fn handle_debug_grant(sender: House, target_house_idx: u8, requested_id: u8) {
    if !state::is_single_player() {
        return;
    }
    if !state::slot_of(sender).is_some_and(|s| s.is_human()) {
        return;
    }
    if by_id(requested_id).is_none() {
        return;
    }
    let Some(target) = state::slot_by_house_index(target_house_idx) else {
        return;
    };
    let target_house = target.house();
    if get(target_house, Prop::IsDefeated) == Ok(1) {
        return;
    }
    if target.mask().has(requested_id) {
        return;
    }

    if requested_id == id::P36_GOLDEN_AGE || requested_id == id::G17_ALCHEMY_TRANSMUTE {
        if crate::golden::active(target_house) {
            crate::golden::finish_all(target_house);
        }
    }
    let existing = target.picked();
    let slot_idx = existing
        .iter()
        .position(|&p| p == 0)
        .unwrap_or(MAX_ROUNDS - 1);

    let (aug_id, transmuted) = if requested_id == id::G17_ALCHEMY_TRANSMUTE {
        resolve_alchemy_transmute(target, (slot_idx + 1) as u8)
    } else {
        (requested_id, false)
    };
    let Some(def) = by_id(aug_id) else {
        return;
    };

    let fate_subs = if aug_id == id::P36_GOLDEN_AGE {
        if OFFER_ROUND.get(target_house).unwrap_or(0) > 0 {
            let prev = OFFER_ROUND.get(target_house).unwrap_or(0) as u8;
            commit_pick(target_house, prev, 0, true);
        }
        let p = target.picked();
        let idx = p.iter().position(|&c| c == 0).unwrap_or(MAX_ROUNDS - 1);
        let round = (state::STARTED_ROUND.load(Relaxed) as u8).max(1);
        crate::golden::open(target, round, idx);
        if !target.is_human() {
            crate::golden::finish_all(target_house);
        }
        [0, 0]
    } else if aug_id == id::P29_WHEEL_OF_FATE {
        apply_wheel_of_fate(target, slot_idx, (slot_idx + 1) as u8, false)
    } else {
        let packed = target.record_pick(slot_idx, aug_id);
        let _ = PICKED.set(target_house, packed);
        state::enable_lazy_trigger_for(aug_id);
        effects::on_augment_picked(target, aug_id);
        [0, 0]
    };

    let mode_tag = if target_house == sender { 2 } else { 3 };
    let payload = [
        (slot_idx + 1) as u8,
        aug_id,
        mode_tag,
        fate_subs[0],
        fate_subs[1],
    ];
    let _ = HEX_PICKED.send(sender, &payload);

    let mut line = Line::<160>::new();
    line.text("【海克斯测试】已为");
    if target.is_human() {
        line.text("玩家#");
    } else {
        line.text("电脑#");
    }
    line.num(i64::from(target.house_index.load(Relaxed) + 1));
    if transmuted {
        line.text(" 炼金转化注入【").text(def.name).text("】");
    } else {
        line.text(" 注入【").text(def.name).text("】");
    }
    log(line.as_str());
}

/// Single-player debug/sandbox helper: opens a 3-card draft offer immediately.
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

/// Resolves the effective scheduled round (`1..=4`) for `min_round` gating.
/// Extra debug slots (> `BASE_ROUNDS`) inherit the actual match stage (`STARTED_ROUND`).
fn effective_round(round_num: u8) -> u8 {
    let started = state::STARTED_ROUND.load(Relaxed) as u8;
    if round_num > BASE_ROUNDS as u8 {
        started.max(1)
    } else {
        round_num.max(started).max(1)
    }
}

/// Per-house draft context computed ONCE before rolling cards (never inside the
/// `weighted_pick` inner loop, avoiding O(N^2) host queries on 32-player maps!).
pub(crate) struct DraftCtx {
    round: u8,
    map_has_oil: bool,
    owns_shipyard: bool,
    can_use_sw_overload: bool,
    owns_sw_building: bool,
    has_living_ally: bool,
    enemy_has_air_supremacy: bool,
    has_yuri_enemy: bool,
    is_behind_assets: bool,
}

impl DraftCtx {
    pub(crate) fn compute(tier: Tier, round_num: u8, slot: &HouseSlot, for_ai: bool) -> Self {
        let is_silver = tier == Tier::Silver;
        let is_gold = tier == Tier::Gold;
        let round = effective_round(round_num);
        let map_has_oil = is_silver && state::MAP_HAS_CASH_TECH_BLDG.load(Relaxed) != 0;
        let owns_shipyard = is_gold && effects::house_owns_shipyard(slot.house());
        let owns_sw_building = is_gold && round >= 2 && effects_b3::house_owns_sw_building(slot.house());
        let can_use_sw_overload = is_gold
            && round >= 2
            && (owns_sw_building || effects_b3::house_has_sw_augment(slot.mask()));
        let has_living_ally = is_gold && effects_b3::has_living_ally(slot.house());
        let enemy_has_air_supremacy =
            is_silver && for_ai && effects_b3::enemy_has_air_supremacy(slot.house());
        let has_yuri_enemy =
            is_gold && for_ai && slot.side() != Side::Yuri && has_living_yuri_enemy(slot.house());
        let is_behind_assets = is_gold && for_ai && effects::is_house_behind_fast(slot);
        Self {
            round,
            map_has_oil,
            owns_shipyard,
            can_use_sw_overload,
            owns_sw_building,
            has_living_ally,
            enemy_has_air_supremacy,
            has_yuri_enemy,
            is_behind_assets,
        }
    }

    fn compute_all_tiers(round_num: u8, slot: &HouseSlot, for_ai: bool) -> Self {
        let round = effective_round(round_num);
        let map_has_oil = state::MAP_HAS_CASH_TECH_BLDG.load(Relaxed) != 0;
        let owns_shipyard = effects::house_owns_shipyard(slot.house());
        let owns_sw_building = round >= 2 && effects_b3::house_owns_sw_building(slot.house());
        let can_use_sw_overload =
            round >= 2 && (owns_sw_building || effects_b3::house_has_sw_augment(slot.mask()));
        let has_living_ally = effects_b3::has_living_ally(slot.house());
        let enemy_has_air_supremacy = for_ai && effects_b3::enemy_has_air_supremacy(slot.house());
        let has_yuri_enemy =
            for_ai && slot.side() != Side::Yuri && has_living_yuri_enemy(slot.house());
        let is_behind_assets = for_ai && effects::is_house_behind_fast(slot);
        Self {
            round,
            map_has_oil,
            owns_shipyard,
            can_use_sw_overload,
            owns_sw_building,
            has_living_ally,
            enemy_has_air_supremacy,
            has_yuri_enemy,
            is_behind_assets,
        }
    }
}

/// Round-gate and conditional eligibility check (`min_round` + `S19`/`G19`/`G24`/`G29`).
pub(crate) fn eligible(def: &AugmentDef, ctx: &DraftCtx) -> bool {
    if ctx.round < def.min_round {
        return false;
    }
    match def.id {
        id::S19_OIL_TYCOON => ctx.map_has_oil,
        id::G19_NAVAL_SUPREMACY => ctx.owns_shipyard,
        id::G24_SUPERWEAPON_OVERLOAD => ctx.can_use_sw_overload,
        id::G29_BROTHERS_IN_ARMS => ctx.has_living_ally,
        _ => true,
    }
}

/// Dynamic draft weight supporting context-aware AI choices for `S20`, `G14`, `G16`, and `G24`.
pub(crate) fn effective_weight(def: &AugmentDef, slot: &HouseSlot, ctx: &DraftCtx, for_ai: bool) -> u16 {
    if !for_ai {
        return def.weight;
    }
    match def.id {
        id::S20_FLAK_NETWORK => {
            if ctx.enemy_has_air_supremacy {
                140
            } else {
                90
            }
        }
        id::G14_COUNTER_PROTOCOL => {
            if slot.side() == Side::Yuri {
                50
            } else if ctx.has_yuri_enemy {
                125
            } else {
                85
            }
        }
        id::G16_LAST_STAND => {
            if ctx.is_behind_assets {
                140
            } else {
                20
            }
        }
        id::G24_SUPERWEAPON_OVERLOAD => {
            if ctx.owns_sw_building {
                140
            } else {
                70
            }
        }
        _ => def.ai_weight,
    }
}

/// Single-query check whether any living enemy house of `house` is Yuri.
fn has_living_yuri_enemy(house: House) -> bool {
    let mut has_any_yuri = false;
    for other in state::active_slots() {
        if other.house() != house && other.side() == Side::Yuri {
            has_any_yuri = true;
            break;
        }
    }
    if !has_any_yuri {
        return false;
    }
    let mut buf = [NO_HANDLE; hextech_data::MAX_HOUSES];
    let mut after = 0;
    for _ in 0..2 {
        let Ok((n, next)) = Find::houses()
            .seen_by(house)
            .where_prop(Prop::Relation, Op::Eq, Relation::Enemy as i64)
            .page(&mut buf, after)
        else {
            break;
        };
        for &raw in &buf[..n] {
            let eh = House(raw);
            if let Some(eslot) = state::slot_of(eh) {
                if eslot.side() == Side::Yuri && get(eh, Prop::IsDefeated) != Ok(1) {
                    return true;
                }
            }
        }
        if next == 0 {
            break;
        }
        after = next;
    }
    false
}

fn pick_best_for_ai(cards: [u8; 3], slot: &HouseSlot, ctx: &DraftCtx) -> usize {
    let mut best_slot = 0usize;
    let mut best_score = 0u32;
    for (idx, &cid) in cards.iter().enumerate() {
        let w = by_id(cid).map_or(1, |d| u32::from(effective_weight(d, slot, ctx, true)));
        let score = w.saturating_mul(10) + (random(0, 99) as u32);
        if score > best_score {
            best_score = score;
            best_slot = idx;
        }
    }
    best_slot
}

/// Bitwise union of `excl_mask` across all augments currently owned by the house.
pub(crate) fn excluded_bits_of(owned_mask: AugmentMask) -> u16 {
    let mut bits = 0u16;
    for def in &AUGMENTS {
        if owned_mask.has(def.id) {
            bits |= def.excl_mask;
        }
    }
    bits
}

/// Rolls 3 distinct augments of `tier` matching `slot`'s faction & eligibility,
/// avoiding already-picked cards, bitwise exclusion conflicts, and (when possible) `avoid`.
fn roll_three_cards(
    tier: Tier,
    round_num: u8,
    slot: &HouseSlot,
    for_ai: bool,
    avoid: [u8; 3],
) -> [u8; 3] {
    let owned_mask = slot.mask();
    let excluded_bits = excluded_bits_of(owned_mask);
    let ctx = DraftCtx::compute(tier, round_num, slot, for_ai);

    let mut result = [0u8; 3];
    let mut chosen_mask = owned_mask;
    for card in &mut result {
        let pick = weighted_pick(tier, slot, &ctx, chosen_mask, excluded_bits, for_ai, avoid)
            .or_else(|| {
                weighted_pick(
                    tier,
                    slot,
                    &ctx,
                    chosen_mask,
                    excluded_bits,
                    for_ai,
                    [0, 0, 0],
                )
            });
        if let Some(aug_id) = pick {
            *card = aug_id;
            chosen_mask = chosen_mask.with(aug_id);
        }
    }
    result
}

fn weighted_pick(
    tier: Tier,
    slot: &HouseSlot,
    ctx: &DraftCtx,
    chosen_mask: AugmentMask,
    excluded_bits: u16,
    for_ai: bool,
    avoid: [u8; 3],
) -> Option<u8> {
    let faction = slot.side().to_faction();
    let mut total: i32 = 0;
    for def in &AUGMENTS {
        if def.tier != tier {
            continue;
        }
        if def.faction != Faction::Any && def.faction != faction {
            continue;
        }
        if chosen_mask.has(def.id) {
            continue;
        }
        if (def.excl_mask & excluded_bits) != 0 {
            continue;
        }
        if def.id == avoid[0] || def.id == avoid[1] || def.id == avoid[2] {
            continue;
        }
        if def.id == id::P36_GOLDEN_AGE && !crate::golden::available(slot) {
            continue;
        }
        if !eligible(def, ctx) {
            continue;
        }
        total += i32::from(effective_weight(def, slot, ctx, for_ai));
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
        if chosen_mask.has(def.id) {
            continue;
        }
        if (def.excl_mask & excluded_bits) != 0 {
            continue;
        }
        if def.id == avoid[0] || def.id == avoid[1] || def.id == avoid[2] {
            continue;
        }
        if def.id == id::P36_GOLDEN_AGE && !crate::golden::available(slot) {
            continue;
        }
        if !eligible(def, ctx) {
            continue;
        }
        let w = i32::from(effective_weight(def, slot, ctx, for_ai));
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
