"""
Erscheinungsbild — Referenzseite für das Komponenten-Kit.

Zeigt die vier Muster, an denen sich alle weiteren Seiten orientieren:
    Section  → Adw.PreferencesGroup mit Titel/Beschreibung
    Specs    → switch / select / slider / info / button
    Binding  → value=lambda s: …  ·  action="backend_action"
    Reihenfolge → Nutzerabsicht (Farbe → Zeiger → Schrift → Palette)
"""

import os
import subprocess
import gi

gi.require_version("Gtk", "4.0")
gi.require_version("Gdk", "4.0")
gi.require_version("Adw", "1")
from gi.repository import Adw, Gdk, Gtk

import tokens as T
from i18n import tr
from widgets import Section, button, info, select, slider, switch

SCHEME_LABELS = {
    "scheme-tonal-spot": "Tonal Spot",
    "scheme-vibrant": "Vibrant",
    "scheme-expressive": "Expressive",
    "scheme-fruitsalad": "Fruit Salad",
    "scheme-rainbow": "Rainbow",
    "scheme-neutral": "Neutral",
    "scheme-monochrome": "Monochrome",
}


def _theme(status):
    return status.get("theme") or {}


def _scheme_name(status) -> str:
    raw = str(_theme(status).get("scheme") or "—")
    return SCHEME_LABELS.get(raw, raw.replace("scheme-", "").title())


def _ctx(window, domain="theme"):
    from window import PageCtx

    return PageCtx(window, domain)


def build(window, status) -> Gtk.Widget:
    theme = _theme(status)
    wallpaper = str(theme.get("wallpaper") or "—")
    wallpaper_name = wallpaper.rsplit("/", 1)[-1] if wallpaper != "—" else "—"

    root = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=T.SPACE["xxl"])

    color = Section(
        "appearance.color.title",
        description="appearance.color.description",
        rows=[
            switch(
                "dark-mode",
                "appearance.mode.label",
                description="appearance.mode.description",
                value=lambda s: str(_theme(s).get("mode", "")).lower() == "dark",
                action="theme_toggle",
                icon="weather-clear-night-symbolic",
            ),
            select(
                "scheme",
                "appearance.scheme.label",
                description="appearance.scheme.description",
                options=lambda s: [
                    (name, SCHEME_LABELS.get(name, name.replace("scheme-", "").title()))
                    for name in (_theme(s).get("availableSchemes") or [])
                ],
                value=lambda s: _theme(s).get("scheme"),
                action="theme_set_scheme",
                icon="applications-graphics-symbolic",
            ),
            button(
                "waypaper",
                "appearance.wallpaper.label",
                label="appearance.wallpaper.open",
                description="appearance.wallpaper.description",
                badge=wallpaper_name if wallpaper_name != "—" else None,
                action="theme_waypaper",
                style="suggested-action",
                icon="preferences-desktop-wallpaper-symbolic",
            ),
        ],
    )

    pointer = Section(
        "appearance.cursor.title",
        rows=[
            slider(
                "cursor-size",
                "appearance.cursorSize.label",
                description="appearance.cursorSize.description",
                min=20,
                max=48,
                step=4,
                suffix=" px",
                value=lambda s: max(20, min(48, int(_theme(s).get("cursorSize", 24)))),
                action="theme_set_cursor_size",
            ),
            select(
                "cursor-theme",
                "appearance.cursor.theme.label",
                options=lambda s: [
                    (t, t) for t in (_theme(s).get("availableCursorThemes") or ["Bibata-Modern-Classic"])
                ],
                value=lambda s: str(_theme(s).get("cursorTheme") or "Bibata-Modern-Classic"),
                action="theme_set_cursor_theme",
            ),
        ],
    )

    typography = Section(
        "appearance.typography.title",
        rows=[
            select(
                "font",
                "appearance.font.label",
                options=lambda s: [(f, f) for f in (_theme(s).get("availableFonts") or [])],
                value=lambda s: _theme(s).get("font"),
                action="theme_set_font",
                icon="font-x-generic-symbolic",
            ),
            slider(
                "font-size",
                "appearance.fontSize.label",
                description="appearance.fontSize.description",
                min=9,
                max=15,
                step=1,
                suffix=" pt",
                value=lambda s: max(9, min(15, int(_theme(s).get("fontSize") or 10))),
                action="theme_set_font_size",
                args=lambda s, v: (str(int(v)),),
                icon="font-x-generic-symbolic",
            ),
            button(
                "font-install",
                "appearance.font.dropzone",
                label="appearance.font.dropzone.action",
                description="appearance.font.dropzone.description",
                action="internal:font_picker",
                icon="list-add-symbolic",
                style="suggested-action",
            ),
        ],
    )

    pal_data = theme.get("palette") or {}
    palette_rows = [
        button(
            "random",
            "appearance.palette.random.title",
            label="appearance.palette.random",
            description="appearance.palette.random.description",
            action="theme_random",
            icon="media-playlist-shuffle-symbolic",
        ),
    ]
    for token_key, label_key in (
        ("primary", "appearance.palette.primary"),
        ("secondary", "appearance.palette.secondary"),
        ("tertiary", "appearance.palette.tertiary"),
        ("surface", "appearance.palette.surface"),
        ("error", "appearance.palette.error"),
    ):
        if pal_data.get(token_key):
            palette_rows.append(
                info(
                    f"pal-{token_key}",
                    label_key,
                    value=lambda s, tk=token_key: str((_theme(s).get("palette") or {}).get(tk) or "—"),
                    mono=True,
                    swatch=True,
                )
            )

    palette = Section(
        "appearance.palette.title",
        rows=palette_rows,
    )

    ctx = _ctx(window)
    root.append(color.build(status, ctx))
    root.append(pointer.build(status, ctx))

    typo_widget = typography.build(status, ctx)
    drop_target = Gtk.DropTarget.new(Gdk.FileList, Gdk.DragAction.COPY)

    def on_drop(_target, file_list, _x, _y):
        try:
            files = file_list.get_files()
            font_dir = os.path.expanduser("~/.local/share/fonts")
            os.makedirs(font_dir, exist_ok=True)
            installed = 0
            for gfile in files:
                path = gfile.get_path()
                if path and path.lower().endswith((".ttf", ".otf")):
                    import shutil
                    shutil.copy2(path, os.path.join(font_dir, os.path.basename(path)))
                    installed += 1
            if installed > 0:
                subprocess.run(["fc-cache", "-f", font_dir], capture_output=True, timeout=10)
                window.toast(f"{installed} Schriftart(en) installiert!")
                window.load_status()
                return True
        except Exception as e:
            window.toast(str(e)[:100])
        return False

    drop_target.connect("drop", on_drop)
    typo_widget.add_controller(drop_target)
    root.append(typo_widget)

    root.append(palette.build(status, ctx))
    return root
