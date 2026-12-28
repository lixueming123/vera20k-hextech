#!/usr/bin/env python3
"""Generate authentic LoL Arena / ARAM Mayhem-inspired Hextech Augment UI assets (32-bit RGBA PNG).

Features:
- Whole-card clickable 4-state LoL portrait cards (normal / hover / pressed / disabled)
  for Silver, Gold, and Prismatic tiers (translucent glass lower panel, ornate crown & filigree)
- Per-card Hextech Dice reroll buttons (with drawn isometric Hextech die icon)
- 15 distinct 2x-supersampled archetype emblems (card / HUD / Intel sizes)
- Pointy-top hexagonal LoL Hextech rune slots (supporting up to 6 augment slots)
- Outputs directly to both `VERA20k/Mods/Hextech/` and repo `mod/`
"""

from __future__ import annotations

import math
from pathlib import Path
from PIL import Image, ImageDraw, ImageFilter

SCRIPT_DIR = Path(__file__).resolve().parent
DIST_DIR = SCRIPT_DIR / "mod"
MOD_DIR = SCRIPT_DIR.parent.parent / "Mods" / "Hextech"
PREVIEW_PATH = SCRIPT_DIR / "ui_preview.png"

SS = 2


def s(v: float) -> float:
    return v * SS


def lerp(a: float, b: float, t: float) -> float:
    return a + (b - a) * t


def lerp_rgb(c0: tuple[int, int, int], c1: tuple[int, int, int], t: float) -> tuple[int, int, int]:
    return (
        int(lerp(c0[0], c1[0], t)),
        int(lerp(c0[1], c1[1], t)),
        int(lerp(c0[2], c1[2], t)),
    )


def scale_rgb(c: tuple[int, int, int], m: float) -> tuple[int, int, int]:
    return tuple(max(0, min(255, int(v * m))) for v in c)  # type: ignore[return-value]


def sample_gradient(stops: list[tuple[float, tuple[int, int, int]]], t: float) -> tuple[int, int, int]:
    t = max(0.0, min(1.0, t))
    for i in range(len(stops) - 1):
        t0, c0 = stops[i]
        t1, c1 = stops[i + 1]
        if t <= t1:
            local = 0.0 if t1 == t0 else (t - t0) / (t1 - t0)
            return lerp_rgb(c0, c1, local)
    return stops[-1][1]


def octagon_points(x0: float, y0: float, x1: float, y1: float, cut: float) -> list[tuple[float, float]]:
    return [
        (x0 + cut, y0),
        (x1 - cut, y0),
        (x1, y0 + cut),
        (x1, y1 - cut),
        (x1 - cut, y1),
        (x0 + cut, y1),
        (x0, y1 - cut),
        (x0, y0 + cut),
    ]


def hex_points(cx: float, cy: float, r: float) -> list[tuple[float, float]]:
    """Pointy-top regular hexagon (authentic LoL Hextech rune slot silhouette)."""
    pts = []
    for k in range(6):
        ang = math.radians(k * 60 - 90)
        pts.append((cx + math.cos(ang) * r, cy + math.sin(ang) * r))
    return pts


def lol_card_silhouette(x0: float, y0: float, x1: float, y1: float, cut: float, peak: float) -> list[tuple[float, float]]:
    """LoL Arena / ARAM Mayhem Hextech portrait card silhouette with pointed top crown."""
    cx = (x0 + x1) * 0.5
    crown_half = s(48)
    return [
        (x0 + cut, y0 + peak),
        (cx - crown_half, y0 + peak),
        (cx, y0),
        (cx + crown_half, y0 + peak),
        (x1 - cut, y0 + peak),
        (x1, y0 + peak + cut),
        (x1, y1 - cut),
        (x1 - cut, y1),
        (x0 + cut, y1),
        (x0, y1 - cut),
        (x0, y0 + peak + cut),
    ]


def make_vertical_gradient(
    w: int, h: int, stops: list[tuple[float, tuple[int, int, int, int]]]
) -> Image.Image:
    img = Image.new("RGBA", (w, h))
    px = img.load()
    for y in range(h):
        t = y / max(1, h - 1)
        c = stops[-1][1]
        for i in range(len(stops) - 1):
            t0, c0 = stops[i]
            t1, c1 = stops[i + 1]
            if t <= t1:
                u = 0.0 if t1 == t0 else (t - t0) / (t1 - t0)
                c = (
                    int(lerp(c0[0], c1[0], u)),
                    int(lerp(c0[1], c1[1], u)),
                    int(lerp(c0[2], c1[2], u)),
                    int(lerp(c0[3], c1[3], u)),
                )
                break
        for x in range(w):
            px[x, y] = c
    return img


def make_diagonal_gradient(
    w: int, h: int, stops: list[tuple[float, tuple[int, int, int]]], alpha: int = 255
) -> Image.Image:
    img = Image.new("RGBA", (w, h))
    px = img.load()
    denom = max(1.0, float(w + h - 2))
    for y in range(h):
        for x in range(w):
            t = (x + y) / denom
            r, g, b = sample_gradient(stops, t)
            px[x, y] = (r, g, b, alpha)
    return img


def add_radial_glow(
    base: Image.Image,
    cx: float,
    cy: float,
    rx: float,
    ry: float,
    color: tuple[int, int, int],
    max_alpha: int,
    power: float = 2.0,
) -> None:
    w, h = base.size
    glow = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    px = glow.load()
    x0 = max(0, int(cx - rx))
    x1 = min(w, int(cx + rx) + 1)
    y0 = max(0, int(cy - ry))
    y1 = min(h, int(cy + ry) + 1)
    for y in range(y0, y1):
        dy = (y - cy) / max(1.0, ry)
        dy2 = dy * dy
        for x in range(x0, x1):
            dx = (x - cx) / max(1.0, rx)
            d2 = dx * dx + dy2
            if d2 < 1.0:
                falloff = (1.0 - math.sqrt(d2)) ** power
                a = int(max_alpha * falloff)
                if a > 0:
                    px[x, y] = (color[0], color[1], color[2], a)
    base.alpha_composite(glow)


def add_starburst(
    base: Image.Image,
    mask: Image.Image,
    cx: float,
    cy: float,
    radius: float,
    color: tuple[int, int, int],
    alpha: int,
    rays: int = 12,
) -> None:
    w, h = base.size
    layer = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    draw = ImageDraw.Draw(layer)
    for k in range(rays):
        a0 = math.radians(k * (360.0 / rays) - 5.2)
        a1 = math.radians(k * (360.0 / rays) + 5.2)
        pts = [
            (cx, cy),
            (cx + math.cos(a0) * radius, cy + math.sin(a0) * radius),
            (cx + math.cos(a1) * radius, cy + math.sin(a1) * radius),
        ]
        draw.polygon(pts, fill=(*color, alpha))
    layer = layer.filter(ImageFilter.GaussianBlur(s(4)))
    clipped = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    clipped.paste(layer, (0, 0), mask)
    base.alpha_composite(clipped)


def add_holo_sheen(base: Image.Image, mask: Image.Image, boost: float = 1.0) -> None:
    """Subtle LoL Prismatic holographic diagonal crystal light bands."""
    w, h = base.size
    layer = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    draw = ImageDraw.Draw(layer)
    bands = [
        ((-s(40), s(110), s(190), -s(20)), (96, 245, 255, min(255, int(36 * boost))), int(s(22))),
        ((s(15), s(285), s(265), s(68)), (255, 118, 214, min(255, int(30 * boost))), int(s(26))),
        ((s(78), s(360), s(295), s(165)), (150, 128, 255, min(255, int(32 * boost))), int(s(20))),
    ]
    for (x0, y0, x1, y1), col, width in bands:
        draw.line([(x0, y0), (x1, y1)], fill=col, width=width)
    layer = layer.filter(ImageFilter.GaussianBlur(s(6)))
    clipped = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    clipped.paste(layer, (0, 0), mask)
    base.alpha_composite(clipped)


def save_png(img: Image.Image, name: str) -> Image.Image:
    DIST_DIR.mkdir(parents=True, exist_ok=True)
    img.save(DIST_DIR / name, format="PNG", optimize=True)
    if MOD_DIR.exists():
        img.save(MOD_DIR / name, format="PNG", optimize=True)
    return img


def save_downsampled(img: Image.Image, name: str) -> Image.Image:
    w, h = img.size
    out = img.resize((w // SS, h // SS), Image.Resampling.LANCZOS)
    return save_png(out, name)


# ------------------------------------------------------------ Floating LoL Header

def build_header() -> Image.Image:
    W, H = 600, 52
    w, h = W * SS, H * SS
    canvas = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    cx, cy = w * 0.5, h * 0.5

    px = canvas.load()
    for y in range(int(s(5)), h - int(s(5))):
        for x in range(w):
            dx = abs(x - cx) / (w * 0.5)
            fade = max(0.0, 1.0 - max(0.0, (dx - 0.52) / 0.48))
            a = int(218 * (fade ** 1.35))
            if a > 0:
                px[x, y] = (7, 13, 24, a)

    add_radial_glow(canvas, cx, cy, w * 0.34, h * 0.55, (218, 174, 88), 38, power=2.0)

    draw = ImageDraw.Draw(canvas)
    gold = (232, 192, 108, 240)
    soft = (196, 158, 86, 118)
    draw.line([(s(46), s(5)), (w - s(46), s(5))], fill=soft, width=int(s(1.2)))
    draw.line([(cx - s(165), s(5)), (cx + s(165), s(5))], fill=gold, width=int(s(2.1)))
    draw.line([(s(26), h - s(5)), (w - s(26), h - s(5))], fill=soft, width=int(s(1.4)))
    draw.line([(cx - s(195), h - s(5)), (cx + s(195), h - s(5))], fill=gold, width=int(s(2.3)))

    # Top and bottom center Hextech crest diamonds
    for dy, sz in [(s(5), 4.0), (h - s(5), 5.2)]:
        draw.polygon(
            [(cx, dy - s(sz)), (cx + s(sz * 1.3), dy), (cx, dy + s(sz)), (cx - s(sz * 1.3), dy)],
            fill=(255, 238, 178, 250),
            outline=(135, 96, 34, 240),
        )
    return save_downsampled(canvas, "hex_header.png")


# ---------------------------------------------------- Whole-Card 4-State LoL Cards

def build_lol_card_states(
    base_name: str,
    border_stops: list[tuple[float, tuple[int, int, int]]],
    body_stops: list[tuple[float, tuple[int, int, int, int]]],
    glow_color: tuple[int, int, int],
    ring_color: tuple[int, int, int, int],
    jewel_color: tuple[int, int, int, int],
    prismatic: bool = False,
) -> dict[str, Image.Image]:
    """Builds normal / .hover / .pressed / .disabled states for a clickable LoL card button."""
    W, H = 256, 356
    w, h = W * SS, H * SS
    pad = int(s(10))
    cut = s(14)
    peak = s(13)

    states = [
        ("", 1.0, 1.0, 1.0),
        (".hover", 1.18, 1.38, 1.55),
        (".pressed", 0.84, 0.92, 0.90),
        (".disabled", 0.52, 0.45, 0.35),
    ]
    results: dict[str, Image.Image] = {}

    outer_pts = lol_card_silhouette(pad, pad, w - pad, h - pad, cut, peak)
    inner_pts = lol_card_silhouette(
        pad + s(4.0), pad + s(4.0), w - pad - s(4.0), h - pad - s(4.0), cut - s(1.8), peak - s(0.9)
    )

    for suffix, body_mul, border_mul, glow_mul in states:
        canvas = Image.new("RGBA", (w, h), (0, 0, 0, 0))
        is_hover = suffix == ".hover"
        is_disabled = suffix == ".disabled"

        adj_glow = scale_rgb(glow_color, glow_mul) if not is_disabled else (95, 102, 114)
        adj_border = [
            (t, scale_rgb(c, border_mul) if not is_disabled else (102, 108, 118))
            for t, c in border_stops
        ]
        adj_body = []
        for t, (r, g, b, a) in body_stops:
            if is_disabled:
                gval = int((r + g + b) / 3 * 0.6)
                adj_body.append((t, (gval, gval, gval, int(a * 0.82))))
            else:
                nr, ng, nb = scale_rgb((r, g, b), body_mul)
                adj_body.append((t, (nr, ng, nb, a)))

        # 1. Outer luminous LoL sheen glow (intensified dramatically on hover!)
        aura_mask = Image.new("L", (w, h), 0)
        ImageDraw.Draw(aura_mask).polygon(outer_pts, fill=255)
        aura = Image.new("RGBA", (w, h), (0, 0, 0, 0))
        aura_alpha = int((155 if prismatic else 108) * (1.42 if is_hover else (0.35 if is_disabled else 1.0)))
        aura.paste(
            (*adj_glow, min(235, aura_alpha)),
            (0, 0),
            aura_mask.filter(ImageFilter.GaussianBlur(s(9 if is_hover else 6.5))),
        )
        canvas.alpha_composite(aura)

        # Crisp separation drop shadow
        shadow = Image.new("RGBA", (w, h), (0, 0, 0, 0))
        shadow.paste((0, 0, 0, 195), (0, int(s(3))), aura_mask.filter(ImageFilter.GaussianBlur(s(4))))
        canvas.alpha_composite(shadow)

        # 2. Rich jewel-toned LoL card body (seamless top-to-bottom glass gradient, no harsh black box)
        body_mask = Image.new("L", (w, h), 0)
        ImageDraw.Draw(body_mask).polygon(inner_pts, fill=255)
        body_grad = make_vertical_gradient(w, h, adj_body)
        body = Image.new("RGBA", (w, h), (0, 0, 0, 0))
        body.paste(body_grad, (0, 0), body_mask)
        canvas.alpha_composite(body)

        # 3. Medallion spotlight & sunburst (centered at y = 92px)
        mcx, mcy = w * 0.5, s(92)
        ray_alpha = int((46 if prismatic else 36) * (1.45 if is_hover else (0.4 if is_disabled else 1.0)))
        add_starburst(canvas, body_mask, mcx, mcy, s(142), adj_glow, min(115, ray_alpha), rays=14)
        add_radial_glow(
            canvas,
            mcx,
            mcy,
            s(112),
            s(98),
            adj_glow,
            min(185, int((122 if prismatic else 96) * (1.32 if is_hover else 1.0))),
            power=1.85,
        )
        if prismatic and not is_disabled:
            add_radial_glow(canvas, mcx - s(38), mcy - s(16), s(78), s(68), (78, 245, 255), 80 if is_hover else 66, power=2.0)
            add_radial_glow(canvas, mcx + s(40), mcy + s(14), s(78), s(68), (255, 92, 205), 76 if is_hover else 62, power=2.0)
            add_holo_sheen(canvas, body_mask, boost=1.35 if is_hover else 1.0)

        # Hover bottom energy flare
        if is_hover:
            add_radial_glow(canvas, w * 0.5, h - s(34), s(112), s(44), adj_glow, 92, power=1.7)

        # 4. Ornate circular LoL medallion ring (bigger, crisper, glowing)
        draw = ImageDraw.Draw(canvas)
        ring_col = (
            (*scale_rgb(ring_color[:3], 1.18 if is_hover else 1.0), ring_color[3])
            if not is_disabled
            else (122, 128, 138, 180)
        )
        jewel_col = (
            (*scale_rgb(jewel_color[:3], 1.12 if is_hover else 1.0), jewel_color[3])
            if not is_disabled
            else (140, 146, 156, 200)
        )

        # Subtle outer halo arc + double sculpted ring
        for r, col, wid in [
            (s(49), (*adj_glow, 115 if is_hover else 72), int(s(1.3))),
            (s(43), ring_col, int(s(2.7 if is_hover else 2.3))),
            (s(37.5), (*adj_glow, 145 if is_hover else 108), int(s(1.2))),
        ]:
            draw.ellipse([mcx - r, mcy - r, mcx + r, mcy + r], outline=col, width=wid)
        cr = s(36)
        draw.ellipse([mcx - cr, mcy - cr, mcx + cr, mcy + cr], fill=(7, 11, 20, 224))
        # 4 cardinal filigree diamonds on medallion ring
        for ang in (0, 90, 180, 270):
            rad = math.radians(ang)
            px_d = mcx + math.cos(rad) * s(43.5)
            py_d = mcy + math.sin(rad) * s(43.5)
            d = s(4.2)
            draw.polygon([(px_d, py_d - d), (px_d + d, py_d), (px_d, py_d + d), (px_d - d, py_d)], fill=jewel_col)

        # 5. LoL ornate filigree divider below title (y = 196px)
        div_y = s(196)
        draw.line([(pad + s(24), div_y), (w - pad - s(24), div_y)], fill=(*adj_glow, 165 if is_hover else 125), width=int(s(1.2)))
        draw.line([(w * 0.5 - s(56), div_y), (w * 0.5 + s(56), div_y)], fill=ring_col, width=int(s(1.9)))
        draw.polygon(
            [
                (w * 0.5, div_y - s(5.5)),
                (w * 0.5 + s(7.5), div_y),
                (w * 0.5, div_y + s(5.5)),
                (w * 0.5 - s(7.5), div_y),
            ],
            fill=jewel_col,
            outline=(18, 16, 14, 225),
        )

        # 6. Soft translucent glass scrim behind description text (y = 208..296px) — no stark black box!
        scrim = Image.new("RGBA", (w, h), (0, 0, 0, 0))
        sdraw = ImageDraw.Draw(scrim)
        scrim_pts = octagon_points(pad + s(16), s(212), w - pad - s(16), s(294), s(8))
        sdraw.polygon(scrim_pts, fill=(5, 9, 18, 72))
        canvas.alpha_composite(scrim)

        # Subtle bottom LoL keybind footer ribbon (y = 304..332px)
        draw = ImageDraw.Draw(canvas)
        foot_pts = octagon_points(pad + s(32), s(304), w - pad - s(32), s(331), s(6))
        draw.polygon(
            foot_pts,
            fill=(*scale_rgb(adj_glow, 0.28), 165 if is_hover else 110),
            outline=(*ring_col[:3], 220 if is_hover else 125),
            width=int(s(1.4 if is_hover else 1.1)),
        )

        # 7. Sculpted metallic gradient outer border
        ring_mask = Image.new("L", (w, h), 0)
        rdraw = ImageDraw.Draw(ring_mask)
        rdraw.polygon(outer_pts, fill=255)
        rdraw.polygon(inner_pts, fill=0)
        bgrad = make_diagonal_gradient(w, h, adj_border, alpha=254 if is_hover else 248)
        border_img = Image.new("RGBA", (w, h), (0, 0, 0, 0))
        border_img.paste(bgrad, (0, 0), ring_mask)
        canvas.alpha_composite(border_img)

        # 8. Inner filigree trim + top crown gem + bottom forged clasp
        draw = ImageDraw.Draw(canvas)
        filigree_pts = lol_card_silhouette(
            pad + s(7.5), pad + s(7.5), w - pad - s(7.5), h - pad - s(7.5), cut - s(3.5), peak - s(1.8)
        )
        draw.polygon(filigree_pts, outline=(*adj_glow, 155 if is_hover else 85), width=int(s(1.3 if is_hover else 1.0)))

        # Top crown diamond gem
        cy_gem = pad + s(8.0)
        draw.polygon(
            [
                (w * 0.5, cy_gem - s(7.2)),
                (w * 0.5 + s(9.5), cy_gem),
                (w * 0.5, cy_gem + s(7.2)),
                (w * 0.5 - s(9.5), cy_gem),
            ],
            fill=jewel_col,
            outline=(14, 18, 28, 235),
        )

        # Bottom forged clasp bar
        by = h - pad - s(2)
        draw.polygon(
            [
                (w * 0.5 - s(38), by - s(3.2)),
                (w * 0.5 + s(38), by - s(3.2)),
                (w * 0.5 + s(28), by + s(2.2)),
                (w * 0.5 - s(28), by + s(2.2)),
            ],
            fill=ring_col,
        )

        results[suffix] = save_downsampled(canvas, f"{base_name}{suffix}.png")
    return results


# ------------------------------------------------------------ Multi-state Buttons

def draw_mini_dice(draw: ImageDraw.ImageDraw, cx: float, cy: float, r: float, col: tuple[int, int, int, int]) -> None:
    """Draws a crisp isometric Hextech die icon on the left side of per-card reroll buttons."""
    # Outer diamond/cube silhouette
    pts = hex_points(cx, cy, r)
    draw.polygon(pts, fill=(10, 28, 38, 230), outline=col, width=int(s(1.5)))
    # Inner Y-edges giving 3D cube perspective
    top = pts[0]
    bot_l = pts[4]
    bot_r = pts[2]
    draw.line([(cx, cy), top], fill=col, width=int(s(1.1)))
    draw.line([(cx, cy), bot_l], fill=col, width=int(s(1.1)))
    draw.line([(cx, cy), bot_r], fill=col, width=int(s(1.1)))
    # Glowing pips on faces
    p = s(1.3)
    for px_p, py_p in [(cx, cy - r * 0.48), (cx - r * 0.42, cy + r * 0.25), (cx + r * 0.42, cy + r * 0.25)]:
        draw.ellipse([px_p - p, py_p - p, px_p + p, py_p + p], fill=(240, 254, 255, 250))


def build_button_states(
    base_name: str,
    W: int,
    H: int,
    top_rgb: tuple[int, int, int],
    bot_rgb: tuple[int, int, int],
    border_rgb: tuple[int, int, int],
    cut_px: float = 7.0,
    with_dice: bool = False,
) -> dict[str, Image.Image]:
    results = {}
    configs = [
        ("", 1.0, 1.0, 240),
        (".hover", 1.28, 1.34, 252),
        (".pressed", 0.76, 0.88, 248),
        (".disabled", 0.45, 0.45, 145),
    ]
    for suffix, body_mul, border_mul, alpha in configs:
        w, h = W * SS, H * SS
        pad = int(s(2))
        cut = s(cut_px)
        canvas = Image.new("RGBA", (w, h), (0, 0, 0, 0))

        t_c = scale_rgb(top_rgb, body_mul)
        b_c = scale_rgb(bot_rgb, body_mul)
        br_c = scale_rgb(border_rgb, border_mul)
        if suffix == ".disabled":
            gt = int(sum(t_c) / 3)
            gb = int(sum(b_c) / 3)
            t_c = (gt, gt, gt)
            b_c = (gb, gb, gb)
            br_c = (90, 96, 108)

        pts = octagon_points(pad, pad, w - pad, h - pad, cut)
        mask = Image.new("L", (w, h), 0)
        ImageDraw.Draw(mask).polygon(pts, fill=255)

        grad = make_vertical_gradient(w, h, [(0.0, (*t_c, alpha)), (1.0, (*b_c, alpha))])
        body = Image.new("RGBA", (w, h), (0, 0, 0, 0))
        body.paste(grad, (0, 0), mask)
        canvas.alpha_composite(body)

        if suffix == ".hover":
            add_radial_glow(canvas, w * 0.5, h * 0.38, w * 0.48, h * 0.72, br_c, 92)

        draw = ImageDraw.Draw(canvas)
        draw.line(
            [(pad + cut, pad + s(2)), (w - pad - cut, pad + s(2))],
            fill=(255, 255, 255, 110 if suffix != ".pressed" else 30),
            width=int(s(1.2)),
        )
        draw.polygon(pts, outline=(*br_c, 242 if suffix != ".disabled" else 125), width=int(s(2.0)))

        if with_dice:
            draw_mini_dice(draw, pad + s(19), h * 0.5, s(9.5), (*br_c, 240 if suffix != ".disabled" else 135))
            # Right balance diamond
            sx = w - pad - s(10)
            sy = h * 0.5
            d = s(3.2)
            draw.polygon([(sx, sy - d), (sx + d, sy), (sx, sy + d), (sx - d, sy)], fill=(*br_c, 225))
        else:
            for sx in (pad + s(6.5), w - pad - s(6.5)):
                sy = h * 0.5
                d = s(3.0)
                draw.polygon([(sx, sy - d), (sx + d, sy), (sx, sy + d), (sx - d, sy)], fill=(*br_c, 225))

        results[suffix] = save_downsampled(canvas, f"{base_name}{suffix}.png")
    return results


# ------------------------------------------------------------ 12 Archetype Emblems

def build_emblem(name: str, primary: tuple[int, int, int], secondary: tuple[int, int, int], kind: str) -> Image.Image:
    W, H = 60, 60
    w, h = W * SS, H * SS
    cx, cy = w * 0.5, h * 0.5
    canvas = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    add_radial_glow(canvas, cx, cy, s(26), s(26), primary, 105)
    draw = ImageDraw.Draw(canvas)

    if kind == "econ":
        pts = [(cx, cy - s(19)), (cx + s(14), cy - s(3)), (cx, cy + s(19)), (cx - s(14), cy - s(3))]
        draw.polygon(pts, fill=(*primary, 240), outline=(255, 250, 228, 250), width=int(s(1.8)))
        inner = [(cx, cy - s(10.5)), (cx + s(7), cy - s(2)), (cx, cy + s(10.5)), (cx - s(7), cy - s(2))]
        draw.polygon(inner, fill=(*secondary, 248))
        draw.line([(cx, cy - s(19)), (cx, cy + s(19))], fill=(255, 255, 255, 180), width=int(s(1.3)))
    elif kind == "offense":
        r = s(17)
        draw.ellipse([cx - r, cy - r, cx + r, cy + r], outline=(*primary, 242), width=int(s(2.4)))
        for ang in (0, 90, 180, 270):
            rad = math.radians(ang)
            draw.line(
                [(cx + math.cos(rad) * s(12), cy + math.sin(rad) * s(12)),
                 (cx + math.cos(rad) * s(22), cy + math.sin(rad) * s(22))],
                fill=(*secondary, 248),
                width=int(s(2.5)),
            )
        bolt = [
            (cx + s(2.5), cy - s(14.5)), (cx - s(7.5), cy + s(1)), (cx + s(1), cy + s(1)),
            (cx - s(2.5), cy + s(14.5)), (cx + s(8.5), cy - s(1)), (cx, cy - s(1)),
        ]
        draw.polygon(bolt, fill=(255, 248, 208, 252), outline=(*primary, 255))
    elif kind == "defense":
        shield = [
            (cx, cy - s(19)), (cx + s(16.5), cy - s(12)), (cx + s(14.5), cy + s(5.5)),
            (cx, cy + s(20)), (cx - s(14.5), cy + s(5.5)), (cx - s(16.5), cy - s(12)),
        ]
        draw.polygon(shield, fill=(*primary, 228), outline=(238, 250, 255, 252), width=int(s(2.1)))
        core = [(cx, cy - s(8.5)), (cx + s(7.5), cy), (cx, cy + s(9.5)), (cx - s(7.5), cy)]
        draw.polygon(core, fill=(*secondary, 250))
    elif kind == "tactics":
        for r, al in [(s(19), 224), (s(11.5), 248)]:
            draw.ellipse([cx - r, cy - r, cx + r, cy + r], outline=(*primary, al), width=int(s(2.2)))
        chev1 = [(cx - s(10.5), cy - s(4.5)), (cx, cy - s(14.5)), (cx + s(10.5), cy - s(4.5)), (cx, cy - s(9.5))]
        chev2 = [(cx - s(10.5), cy + s(5)), (cx, cy - s(5)), (cx + s(10.5), cy + s(5)), (cx, cy)]
        draw.polygon(chev1, fill=(*secondary, 250))
        draw.polygon(chev2, fill=(242, 253, 255, 248))
    elif kind == "crit":
        # 4-point jeweled crit starburst + diagonal crossed blades
        star = []
        for k in range(8):
            ang = math.radians(k * 45 - 90)
            rad = s(21) if k % 2 == 0 else s(6.5)
            star.append((cx + math.cos(ang) * rad, cy + math.sin(ang) * rad))
        draw.polygon(star, fill=(*primary, 240), outline=(255, 244, 212, 252), width=int(s(1.6)))
        inner = []
        for k in range(8):
            ang = math.radians(k * 45 - 90)
            rad = s(11) if k % 2 == 0 else s(3.8)
            inner.append((cx + math.cos(ang) * rad, cy + math.sin(ang) * rad))
        draw.polygon(inner, fill=(*secondary, 252))
    elif kind == "air":
        # Sleek swept-wing jet fighter silhouette
        jet = [
            (cx, cy - s(20)),
            (cx + s(4.5), cy - s(7)),
            (cx + s(20), cy + s(5)),
            (cx + s(18), cy + s(9.5)),
            (cx + s(4.5), cy + s(4)),
            (cx + s(9.5), cy + s(16)),
            (cx, cy + s(12.5)),
            (cx - s(9.5), cy + s(16)),
            (cx - s(4.5), cy + s(4)),
            (cx - s(18), cy + s(9.5)),
            (cx - s(20), cy + s(5)),
            (cx - s(4.5), cy - s(7)),
        ]
        draw.polygon(jet, fill=(*primary, 238), outline=(235, 250, 255, 252), width=int(s(1.6)))
        draw.line([(cx, cy - s(16)), (cx, cy + s(10))], fill=(*secondary, 250), width=int(s(2.4)))
    elif kind == "psychic":
        # Yuri psychic eye + concentric psi arcs
        for r in (s(20), s(14)):
            draw.ellipse([cx - r, cy - r, cx + r, cy + r], outline=(*primary, 200), width=int(s(1.8)))
        eye = [
            (cx - s(16), cy), (cx - s(7), cy - s(9)), (cx, cy - s(11)), (cx + s(7), cy - s(9)),
            (cx + s(16), cy), (cx + s(7), cy + s(9)), (cx, cy + s(11)), (cx - s(7), cy + s(9)),
        ]
        draw.polygon(eye, fill=(32, 12, 58, 240), outline=(*secondary, 252), width=int(s(2.0)))
        draw.ellipse([cx - s(6.5), cy - s(6.5), cx + s(6.5), cy + s(6.5)], fill=(*secondary, 248))
        draw.ellipse([cx - s(2.5), cy - s(2.5), cx + s(2.5), cy + s(2.5)], fill=(255, 255, 255, 255))
    elif kind == "prism":
        # Optical prism triangle splitting dual refracted beams
        draw.line([(cx - s(21), cy + s(2)), (cx - s(5), cy + s(2))], fill=(240, 252, 255, 240), width=int(s(2.6)))
        draw.line([(cx + s(5), cy - s(2)), (cx + s(21), cy - s(11))], fill=(*primary, 250), width=int(s(2.8)))
        draw.line([(cx + s(5), cy + s(4)), (cx + s(21), cy + s(12))], fill=(*secondary, 250), width=int(s(2.8)))
        tri = [(cx, cy - s(16)), (cx + s(15), cy + s(13)), (cx - s(15), cy + s(13))]
        draw.polygon(tri, fill=(40, 88, 138, 225), outline=(220, 252, 255, 255), width=int(s(2.2)))
        inner = [(cx, cy - s(7)), (cx + s(7), cy + s(8)), (cx - s(7), cy + s(8))]
        draw.polygon(inner, fill=(*primary, 220))
    elif kind == "dice":
        # Large glowing 3D Hextech die
        pts = hex_points(cx, cy, s(19))
        draw.polygon(pts, fill=(*primary, 210), outline=(235, 252, 255, 252), width=int(s(2.2)))
        draw.line([(cx, cy), pts[0]], fill=(235, 252, 255, 235), width=int(s(1.8)))
        draw.line([(cx, cy), pts[2]], fill=(235, 252, 255, 235), width=int(s(1.8)))
        draw.line([(cx, cy), pts[4]], fill=(235, 252, 255, 235), width=int(s(1.8)))
        for px_p, py_p in [
            (cx, cy - s(9.5)),
            (cx - s(7.5), cy + s(3.5)), (cx - s(4.5), cy + s(8.5)),
            (cx + s(7.5), cy + s(3.5)), (cx + s(4.5), cy + s(8.5)),
        ]:
            p = s(2.4)
            draw.ellipse([px_p - p, py_p - p, px_p + p, py_p + p], fill=(*secondary, 255))
    elif kind == "tech":
        # Hextech hex core + orbital gear teeth
        for k in range(6):
            ang = math.radians(k * 60)
            x1 = cx + math.cos(ang) * s(13)
            y1 = cy + math.sin(ang) * s(13)
            x2 = cx + math.cos(ang) * s(20.5)
            y2 = cy + math.sin(ang) * s(20.5)
            draw.line([(x1, y1), (x2, y2)], fill=(*primary, 245), width=int(s(4.2)))
        draw.polygon(hex_points(cx, cy, s(14.5)), fill=(16, 36, 56, 240), outline=(*primary, 252), width=int(s(2.4)))
        draw.polygon(hex_points(cx, cy, s(7.5)), fill=(*secondary, 250))
    elif kind == "veteran":
        # Golden 5-point Heroic Star + twin veteran chevrons
        star = []
        for k in range(10):
            ang = math.radians(k * 36 - 90)
            rad = s(16) if k % 2 == 0 else s(7)
            star.append((cx + math.cos(ang) * rad, cy - s(4) + math.sin(ang) * rad))
        draw.polygon(star, fill=(*primary, 245), outline=(255, 252, 224, 255), width=int(s(1.6)))
        chev = [(cx - s(14), cy + s(10)), (cx, cy + s(19)), (cx + s(14), cy + s(10)), (cx, cy + s(14))]
        draw.polygon(chev, fill=(*secondary, 250))
    elif kind == "naval":
        # Naval anchor + twin ocean wave chevrons
        ring_r = s(4.8)
        draw.ellipse([cx - ring_r, cy - s(19), cx + ring_r, cy - s(19) + ring_r * 2], outline=(*secondary, 252), width=int(s(2.4)))
        draw.line([(cx, cy - s(10)), (cx, cy + s(16))], fill=(*primary, 248), width=int(s(3.2)))
        draw.line([(cx - s(11), cy - s(5)), (cx + s(11), cy - s(5))], fill=(*secondary, 248), width=int(s(2.6)))
        fluke = [
            (cx - s(16), cy + s(4)),
            (cx - s(11), cy + s(14)),
            (cx, cy + s(19)),
            (cx + s(11), cy + s(14)),
            (cx + s(16), cy + s(4)),
            (cx + s(10), cy + s(10)),
            (cx, cy + s(13.5)),
            (cx - s(10), cy + s(10)),
        ]
        draw.polygon(fluke, fill=(*primary, 242), outline=(228, 250, 255, 252), width=int(s(1.4)))
    elif kind == "quest":
        # Golden Hextech quest compass / scroll diamond with cyan core seal
        outer = [
            (cx, cy - s(20)), (cx + s(15), cy - s(6)), (cx + s(15), cy + s(9)),
            (cx, cy + s(20)), (cx - s(15), cy + s(9)), (cx - s(15), cy - s(6)),
        ]
        draw.polygon(outer, fill=(*primary, 232), outline=(255, 250, 224, 252), width=int(s(2.0)))
        # Inner scroll lines + glowing cyan Hextech seal
        draw.line([(cx - s(8), cy - s(8)), (cx + s(8), cy - s(8))], fill=(62, 40, 12, 210), width=int(s(2.2)))
        draw.line([(cx - s(8), cy - s(2)), (cx + s(8), cy - s(2))], fill=(62, 40, 12, 210), width=int(s(2.2)))
        seal = [(cx, cy + s(2)), (cx + s(7.5), cy + s(8.5)), (cx, cy + s(15)), (cx - s(7.5), cy + s(8.5))]
        draw.polygon(seal, fill=(*secondary, 252), outline=(240, 255, 255, 255), width=int(s(1.4)))
    elif kind == "ally":
        # Twin interlocked emerald-cyan Hextech shields + central unity diamond
        left_sh = [
            (cx - s(16), cy - s(12)), (cx - s(2), cy - s(15)), (cx - s(2), cy + s(3)),
            (cx - s(9), cy + s(16)), (cx - s(16), cy + s(3)),
        ]
        right_sh = [
            (cx + s(2), cy - s(15)), (cx + s(16), cy - s(12)), (cx + s(16), cy + s(3)),
            (cx + s(9), cy + s(16)), (cx + s(2), cy + s(3)),
        ]
        draw.polygon(left_sh, fill=(*primary, 224), outline=(228, 255, 246, 250), width=int(s(1.8)))
        draw.polygon(right_sh, fill=(*primary, 224), outline=(228, 255, 246, 250), width=int(s(1.8)))
        core = [(cx, cy - s(9)), (cx + s(7.5), cy - s(1)), (cx, cy + s(7)), (cx - s(7.5), cy - s(1))]
        draw.polygon(core, fill=(*secondary, 252), outline=(248, 255, 255, 255), width=int(s(1.5)))
    else:
        # Swarm: tri-node hive
        r = s(18)
        draw.ellipse([cx - r, cy - r, cx + r, cy + r], outline=(*primary, 195), width=int(s(1.8)))
        for ox, oy, rad in [(0, -s(9.5), s(7.5)), (-s(9.5), s(7), s(7.5)), (s(9.5), s(7), s(7.5))]:
            pts = [(cx + ox, cy + oy - rad), (cx + ox + rad, cy + oy), (cx + ox, cy + oy + rad), (cx + ox - rad, cy + oy)]
            draw.polygon(pts, fill=(*secondary, 242), outline=(255, 248, 255, 240), width=int(s(1.5)))

    return save_downsampled(canvas, name)


# ------------------------------------------------------------ Compact 6-Slot HUD

def build_hud_panel() -> Image.Image:
    W, H = 352, 126
    w, h = W * SS, H * SS
    pad = int(s(3))
    cut = s(10)
    canvas = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    pts = octagon_points(pad, pad, w - pad, h - pad, cut)
    mask = Image.new("L", (w, h), 0)
    ImageDraw.Draw(mask).polygon(pts, fill=255)

    grad = make_vertical_gradient(w, h, [(0.0, (11, 20, 34, 220)), (1.0, (6, 11, 21, 232))])
    body = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    body.paste(grad, (0, 0), mask)
    canvas.alpha_composite(body)

    draw = ImageDraw.Draw(canvas)
    draw.polygon(pts, outline=(204, 168, 92, 208), width=int(s(1.8)))
    draw.rectangle([pad + cut, pad, w - pad - cut, pad + s(3)], fill=(242, 202, 108, 238))
    return save_downsampled(canvas, "hex_hud_panel.png")


def build_hex_slot(
    name: str,
    rim_rgb: tuple[int, int, int],
    glow_rgb: tuple[int, int, int],
    fill_top: tuple[int, int, int],
    fill_bot: tuple[int, int, int],
    empty: bool = False,
    prismatic: bool = False,
) -> Image.Image:
    """50x50 pointy-top LoL hexagonal Hextech rune medallion."""
    W, H = 50, 50
    w, h = W * SS, H * SS
    cx, cy = w * 0.5, h * 0.5
    canvas = Image.new("RGBA", (w, h), (0, 0, 0, 0))

    if not empty:
        add_radial_glow(canvas, cx, cy, s(24), s(24), glow_rgb, 118)

    outer_hex = hex_points(cx, cy, s(22.0))
    inner_hex = hex_points(cx, cy, s(18.6))

    mask = Image.new("L", (w, h), 0)
    ImageDraw.Draw(mask).polygon(inner_hex, fill=255)
    grad = make_vertical_gradient(w, h, [(0.0, (*fill_top, 236)), (1.0, (*fill_bot, 246))])
    inner = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    inner.paste(grad, (0, 0), mask)
    canvas.alpha_composite(inner)

    ring_mask = Image.new("L", (w, h), 0)
    rm = ImageDraw.Draw(ring_mask)
    rm.polygon(outer_hex, fill=255)
    rm.polygon(inner_hex, fill=0)

    if prismatic:
        pgrad = make_diagonal_gradient(
            w,
            h,
            [(0.0, (112, 248, 255)), (0.45, (192, 132, 255)), (1.0, (255, 118, 214))],
            alpha=252,
        )
        ring = Image.new("RGBA", (w, h), (0, 0, 0, 0))
        ring.paste(pgrad, (0, 0), ring_mask)
        canvas.alpha_composite(ring)
    else:
        rgrad = make_vertical_gradient(
            w,
            h,
            [
                (0.0, (*scale_rgb(rim_rgb, 1.15), 145 if empty else 248)),
                (1.0, (*scale_rgb(rim_rgb, 0.78), 125 if empty else 238)),
            ],
        )
        ring = Image.new("RGBA", (w, h), (0, 0, 0, 0))
        ring.paste(rgrad, (0, 0), ring_mask)
        canvas.alpha_composite(ring)

    draw = ImageDraw.Draw(canvas)
    draw.polygon(hex_points(cx, cy, s(16.2)), outline=(*rim_rgb, 55 if empty else 112), width=int(s(1.0)))
    if empty:
        draw.polygon(hex_points(cx, cy, s(6.5)), outline=(*rim_rgb, 118), width=int(s(1.4)))
    else:
        for vy in (outer_hex[0][1], outer_hex[3][1]):
            d = s(2.8)
            draw.polygon(
                [(cx, vy - d), (cx + d, vy), (cx, vy + d), (cx - d, vy)],
                fill=(*rim_rgb, 250),
                outline=(10, 14, 24, 220),
            )

    return save_downsampled(canvas, name)


def build_tooltip_panel(
    name: str,
    border_rgb: tuple[int, int, int],
    accent_rgb: tuple[int, int, int],
    top_rgb: tuple[int, int, int],
    bot_rgb: tuple[int, int, int],
    prismatic: bool = False,
) -> Image.Image:
    W, H = 304, 114
    w, h = W * SS, H * SS
    pad = int(s(3))
    cut = s(10)
    canvas = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    pts = octagon_points(pad, pad, w - pad, h - pad, cut)
    mask = Image.new("L", (w, h), 0)
    ImageDraw.Draw(mask).polygon(pts, fill=255)

    grad = make_vertical_gradient(w, h, [(0.0, (*top_rgb, 240)), (1.0, (*bot_rgb, 248))])
    body = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    body.paste(grad, (0, 0), mask)
    canvas.alpha_composite(body)

    add_radial_glow(canvas, w * 0.16, h * 0.18, w * 0.35, h * 0.55, accent_rgb, 58)

    draw = ImageDraw.Draw(canvas)
    if prismatic:
        bmask = Image.new("L", (w, h), 0)
        ImageDraw.Draw(bmask).polygon(pts, outline=255, width=int(s(2.8)))
        bgrad = make_diagonal_gradient(
            w, h, [(0.0, (112, 248, 255)), (0.5, (192, 132, 255)), (1.0, (255, 118, 214))], alpha=250
        )
        border = Image.new("RGBA", (w, h), (0, 0, 0, 0))
        border.paste(bgrad, (0, 0), bmask)
        canvas.alpha_composite(border)
    else:
        draw.polygon(pts, outline=(*border_rgb, 232), width=int(s(2.0)))

    draw.rectangle([pad + cut, pad, w - pad - cut, pad + s(3.2)], fill=(*accent_rgb, 245))
    draw.line([(pad + s(12), s(53)), (w - pad - s(12), s(53))], fill=(*border_rgb, 102), width=int(s(1.1)))
    return save_downsampled(canvas, name)


def build_intel_row_bg(
    name: str,
    top_rgb: tuple[int, int, int],
    bot_rgb: tuple[int, int, int],
    border_rgb: tuple[int, int, int],
    accent_rgb: tuple[int, int, int],
    alpha_top: int = 222,
    alpha_bot: int = 234,
) -> Image.Image:
    W, H = 352, 36
    w, h = W * SS, H * SS
    pad = int(s(2))
    cut = s(6)
    canvas = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    pts = octagon_points(pad, pad, w - pad, h - pad, cut)
    mask = Image.new("L", (w, h), 0)
    ImageDraw.Draw(mask).polygon(pts, fill=255)

    grad = make_vertical_gradient(w, h, [(0.0, (*top_rgb, alpha_top)), (1.0, (*bot_rgb, alpha_bot))])
    body = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    body.paste(grad, (0, 0), mask)
    canvas.alpha_composite(body)

    draw = ImageDraw.Draw(canvas)
    draw.polygon(pts, outline=(*border_rgb, 196), width=int(s(1.5)))
    draw.rectangle([pad + s(2), pad + cut, pad + s(5.0), h - pad - cut], fill=(*accent_rgb, 236))
    return save_downsampled(canvas, name)


def build_debug_panel() -> Image.Image:
    W, H = 780, 438
    w, h = W * SS, H * SS
    pad = int(s(4))
    cut = s(14)
    canvas = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    pts = octagon_points(pad, pad, w - pad, h - pad, cut)
    mask = Image.new("L", (w, h), 0)
    ImageDraw.Draw(mask).polygon(pts, fill=255)

    grad = make_vertical_gradient(w, h, [(0.0, (14, 24, 42, 244)), (1.0, (7, 12, 24, 250))])
    body = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    body.paste(grad, (0, 0), mask)
    canvas.alpha_composite(body)

    add_radial_glow(canvas, w * 0.5, h * 0.08, w * 0.45, h * 0.25, (108, 224, 244), 48)

    draw = ImageDraw.Draw(canvas)
    draw.polygon(pts, outline=(196, 166, 98, 232), width=int(s(2.0)))
    draw.rectangle([pad + cut, pad, w - pad - cut, pad + s(3.2)], fill=(120, 236, 252, 245))
    # Header divider & footer divider
    draw.line([(pad + s(14), s(38)), (w - pad - s(14), s(38))], fill=(186, 152, 86, 118), width=int(s(1.1)))
    draw.line([(pad + s(14), s(354)), (w - pad - s(14), s(354))], fill=(186, 152, 86, 118), width=int(s(1.1)))
    return save_downsampled(canvas, "hex_debug_panel.png")


def build_preview(
    header: Image.Image,
    cards: list[tuple[Image.Image, Image.Image]],
    reroll: Image.Image,
    reroll_hover: Image.Image,
    ghost: Image.Image,
    hud: Image.Image,
) -> None:
    pw, ph = 1220, 660
    bg = make_vertical_gradient(pw, ph, [(0.0, (24, 34, 28, 255)), (1.0, (13, 20, 17, 255))])
    hud_x = pw - hud.width - 16
    hud_y = 14
    bg.alpha_composite(hud, (hud_x, hud_y))

    tip = Image.open(DIST_DIR / "hex_tooltip_prism.png").convert("RGBA")
    bg.alpha_composite(tip, (hud_x - tip.width - 8, hud_y + 8))
    for i, (slot_f, mini_f) in enumerate([
        ("hex_slot_silver.png", "hex_mini_crit.png"),
        ("hex_slot_gold.png", "hex_mini_air.png"),
        ("hex_slot_prism.png", "hex_mini_psychic.png"),
        ("hex_slot_prism.png", "hex_mini_dice.png"),
        ("hex_slot_gold.png", "hex_mini_ally.png"),
        ("hex_slot_empty.png", None),
    ]):
        sx = hud_x + 11 + i * (50 + 6)
        sy = hud_y + 34
        bg.alpha_composite(Image.open(DIST_DIR / slot_f).convert("RGBA"), (sx, sy))
        if mini_f:
            bg.alpha_composite(Image.open(DIST_DIR / mini_f).convert("RGBA"), (sx + 8, sy + 8))
    bg.alpha_composite(Image.open(DIST_DIR / "hex_btn_hud.png").convert("RGBA"), (hud_x + 12, hud_y + 94))

    row_bg = Image.open(DIST_DIR / "hex_intel_row.png").convert("RGBA")
    for r, row_slots in enumerate([
        [("hex_intel_slot_silver.png", "hex_micro_crit.png"), ("hex_intel_slot_gold.png", "hex_micro_air.png"), ("hex_intel_slot_prism.png", "hex_micro_psychic.png"), ("hex_intel_slot_prism.png", "hex_micro_dice.png"), ("hex_intel_slot_gold.png", "hex_micro_ally.png"), ("hex_intel_slot_empty.png", None)],
        [("hex_intel_slot_silver.png", "hex_micro_econ.png"), ("hex_intel_slot_gold.png", "hex_micro_defense.png"), ("hex_intel_slot_prism.png", "hex_micro_prism.png"), ("hex_intel_slot_gold.png", "hex_micro_tech.png"), ("hex_intel_slot_empty.png", None), ("hex_intel_slot_empty.png", None)],
    ]):
        ry = hud_y + 132 + r * 38
        bg.alpha_composite(row_bg, (hud_x, ry))
        for s_idx, (sf, mf) in enumerate(row_slots):
            sx = hud_x + 352 - 10 - 28 - (5 - s_idx) * 33
            bg.alpha_composite(Image.open(DIST_DIR / sf).convert("RGBA"), (sx, ry + 4))
            if mf:
                bg.alpha_composite(Image.open(DIST_DIR / mf).convert("RGBA"), (sx + 4, ry + 8))

    cx_mid = pw // 2 - 40
    cy_mid = ph // 2 + 10

    bg.alpha_composite(header, (cx_mid - header.width // 2, cy_mid - 232 - header.height // 2))
    # Mock gold countdown progress bar right beneath header
    pdraw = ImageDraw.Draw(bg)
    pdraw.rectangle([cx_mid - 220, cy_mid - 202, cx_mid + 220, cy_mid - 196], fill=(24, 32, 46, 230))
    pdraw.rectangle([cx_mid - 220, cy_mid - 202, cx_mid + 110, cy_mid - 196], fill=(242, 198, 92, 245))

    for idx, (card, ico) in enumerate(cards):
        cx = cx_mid + (idx - 1) * 276
        cy = cy_mid - 8
        bg.alpha_composite(card, (cx - card.width // 2, cy - card.height // 2))
        bg.alpha_composite(ico, (cx - ico.width // 2, cy - 86 - ico.height // 2))
        rbtn = reroll_hover if idx == 2 else reroll
        bg.alpha_composite(rbtn, (cx - rbtn.width // 2, cy + 198 - rbtn.height // 2))

    bg.alpha_composite(ghost, (cx_mid - ghost.width // 2, cy_mid + 244 - ghost.height // 2))
    bg.save(PREVIEW_PATH, format="PNG")


def _save_badge(img: Image.Image, name: str) -> None:
    out = DIST_DIR / name
    img.save(out, format="PNG")
    if MOD_DIR.exists():
        img.save(MOD_DIR / name, format="PNG")


def build_flagship_crown() -> None:
    """Crisp dark-outlined royal gold crown icon (24x18) for P35 flagship."""
    scale = 4
    w, h = 24, 18
    im = Image.new("RGBA", (w * scale, h * scale), (0, 0, 0, 0))
    d = ImageDraw.Draw(im)

    def pt(x: float, y: float) -> tuple[float, float]:
        return (x * scale, y * scale)

    crown_outer = [
        pt(2.0, 14.8),
        pt(1.2, 4.6),
        pt(6.9, 8.6),
        pt(12.0, 1.8),
        pt(17.1, 8.6),
        pt(22.8, 4.6),
        pt(22.0, 14.8),
    ]
    d.polygon(crown_outer, fill=(24, 14, 4, 255))
    d.line(crown_outer + [crown_outer[0]], fill=(16, 10, 2, 255), width=scale * 2, joint="curve")
    d.rounded_rectangle([pt(2.0, 12.2), pt(22.0, 16.4)], radius=scale * 1.2, fill=(20, 12, 2, 255))

    crown_fill = [
        pt(3.2, 13.4),
        pt(2.7, 6.2),
        pt(7.2, 9.8),
        pt(12.0, 3.3),
        pt(16.8, 9.8),
        pt(21.3, 6.2),
        pt(20.8, 13.4),
    ]
    d.polygon(crown_fill, fill=(242, 178, 36, 255))
    d.polygon([pt(3.5, 13.0), pt(2.9, 6.6), pt(7.2, 9.8), pt(12.0, 3.6), pt(12.0, 13.0)], fill=(255, 224, 88, 255))
    d.rounded_rectangle([pt(3.1, 12.6), pt(20.9, 15.2)], radius=scale * 0.8, fill=(255, 212, 68, 255))
    d.line([pt(3.6, 13.1), pt(20.4, 13.1)], fill=(255, 248, 196, 235), width=scale)
    d.line([pt(3.6, 14.8), pt(20.4, 14.8)], fill=(176, 104, 12, 255), width=scale)
    for tx, ty in [(2.6, 5.2), (12.0, 2.5), (21.4, 5.2)]:
        r = 1.65 * scale
        d.ellipse([tx * scale - r, ty * scale - r, tx * scale + r, ty * scale + r], fill=(255, 244, 172, 255), outline=(28, 16, 4, 255), width=int(scale * 0.7))
    d.polygon([pt(12.0, 7.6), pt(14.0, 10.1), pt(12.0, 12.2), pt(10.0, 10.1)], fill=(224, 42, 52, 255), outline=(255, 228, 196, 255))
    for jx in (6.6, 17.4):
        jr = 1.15 * scale
        d.ellipse([jx * scale - jr, 13.9 * scale - jr, jx * scale + jr, 13.9 * scale + jr], fill=(80, 220, 255, 255))

    _save_badge(im.resize((w, h), Image.Resampling.LANCZOS), "hex_flagship_crown.png")


def build_kinetic_shells() -> None:
    """Crisp upright AP kinetic shell pips (8x10) for P37 Segments indicator."""
    scale = 4
    w, h = 8, 10

    def draw_shell(charged: bool) -> Image.Image:
        im = Image.new("RGBA", (w * scale, h * scale), (0, 0, 0, 0))
        d = ImageDraw.Draw(im)

        def pt(x: float, y: float) -> tuple[float, float]:
            return (x * scale, y * scale)

        # Outer dark silhouette (bullet/AP shell profile: ogive tip + cylindrical body + base rim)
        outer = [
            pt(4.0, 0.5),
            pt(6.2, 3.0),
            pt(6.6, 5.2),
            pt(6.6, 7.6),
            pt(7.2, 8.2),
            pt(7.2, 9.5),
            pt(0.8, 9.5),
            pt(0.8, 8.2),
            pt(1.4, 7.6),
            pt(1.4, 5.2),
            pt(1.8, 3.0),
        ]
        if charged:
            # Subtle warm outline for strong silhouette against both grass & sand
            d.polygon(outer, fill=(28, 14, 4, 255))
            d.line(outer + [outer[0]], fill=(18, 9, 2, 255), width=scale, joint="curve")

            # Warhead body: hot amber-orange gradient bands
            body = [
                pt(4.0, 1.5),
                pt(5.5, 3.6),
                pt(5.7, 7.2),
                pt(2.3, 7.2),
                pt(2.5, 3.6),
            ]
            d.polygon(body, fill=(238, 106, 20, 255))
            # Mid bright amber band
            d.polygon(
                [pt(4.0, 1.6), pt(5.3, 3.7), pt(5.4, 6.0), pt(2.6, 6.0), pt(2.7, 3.7)],
                fill=(255, 178, 42, 255),
            )
            # Incandescent nose tip & vertical specular core
            d.polygon(
                [pt(4.0, 1.8), pt(4.9, 3.7), pt(4.5, 5.4), pt(3.2, 5.4), pt(3.1, 3.7)],
                fill=(255, 246, 198, 255),
            )
            # Brass casing base rim
            d.rectangle([pt(1.7, 7.5), pt(6.3, 8.9)], fill=(232, 182, 68, 255))
            d.line([pt(1.8, 7.7), pt(6.2, 7.7)], fill=(255, 232, 152, 255), width=int(scale * 0.7))
            d.line([pt(1.8, 8.8), pt(6.2, 8.8)], fill=(142, 88, 18, 255), width=int(scale * 0.7))
        else:
            # Recessed empty steel socket — low visual noise when uncharged
            d.polygon(outer, fill=(10, 14, 20, 225))
            d.line(outer + [outer[0]], fill=(8, 12, 18, 235), width=scale, joint="curve")
            inner = [
                pt(4.0, 1.9),
                pt(5.2, 3.7),
                pt(5.4, 7.2),
                pt(2.6, 7.2),
                pt(2.8, 3.7),
            ]
            d.polygon(inner, fill=(40, 50, 62, 195))
            d.line([pt(3.1, 3.8), pt(4.0, 2.3)], fill=(88, 104, 122, 155), width=int(scale * 0.6))
            d.rectangle([pt(2.0, 7.6), pt(6.0, 8.7)], fill=(58, 70, 84, 205))

        return im.resize((w, h), Image.Resampling.LANCZOS)

    _save_badge(draw_shell(True), "hex_kinetic_on.png")
    _save_badge(draw_shell(False), "hex_kinetic_off.png")


def build_armor_plates() -> None:
    """Crisp beveled reactive armor plate pips (8x10) for G31 Segments indicator."""
    scale = 4
    w, h = 8, 10

    def draw_plate(intact: bool) -> Image.Image:
        im = Image.new("RGBA", (w * scale, h * scale), (0, 0, 0, 0))
        d = ImageDraw.Draw(im)

        def pt(x: float, y: float) -> tuple[float, float]:
            return (x * scale, y * scale)

        # Classic angled ERA heater-shield armor plate silhouette
        outer = [
            pt(1.0, 0.8),
            pt(7.0, 0.8),
            pt(7.4, 1.8),
            pt(7.4, 6.2),
            pt(4.0, 9.4),
            pt(0.6, 6.2),
            pt(0.6, 1.8),
        ]
        if intact:
            d.polygon(outer, fill=(14, 22, 32, 255))
            d.line(outer + [outer[0]], fill=(10, 16, 24, 255), width=scale, joint="curve")

            inner = [
                pt(1.8, 1.7),
                pt(6.2, 1.7),
                pt(6.5, 2.3),
                pt(6.5, 5.8),
                pt(4.0, 8.2),
                pt(1.5, 5.8),
                pt(1.5, 2.3),
            ]
            # Base brushed steel plate
            d.polygon(inner, fill=(116, 142, 168, 255))
            # Left/top lit bevel facet
            d.polygon(
                [pt(1.8, 1.7), pt(6.2, 1.7), pt(4.0, 4.9), pt(1.5, 5.8), pt(1.5, 2.3)],
                fill=(208, 226, 244, 255),
            )
            # Crisp specular diagonal highlight bar
            d.line([pt(1.9, 2.2), pt(6.0, 2.2)], fill=(246, 252, 255, 255), width=int(scale * 0.8))
            d.line([pt(2.0, 2.4), pt(2.0, 5.5)], fill=(236, 246, 255, 225), width=int(scale * 0.6))
            # Right/bottom cool shadow ridge
            d.line([pt(6.3, 5.8), pt(4.0, 8.0)], fill=(68, 90, 114, 255), width=int(scale * 0.7))
            # Center ridge vertical accent (reactive block seam)
            d.line([pt(4.0, 2.4), pt(4.0, 7.6)], fill=(78, 102, 128, 190), width=int(scale * 0.6))
            # Corner bolts
            for bx, by in [(2.6, 3.3), (5.4, 3.3)]:
                r = 0.45 * scale
                d.ellipse([bx * scale - r, by * scale - r, bx * scale + r, by * scale + r], fill=(42, 58, 76, 255))
        else:
            # Recessed empty steel socket matching hex_kinetic_off.png
            d.polygon(outer, fill=(10, 14, 20, 225))
            d.line(outer + [outer[0]], fill=(8, 12, 18, 235), width=scale, joint="curve")
            inner = [
                pt(1.9, 1.9),
                pt(6.1, 1.9),
                pt(6.3, 2.4),
                pt(6.3, 5.7),
                pt(4.0, 8.0),
                pt(1.7, 5.7),
                pt(1.7, 2.4),
            ]
            d.polygon(inner, fill=(38, 48, 60, 195))
            d.line([pt(2.1, 2.3), pt(5.9, 2.3)], fill=(86, 102, 120, 150), width=int(scale * 0.6))
            d.line([pt(4.0, 2.6), pt(4.0, 7.2)], fill=(58, 70, 84, 155), width=int(scale * 0.5))

        return im.resize((w, h), Image.Resampling.LANCZOS)

    _save_badge(draw_plate(True), "hex_plate_on.png")
    _save_badge(draw_plate(False), "hex_plate_off.png")


def main() -> None:
    DIST_DIR.mkdir(parents=True, exist_ok=True)
    if MOD_DIR.exists():
        MOD_DIR.mkdir(parents=True, exist_ok=True)
    build_flagship_crown()
    build_kinetic_shells()
    build_armor_plates()

    header = build_header()
    hud = build_hud_panel()

    # Whole-card clickable 4-state LoL cards!
    card_silver = build_lol_card_states(
        "hex_card_silver",
        border_stops=[(0.0, (242, 248, 255)), (0.45, (138, 170, 202)), (1.0, (214, 232, 248))],
        body_stops=[
            (0.0, (44, 64, 92, 244)),
            (0.45, (22, 35, 54, 246)),
            (1.0, (11, 18, 30, 250)),
        ],
        glow_color=(178, 216, 248),
        ring_color=(218, 236, 252, 245),
        jewel_color=(240, 250, 255, 252),
    )
    card_gold = build_lol_card_states(
        "hex_card_gold",
        border_stops=[(0.0, (255, 244, 184)), (0.5, (218, 152, 38)), (1.0, (255, 224, 122))],
        body_stops=[
            (0.0, (86, 60, 18, 246)),
            (0.45, (44, 30, 12, 248)),
            (1.0, (18, 13, 7, 252)),
        ],
        glow_color=(250, 198, 76),
        ring_color=(252, 214, 116, 248),
        jewel_color=(255, 244, 180, 254),
    )
    card_prism = build_lol_card_states(
        "hex_card_prism",
        border_stops=[
            (0.0, (108, 248, 255)),
            (0.35, (190, 132, 255)),
            (0.70, (255, 116, 216)),
            (1.0, (132, 250, 255)),
        ],
        body_stops=[
            (0.0, (44, 50, 114, 246)),
            (0.48, (56, 24, 86, 248)),
            (1.0, (16, 10, 34, 252)),
        ],
        glow_color=(204, 138, 255),
        ring_color=(152, 246, 255, 248),
        jewel_color=(172, 252, 255, 255),
        prismatic=True,
    )

    # 15 distinct vector-painted Hextech emblems
    emblem_specs = [
        ("econ", (246, 196, 72), (255, 234, 144)),
        ("offense", (255, 106, 70), (255, 206, 88)),
        ("defense", (92, 188, 255), (178, 238, 255)),
        ("tactics", (76, 238, 255), (198, 136, 255)),
        ("swarm", (192, 106, 255), (255, 112, 198)),
        ("crit", (255, 122, 82), (255, 236, 152)),
        ("air", (96, 224, 255), (225, 250, 255)),
        ("psychic", (198, 96, 255), (255, 132, 232)),
        ("prism", (86, 242, 255), (255, 198, 104)),
        ("dice", (62, 216, 238), (255, 232, 138)),
        ("tech", (82, 232, 182), (186, 255, 224)),
        ("veteran", (255, 208, 76), (255, 244, 186)),
        ("naval", (64, 198, 255), (186, 246, 255)),
        ("quest", (255, 212, 82), (142, 248, 255)),
        ("ally", (82, 238, 174), (192, 255, 224)),
    ]
    emblems: dict[str, Image.Image] = {}
    for stem, c1, c2 in emblem_specs:
        ico = build_emblem(f"hex_ico_{stem}.png", c1, c2, stem)
        emblems[stem] = ico
        save_png(ico.resize((34, 34), Image.Resampling.LANCZOS), f"hex_mini_{stem}.png")
        save_png(ico.resize((20, 20), Image.Resampling.LANCZOS), f"hex_micro_{stem}.png")

    # 50x50 pointy-top LoL hexagonal rune slots
    slot_empty = build_hex_slot("hex_slot_empty.png", (148, 126, 84), (80, 96, 120), (14, 22, 36), (8, 13, 22), empty=True)
    slot_silver = build_hex_slot("hex_slot_silver.png", (210, 232, 250), (170, 212, 246), (36, 54, 78), (14, 22, 36))
    slot_gold = build_hex_slot("hex_slot_gold.png", (250, 212, 114), (248, 192, 68), (78, 54, 18), (24, 16, 8))
    slot_prism = build_hex_slot("hex_slot_prism.png", (150, 244, 255), (206, 136, 255), (46, 36, 98), (18, 10, 38), prismatic=True)

    for stem, src_slot in [
        ("empty", slot_empty),
        ("silver", slot_silver),
        ("gold", slot_gold),
        ("prism", slot_prism),
    ]:
        save_png(src_slot.resize((28, 28), Image.Resampling.LANCZOS), f"hex_intel_slot_{stem}.png")
    build_intel_row_bg(
        "hex_intel_row.png",
        top_rgb=(13, 21, 36),
        bot_rgb=(8, 13, 24),
        border_rgb=(186, 152, 86),
        accent_rgb=(218, 178, 96),
    )
    build_intel_row_bg(
        "hex_intel_row_self.png",
        top_rgb=(18, 38, 56),
        bot_rgb=(10, 22, 36),
        border_rgb=(112, 228, 242),
        accent_rgb=(128, 244, 255),
        alpha_top=232,
        alpha_bot=242,
    )
    build_intel_row_bg(
        "hex_intel_row_ally.png",
        top_rgb=(14, 38, 34),
        bot_rgb=(9, 24, 22),
        border_rgb=(88, 212, 162),
        accent_rgb=(104, 238, 180),
        alpha_top=228,
        alpha_bot=238,
    )
    build_intel_row_bg(
        "hex_intel_row_defeated.png",
        top_rgb=(20, 22, 28),
        bot_rgb=(12, 14, 18),
        border_rgb=(96, 102, 114),
        accent_rgb=(112, 118, 132),
        alpha_top=188,
        alpha_bot=202,
    )
    build_debug_panel()

    # 304x114 tier-colored LoL hover tooltip panels
    build_tooltip_panel("hex_tooltip_empty.png", (184, 152, 88), (222, 184, 100), (14, 22, 36), (8, 12, 22))
    build_tooltip_panel("hex_tooltip_silver.png", (198, 224, 248), (220, 240, 255), (26, 40, 62), (11, 18, 28))
    build_tooltip_panel("hex_tooltip_gold.png", (246, 202, 98), (255, 226, 134), (56, 39, 14), (18, 12, 6))
    build_tooltip_panel("hex_tooltip_prism.png", (150, 244, 255), (190, 136, 255), (38, 28, 80), (14, 9, 28), prismatic=True)

    # Per-card Hextech Dice Reroll button (216x32, with 3D die icon)
    btn_reroll = build_button_states(
        "hex_btn_reroll", 216, 32, (20, 88, 112), (10, 46, 62), (112, 232, 248), with_dice=True
    )
    btn_ghost = build_button_states("hex_btn_ghost", 180, 30, (34, 42, 58), (16, 22, 34), (206, 172, 102))
    build_button_states("hex_btn_badge", 380, 28, (22, 50, 86), (10, 24, 46), (242, 202, 106), cut_px=6.0)
    build_button_states("hex_btn_hud", 328, 22, (24, 42, 68), (12, 22, 40), (208, 172, 98), cut_px=5.0)

    build_preview(
        header,
        [
            (card_silver[""], emblems["crit"]),
            (card_gold[""], emblems["air"]),
            (card_prism[".hover"], emblems["psychic"]),
        ],
        btn_reroll[""],
        btn_reroll[".hover"],
        btn_ghost[""],
        hud,
    )
    print("Generated LoL ARAM Mayhem-style Hextech UI assets (whole-card buttons, dice rerolls, 15 emblems, 6-slot hex HUD)!")


if __name__ == "__main__":
    main()
