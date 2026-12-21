"""Bildschirme & Eingabe — Monitore, Zeiger, Touchpad, Tastatur, Tablet."""

import gi

gi.require_version("Gtk", "4.0")
gi.require_version("Adw", "1")
from gi.repository import Gtk

import backend
import tokens as T
from i18n import tr
from widgets import Section, button, info, select, slider, spin, switch

LAYOUTS = [("de", "Deutsch"), ("us", "English (US)"), ("fr", "Français"), ("gb", "English (UK)")]


def _input(s):
    return s.get("input") or {}


def _display(s):
    return s.get("display") or {}


def build(window, status) -> Gtk.Widget:
    from window import PageCtx

    ctx = PageCtx(window, "display")
    root = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=T.SPACE["xxl"])

    icc_options = [("none", "p.devices.monitor.icc.none")] + [
        (str(p.get("path") or ""), str(p.get("name") or ""))
        for p in (_display(status).get("iccProfiles") or [])
        if p.get("path") and p.get("name")
    ]

    # ── Monitore: pro Gerät eine Sektion (Port + Modus) ─────────────────────
    for mon in (_display(status).get("monitors") or []):
        port = str(mon.get("port") or "")
        model = str(mon.get("model") or port)
        # Zwei gleiche Monitore müssen unterscheidbar bleiben → Port anhängen.
        label = f"{model} · {port}" if port else model
        modes = mon.get("modes") or []
        rows = []
        if modes:
            rows.append(
                select(
                    f"mon-{port}-mode",
                    "p.devices.monitor.mode",
                    options=[(str(m.get("mode_str")), str(m.get("label") or m.get("hz"))) for m in modes],
                    value=lambda s, p=port: _monitor_mode(s, p),
                    action="display_set_monitor_mode",
                    args=lambda s, v, p=port: (p, v),
                )
            )
        else:
            rows.append(
                info(f"mon-{port}-now", "p.devices.monitor.current",
                     value=str(mon.get("mode_label") or mon.get("mode") or "—"),
                     mono=True)
            )
        rows.append(
            select(
                f"mon-{port}-transform",
                "p.devices.monitor.transform",
                options=[
                    ("Normal", "p.devices.monitor.transform.0"),
                    ("90", "p.devices.monitor.transform.90"),
                    ("180", "p.devices.monitor.transform.180"),
                    ("270", "p.devices.monitor.transform.270"),
                ],
                value=lambda s, p=port: _monitor_transform(s, p),
                action="display_set_monitor_transform",
                args=lambda s, v, p=port: (p, v),
                icon="object-rotate-right-symbolic",
            )
        )
        rows.append(
            select(
                f"mon-{port}-scale",
                "p.devices.monitor.scale",
                options=[
                    ("1.0", "100 %"),
                    ("1.25", "125 %"),
                    ("1.5", "150 %"),
                    ("1.75", "175 %"),
                    ("2.0", "200 %"),
                ],
                value=lambda s, p=port: _monitor_scale(s, p),
                action="display_set_monitor_scale",
                args=lambda s, v, p=port: (p, v),
                icon="zoom-in-symbolic",
            )
        )
        rows.append(
            info(f"mon-{port}-max", "p.devices.monitor.max",
                 value=f"{mon.get('max_hz', '—')} Hz", mono=True)
        )
        rows.append(
            slider(f"mon-{port}-brightness", "p.devices.monitor.brightness",
                   min=10, max=100, step=5, suffix=" %",
                   value=lambda s, p=port: max(10, _monitor_brightness(s, p)),
                   action="display_set_brightness",
                   args=lambda s, v, p=port: (p, str(int(v))),
                   icon="display-brightness-symbolic")
        )
        rows.append(
            select(
                f"mon-{port}-icc",
                "p.devices.monitor.icc",
                options=icc_options,
                value=lambda s, p=port: _monitor_icc(s, p),
                action="display_set_icc_profile",
                args=lambda s, v, p=port: (p, v),
                icon="preferences-color-symbolic",
            )
        )
        root.append(Section(label, rows).build(status, ctx))

    # ── Anordnung: Monitore visuell anordnen & identifizieren ──────────────
    screens_rows = [
        button("auto-align", "p.devices.auto_align",
               label="p.devices.auto_align.label",
               description="p.devices.auto_align.description",
               action="display_auto_align",
               icon="view-grid-symbolic"),
        button("identify", "p.devices.identify",
               label="p.devices.identify.label",
               description="p.devices.identify.description",
               action="display_identify_monitors",
               icon="find-location-symbolic"),
        button("monitors-canvas", "p.devices.canvas",
               label="p.devices.canvas.label",
               description="p.devices.canvas.description",
               action="internal:launch_niri_canvas",
               style="suggested-action",
               icon="video-display-symbolic"),
        button("monitors-edit", "p.devices.monitors.edit",
               label="p.devices.monitors.edit.label",
               action="open_config",
               args=(backend.settings_path("monitors.kdl"),),
               icon="document-edit-symbolic"),
    ]
    screens = Section("p.devices.screens.title",
                      description="p.devices.screens.description",
                      rows=screens_rows)

    nightlight = Section(
        "p.devices.nightlight.title",
        description="p.devices.nightlight.description",
        rows=[
            switch("nightlight", "p.devices.nightlight.active",
                   value=lambda s: bool(_display(s).get("nightLight")),
                   action="display_toggle_nightlight",
                   icon="weather-clear-night-symbolic"),
            slider("nightlight-temp", "p.devices.nightlight.temp",
                   min=2500, max=6500, step=100, suffix=" K",
                   enabled=lambda s: bool(_display(s).get("nightLight")),
                   value=lambda s: int(_display(s).get("nightLightTemp") or 4500),
                   action="display_set_nightlight_temp",
                   args=lambda s, v: (str(int(v)),),
                   icon="weather-clear-night-symbolic"),
        ],
    )

    pointer = Section(
        "p.devices.pointer.title",
        rows=[
            slider("speed", "p.devices.pointer.speed",
                   min=-0.6, max=0.8, step=0.05,
                   description="p.devices.pointer.speed.description",
                   # Niri wendet accel-speed NUR mit Beschleunigung "adaptiv" an.
                   # Bei "flach" ist der Regler wirkungslos — dann wird er
                   # gesperrt statt eine Wirkung vorzutäuschen.
                   enabled=lambda s: (_input(s).get("accelProfile") or "adaptive") == "adaptive",
                   value=lambda s: max(-0.6, min(0.8, float(_input(s).get("accelSpeed", 0.0)))),
                   action="input_set_accel_speed",
                   args=lambda s, v: (round(v, 2),),
                   icon="input-mouse-symbolic"),
            select("profile", "p.devices.pointer.profile",
                   options=[("adaptive", "p.devices.pointer.profile.adaptive"),
                            ("flat", "p.devices.pointer.profile.flat")],
                   value=lambda s: _input(s).get("accelProfile"),
                   action="input_set_accel_profile"),
            switch("natural", "p.devices.pointer.natural",
                   value=lambda s: bool(_input(s).get("naturalScroll")),
                   action="input_toggle_natural_scroll"),
            switch("left-handed", "p.devices.pointer.left",
                   value=lambda s: bool(_input(s).get("leftHanded")),
                   action="input_toggle_handedness"),
            switch("warp", "p.devices.pointer.warp",
                   description="p.devices.pointer.warp.description",
                   value=lambda s: bool(_input(s).get("warpMouse")),
                   action="input_toggle_warp_mouse"),
        ],
    )

    touchpad = Section(
        "p.devices.touchpad.title",
        rows=[
            switch("tap", "p.devices.touchpad.tap",
                   value=lambda s: bool(_input(s).get("touchpadTap")),
                   action="input_toggle_touchpad_tap"),
            switch("tp-natural", "p.devices.touchpad.natural",
                   value=lambda s: bool(_input(s).get("touchpadNaturalScroll", True)),
                   action="input_toggle_touchpad_natural_scroll"),
            switch("dwt", "p.devices.touchpad.dwt",
                   description="p.devices.touchpad.dwt.description",
                   value=lambda s: bool(_input(s).get("touchpadDwt")),
                   action="input_toggle_touchpad_dwt"),
            select("tp-profile", "p.devices.touchpad.profile",
                   options=[("adaptive", "p.devices.pointer.profile.adaptive"),
                            ("flat", "p.devices.pointer.profile.flat")],
                   value=lambda s: str(_input(s).get("touchpadAccelProfile") or "flat"),
                   action="input_set_touchpad_profile",
                   args=lambda s, v: (v,)),
            slider("tp-speed", "p.devices.touchpad.speed",
                   min=-0.6, max=0.8, step=0.05,
                   decimals=2,
                   enabled=lambda s: (_input(s).get("touchpadAccelProfile") or "flat") == "adaptive",
                   value=lambda s: max(-0.6, min(0.8, float(_input(s).get("touchpadAccelSpeed", 0.0)))),
                   action="input_set_touchpad_speed",
                   args=lambda s, v: (round(v, 2),)),
        ],
    )

    keyboard = Section(
        "p.devices.keyboard.title",
        rows=[
            select("layout", "p.devices.keyboard.layout",
                   options=LAYOUTS,
                   value=lambda s: _input(s).get("xkbLayout"),
                   action="input_set_xkb_layout",
                   icon="input-keyboard-symbolic"),
            slider("repeat-delay", "p.devices.keyboard.repeat_delay",
                   description="p.devices.keyboard.repeat_delay.description",
                   min=150, max=600, step=25, suffix=" ms",
                   value=lambda s: max(150, min(600, int(_input(s).get("repeatDelay") or 300))),
                   action="input_set_repeat_delay",
                   args=lambda s, v: (int(round(v)),)),
            slider("repeat-rate", "p.devices.keyboard.repeat_rate",
                   description="p.devices.keyboard.repeat_rate.description",
                   min=10, max=60, step=5, suffix=" /s",
                   value=lambda s: max(10, min(60, int(_input(s).get("repeatRate") or 30))),
                   action="input_set_repeat_rate",
                   args=lambda s, v: (int(round(v)),)),
            switch("numlock", "p.devices.keyboard.numlock",
                   value=lambda s: bool(_input(s).get("numlock", True)),
                   action="input_toggle_numlock"),
            switch("focus-follows", "p.devices.keyboard.focus",
                   value=lambda s: bool(_input(s).get("focusFollowsMouse")),
                   action="input_toggle_focus_follows_mouse"),
            button("input-edit", "p.devices.keyboard.edit",
                   label="p.devices.keyboard.edit.label",
                   action="open_config",
                   args=(backend.settings_path("input.kdl"),),
                   icon="document-edit-symbolic"),
        ],
    )

    tablet_output_options = [("", "p.devices.tablet.output.all")] + [
        (str(m.get("port")), f"{m.get('port')} — {m.get('model') or m.get('port')}")
        for m in (_display(status).get("monitors") or []) if m.get("port")
    ]

    tablet = Section(
        "p.devices.tablet.title",
        description="p.devices.tablet.description",
        rows=[
            switch("tablet-off", "p.devices.tablet.off",
                   value=lambda s: bool(_input(s).get("tabletOff")),
                   action="input_toggle_tablet",
                   icon="input-tablet-symbolic"),
            switch("tablet-left", "p.devices.tablet.left",
                   enabled=lambda s: not bool(_input(s).get("tabletOff")),
                   value=lambda s: bool(_input(s).get("tabletLeftHanded")),
                   action="input_toggle_tablet_left_handed"),
            switch("tablet-mouse", "p.devices.tablet.mouse",
                   description="p.devices.tablet.mouse.description",
                   enabled=lambda s: not bool(_input(s).get("tabletOff")),
                   value=lambda s: bool(_input(s).get("tabletMouseMode")),
                   action="input_toggle_tablet_mouse_mode"),
            select("tablet-output", "p.devices.tablet.output",
                   options=tablet_output_options,
                   enabled=lambda s: not bool(_input(s).get("tabletOff")),
                   value=lambda s: str(_input(s).get("tabletMapToOutput") or ""),
                   action="input_set_tablet_output",
                   args=lambda s, v: (v,),
                   icon="video-display-symbolic"),
            slider("tablet-speed", "p.devices.tablet.speed",
                   min=15, max=100, step=5, suffix=" %",
                   enabled=lambda s: (not bool(_input(s).get("tabletOff"))) and bool(_input(s).get("tabletMouseMode")),
                   value=lambda s: max(15, min(100, int(_input(s).get("tabletMouseSpeed") or 40))),
                   action="input_set_tablet_speed",
                   args=lambda s, v: (str(int(v)),)),
            spin("tablet-scroll-step", "p.devices.tablet.scroll_step",
                 min=50, max=800, step=25,
                 enabled=lambda s: not bool(_input(s).get("tabletOff")),
                 value=lambda s: max(50, min(800, int(_input(s).get("tabletScrollStep") or 300))),
                 action="input_set_tablet_scroll_step",
                 args=lambda s, v: (str(int(v)),)),
            switch("tablet-invert", "p.devices.tablet.scroll_invert",
                   enabled=lambda s: not bool(_input(s).get("tabletOff")),
                   value=lambda s: bool(_input(s).get("tabletScrollInvert")),
                   action="input_toggle_tablet_scroll_invert"),
            select("tablet-button", "p.devices.tablet.button",
                   options=[
                       ("scroll", "p.devices.tablet.button.scroll"),
                       ("right", "p.devices.tablet.button.right"),
                       ("middle", "p.devices.tablet.button.middle"),
                   ],
                   enabled=lambda s: not bool(_input(s).get("tabletOff")),
                   value=lambda s: str(_input(s).get("tabletUpperButton") or "scroll"),
                   action="input_set_tablet_button",
                   args=lambda s, v: (v,)),
        ],
    )

    for section in (screens, nightlight, pointer, touchpad, keyboard, tablet):
        root.append(section.build(status, ctx))
    return root


def _monitor_brightness(status, port):
    for mon in (_display(status).get("monitors") or []):
        if str(mon.get("port")) == str(port):
            return int(mon.get("brightness") or 100)
    return 100


def _primary_port(status):
    for mon in (_display(status).get("monitors") or []):
        if mon.get("is_primary") or mon.get("primary"):
            return str(mon.get("port"))
    return None


def _monitor_mode(status, port):
    for mon in (_display(status).get("monitors") or []):
        if str(mon.get("port")) == str(port):
            return mon.get("mode")
    return None


def _monitor_transform(status, port):
    for mon in (_display(status).get("monitors") or []):
        if str(mon.get("port")) == str(port):
            tf = str(mon.get("transform") or "Normal")
            return "Normal" if tf.lower() in ("normal", "0", "") else tf
    return "Normal"


def _monitor_scale(status, port):
    for mon in (_display(status).get("monitors") or []):
        if str(mon.get("port")) == str(port):
            try:
                val = float(mon.get("scale") or 1.0)
            except (TypeError, ValueError):
                return "1.0"
            if val == int(val):
                return f"{int(val)}.0"
            return f"{val:.2f}".rstrip("0")
    return "1.0"


def _monitor_x(status, port) -> int:
    for mon in (_display(status).get("monitors") or []):
        if str(mon.get("port")) == str(port):
            return int(mon.get("x") or 0)
    return 0


def _monitor_y(status, port) -> int:
    for mon in (_display(status).get("monitors") or []):
        if str(mon.get("port")) == str(port):
            return int(mon.get("y") or 0)
    return 0


def _monitor_icc(status, port) -> str:
    for mon in (_display(status).get("monitors") or []):
        if str(mon.get("port")) == str(port):
            return str(mon.get("icc_profile") or "none")
    return "none"
