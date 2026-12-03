#!/usr/bin/env python3
"""Generate clean-room Push2Text desktop icons and Windows installer bitmaps.

Outputs under apps/desktop/src-tauri/icons/:
  - icon.svg
  - 32x32.png, 64x64.png, 128x128.png, 128x128@2x.png, icon.png (512x512)
  - icon.ico (16, 24, 32, 48, 64, 128 as 32-bit BGRA DIB/BMP + AND mask; 256 as PNG)
  - icon.icns (macOS HIG padded squircle with soft shadow)
  - nsis-header.bmp (150x57, 24-bit RGB)
  - nsis-sidebar.bmp (164x314, 24-bit RGB)
  - wix-banner.bmp (493x58, 24-bit RGB)
  - wix-dialog.bmp (493x312, 24-bit RGB)
"""

from __future__ import annotations

import io
import os
import struct
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFilter, ImageFont

ROOT_DIR = Path(__file__).resolve().parent.parent
ICONS_DIR = ROOT_DIR / "apps" / "desktop" / "src-tauri" / "icons"

FONT_BOLD_CANDIDATES = [
    "/usr/share/fonts/truetype/noto/NotoSans-Bold.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
]
FONT_REG_CANDIDATES = [
    "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
]


def pick_font(candidates: list[str], size: int) -> ImageFont.FreeTypeFont:
    for path in candidates:
        if os.path.exists(path):
            return ImageFont.truetype(path, size)
    return ImageFont.load_default()


def sdf_capsule(
    px: np.ndarray,
    py: np.ndarray,
    ax: float,
    ay: float,
    bx: float,
    by: float,
    radius: float,
) -> np.ndarray:
    """Exact Euclidean SDF for a rounded capsule segment in canonical coordinates."""
    vx = bx - ax
    vy = by - ay
    wx = px - ax
    wy = py - ay
    vv = vx * vx + vy * vy
    if vv <= 1e-12:
        return np.hypot(wx, wy) - radius
    t = np.clip((wx * vx + wy * vy) / vv, 0.0, 1.0)
    dx = wx - t * vx
    dy = wy - t * vy
    return np.hypot(dx, dy) - radius


def sdf_squircle(
    px: np.ndarray,
    py: np.ndarray,
    cx: float,
    cy: float,
    half_size: float,
    power: float = 4.6,
) -> np.ndarray:
    """Gradient-normalized SDF for a continuous superellipse squircle."""
    nx = np.abs(px - cx) / half_size
    ny = np.abs(py - cy) / half_size
    # Avoid 0^0 warnings while keeping exact values near axes.
    nx_safe = np.maximum(nx, 1e-9)
    ny_safe = np.maximum(ny, 1e-9)
    s = np.power(nx_safe, power) + np.power(ny_safe, power)
    val = np.power(s, 1.0 / power)
    grad = np.power(val, 1.0 - power) * np.sqrt(
        np.power(nx_safe, 2.0 * power - 2.0) + np.power(ny_safe, 2.0 * power - 2.0)
    )
    grad = np.maximum(grad, 1e-6)
    return (val - 1.0) * half_size / grad


def alpha_over(dst: np.ndarray, src: np.ndarray, mask: np.ndarray) -> np.ndarray:
    """Composite linear RGB `src` over `dst` using coverage `mask` (H, W, 1)."""
    return dst * (1.0 - mask) + src * mask


def render_icon_rgba(
    out_size: int,
    *,
    squircle_half: float = 472.0,
    macos_shadow: bool = False,
) -> Image.Image:
    """Render Push2Text icon directly via 4x analytical SDF supersampling."""
    ss = max(out_size * 4, 256)
    scale = ss / 1024.0

    # Pixel centers in canonical 1024x1024 coordinates.
    coords = (np.arange(ss, dtype=np.float32) + 0.5) * (1024.0 / ss)
    px = coords[None, :]
    py = coords[:, None]

    # Shift glyph/background slightly if squircle is smaller (e.g. macOS HIG 824/1024).
    glyph_scale = squircle_half / 472.0
    gx = 512.0 + (px - 512.0) / glyph_scale
    gy = 512.0 + (py - 512.0) / glyph_scale

    # --- Squircle background ---
    d_sq_canon = sdf_squircle(px, py, 512.0, 512.0, squircle_half, power=4.6)
    d_sq_px = d_sq_canon * scale
    sq_alpha = np.clip(0.5 - d_sq_px, 0.0, 1.0)

    # Diagonal navy gradient: #163564 -> #0E2346 -> #08142B
    t_diag = np.clip(
        ((px - 512.0) + (py - 512.0)) / (2.0 * squircle_half) * 0.5 + 0.5, 0.0, 1.0
    )
    c_tl = np.array([22.0, 53.0, 100.0], dtype=np.float32)
    c_mid = np.array([14.0, 35.0, 70.0], dtype=np.float32)
    c_br = np.array([8.0, 20.0, 43.0], dtype=np.float32)
    bg_rgb = np.where(
        t_diag[..., None] < 0.5,
        c_tl + (c_mid - c_tl) * (t_diag[..., None] * 2.0),
        c_mid + (c_br - c_mid) * ((t_diag[..., None] - 0.5) * 2.0),
    )

    # Top-left soft sky glow (#2A62A8, max 0.22)
    glow_cx = 512.0 - 0.45 * squircle_half
    glow_cy = 512.0 - 0.45 * squircle_half
    glow_r = np.clip(
        np.hypot(px - glow_cx, py - glow_cy) / (0.95 * squircle_half), 0.0, 1.0
    )
    glow_a = 0.22 * np.square(1.0 - np.square(glow_r))
    bg_rgb = alpha_over(
        bg_rgb, np.array([42.0, 98.0, 168.0], dtype=np.float32), glow_a[..., None]
    )

    # Crisp 1.5px inner rim highlight along inside edge of squircle (for >= 48px)
    if out_size >= 48:
        rim_dist_px = -d_sq_canon * scale
        rim_band = np.exp(-np.square((rim_dist_px - 1.2) / 1.4))
        rim_fade = 0.16 * (1.0 - 0.72 * t_diag)
        rim_a = np.where(d_sq_canon < 0.0, rim_band * rim_fade, 0.0)
        bg_rgb = alpha_over(
            bg_rgb, np.array([125.0, 211.0, 252.0], dtype=np.float32), rim_a[..., None]
        )

    # --- Foreground Glyph: Variant 2 (Soundwave -> Text Lines) ---
    # Slightly bolder stroke on tiny tray sizes so bars & gaps stay crisp.
    r = (43.0 if out_size <= 24 else 40.0)
    r_mid = 64.0
    bend_cx = 492.0
    bend_cy = 614.0
    stem_x = bend_cx - r_mid  # 428.0
    bottom_y = bend_cy + r_mid  # 678.0

    # Voice bars (sky blue)
    d_bar1 = sdf_capsule(gx, gy, 180.0, 524.0, 180.0, 646.0, r)
    d_bar2 = sdf_capsule(gx, gy, 304.0, 424.0, 304.0, 678.0, r)
    d_wave = np.minimum(d_bar1, d_bar2)

    # L-ligature (tall bar 3 bending 90 deg into bottom text line)
    d_stem = sdf_capsule(gx, gy, stem_x, 330.0, stem_x, bend_cy, r)
    d_horiz_bot = sdf_capsule(gx, gy, bend_cx, bottom_y, 824.0, bottom_y, r)
    dx_b = gx - bend_cx
    dy_b = gy - bend_cy
    d_arc = np.where(
        (dx_b <= 0.0) & (dy_b >= 0.0),
        np.abs(np.hypot(dx_b, dy_b) - r_mid) - r,
        1e6,
    )
    d_ligature = np.minimum(d_stem, np.minimum(d_horiz_bot, d_arc))

    # Top and middle horizontal text lines
    d_line_mid = sdf_capsule(gx, gy, 564.0, 540.0, 824.0, 540.0, r)
    d_line_top = sdf_capsule(gx, gy, 564.0, 402.0, 824.0, 402.0, r)
    d_text = np.minimum(d_ligature, np.minimum(d_line_mid, d_line_top))

    # Convert canonical glyph SDFs to pixel-space coverage
    glyph_px_scale = scale * glyph_scale
    wave_alpha = np.clip(0.5 - d_wave * glyph_px_scale, 0.0, 1.0)
    text_alpha = np.clip(0.5 - d_text * glyph_px_scale, 0.0, 1.0)

    # Subtle soft glyph drop shadow on >= 64px sizes
    if out_size >= 64:
        d_all = np.minimum(d_wave, d_text)
        shadow_shift_y = 7.0
        # Evaluate shifted glyph union cheaply by slicing array
        shift_px = max(1, int(round(shadow_shift_y * glyph_px_scale)))
        d_all_cov = np.clip(0.5 - d_all * glyph_px_scale, 0.0, 1.0)
        sh_arr = np.zeros_like(d_all_cov)
        sh_arr[shift_px:, :] = d_all_cov[:-shift_px, :]
        sh_img = Image.fromarray((sh_arr * 255.0).astype(np.uint8), mode="L").filter(
            ImageFilter.GaussianBlur(radius=max(1.0, 10.0 * glyph_px_scale))
        )
        sh_mask = (np.asarray(sh_img, dtype=np.float32) / 255.0) * 0.28
        bg_rgb = alpha_over(
            bg_rgb, np.array([2.0, 6.0, 23.0], dtype=np.float32), sh_mask[..., None]
        )

    # Sky-blue gradient on Bar 1 & Bar 2: #7DD3FC (top) -> #38BDF8 (bottom)
    t_wave = np.clip((gy - 384.0) / (718.0 - 384.0), 0.0, 1.0)
    wave_top = np.array([125.0, 211.0, 252.0], dtype=np.float32)
    wave_bot = np.array([56.0, 189.0, 248.0], dtype=np.float32)
    wave_rgb = wave_top + (wave_bot - wave_top) * t_wave[..., None]

    # Bright crisp white on L-ligature + text lines: #F8FAFC
    text_rgb = np.array([248.0, 250.0, 252.0], dtype=np.float32)

    fg_rgb = alpha_over(bg_rgb, wave_rgb, wave_alpha[..., None])
    fg_rgb = alpha_over(fg_rgb, text_rgb, text_alpha[..., None])

    # Assemble RGBA at supersampled resolution
    rgba_ss = np.zeros((ss, ss, 4), dtype=np.uint8)
    rgba_ss[..., :3] = np.clip(np.rint(fg_rgb), 0, 255).astype(np.uint8)
    rgba_ss[..., 3] = np.clip(np.rint(sq_alpha * 255.0), 0, 255).astype(np.uint8)

    # Optional macOS Dock drop shadow underneath the 824x824 squircle
    if macos_shadow and out_size >= 32:
        sh_base = Image.fromarray(rgba_ss[..., 3], mode="L")
        dy_px = max(1, int(round(16.0 * scale)))
        sh_shifted = Image.new("L", (ss, ss), 0)
        sh_shifted.paste(sh_base, (0, dy_px))
        sh_blurred = sh_shifted.filter(
            ImageFilter.GaussianBlur(radius=max(1.0, 22.0 * scale))
        )
        sh_alpha = (np.asarray(sh_blurred, dtype=np.float32) / 255.0) * 0.28
        shadow_layer = Image.new("RGBA", (ss, ss), (2, 6, 23, 0))
        shadow_arr = np.array(shadow_layer, dtype=np.uint8)
        shadow_arr[..., 3] = np.clip(np.rint(sh_alpha * 255.0), 0, 255).astype(np.uint8)
        composed = Image.alpha_composite(
            Image.fromarray(shadow_arr, mode="RGBA"),
            Image.fromarray(rgba_ss, mode="RGBA"),
        )
        return composed.resize((out_size, out_size), Image.Resampling.LANCZOS)

    img_ss = Image.fromarray(rgba_ss, mode="RGBA")
    return img_ss.resize((out_size, out_size), Image.Resampling.LANCZOS)


def squircle_svg_path(cx: float, cy: float, a: float, power: float = 4.6, steps: int = 160) -> str:
    """Generate a smooth closed SVG path for the superellipse squircle."""
    pts: list[str] = []
    for i in range(steps):
        theta = 2.0 * np.pi * i / steps
        ct = np.cos(theta)
        st = np.sin(theta)
        x = cx + a * np.sign(ct) * (abs(ct) ** (2.0 / power))
        y = cy + a * np.sign(st) * (abs(st) ** (2.0 / power))
        cmd = "M" if i == 0 else "L"
        pts.append(f"{cmd} {x:.2f} {y:.2f}")
    pts.append("Z")
    return " ".join(pts)


def write_icon_svg(path: Path) -> None:
    """Write clean-room vector SVG master matching the SDF geometry."""
    sq_path = squircle_svg_path(512.0, 512.0, 472.0, power=4.6)
    # L-ligature centerline path from (428, 330) down to (428, 614), arc to (492, 678), right to (824, 678)
    svg = f"""<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024" width="1024" height="1024">
  <defs>
    <linearGradient id="bgGrad" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0%" stop-color="#163564"/>
      <stop offset="50%" stop-color="#0E2346"/>
      <stop offset="100%" stop-color="#08142B"/>
    </linearGradient>
    <radialGradient id="topGlow" cx="0.28" cy="0.28" r="0.65">
      <stop offset="0%" stop-color="#2A62A8" stop-opacity="0.24"/>
      <stop offset="100%" stop-color="#2A62A8" stop-opacity="0"/>
    </radialGradient>
    <linearGradient id="waveGrad" x1="0" y1="384" x2="0" y2="718" gradientUnits="userSpaceOnUse">
      <stop offset="0%" stop-color="#7DD3FC"/>
      <stop offset="100%" stop-color="#38BDF8"/>
    </linearGradient>
    <linearGradient id="rimGrad" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0%" stop-color="#7DD3FC" stop-opacity="0.22"/>
      <stop offset="100%" stop-color="#7DD3FC" stop-opacity="0.04"/>
    </linearGradient>
  </defs>
  <path d="{sq_path}" fill="url(#bgGrad)"/>
  <path d="{sq_path}" fill="url(#topGlow)"/>
  <path d="{sq_path}" fill="none" stroke="url(#rimGrad)" stroke-width="3"/>
  <!-- Voice bars -->
  <line x1="180" y1="524" x2="180" y2="646" stroke="url(#waveGrad)" stroke-width="80" stroke-linecap="round"/>
  <line x1="304" y1="424" x2="304" y2="678" stroke="url(#waveGrad)" stroke-width="80" stroke-linecap="round"/>
  <!-- L-ligature: voice bar curving seamlessly into bottom text line -->
  <path d="M 428 330 L 428 614 A 64 64 0 0 0 492 678 L 824 678" fill="none" stroke="#F8FAFC" stroke-width="80" stroke-linecap="round" stroke-linejoin="round"/>
  <!-- Top and middle text lines -->
  <line x1="564" y1="402" x2="824" y2="402" stroke="#F8FAFC" stroke-width="80" stroke-linecap="round"/>
  <line x1="564" y1="540" x2="824" y2="540" stroke="#F8FAFC" stroke-width="80" stroke-linecap="round"/>
</svg>
"""
    path.write_text(svg, encoding="utf-8")


def encode_bmp_ico_frame(img: Image.Image) -> bytes:
    """Encode an RGBA image as a 32-bit BGRA DIB + 1-bit AND mask for Windows ICO."""
    rgba = np.array(img.convert("RGBA"), dtype=np.uint8)
    h, w, _ = rgba.shape

    # Bottom-up BGRA pixel data
    bottom_up = rgba[::-1, :, :]
    bgra = np.empty((h, w, 4), dtype=np.uint8)
    bgra[..., 0] = bottom_up[..., 2]  # B
    bgra[..., 1] = bottom_up[..., 1]  # G
    bgra[..., 2] = bottom_up[..., 0]  # R
    bgra[..., 3] = bottom_up[..., 3]  # A
    xor_bytes = bgra.tobytes()

    # Bottom-up 1-bit AND mask padded to 4-byte row stride (1 = transparent)
    row_stride = ((w + 31) // 32) * 4
    and_buf = bytearray(row_stride * h)
    alpha_bu = bottom_up[..., 3]
    for y in range(h):
        for x in range(w):
            if alpha_bu[y, x] == 0:
                byte_idx = y * row_stride + (x >> 3)
                and_buf[byte_idx] |= 0x80 >> (x & 7)

    header = struct.pack(
        "<IIIHHIIIIII",
        40,              # biSize
        w,               # biWidth
        h * 2,           # biHeight (XOR + AND)
        1,               # biPlanes
        32,              # biBitCount
        0,               # biCompression = BI_RGB
        len(xor_bytes),  # biSizeImage
        0,               # biXPelsPerMeter
        0,               # biYPelsPerMeter
        0,               # biClrUsed
        0,               # biClrImportant
    )
    return header + xor_bytes + bytes(and_buf)


def write_windows_ico(path: Path, frames: list[tuple[int, Image.Image, str]]) -> None:
    """Write a multi-resolution Windows ICO with BMP DIBs (<=128) and PNG (256)."""
    payloads: list[tuple[int, bytes]] = []
    for size, img, fmt in frames:
        if fmt == "png":
            buf = io.BytesIO()
            img.convert("RGBA").save(buf, format="PNG")
            payloads.append((size, buf.getvalue()))
        else:
            payloads.append((size, encode_bmp_ico_frame(img)))

    count = len(payloads)
    offset = 6 + count * 16
    dir_entries = bytearray()
    for size, data in payloads:
        w_byte = 0 if size >= 256 else size
        h_byte = 0 if size >= 256 else size
        dir_entries += struct.pack(
            "<BBBBHHII",
            w_byte,
            h_byte,
            0,          # color palette count
            0,          # reserved
            1,          # planes
            32,         # bpp
            len(data),
            offset,
        )
        offset += len(data)

    with open(path, "wb") as f:
        f.write(struct.pack("<HHH", 0, 1, count))
        f.write(dir_entries)
        for _, data in payloads:
            f.write(data)


def write_macos_icns(path: Path, chunks: list[tuple[bytes, Image.Image]]) -> None:
    """Write an Apple ICNS container with PNG-encoded chunks."""
    body = bytearray()
    for chunk_type, img in chunks:
        buf = io.BytesIO()
        img.convert("RGBA").save(buf, format="PNG")
        png_bytes = buf.getvalue()
        body += chunk_type + struct.pack(">I", 8 + len(png_bytes)) + png_bytes

    total_len = 8 + len(body)
    with open(path, "wb") as f:
        f.write(b"icns" + struct.pack(">I", total_len))
        f.write(body)


def save_bmp_24bit(img: Image.Image, path: Path) -> None:
    """Save image strictly as uncompressed 24-bit RGB Windows BMP."""
    img.convert("RGB").save(path, format="BMP")


def render_nsis_header(path: Path) -> Image.Image:
    """Render 150x57 NSIS MUI2 header bitmap on pure white background."""
    w, h = 150, 57
    ss = 4
    canvas = Image.new("RGB", (w * ss, h * ss), (255, 255, 255))

    # Crisp icon on the left
    icon_px = 38 * ss
    icon_img = render_icon_rgba(icon_px, squircle_half=472.0)
    icon_x = 12 * ss
    icon_y = ((h * ss) - icon_px) // 2
    canvas.paste(icon_img, (icon_x, icon_y), icon_img)

    draw = ImageDraw.Draw(canvas)
    font = pick_font(FONT_BOLD_CANDIDATES, 16 * ss)
    text_x = 57 * ss
    text_y = 14 * ss
    draw.text((text_x, text_y), "Push2Text", fill=(15, 23, 42), font=font)

    # Sky-blue accent bar cleanly tucked beneath the wordmark
    bbox = draw.textbbox((text_x, text_y), "Push2Text", font=font)
    bar_y1 = bbox[3] + 5 * ss
    bar_y2 = bar_y1 + int(2.5 * ss)
    draw.rounded_rectangle(
        [text_x, bar_y1, min(bbox[2], (w - 10) * ss), bar_y2],
        radius=ss,
        fill=(14, 165, 233),
    )

    out = canvas.resize((w, h), Image.Resampling.LANCZOS).convert("RGB")
    save_bmp_24bit(out, path)
    return out


def render_sidebar_image(w: int, h: int, path: Path) -> Image.Image:
    """Render branded dark-navy Windows installer sidebar (164x314 or 164x312)."""
    ss = 4
    sw, sh = w * ss, h * ss

    # Vertical dark-navy gradient (#0E2346 -> #08142B) + radial glow
    y_norm = np.linspace(0.0, 1.0, sh, dtype=np.float32)[:, None]
    x_norm = np.linspace(0.0, 1.0, sw, dtype=np.float32)[None, :]

    top_c = np.array([14.0, 35.0, 70.0], dtype=np.float32)
    bot_c = np.array([8.0, 20.0, 43.0], dtype=np.float32)
    bg = top_c + (bot_c - top_c) * y_norm[..., None]

    # Soft radial sky-blue glow behind icon (centered horizontally, y~0.30)
    dist_glow = np.hypot((x_norm - 0.5) * (w / h), (y_norm - 0.30))
    glow = 0.22 * np.square(np.clip(1.0 - dist_glow / 0.48, 0.0, 1.0))
    bg = alpha_over(bg, np.array([29.0, 78.0, 137.0], dtype=np.float32), glow[..., None])

    # Faint subtle diagonal wave lines near bottom
    for idx, base_y in enumerate([0.82, 0.86, 0.90]):
        wave_y = base_y + 0.025 * np.sin(x_norm * np.pi * 2.2 + idx * 0.9)
        line_dist = np.abs(y_norm - wave_y) * sh
        line_a = np.clip(1.0 - line_dist / (1.3 * ss), 0.0, 1.0) * 0.08
        bg = alpha_over(bg, np.array([56.0, 189.0, 248.0], dtype=np.float32), line_a[..., None])

    # Right 1px crisp border (#1E293B) separating dark sidebar from white pane
    bg[:, -ss:, :] = np.array([30.0, 41.0, 59.0], dtype=np.float32)

    canvas = Image.fromarray(np.clip(np.rint(bg), 0, 255).astype(np.uint8), mode="RGB").convert("RGBA")

    # Centered Push2Text squircle icon with soft drop shadow
    icon_px = 84 * ss
    icon_img = render_icon_rgba(icon_px, squircle_half=472.0)
    icon_x = (sw - icon_px) // 2
    icon_y = 46 * ss

    sh_mask = Image.new("L", (sw, sh), 0)
    sh_mask.paste(icon_img.split()[3], (icon_x, icon_y + 5 * ss))
    sh_mask = sh_mask.filter(ImageFilter.GaussianBlur(radius=8 * ss))
    sh_arr = np.zeros((sh, sw, 4), dtype=np.uint8)
    sh_arr[..., 0] = 2
    sh_arr[..., 1] = 6
    sh_arr[..., 2] = 23
    sh_arr[..., 3] = np.clip(np.rint(np.asarray(sh_mask, dtype=np.float32) * 0.45), 0, 255).astype(np.uint8)
    canvas = Image.alpha_composite(canvas, Image.fromarray(sh_arr, mode="RGBA"))
    canvas.paste(icon_img, (icon_x, icon_y), icon_img)

    draw = ImageDraw.Draw(canvas)

    # Bold white title
    font_title = pick_font(FONT_BOLD_CANDIDATES, 19 * ss)
    title = "Push2Text"
    tb = draw.textbbox((0, 0), title, font=font_title)
    tw = tb[2] - tb[0]
    tx = (sw - tw) // 2 - tb[0]
    ty = 148 * ss
    draw.text((tx, ty), title, fill=(248, 250, 252, 255), font=font_title)

    # Sky-blue accent divider
    div_w = 36 * ss
    div_x = (sw - div_w) // 2
    div_y = 181 * ss
    draw.rounded_rectangle(
        [div_x, div_y, div_x + div_w, div_y + 2 * ss],
        radius=ss,
        fill=(56, 189, 248, 255),
    )

    # Subtle slate tagline
    font_sub = pick_font(FONT_REG_CANDIDATES, 11 * ss)
    for idx, line in enumerate(["100% Offline", "Voice to Text"]):
        lb = draw.textbbox((0, 0), line, font=font_sub)
        lw = lb[2] - lb[0]
        lx = (sw - lw) // 2 - lb[0]
        ly = (195 + idx * 17) * ss
        draw.text((lx, ly), line, fill=(148, 163, 184, 255), font=font_sub)

    out = canvas.resize((w, h), Image.Resampling.LANCZOS).convert("RGB")
    save_bmp_24bit(out, path)
    return out


def render_wix_banner(header_img: Image.Image, path: Path) -> Image.Image:
    """Render 493x58 WiX top banner with right-aligned Push2Text branding."""
    w, h = 493, 58
    canvas = Image.new("RGB", (w, h), (255, 255, 255))
    canvas.paste(header_img, (w - header_img.width, 0))
    draw = ImageDraw.Draw(canvas)
    draw.line([(0, h - 1), (w - 1, h - 1)], fill=(226, 232, 240), width=1)
    save_bmp_24bit(canvas, path)
    return canvas


def render_wix_dialog(sidebar_312: Image.Image, path: Path) -> Image.Image:
    """Render 493x312 WiX welcome/completion bitmap (164px sidebar + white pane)."""
    w, h = 493, 312
    canvas = Image.new("RGB", (w, h), (255, 255, 255))
    canvas.paste(sidebar_312, (0, 0))
    save_bmp_24bit(canvas, path)
    return canvas


def main() -> None:
    ICONS_DIR.mkdir(parents=True, exist_ok=True)

    print("Generating vector SVG master...")
    write_icon_svg(ICONS_DIR / "icon.svg")

    print("Rendering PNG icon set...")
    png_targets = [
        ("32x32.png", 32),
        ("64x64.png", 64),
        ("128x128.png", 128),
        ("128x128@2x.png", 256),
        ("icon.png", 512),
    ]
    for filename, size in png_targets:
        img = render_icon_rgba(size, squircle_half=472.0)
        img.save(ICONS_DIR / filename, format="PNG")
        print(f"  wrote {filename} ({size}x{size})")

    print("Rendering Windows icon.ico (BMP DIB <=128 + PNG 256)...")
    ico_frames: list[tuple[int, Image.Image, str]] = []
    for size in [16, 24, 32, 48, 64, 128]:
        ico_frames.append((size, render_icon_rgba(size, squircle_half=472.0), "bmp"))
    ico_frames.append((256, render_icon_rgba(256, squircle_half=472.0), "png"))
    write_windows_ico(ICONS_DIR / "icon.ico", ico_frames)
    print("  wrote icon.ico (16, 24, 32, 48, 64, 128 BMP + 256 PNG)")

    print("Rendering macOS icon.icns (Apple HIG squircle + soft shadow)...")
    icns_specs = [
        (b"icp4", 16),
        (b"icp5", 32),
        (b"icp6", 64),
        (b"ic07", 128),
        (b"ic08", 256),
        (b"ic09", 512),
        (b"ic10", 1024),
        (b"ic11", 32),
        (b"ic12", 64),
        (b"ic13", 256),
        (b"ic14", 512),
    ]
    icns_cache: dict[int, Image.Image] = {}
    icns_chunks: list[tuple[bytes, Image.Image]] = []
    for chunk_type, size in icns_specs:
        if size not in icns_cache:
            icns_cache[size] = render_icon_rgba(
                size, squircle_half=412.0, macos_shadow=True
            )
        icns_chunks.append((chunk_type, icns_cache[size]))
    write_macos_icns(ICONS_DIR / "icon.icns", icns_chunks)
    print("  wrote icon.icns")

    print("Rendering Windows NSIS & WiX installer bitmaps...")
    header_img = render_nsis_header(ICONS_DIR / "nsis-header.bmp")
    render_sidebar_image(164, 314, ICONS_DIR / "nsis-sidebar.bmp")
    render_wix_banner(header_img, ICONS_DIR / "wix-banner.bmp")
    wix_side = render_sidebar_image(164, 312, ICONS_DIR / "wix-dialog.bmp")
    # Re-compose wix-dialog with full 493x312 white pane
    render_wix_dialog(wix_side, ICONS_DIR / "wix-dialog.bmp")
    print("  wrote nsis-header.bmp, nsis-sidebar.bmp, wix-banner.bmp, wix-dialog.bmp")


if __name__ == "__main__":
    main()
