//! Augment draft scheduler v1.0: tier plan roll, weighted 3-card offers,
//! conditional eligibility (`G19`), bitwise pairwise mutual exclusion (`excl_mask`),
//! `G17` Alchemy Transmute dual-bit rolling, dynamic AI weights (`G14`/`G16`),
//! per-card independent rerolls, bonus 4th-round encore, and timeout fallback.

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
    HEX_OFFER, HEX_PICKED, HEX_REROLLED, OFFER_CARDS, OFFER_DEADLINE, OFFER_ROUND, PICKED, REROLLS,
    ROUND, TIER_PLAN, effects,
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
    line.text("【海克斯协议 v1.0】本局三轮品质：")
        .text(tier_name(plan[0]))
        .text(" → ")
        .text(tier_name(plan[1]))
        .text(" → ")
        .text(tier_name(plan[2]));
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

/// Runs once per second (`frame % 15 == 0`) to trigger scheduled rounds and bonus encore drafts.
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
            if slot.is_human() || budget_left() >= 220_000 {
                open_offer_for_slot(slot, 4, Tier::Gold, now);
            } else {
                slot.pending_offer_tier.store(Tier::Gold as u32, Relaxed);
                slot.pending_offer_round.store(4, Relaxed);
            }
        }
    }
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
        // Pool exhausted fallback: $2500 compensation.
        let _ = Action::add_money(slot.house(), 2500);
        (id::G17_ALCHEMY_TRANSMUTE, false)
    }
}

fn commit_pick(house: House, round_num: u8, slot_idx: usize, auto_picked: bool) {
    let Some(slot) = state::slot_of(house) else {
        return;
    };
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

/// Resolves the effective scheduled round (`1..=3`) for `min_round` gating.
/// Bonus Round 4 (from `P15_ENCORE_DRAFT`) inherits the actual match stage
/// (`STARTED_ROUND`) so picking `P15` in Round 1/2 -> `G17` cannot smuggle
/// Round 3 endgame Prismatics early.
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
struct DraftCtx {
    round: u8,
    owns_shipyard: bool,
    has_yuri_enemy: bool,
    is_behind_assets: bool,
}

impl DraftCtx {
    fn compute(tier: Tier, round_num: u8, slot: &HouseSlot, for_ai: bool) -> Self {
        let is_gold = tier == Tier::Gold;
        let owns_shipyard = is_gold && effects::house_owns_shipyard(slot.house());
        let has_yuri_enemy =
            is_gold && for_ai && slot.side() != Side::Yuri && has_living_yuri_enemy(slot.house());
        let is_behind_assets = is_gold && for_ai && effects::is_house_behind_fast(slot);
        Self {
            round: effective_round(round_num),
            owns_shipyard,
            has_yuri_enemy,
            is_behind_assets,
        }
    }
}

/// Round-gate and conditional eligibility check (`min_round` + `G19` shipyard).
fn eligible(def: &AugmentDef, ctx: &DraftCtx) -> bool {
    if ctx.round < def.min_round {
        return false;
    }
    match def.id {
        id::G19_NAVAL_SUPREMACY => ctx.owns_shipyard,
        _ => true,
    }
}

/// Dynamic draft weight supporting context-aware AI choices for `G14` and `G16`.
fn effective_weight(def: &AugmentDef, slot: &HouseSlot, ctx: &DraftCtx, for_ai: bool) -> u16 {
    if !for_ai {
        return def.weight;
    }
    match def.id {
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
        _ => def.ai_weight,
    }
}

/// Single-query check whether any living enemy house of `house` is Yuri
/// or owns `G03_GHOST_ARMOR` (both strongly countered by `G14_COUNTER_PROTOCOL`).
fn has_living_yuri_enemy(house: House) -> bool {
    let mut has_any_target = false;
    for other in state::active_slots() {
        if other.house() != house
            && (other.side() == Side::Yuri || other.mask().has(id::G03_GHOST_ARMOR))
        {
            has_any_target = true;
            break;
        }
    }
    if !has_any_target {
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
                if (eslot.side() == Side::Yuri || eslot.mask().has(id::G03_GHOST_ARMOR))
                    && get(eh, Prop::IsDefeated) != Ok(1)
                {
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
fn excluded_bits_of(owned_mask: AugmentMask) -> u16 {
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
