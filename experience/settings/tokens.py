"""
BalonixOS Settings 1.0 — Design Tokens (einzige Zahlenquelle)

Warum hier und nicht in CSS?
    GTK4-CSS kennt kein `display: grid`, kein `gap` und keine CSS-Variablen.
    `var(--x)` wird vom Parser akzeptiert, aber NICHT aufgelöst — Werte fallen
    still auf Defaults zurück. Genau so entsteht inkonsistentes Design ohne
    Fehlermeldung. Deshalb: Abstände, Typografie und Raster leben im Code,
    `style.css` darf nur Farben, Zustände und drei Typo-Klassen enthalten.
"""

APP_VERSION = "1.0.0"

# ── Abstände: 4-px-Basis, 8-px-Rhythmus ──────────────────────────────────────
SPACE = {
    "xs": 4,
    "sm": 8,
    "md": 12,
    "lg": 16,
    "xl": 24,
    "xxl": 32,
    "xxxl": 48,
    "huge": 64,
}

# ── Radien: innen immer kleiner als außen ───────────────────────────────────
# G11 (niri-grid-whitepaper §3): r_max = r_min = 18 px. Das kleinste Rasterelement
# (36-px-Button/Pill) setzt das Maß — größere Flächen erben, sie skalieren nicht.
RADIUS = {
    "chip": 8,
    "control": 12,
    "card": 16,
    "panel": 18,
    "sheet": 18,
    "capsule": 999,
}

# ── Raster & Fenster ────────────────────────────────────────────────────────
LAYOUT = {
    "window_min": (460, 420),
    "window_default": (1120, 760),
    "sidebar": 240,
    "sidebar_rail": 68,
    "content_max": 1000,
    "form_max": 720,
    "card_min": 240,
    "card_height": 112,
    "gutter": SPACE["lg"],
    "page_pad": SPACE["xxl"],
    "row_single": 56,
    "row_double": 72,
    "row_slider": 88,
    "control_min_width": 160,
    "icon": 20,
}

# ── Breakpoints (in sp, damit sie mit der Systemschrift skalieren) ──────────
BREAKPOINTS = {
    "compact": 640,
    "rail": 740,
    "medium": 1080,
    "expanded": 1440,
}

# Spalten pro Modus für Kartenraster (FlowBox setzt das zur Laufzeit)
COLUMNS = {
    "compact": 1,
    "medium": 2,
    "expanded": 3,
    "wide": 4,
}

# ── Typografie ──────────────────────────────────────────────────────────────
# Innerhalb von Zeilen nutzen wir Libadwaitas eigene Klassen (heading, body,
# caption, dim-label, monospace), damit sich die App wie jede GNOME-App
# verhält. Nur die drei Marken-Ebenen sind eigene CSS-Klassen.
TYPE = {
    "display": {"size": 32, "line": 38, "weight": 600, "css": "b-display"},
    "headline": {"size": 24, "line": 30, "weight": 600, "css": "b-headline"},
    "title": {"size": 18, "line": 24, "weight": 600, "css": "b-title"},
    "item": {"size": 15, "line": 20, "weight": 500, "css": None},
    "body": {"size": 14, "line": 20, "weight": 400, "css": "body"},
    "label": {"size": 13, "line": 18, "weight": 500, "css": "caption-heading"},
    "caption": {"size": 12, "line": 16, "weight": 400, "css": "caption"},
    "eyebrow": {"size": 11, "line": 14, "weight": 600, "tracking": 0.04, "css": "b-eyebrow"},
}


def mode_for_width(width: int) -> str:
    """Fenstermodus aus der Breite. `sp` ≈ px bei Faktor 1.0."""
    if width < BREAKPOINTS["compact"]:
        return "compact"
    if width < BREAKPOINTS["medium"]:
        return "medium"
    if width < BREAKPOINTS["expanded"]:
        return "expanded"
    return "wide"


def columns_for_width(width: int) -> int:
    return COLUMNS[mode_for_width(width)]
