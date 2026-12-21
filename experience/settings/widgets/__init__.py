"""
BalonixOS Settings 2.0 — Komponenten-Kit (Fassade)

Re-exportiert alle Spec-Bausteine (`widgets.spec`), den GTK4/Adw-Row-Builder
(`widgets.row_builder`) sowie Karten- und Layout-Container (`widgets.cards`).
"""

from .cards import (
    Card,
    ChipRow,
    GridSection,
    NavCard,
    PageIntro,
    PillChip,
    RebuildPill,
    Section,
    StatCard,
    page_container,
)
from .row_builder import (
    _bind_value,
    _configure_row_lines,
    _hex_to_rgba,
    _make_row,
    _parse_swatch_rgba,
    _prefix_icon,
    _rgba_to_hex,
    build_row,
)
from .spec import (
    Flag,
    _args,
    _enabled,
    _esc,
    _label,
    _opts,
    _val,
    button,
    color,
    entry,
    expander,
    format_value,
    info,
    link,
    select,
    slider,
    spin,
    switch,
)

__all__ = [
    "Flag",
    "format_value",
    "switch",
    "select",
    "slider",
    "spin",
    "info",
    "button",
    "link",
    "entry",
    "expander",
    "color",
    "_hex_to_rgba",
    "_parse_swatch_rgba",
    "_rgba_to_hex",
    "_val",
    "_args",
    "_opts",
    "_label",
    "_enabled",
    "build_row",
    "Section",
    "GridSection",
    "Card",
    "_ClickableCard",
    "StatCard",
    "NavCard",
    "PillChip",
    "PageIntro",
    "ChipRow",
    "page_container",
    "RebuildPill",
]

from .cards import _ClickableCard  # noqa: E402
