#!/usr/bin/env python3
"""Generate LoL Arena / TFT-inspired Hextech Augment UI assets (32-bit RGBA PNG).

Rendered at 2x supersampling and Lanczos-downsampled for crisp bevels,
iridescent borders, glowing medallions and multi-state buttons.
"""

from __future__ import annotations

import math
from pathlib import Path
from PIL import Image, ImageDraw, ImageFilter

OUT_DIR = Path(__file__).resolve().parent.parent.parent / "Mods" / "Hextech"
PREVIEW_PATH = Path(__file__).resolve().parent / "ui_preview.png"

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


def lol_card_silhouette(x0: float, y0: float, x1: float, y1: float, cut: float, peak: float) -> list[tuple[float, float]]:
    """LoL Arena / TFT Hextech portrait card silhouette with a pointed top crown."""
    cx = (x0 + x1) * 0.5
    crown_half = s(44)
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
        a0 = math.radians(k * (360.0 / rays) - 5.5)
        a1 = math.radians(k * (360.0 / rays) + 5.5)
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


def add_holo_sheen(base: Image.Image, mask: Image.Image) -> None:
    """Subtle LoL Prismatic holographic diagonal crystal light bands."""
    w, h = base.size
    layer = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    draw = ImageDraw.Draw(layer)
    bands = [
        ((-s(40), s(110), s(180), -s(20)), (96, 245, 255, 32), int(s(22))),
        ((s(20), s(280), s(260), s(70)), (255, 118, 212, 26), int(s(26))),
        ((s(80), s(360), s(290), s(170)), (150, 128, 255, 28), int(s(20))),
    ]
    for (x0, y0, x1, y1), col, width in bands:
        draw.line([(x0, y0), (x1, y1)], fill=col, width=width)
    layer = layer.filter(ImageFilter.GaussianBlur(s(6)))
    clipped = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    clipped.paste(layer, (0, 0), mask)
    base.alpha_composite(clipped)


def save_downsampled(img: Image.Image, name: str) -> Image.Image:
    w, h = img.size
    out = img.resize((w // SS, h // SS), Image.Resampling.LANCZOS)
    out.save(OUT_DIR / name, format="PNG", optimize=True)
    return out


# ------------------------------------------------------------ Floating LoL Header

def build_header() -> Image.Image:
    W, H = 560, 48
    w, h = W * SS, H * SS
    canvas = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    cx, cy = w * 0.5, h * 0.5

    # Tapered horizontal dark-navy banner with soft edge fade
    px = canvas.load()
    for y in range(int(s(4)), h - int(s(4))):
        for x in range(w):
            dx = abs(x - cx) / (w * 0.5)
            fade = max(0.0, 1.0 - max(0.0, (dx - 0.55) / 0.45))
            a = int(205 * (fade ** 1.4))
            if a > 0:
                px[x, y] = (8, 14, 24, a)

    draw = ImageDraw.Draw(canvas)
    # LoL Hextech gold-bronze top & bottom accent hairlines + center diamond
    gold = (218, 178, 98, 225)
    soft = (200, 162, 92, 110)
    draw.line([(s(48), s(4)), (w - s(48), s(4))], fill=soft, width=int(s(1.2)))
    draw.line([(cx - s(130), s(4)), (cx + s(130), s(4))], fill=gold, width=int(s(2)))
    draw.line([(s(28), h - s(4)), (w - s(28), h - s(4))], fill=soft, width=int(s(1.4)))
    draw.line([(cx - s(160), h - s(4)), (cx + s(160), h - s(4))], fill=gold, width=int(s(2.2)))

    # Center diamond jewel on bottom rule
    dy = h - s(4)
    draw.polygon(
        [(cx, dy - s(4.5)), (cx + s(6), dy), (cx, dy + s(4.5)), (cx - s(6), dy)],
        fill=(255, 232, 165, 245),
        outline=(150, 110, 42, 235),
    )
    return save_downsampled(canvas, "hex_header.png")


# ------------------------------------------------------------ LoL Hextech Card

def build_lol_card(
    name: str,
    border_stops: list[tuple[float, tuple[int, int, int]]],
    body_stops: list[tuple[float, tuple[int, int, int, int]]],
    glow_color: tuple[int, int, int],
    ring_color: tuple[int, int, int, int],
    jewel_color: tuple[int, int, int, int],
    prismatic: bool = False,
) -> Image.Image:
    W, H = 256, 356
    w, h = W * SS, H * SS
    pad = int(s(10))
    cut = s(14)
    peak = s(12)

    canvas = Image.new("RGBA", (w, h), (0, 0, 0, 0))

    outer_pts = lol_card_silhouette(pad, pad, w - pad, h - pad, cut, peak)
    inner_pts = lol_card_silhouette(
        pad + s(3.8), pad + s(3.8), w - pad - s(3.8), h - pad - s(3.8), cut - s(1.8), peak - s(0.8)
    )

    # 1. Soft luminous outer sheen glow (like LoL augmentcard_sheenglow_*.png)
    aura_mask = Image.new("L", (w, h), 0)
    ImageDraw.Draw(aura_mask).polygon(outer_pts, fill=255)
    aura = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    aura.paste((*glow_color, 138 if prismatic else 92), (0, 0), aura_mask.filter(ImageFilter.GaussianBlur(s(7))))
    canvas.alpha_composite(aura)

    # Subtle dark drop shadow right behind frame for crisp separation over bright map terrain
    shadow = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    shadow.paste((0, 0, 0, 185), (0, int(s(3))), aura_mask.filter(ImageFilter.GaussianBlur(s(4))))
    canvas.alpha_composite(shadow)

    # 2. Rich jewel-toned card body
    body_mask = Image.new("L", (w, h), 0)
    ImageDraw.Draw(body_mask).polygon(inner_pts, fill=255)
    body_grad = make_vertical_gradient(w, h, body_stops)
    body = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    body.paste(body_grad, (0, 0), body_mask)
    canvas.alpha_composite(body)

    # 3. Medallion spotlight & sunburst inside card body (centered at y = 84px)
    mcx, mcy = w * 0.5, s(84)
    add_starburst(canvas, body_mask, mcx, mcy, s(128), glow_color, 44 if prismatic else 34, rays=12)
    add_radial_glow(canvas, mcx, mcy, s(106), s(94), glow_color, 118 if prismatic else 90, power=1.9)
    if prismatic:
        add_radial_glow(canvas, mcx - s(36), mcy - s(16), s(74), s(64), (78, 245, 255), 72, power=2.0)
        add_radial_glow(canvas, mcx + s(38), mcy + s(12), s(74), s(64), (255, 92, 205), 68, power=2.0)
        add_holo_sheen(canvas, body_mask)

    # 4. Ornate circular LoL medallion frame behind the icon
    draw = ImageDraw.Draw(canvas)
    for r, col, wid in [
        (s(43), (*glow_color, 78), int(s(1.2))),
        (s(38), ring_color, int(s(2.4))),
        (s(33), (*glow_color, 125), int(s(1.2))),
    ]:
        draw.ellipse([mcx - r, mcy - r, mcx + r, mcy + r], outline=col, width=wid)
    # Dark circular core under emblem so icon pops crisply
    cr = s(31.5)
    draw.ellipse([mcx - cr, mcy - cr, mcx + cr, mcy + cr], fill=(8, 12, 22, 215))
    # 4 cardinal filigree diamonds on medallion ring
    for ang in (0, 90, 180, 270):
        rad = math.radians(ang)
        px = mcx + math.cos(rad) * s(38.5)
        py = mcy + math.sin(rad) * s(38.5)
        d = s(3.8)
        draw.polygon([(px, py - d), (px + d, py), (px, py + d), (px - d, py)], fill=jewel_color)

    # 5. LoL ornate horizontal divider below title (y = 178px)
    div_y = s(178)
    draw.line([(pad + s(24), div_y), (w - pad - s(24), div_y)], fill=(*glow_color, 145), width=int(s(1.2)))
    draw.line([(w * 0.5 - s(52), div_y), (w * 0.5 + s(52), div_y)], fill=ring_color, width=int(s(1.8)))
    # Center filigree diamond jewel
    draw.polygon(
        [
            (w * 0.5, div_y - s(5.5)),
            (w * 0.5 + s(7), div_y),
            (w * 0.5, div_y + s(5.5)),
            (w * 0.5 - s(7), div_y),
        ],
        fill=jewel_color,
        outline=(20, 16, 12, 220),
    )

    # 6. Subtle recessed lore/description well (y = 210..278px)
    well = octagon_points(pad + s(16), s(212), w - pad - s(16), s(278), s(6))
    draw.polygon(well, fill=(4, 7, 14, 118), outline=(*glow_color, 55), width=int(s(1)))

    # 7. Sculpted metallic gradient outer border
    ring_mask = Image.new("L", (w, h), 0)
    rdraw = ImageDraw.Draw(ring_mask)
    rdraw.polygon(outer_pts, fill=255)
    rdraw.polygon(inner_pts, fill=0)
    bgrad = make_diagonal_gradient(w, h, border_stops, alpha=250)
    border_img = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    border_img.paste(bgrad, (0, 0), ring_mask)
    canvas.alpha_composite(border_img)

    # 8. Inner filigree trim + top crown jewel + bottom crest clasp
    draw = ImageDraw.Draw(canvas)
    filigree_pts = lol_card_silhouette(
        pad + s(7.5), pad + s(7.5), w - pad - s(7.5), h - pad - s(7.5), cut - s(3.5), peak - s(1.8)
    )
    draw.polygon(filigree_pts, outline=(*glow_color, 85), width=int(s(1.1)))

    # Top crown diamond gem
    cy_gem = pad + s(7.5)
    draw.polygon(
        [
            (w * 0.5, cy_gem - s(6.5)),
            (w * 0.5 + s(8.5), cy_gem),
            (w * 0.5, cy_gem + s(6.5)),
            (w * 0.5 - s(8.5), cy_gem),
        ],
        fill=jewel_color,
        outline=(15, 20, 30, 230),
    )

    # Bottom forged clasp bar
    by = h - pad - s(2)
    draw.polygon(
        [(w * 0.5 - s(34), by - s(3)), (w * 0.5 + s(34), by - s(3)), (w * 0.5 + s(26), by + s(2)), (w * 0.5 - s(26), by + s(2))],
        fill=ring_color,
    )

    return save_downsampled(canvas, name)


# ------------------------------------------------------------ Multi-state Buttons

def build_button_states(
    base_name: str,
    W: int,
    H: int,
    top_rgb: tuple[int, int, int],
    bot_rgb: tuple[int, int, int],
    border_rgb: tuple[int, int, int],
    cut_px: float = 7.0,
) -> dict[str, Image.Image]:
    results = {}
    configs = [
        ("", 1.0, 1.0, 238),
        (".hover", 1.26, 1.32, 250),
        (".pressed", 0.76, 0.88, 246),
        (".disabled", 0.45, 0.45, 145),
    ]
    for suffix, body_mul, border_mul, alpha in configs:
        w, h = W * SS, H * SS
        pad = int(s(2))
        cut = s(cut_px)
        canvas = Image.new("RGBA", (w, h), (0, 0, 0, 0))

        def scale_c(c: tuple[int, int, int], m: float) -> tuple[int, int, int]:
            return tuple(max(0, min(255, int(v * m))) for v in c)  # type: ignore[return-value]

        t_c = scale_c(top_rgb, body_mul)
        b_c = scale_c(bot_rgb, body_mul)
        br_c = scale_c(border_rgb, border_mul)
        if suffix == ".disabled":
            gt = int(sum(t_c) / 3)
            gb = int(sum(b_c) / 3)
            t_c = (gt, gt, gt)
            b_c = (gb, gb, gb)
            br_c = (92, 98, 108)

        pts = octagon_points(pad, pad, w - pad, h - pad, cut)
        mask = Image.new("L", (w, h), 0)
        ImageDraw.Draw(mask).polygon(pts, fill=255)

        grad = make_vertical_gradient(w, h, [(0.0, (*t_c, alpha)), (1.0, (*b_c, alpha))])
        body = Image.new("RGBA", (w, h), (0, 0, 0, 0))
        body.paste(grad, (0, 0), mask)
        canvas.alpha_composite(body)

        if suffix == ".hover":
            add_radial_glow(canvas, w * 0.5, h * 0.38, w * 0.48, h * 0.72, br_c, 88)

        draw = ImageDraw.Draw(canvas)
        draw.line(
            [(pad + cut, pad + s(2)), (w - pad - cut, pad + s(2))],
            fill=(255, 255, 255, 105 if suffix != ".pressed" else 30),
            width=int(s(1.2)),
        )
        draw.polygon(pts, outline=(*br_c, 240 if suffix != ".disabled" else 125), width=int(s(2.0)))
        # LoL Hextech side diamond studs
        for sx in (pad + s(6.5), w - pad - s(6.5)):
            sy = h * 0.5
            d = s(3.0)
            draw.polygon([(sx, sy - d), (sx + d, sy), (sx, sy + d), (sx - d, sy)], fill=(*br_c, 225))

        results[suffix] = save_downsampled(canvas, f"{base_name}{suffix}.png")
    return results


# ------------------------------------------------------------ Archetype Emblems

def build_emblem(name: str, primary: tuple[int, int, int], secondary: tuple[int, int, int], kind: str) -> Image.Image:
    W, H = 52, 52
    w, h = W * SS, H * SS
    cx, cy = w * 0.5, h * 0.5
    canvas = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    add_radial_glow(canvas, cx, cy, s(23), s(23), primary, 95)
    draw = ImageDraw.Draw(canvas)

    if kind == "econ":
        pts = [(cx, cy - s(17)), (cx + s(13), cy - s(3)), (cx, cy + s(17)), (cx - s(13), cy - s(3))]
        draw.polygon(pts, fill=(*primary, 238), outline=(255, 250, 228, 250), width=int(s(1.8)))
        inner = [(cx, cy - s(9.5)), (cx + s(6.5), cy - s(2)), (cx, cy + s(9.5)), (cx - s(6.5), cy - s(2))]
        draw.polygon(inner, fill=(*secondary, 245))
        draw.line([(cx, cy - s(17)), (cx, cy + s(17))], fill=(255, 255, 255, 175), width=int(s(1.2)))
    elif kind == "offense":
        r = s(15)
        draw.ellipse([cx - r, cy - r, cx + r, cy + r], outline=(*primary, 240), width=int(s(2.4)))
        for ang in (0, 90, 180, 270):
            rad = math.radians(ang)
            draw.line(
                [
                    (cx + math.cos(rad) * s(11), cy + math.sin(rad) * s(11)),
                    (cx + math.cos(rad) * s(20), cy + math.sin(rad) * s(20)),
                ],
                fill=(*secondary, 248),
                width=int(s(2.4)),
            )
        bolt = [
            (cx + s(2), cy - s(13)),
            (cx - s(6.5), cy + s(1)),
            (cx + s(1), cy + s(1)),
            (cx - s(2), cy + s(13)),
            (cx + s(7.5), cy - s(1)),
            (cx, cy - s(1)),
        ]
        draw.polygon(bolt, fill=(255, 248, 208, 250), outline=(*primary, 255))
    elif kind == "defense":
        shield = [
            (cx, cy - s(17)),
            (cx + s(15), cy - s(10.5)),
            (cx + s(13), cy + s(5)),
            (cx, cy + s(18)),
            (cx - s(13), cy + s(5)),
            (cx - s(15), cy - s(10.5)),
        ]
        draw.polygon(shield, fill=(*primary, 225), outline=(238, 250, 255, 250), width=int(s(2.0)))
        core = [(cx, cy - s(7.5)), (cx + s(6.5), cy), (cx, cy + s(8.5)), (cx - s(6.5), cy)]
        draw.polygon(core, fill=(*secondary, 248))
    elif kind == "tactics":
        for r, al in [(s(17), 220), (s(10.5), 245)]:
            draw.ellipse([cx - r, cy - r, cx + r, cy + r], outline=(*primary, al), width=int(s(2.1)))
        chev1 = [(cx - s(9.5), cy - s(4)), (cx, cy - s(13)), (cx + s(9.5), cy - s(4)), (cx, cy - s(8.5))]
        chev2 = [(cx - s(9.5), cy + s(4.5)), (cx, cy - s(4.5)), (cx + s(9.5), cy + s(4.5)), (cx, cy)]
        draw.polygon(chev1, fill=(*secondary, 248))
        draw.polygon(chev2, fill=(242, 253, 255, 245))
    else:
        r = s(16)
        draw.ellipse([cx - r, cy - r, cx + r, cy + r], outline=(*primary, 185), width=int(s(1.7)))
        for ox, oy, rad in [(0, -s(8.5), s(6.8)), (-s(8.5), s(6.2), s(6.8)), (s(8.5), s(6.2), s(6.8))]:
            pts = [
                (cx + ox, cy + oy - rad),
                (cx + ox + rad, cy + oy),
                (cx + ox, cy + oy + rad),
                (cx + ox - rad, cy + oy),
            ]
            draw.polygon(pts, fill=(*secondary, 240), outline=(255, 248, 255, 238), width=int(s(1.4)))

    return save_downsampled(canvas, name)


# ------------------------------------------------------------ Compact HUD Panel

def build_hud_panel() -> Image.Image:
    W, H = 218, 128
    w, h = W * SS, H * SS
    pad = int(s(3))
    cut = s(10)
    canvas = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    pts = octagon_points(pad, pad, w - pad, h - pad, cut)
    mask = Image.new("L", (w, h), 0)
    ImageDraw.Draw(mask).polygon(pts, fill=255)

    grad = make_vertical_gradient(w, h, [(0.0, (12, 20, 34, 212)), (1.0, (7, 12, 22, 226))])
    body = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    body.paste(grad, (0, 0), mask)
    canvas.alpha_composite(body)

    draw = ImageDraw.Draw(canvas)
    draw.polygon(pts, outline=(196, 160, 88, 195), width=int(s(1.7)))
    draw.rectangle([pad + cut, pad, w - pad - cut, pad + s(3)], fill=(238, 196, 102, 232))
    return save_downsampled(canvas, "hex_hud_panel.png")


def build_slot_medallion(
    name: str,
    rim_rgb: tuple[int, int, int],
    glow_rgb: tuple[int, int, int],
    fill_top: tuple[int, int, int],
    fill_bot: tuple[int, int, int],
    empty: bool = False,
    prismatic: bool = False,
) -> Image.Image:
    W, H = 54, 54
    w, h = W * SS, H * SS
    cx, cy = w * 0.5, h * 0.5
    canvas = Image.new("RGBA", (w, h), (0, 0, 0, 0))

    if not empty:
        add_radial_glow(canvas, cx, cy, s(25), s(25), glow_rgb, 115)

    # Outer octagonal-circle Hextech medallion socket
    r_out = s(22.5)
    r_in = s(19.5)
    mask = Image.new("L", (w, h), 0)
    ImageDraw.Draw(mask).ellipse([cx - r_in, cy - r_in, cx + r_in, cy + r_in], fill=255)
    grad = make_vertical_gradient(w, h, [(0.0, (*fill_top, 232)), (1.0, (*fill_bot, 244))])
    inner = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    inner.paste(grad, (0, 0), mask)
    canvas.alpha_composite(inner)

    draw = ImageDraw.Draw(canvas)
    if prismatic:
        # Iridescent multi-stop ring (cyan -> violet -> magenta)
        ring_mask = Image.new("L", (w, h), 0)
        rm = ImageDraw.Draw(ring_mask)
        rm.ellipse([cx - r_out, cy - r_out, cx + r_out, cy + r_out], fill=255)
        rm.ellipse([cx - r_in, cy - r_in, cx + r_in, cy + r_in], fill=0)
        pgrad = make_vertical_gradient(
            w,
            h,
            [
                (0.0, (112, 248, 255, 252)),
                (0.45, (192, 132, 255, 252)),
                (1.0, (255, 118, 214, 252)),
            ],
        )
        ring = Image.new("RGBA", (w, h), (0, 0, 0, 0))
        ring.paste(pgrad, (0, 0), ring_mask)
        canvas.alpha_composite(ring)
    else:
        draw.ellipse(
            [cx - r_out, cy - r_out, cx + r_out, cy + r_out],
            outline=(*rim_rgb, 145 if empty else 245),
            width=int(s(2.6 if not empty else 1.8)),
        )

    # Subtle inner filigree circle + top/bottom cardinal diamond pips
    r_fil = s(17.5)
    draw.ellipse(
        [cx - r_fil, cy - r_fil, cx + r_fil, cy + r_fil],
        outline=(*rim_rgb, 55 if empty else 105),
        width=int(s(1.0)),
    )
    if empty:
        # Hollow center diamond for empty/pending slot
        d = s(6.5)
        draw.polygon(
            [(cx, cy - d), (cx + d, cy), (cx, cy + d), (cx - d, cy)],
            outline=(*rim_rgb, 110),
            width=int(s(1.4)),
        )
    else:
        for dy in (-r_out, r_out):
            d = s(3.0)
            draw.polygon(
                [(cx, cy + dy - d), (cx + d, cy + dy), (cx, cy + dy + d), (cx - d, cy + dy)],
                fill=(*rim_rgb, 245),
                outline=(12, 16, 26, 220),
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
    W, H = 296, 112
    w, h = W * SS, H * SS
    pad = int(s(3))
    cut = s(10)
    canvas = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    pts = octagon_points(pad, pad, w - pad, h - pad, cut)
    mask = Image.new("L", (w, h), 0)
    ImageDraw.Draw(mask).polygon(pts, fill=255)

    grad = make_vertical_gradient(w, h, [(0.0, (*top_rgb, 236)), (1.0, (*bot_rgb, 246))])
    body = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    body.paste(grad, (0, 0), mask)
    canvas.alpha_composite(body)

    add_radial_glow(canvas, w * 0.16, h * 0.18, w * 0.35, h * 0.55, accent_rgb, 55)

    draw = ImageDraw.Draw(canvas)
    if prismatic:
        bmask = Image.new("L", (w, h), 0)
        ImageDraw.Draw(bmask).polygon(pts, outline=255, width=int(s(2.6)))
        bgrad = make_vertical_gradient(
            w,
            h,
            [
                (0.0, (112, 248, 255, 250)),
                (0.5, (192, 132, 255, 250)),
                (1.0, (255, 118, 214, 250)),
            ],
        )
        border = Image.new("RGBA", (w, h), (0, 0, 0, 0))
        border.paste(bgrad, (0, 0), bmask)
        canvas.alpha_composite(border)
    else:
        draw.polygon(pts, outline=(*border_rgb, 230), width=int(s(2.0)))

    # Top glowing tier bar + subtle divider under header
    draw.rectangle([pad + cut, pad, w - pad - cut, pad + s(3.2)], fill=(*accent_rgb, 242))
    draw.line(
        [(pad + s(12), s(52)), (w - pad - s(12), s(52))],
        fill=(*border_rgb, 95),
        width=int(s(1.1)),
    )
    return save_downsampled(canvas, name)


def build_intel_row_bg() -> Image.Image:
    W, H = 218, 36
    w, h = W * SS, H * SS
    pad = int(s(2))
    cut = s(6)
    canvas = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    pts = octagon_points(pad, pad, w - pad, h - pad, cut)
    mask = Image.new("L", (w, h), 0)
    ImageDraw.Draw(mask).polygon(pts, fill=255)

    grad = make_vertical_gradient(w, h, [(0.0, (13, 21, 36, 216)), (1.0, (8, 13, 24, 228))])
    body = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    body.paste(grad, (0, 0), mask)
    canvas.alpha_composite(body)

    draw = ImageDraw.Draw(canvas)
    draw.polygon(pts, outline=(182, 148, 84, 175), width=int(s(1.4)))
    # Subtle left bronze-gold accent bar
    draw.rectangle([pad + s(2), pad + cut, pad + s(4.5), h - pad - cut], fill=(224, 184, 98, 210))
    return save_downsampled(canvas, "hex_intel_row.png")


def build_preview(
    header: Image.Image,
    cards: list[tuple[Image.Image, Image.Image, Image.Image]],
    reroll: Image.Image,
    ghost: Image.Image,
    badge: Image.Image,
    hud: Image.Image,
) -> None:
    pw, ph = 1160, 620
    bg = make_vertical_gradient(pw, ph, [(0.0, (30, 42, 34, 255)), (1.0, (18, 26, 22, 255))])
    bg.alpha_composite(badge, ((pw - badge.width) // 2, 14))
    hud_x = pw - hud.width - 16
    hud_y = 14
    bg.alpha_composite(hud, (hud_x, hud_y))

    # Composite 3 medallions + sample prismatic hover tooltip beside the HUD
    tip = Image.open(OUT_DIR / "hex_tooltip_prism.png").convert("RGBA")
    bg.alpha_composite(tip, (hud_x - tip.width - 8, hud_y + 8))
    for i, (slot_f, mini_f) in enumerate([
        ("hex_slot_silver.png", "hex_mini_econ.png"),
        ("hex_slot_gold.png", "hex_mini_defense.png"),
        ("hex_slot_prism.png", "hex_mini_tactics.png"),
    ]):
        sx = hud_x + 14 + i * (54 + 14)
        sy = hud_y + 34
        bg.alpha_composite(Image.open(OUT_DIR / slot_f).convert("RGBA"), (sx, sy))
        bg.alpha_composite(Image.open(OUT_DIR / mini_f).convert("RGBA"), (sx + 9, sy + 9))
    bg.alpha_composite(Image.open(OUT_DIR / "hex_btn_hud.png").convert("RGBA"), (hud_x + 14, hud_y + 96))

    # Composite 2 sample All-Players Intel icon rows below HUD
    row_bg = Image.open(OUT_DIR / "hex_intel_row.png").convert("RGBA")
    for r, row_slots in enumerate([
        [("hex_intel_slot_silver.png", "hex_micro_econ.png"), ("hex_intel_slot_gold.png", "hex_micro_defense.png"), ("hex_intel_slot_prism.png", "hex_micro_tactics.png")],
        [("hex_intel_slot_silver.png", "hex_micro_offense.png"), ("hex_intel_slot_gold.png", "hex_micro_swarm.png"), ("hex_intel_slot_empty.png", None)],
    ]):
        ry = hud_y + 134 + r * 38
        bg.alpha_composite(row_bg, (hud_x, ry))
        for s_idx, (sf, mf) in enumerate(row_slots):
            sx = hud_x + 218 - 14 - 30 - (2 - s_idx) * 40
            bg.alpha_composite(Image.open(OUT_DIR / sf).convert("RGBA"), (sx, ry + 3))
            if mf:
                bg.alpha_composite(Image.open(OUT_DIR / mf).convert("RGBA"), (sx + 4, ry + 7))

    cx_mid = pw // 2
    cy_mid = ph // 2 + 12

    bg.alpha_composite(header, (cx_mid - header.width // 2, cy_mid - 222 - header.height // 2))

    for idx, (card, ico, btn) in enumerate(cards):
        cx = cx_mid + (idx - 1) * 276
        cy = cy_mid - 4
        bg.alpha_composite(card, (cx - card.width // 2, cy - card.height // 2))
        bg.alpha_composite(ico, (cx - ico.width // 2, cy - 94 - ico.height // 2))
        bg.alpha_composite(btn, (cx - btn.width // 2, cy + 132 - btn.height // 2))

    bg.alpha_composite(reroll, (cx_mid - 110 - reroll.width // 2, cy_mid + 206 - reroll.height // 2))
    bg.alpha_composite(ghost, (cx_mid + 106 - ghost.width // 2, cy_mid + 206 - ghost.height // 2))
    bg.save(PREVIEW_PATH, format="PNG")


def main() -> None:
    OUT_DIR.mkdir(parents=True, exist_ok=True)

    header = build_header()
    hud = build_hud_panel()

    card_silver = build_lol_card(
        "hex_card_silver.png",
        border_stops=[(0.0, (238, 246, 255)), (0.45, (132, 162, 192)), (1.0, (206, 224, 240))],
        body_stops=[
            (0.0, (44, 62, 86, 242)),
            (0.45, (23, 35, 52, 244)),
            (1.0, (12, 18, 28, 248)),
        ],
        glow_color=(178, 214, 246),
        ring_color=(212, 232, 248, 240),
        jewel_color=(236, 248, 255, 250),
    )
    card_gold = build_lol_card(
        "hex_card_gold.png",
        border_stops=[(0.0, (255, 242, 178)), (0.5, (214, 148, 36)), (1.0, (255, 220, 118))],
        body_stops=[
            (0.0, (82, 58, 18, 244)),
            (0.45, (42, 30, 12, 246)),
            (1.0, (18, 13, 7, 250)),
        ],
        glow_color=(248, 194, 72),
        ring_color=(248, 210, 112, 245),
        jewel_color=(255, 240, 172, 252),
    )
    card_prism = build_lol_card(
        "hex_card_prism.png",
        border_stops=[
            (0.0, (108, 246, 255)),
            (0.35, (186, 130, 255)),
            (0.70, (255, 114, 214)),
            (1.0, (132, 248, 255)),
        ],
        body_stops=[
            (0.0, (44, 48, 108, 244)),
            (0.48, (54, 24, 82, 246)),
            (1.0, (16, 10, 32, 250)),
        ],
        glow_color=(200, 136, 255),
        ring_color=(148, 242, 255, 245),
        jewel_color=(165, 250, 255, 255),
        prismatic=True,
    )

    ico_econ = build_emblem("hex_ico_econ.png", (245, 195, 72), (255, 232, 140), "econ")
    ico_offense = build_emblem("hex_ico_offense.png", (255, 108, 72), (255, 204, 88), "offense")
    ico_defense = build_emblem("hex_ico_defense.png", (92, 188, 255), (175, 235, 255), "defense")
    ico_tactics = build_emblem("hex_ico_tactics.png", (76, 236, 255), (195, 135, 255), "tactics")
    ico_swarm = build_emblem("hex_ico_swarm.png", (190, 105, 255), (255, 110, 195), "swarm")

    # 36x36 mini emblems (HUD medallions) & 22x22 micro emblems (Intel rows)
    for stem, src_img in [
        ("econ", ico_econ),
        ("offense", ico_offense),
        ("defense", ico_defense),
        ("tactics", ico_tactics),
        ("swarm", ico_swarm),
    ]:
        src_img.resize((36, 36), Image.Resampling.LANCZOS).save(
            OUT_DIR / f"hex_mini_{stem}.png", format="PNG", optimize=True
        )
        src_img.resize((22, 22), Image.Resampling.LANCZOS).save(
            OUT_DIR / f"hex_micro_{stem}.png", format="PNG", optimize=True
        )

    # 54x54 circular tier-rimmed HUD slot medallions
    slot_empty = build_slot_medallion(
        "hex_slot_empty.png", (142, 122, 82), (80, 96, 120), (14, 22, 36), (8, 13, 22), empty=True
    )
    slot_silver = build_slot_medallion(
        "hex_slot_silver.png", (206, 228, 248), (170, 212, 246), (36, 54, 78), (14, 22, 36)
    )
    slot_gold = build_slot_medallion(
        "hex_slot_gold.png", (248, 210, 112), (248, 192, 68), (76, 54, 18), (24, 16, 8)
    )
    slot_prism = build_slot_medallion(
        "hex_slot_prism.png",
        (148, 242, 255),
        (206, 136, 255),
        (46, 36, 98),
        (18, 10, 38),
        prismatic=True,
    )

    # 30x30 mini medallions & row strip for All-Players Intel board
    for stem, src_slot in [
        ("empty", slot_empty),
        ("silver", slot_silver),
        ("gold", slot_gold),
        ("prism", slot_prism),
    ]:
        src_slot.resize((30, 30), Image.Resampling.LANCZOS).save(
            OUT_DIR / f"hex_intel_slot_{stem}.png", format="PNG", optimize=True
        )
    build_intel_row_bg()

    # 296x112 tier-colored hover tooltip panels
    build_tooltip_panel(
        "hex_tooltip_empty.png", (180, 148, 86), (218, 180, 98), (14, 22, 36), (8, 12, 22)
    )
    build_tooltip_panel(
        "hex_tooltip_silver.png", (196, 222, 246), (218, 238, 255), (26, 40, 60), (11, 18, 28)
    )
    build_tooltip_panel(
        "hex_tooltip_gold.png", (244, 200, 96), (255, 224, 132), (54, 38, 14), (18, 12, 6)
    )
    build_tooltip_panel(
        "hex_tooltip_prism.png",
        (148, 242, 255),
        (188, 134, 255),
        (38, 28, 78),
        (14, 9, 28),
        prismatic=True,
    )

    btn_silver = build_button_states("hex_btn_silver", 204, 32, (56, 82, 112), (26, 40, 60), (195, 222, 246))
    btn_gold = build_button_states("hex_btn_gold", 204, 32, (148, 104, 28), (82, 52, 12), (252, 218, 122))
    btn_prism = build_button_states("hex_btn_prism", 204, 32, (106, 48, 152), (48, 24, 92), (132, 244, 255))

    btn_reroll = build_button_states("hex_btn_reroll", 204, 32, (24, 92, 114), (12, 50, 66), (112, 228, 246))
    btn_ghost = build_button_states("hex_btn_ghost", 172, 32, (42, 48, 62), (22, 26, 36), (192, 164, 102))
    btn_badge = build_button_states("hex_btn_badge", 408, 28, (24, 52, 88), (12, 26, 48), (238, 198, 104), cut_px=6.0)
    build_button_states("hex_btn_hud", 190, 22, (26, 44, 70), (14, 24, 42), (206, 170, 96), cut_px=5.0)
    _ = (slot_empty, slot_silver, slot_gold, slot_prism)

    build_preview(
        header,
        [
            (card_silver, ico_econ, btn_silver[""]),
            (card_gold, ico_offense, btn_gold[""]),
            (card_prism, ico_tactics, btn_prism[""]),
        ],
        btn_reroll[""],
        btn_ghost[""],
        btn_badge[""],
        hud,
    )
    print("Generated LoL Arena-style Hextech UI assets!")


if __name__ == "__main__":
    main()
