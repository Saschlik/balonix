"""Desktop & Fenster — Niri-Layout, Effekte, Benachrichtigungen, Kürzel."""

import gi

gi.require_version("Gtk", "4.0")
gi.require_version("Adw", "1")
from gi.repository import Gtk

import backend
import tokens as T
from i18n import tr
from widgets import Section, button, color, expander, info, select, slider, switch


def _niri(s):
    return s.get("niriLayout") or {}


def _inp(s):
    return s.get("input") or {}


def _dnd(s):
    return s.get("dnd") or {}


def build(window, status) -> Gtk.Widget:
    from window import PageCtx

    ctx = PageCtx(window, "niriLayout")
    root = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=T.SPACE["xxl"])

    layout = Section(
        "p.desktop.layout.title",
        description="p.desktop.layout.description",
        rows=[
            slider("gaps", "p.desktop.layout.gaps",
                   min=4, max=32, step=2, suffix=" px",
                   value=lambda s: max(4, min(32, int(_niri(s).get("gaps", 12)))),
                   action="niri_set_gaps",
                   icon="view-fullscreen-symbolic"),
            slider("col-width", "p.desktop.layout.column",
                   min=0.35, max=1.0, step=0.05,
                   display_scale=100, decimals=0, suffix=" %",
                   value=lambda s: max(0.35, min(1.0, float(_niri(s).get("defaultColProportion", 0.5)))),
                   action="niri_set_col_width",
                   args=lambda s, v: (round(v, 2),)),
            slider("corner-radius", "p.desktop.layout.corner_radius",
                   description="p.desktop.layout.corner_radius.description",
                   min=0, max=28, step=2, suffix=" px",
                   value=lambda s: max(0, min(28, int(_niri(s).get("cornerRadius", 18)))),
                   action="niri_set_corner_radius",
                   args=lambda s, v: (int(round(v)),)),
            slider("overview-zoom", "p.desktop.layout.zoom",
                   min=0.4, max=0.85, step=0.05,
                   decimals=2, suffix="×",
                   value=lambda s: max(0.4, min(0.85, float(_niri(s).get("overviewZoom", 0.5)))),
                   action="niri_set_overview_zoom",
                   args=lambda s, v: (round(v, 2),)),
            select("center", "p.desktop.layout.center",
                   description="p.desktop.layout.center.description",
                   options=[
                       ("never", "p.desktop.layout.center.never"),
                       ("on-overflow", "p.desktop.layout.center.overflow"),
                       ("always", "p.desktop.layout.center.always"),
                   ],
                   value=lambda s: str(_niri(s).get("centerFocused") or "never"),
                   action="niri_set_center_focus",
                   args=lambda s, v: (v,),
                   icon="zoom-fit-best-symbolic"),
            switch("hot-corners", "p.desktop.layout.hot_corners",
                   description="p.desktop.layout.hot_corners.description",
                   value=lambda s: bool(_inp(s).get("hotCorners", True)),
                   action="input_toggle_hot_corners"),
            switch("hotkey-overlay", "p.desktop.effects.overlay",
                   value=lambda s: not bool(_niri(s).get("skipHotkeyOverlay")),
                   action="niri_toggle_skip_overlay"),
        ],
    )

    focus_ring = Section(
        "p.desktop.focus.title",
        description="p.desktop.focus.description",
        rows=[
            switch("focus-ring", "p.desktop.effects.focus",
                   description="p.desktop.focus.active.description",
                   value=lambda s: bool(_niri(s).get("focusRingOn")),
                   action="niri_toggle_focus_ring"),
            slider("focus-width", "p.desktop.focus.width",
                   min=1, max=8, step=1, suffix=" px",
                   enabled=lambda s: bool(_niri(s).get("focusRingOn")),
                   value=lambda s: max(1, min(8, int(_niri(s).get("focusRingWidth", 2)))),
                   action="niri_focus_set_width",
                   args=lambda s, v: (int(round(v)),)),
            color("focus-active-color", "p.desktop.focus.active_color",
                  description="p.desktop.focus.active_color.description",
                  enabled=lambda s: bool(_niri(s).get("focusRingOn")),
                  value=lambda s: str(_niri(s).get("focusRingActiveColor") or "#a7d394"),
                  action="niri_focus_set_color",
                  args=lambda s, v: ("active", v)),
            color("focus-inactive-color", "p.desktop.focus.inactive_color",
                  description="p.desktop.focus.inactive_color.description",
                  enabled=lambda s: bool(_niri(s).get("focusRingOn")),
                  value=lambda s: str(_niri(s).get("focusRingInactiveColor") or "#43483f"),
                  action="niri_focus_set_color",
                  args=lambda s, v: ("inactive", v)),
            switch("focus-gradient", "p.desktop.focus.gradient",
                   description="p.desktop.focus.gradient.description",
                   enabled=lambda s: bool(_niri(s).get("focusRingOn")),
                   value=lambda s: bool(_niri(s).get("focusRingGradientOn")),
                   action="niri_focus_toggle_gradient",
                   args=lambda s, v: ("true" if v else "false",)),
            color("focus-grad-from", "p.desktop.focus.grad_from",
                  enabled=lambda s: bool(_niri(s).get("focusRingOn")) and bool(_niri(s).get("focusRingGradientOn")),
                  value=lambda s: str(_niri(s).get("focusRingGradFrom") or "#a7d394"),
                  action="niri_focus_set_gradient",
                  args=lambda s, v: ("from", v)),
            color("focus-grad-to", "p.desktop.focus.grad_to",
                  enabled=lambda s: bool(_niri(s).get("focusRingOn")) and bool(_niri(s).get("focusRingGradientOn")),
                  value=lambda s: str(_niri(s).get("focusRingGradTo") or "#a0cfd1"),
                  action="niri_focus_set_gradient",
                  args=lambda s, v: ("to", v)),
            slider("focus-grad-angle", "p.desktop.focus.grad_angle",
                   min=0, max=360, step=15, suffix="°",
                   enabled=lambda s: bool(_niri(s).get("focusRingOn")) and bool(_niri(s).get("focusRingGradientOn")),
                   value=lambda s: max(0, min(360, int(_niri(s).get("focusRingGradAngle", 45)))),
                   action="niri_focus_set_gradient",
                   args=lambda s, v: ("angle", int(round(v)))),
            button("focus-sync-theme", "p.desktop.focus.sync_theme",
                   label="p.desktop.focus.sync_theme.label",
                   description="p.desktop.focus.sync_theme.description",
                   action="niri_focus_sync_theme",
                   icon="applications-graphics-symbolic"),
        ],
    )

    shadow = Section(
        "p.desktop.shadow.title",
        description="p.desktop.shadow.description",
        rows=[
            switch("shadows", "p.desktop.effects.shadows",
                   value=lambda s: bool(_niri(s).get("shadowOn")),
                   action="niri_toggle_shadows"),
            slider("shadow-softness", "p.desktop.shadow.softness",
                   min=0, max=60, step=2, suffix=" px",
                   enabled=lambda s: bool(_niri(s).get("shadowOn")),
                   value=lambda s: max(0, min(60, int(_niri(s).get("shadowSoftness", 20)))),
                   action="niri_set_shadow",
                   args=lambda s, v: ("softness", int(round(v)))),
            slider("shadow-spread", "p.desktop.shadow.spread",
                   min=0, max=20, step=1, suffix=" px",
                   enabled=lambda s: bool(_niri(s).get("shadowOn")),
                   value=lambda s: max(0, min(20, int(_niri(s).get("shadowSpread", 4)))),
                   action="niri_set_shadow",
                   args=lambda s, v: ("spread", int(round(v)))),
            slider("shadow-offset-y", "p.desktop.shadow.offset_y",
                   min=0, max=20, step=1, suffix=" px",
                   enabled=lambda s: bool(_niri(s).get("shadowOn")),
                   value=lambda s: max(0, min(20, int(_niri(s).get("shadowOffsetY", 4)))),
                   action="niri_set_shadow",
                   args=lambda s, v: ("offset_y", int(round(v)))),
            color("shadow-color", "p.desktop.shadow.color",
                  description="p.desktop.shadow.color.description",
                  with_alpha=True,
                  enabled=lambda s: bool(_niri(s).get("shadowOn")),
                  value=lambda s: str(_niri(s).get("shadowColor") or "#00000060"),
                  action="niri_set_shadow",
                  args=lambda s, v: ("color", v)),
            switch("shadow-behind", "p.desktop.shadow.draw_behind",
                   description="p.desktop.shadow.draw_behind.description",
                   enabled=lambda s: bool(_niri(s).get("shadowOn")),
                   value=lambda s: bool(_niri(s).get("shadowDrawBehind", True)),
                   action="niri_set_shadow",
                   args=lambda s, v: ("draw_behind", "true" if v else "false")),
        ],
    )

    blur_anim = Section(
        "p.desktop.blur_anim.title",
        description="p.desktop.blur_anim.description",
        rows=[
            switch("blur-enable", "p.desktop.blur.enable",
                   description="p.desktop.blur.enable.description",
                   value=lambda s: bool(_niri(s).get("blurEnabled", True)),
                   action="niri_blur_toggle",
                   args=lambda s, v: ("true" if v else "false",)),
            slider("inactive-opacity", "p.desktop.blur.inactive_opacity",
                   description="p.desktop.blur.inactive_opacity.description",
                   min=0.5, max=1.0, step=0.05,
                   display_scale=100, decimals=0, suffix=" %",
                   value=lambda s: max(0.5, min(1.0, float(_niri(s).get("inactiveOpacity", 0.85)))),
                   action="niri_blur_set_opacity",
                   args=lambda s, v: (round(v, 2),)),
            slider("blur-passes", "p.desktop.blur.passes",
                   min=1, max=5, step=1,
                   enabled=lambda s: bool(_niri(s).get("blurEnabled", True)),
                   value=lambda s: max(1, min(5, int(_niri(s).get("blurPasses", 2)))),
                   action="niri_blur_set_param",
                   args=lambda s, v: ("passes", int(round(v)))),
            slider("blur-offset", "p.desktop.blur.offset",
                   min=1.0, max=8.0, step=0.5, decimals=1,
                   enabled=lambda s: bool(_niri(s).get("blurEnabled", True)),
                   value=lambda s: max(1.0, min(8.0, float(_niri(s).get("blurOffset", 3.0)))),
                   action="niri_blur_set_param",
                   args=lambda s, v: ("offset", round(v, 1))),
            slider("blur-saturation", "p.desktop.blur.saturation",
                   min=0.5, max=2.0, step=0.1, decimals=1, suffix="×",
                   enabled=lambda s: bool(_niri(s).get("blurEnabled", True)),
                   value=lambda s: max(0.5, min(2.0, float(_niri(s).get("blurSaturation", 1.2)))),
                   action="niri_blur_set_param",
                   args=lambda s, v: ("saturation", round(v, 1))),
            switch("anim-enable", "p.desktop.anim.enable",
                   value=lambda s: bool(_niri(s).get("animationsEnabled", True)),
                   action="niri_anim_toggle"),
            slider("anim-slowdown", "p.desktop.anim.slowdown",
                   description="p.desktop.anim.slowdown.description",
                   min=0.5, max=2.5, step=0.1, decimals=1, suffix="×",
                   enabled=lambda s: bool(_niri(s).get("animationsEnabled", True)),
                   value=lambda s: max(0.5, min(2.5, float(_niri(s).get("animationSlowdown", 1.0)))),
                   action="niri_anim_set_slowdown",
                   args=lambda s, v: (round(v, 2),)),
        ],
    )

    notifications = Section(
        "p.desktop.notifications.title",
        description="p.desktop.notifications.description",
        rows=[
            switch("calendar-dnd", "p.desktop.notifications.auto",
                   description="p.desktop.notifications.auto.description",
                   value=lambda s: bool(_dnd(s).get("calendarDnd")),
                   action="dnd_toggle_calendar_auto",
                   icon="notifications-disabled-symbolic"),
            info("sync-sources", "p.desktop.notifications.sources",
                 value=lambda s: str(len(_dnd(s).get("syncSources") or [])), mono=True),
            info("events", "p.desktop.notifications.events",
                 value=lambda s: str(_dnd(s).get("eventsCount", 0)), mono=True),
            button("notify-test", "p.desktop.notifications.test",
                   label="p.desktop.notifications.test.label",
                   action="notify_test",
                   icon="notifications-symbolic"),
        ],
    )

    shortcuts = Section(
        "p.desktop.shortcuts.title",
        description="p.desktop.shortcuts.description",
        rows=[
            info("keybinds", "p.desktop.shortcuts.file",
                 value="settings/keybinds.kdl", mono=True,
                 icon="preferences-desktop-keyboard-shortcuts-symbolic"),
            button("keybinds-edit", "p.desktop.shortcuts.edit",
                   label="p.desktop.shortcuts.edit.label",
                   action="open_config",
                   args=(backend.settings_path("keybinds.kdl"),),
                   icon="document-edit-symbolic"),
            button("rules-edit", "p.desktop.shortcuts.rules",
                   label="p.desktop.shortcuts.edit.label",
                   description="p.desktop.shortcuts.rules.description",
                   action="open_config",
                   args=("~/balonixOS/configs/niri/source/window-rules.kdl",),
                   icon="document-edit-symbolic"),
            info("mods", "p.desktop.shortcuts.mod",
                 value="Super · Alt · Ctrl", mono=True),
        ],
    )

    rule_items = _niri(status).get("windowRules") or []
    if rule_items:
        rule_child_rows = [
            info(
                f"wrule-{idx}",
                str(r.get("target") or f"Rule {idx + 1}"),
                value=str(r.get("effect") or ""),
                mono=True,
                literal=True,
            )
            for idx, r in enumerate(rule_items[:20])
        ]
        shortcuts.rows.append(
            expander(
                "wrule-list",
                f"{tr('p.desktop.shortcuts.rules')} ({len(rule_items)})",
                description=tr("p.desktop.shortcuts.rules.description"),
                icon="view-list-symbolic",
                rows=rule_child_rows,
                literal=True,
            )
        )

    for section in (layout, focus_ring, shadow, blur_anim, notifications, shortcuts):
        root.append(section.build(status, ctx))
    return root
