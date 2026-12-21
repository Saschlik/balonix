#!/usr/bin/env python3
"""
Exports the official circle-constructed BalonixOS logo across all
distribution SVG/PNG assets, Matugen templates, and Astal assets.
"""

from __future__ import annotations

import json
import math
import struct
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
ASSETS_LOGO_DIR = ROOT / "assets" / "logo"
MATUGEN_TEMPLATE = ROOT / "configs" / "matugen" / "templates" / "balonix-logo.svg"
MATUGEN_GENERATED = ROOT / "configs" / "matugen" / "generated" / "balonix-logo.svg"
MATUGEN_COLORS_JSON = ROOT / "configs" / "matugen" / "generated" / "astal-colors.json"
ASTAL_LOGO = ROOT / "configs" / "astal" / "assets" / "balonix-logo.svg"

ANGLES_DEG = [0, 240, 120, 60, 180, 300]
DEFAULT_PRIMARY = "#7EBAE4"
DEFAULT_TERTIARY = "#5277C3"

# Closed-form pure-circle construction constants (centered at (0, 0) in 1024x1024 space)
U_UNIT = 36.864
R_HEX = 163.082
R_OUT = 405.422
C30 = math.cos(math.radians(30.0))
S30 = 0.5
HALF_GAP = U_UNIT / 6.0
FILLET_R = U_UNIT / 3.0
R_BELLY = (R_OUT * S30 - HALF_GAP + (U_UNIT / 2.0) * C30) / (C30 + 1.5)
R_IN = R_BELLY - U_UNIT
XC = R_BELLY - U_UNIT / 2.0
YC = -R_OUT + R_BELLY
CLEFT_Y = YC - math.sqrt(R_BELLY**2 - XC**2)


def official_petal_path(fillet: float = FILLET_R) -> str:
    """Exact circle-and-tangent BalonixOS 'B' (zero Beziers) centered at (0, 0), pointing -Y."""
    y_base = -R_HEX
    x_base = (-HALF_GAP - y_base * S30) / C30
    tx_out = XC + R_BELLY * C30
    ty_out = YC + R_BELLY * S30

    parts = [
        f"M {-x_base:.3f} {y_base:.3f}",
        f"L {x_base:.3f} {y_base:.3f}",
        f"L {tx_out:.3f} {ty_out:.3f}",
        f"A {R_BELLY:.3f} {R_BELLY:.3f} 0 0 0 0.000 {CLEFT_Y:.3f}",
        f"A {R_BELLY:.3f} {R_BELLY:.3f} 0 0 0 {-tx_out:.3f} {ty_out:.3f}",
        "Z",
    ]

    y_in_base = y_base - U_UNIT
    x_bridge = U_UNIT / 2.0
    x_in_corner = (-HALF_GAP - U_UNIT - y_in_base * S30) / C30
    tx_in = XC + R_IN * C30
    ty_in = YC + R_IN * S30

    ux = S30
    uy = -C30
    rf = min(fillet, (x_in_corner - x_bridge) * 0.40)
    t120 = rf / math.sqrt(3.0)

    # Right inner counter (exact 90-deg and 120-deg circular arcs)
    parts.extend([
        f"M {x_bridge:.3f} {YC:.3f}",
        f"L {x_bridge:.3f} {y_in_base - rf:.3f}",
        f"A {rf:.3f} {rf:.3f} 0 0 0 {x_bridge + rf:.3f} {y_in_base:.3f}",
        f"L {x_in_corner - t120:.3f} {y_in_base:.3f}",
        f"A {rf:.3f} {rf:.3f} 0 0 0 {x_in_corner + t120 * ux:.3f} {y_in_base + t120 * uy:.3f}",
        f"L {tx_in:.3f} {ty_in:.3f}",
        f"A {R_IN:.3f} {R_IN:.3f} 0 1 0 {x_bridge:.3f} {YC:.3f}",
        "Z",
    ])

    # Left inner counter (exact horizontal mirror)
    parts.extend([
        f"M {-x_bridge:.3f} {YC:.3f}",
        f"A {R_IN:.3f} {R_IN:.3f} 0 1 0 {-tx_in:.3f} {ty_in:.3f}",
        f"L {-x_in_corner - t120 * ux:.3f} {y_in_base + t120 * uy:.3f}",
        f"A {rf:.3f} {rf:.3f} 0 0 0 {-x_in_corner + t120:.3f} {y_in_base:.3f}",
        f"L {-x_bridge - rf:.3f} {y_in_base:.3f}",
        f"A {rf:.3f} {rf:.3f} 0 0 0 {-x_bridge:.3f} {y_in_base - rf:.3f}",
        "Z",
    ])
    return " ".join(parts)


def petal_elements(
    petal_d: str,
    color_a: str,
    color_b: str,
    angles: list[int] | None = None,
) -> str:
    angles = angles or ANGLES_DEG
    lines = []
    for deg in angles:
        fill = color_a if (deg % 120 == 0) else color_b
        tr = f' transform="rotate({deg})"' if deg != 0 else ""
        lines.append(
            f'        <path fill-rule="evenodd" clip-rule="evenodd" d="{petal_d}" fill="{fill}"{tr}/>'
        )
    return "\n".join(lines)


def build_square_logo_svg(petal_d: str, bg_fill: str | None, color_a: str, color_b: str) -> str:
    bg_line = (
        f'    <rect x="-500" y="-500" width="1000" height="1000" fill="{bg_fill}" rx="80"/>\n'
        if bg_fill
        else ""
    )
    petals = petal_elements(petal_d, color_a, color_b)
    return (
        '<svg xmlns="http://www.w3.org/2000/svg" viewBox="-500 -500 1000 1000" width="1024" height="1024">\n'
        f"{bg_line}"
        '    <g id="balonix-logo">\n'
        f"{petals}\n"
        "    </g>\n"
        "</svg>\n"
    )


def build_ui_viewport_svg(petal_d: str, color_a: str, color_b: str) -> str:
    """128x120 / viewBox 0 0 868 811 for Astal Pill & Matugen templates."""
    petals = petal_elements(petal_d, color_a, color_b)
    return (
        '<svg width="128" height="120" viewBox="0 0 868 811" fill="none" xmlns="http://www.w3.org/2000/svg">\n'
        '    <g id="balonix-logo" transform="translate(434.000, 405.422)">\n'
        f"{petals}\n"
        "    </g>\n"
        "</svg>\n"
    )


def rsvg_render(svg_path: Path, png_path: Path, width: int, height: int) -> None:
    subprocess.run(
        [
            "rsvg-convert",
            "-w",
            str(width),
            "-h",
            str(height),
            str(svg_path),
            "-o",
            str(png_path),
        ],
        check=True,
    )


def png_dimensions(png_path: Path) -> tuple[int, int]:
    header = png_path.read_bytes()[:24]
    return struct.unpack(">II", header[16:24])


def write_and_render_square(
    name: str,
    petal_d: str,
    bg_fill: str | None,
    color_a: str,
    color_b: str,
    size: int = 1024,
) -> Path:
    svg_path = ASSETS_LOGO_DIR / f"{name}.svg"
    png_path = ASSETS_LOGO_DIR / f"{name}.png"
    svg_path.write_text(build_square_logo_svg(petal_d, bg_fill, color_a, color_b), encoding="utf-8")
    rsvg_render(svg_path, png_path, size, size)
    return png_path


def load_matugen_colors() -> tuple[str, str]:
    if MATUGEN_COLORS_JSON.exists():
        data = json.loads(MATUGEN_COLORS_JSON.read_text(encoding="utf-8"))
        primary = data.get("primary") or "#b9cf83"
        tertiary = data.get("tertiary") or "#a1d0c7"
        return primary, tertiary
    return "#b9cf83", "#a1d0c7"


def main() -> None:
    ASSETS_LOGO_DIR.mkdir(parents=True, exist_ok=True)
    petal_d = official_petal_path(FILLET_R)

    written = [
        write_and_render_square("logo_balonix_d_soft_dark", petal_d, "#121316", DEFAULT_PRIMARY, DEFAULT_TERTIARY),
        write_and_render_square("logo_balonix_d_soft_light", petal_d, "#f7f9fd", DEFAULT_PRIMARY, DEFAULT_TERTIARY),
        write_and_render_square("logo_balonix_d_soft_mono", petal_d, "#121316", "#ffffff", "#ffffff"),
        write_and_render_square("logo_balonix_transparent", petal_d, None, DEFAULT_PRIMARY, DEFAULT_TERTIARY),
        write_and_render_square("logo_balonix_transparent_mono", petal_d, None, "#ffffff", "#ffffff"),
    ]

    boot_png = ASSETS_LOGO_DIR / "boot_logo.png"
    rsvg_render(ASSETS_LOGO_DIR / "logo_balonix_transparent.svg", boot_png, 256, 256)
    written.append(boot_png)

    MATUGEN_TEMPLATE.write_text(
        build_ui_viewport_svg(
            petal_d,
            "{{colors.primary.default.hex}}",
            "{{colors.tertiary.default.hex}}",
        ),
        encoding="utf-8",
    )
    primary, tertiary = load_matugen_colors()
    MATUGEN_GENERATED.write_text(
        build_ui_viewport_svg(petal_d, primary, tertiary),
        encoding="utf-8",
    )
    ASTAL_LOGO.write_text(
        build_ui_viewport_svg(petal_d, DEFAULT_PRIMARY, DEFAULT_TERTIARY),
        encoding="utf-8",
    )

    for p in written:
        w, h = png_dimensions(p)
        print(f"OK {p}: {w}x{h}")
    print(f"OK Matugen generated ({primary}, {tertiary}): {MATUGEN_GENERATED}")
    print(f"OK Matugen template: {MATUGEN_TEMPLATE}")
    print(f"OK Astal logo: {ASTAL_LOGO}")


if __name__ == "__main__":
    main()
