"""Klang — PipeWire-Ausgabe, Eingabe und Latenz (verifizierte Backend-Actions)."""

import gi

gi.require_version("Gtk", "4.0")
gi.require_version("Adw", "1")
from gi.repository import Gtk

import tokens as T
from i18n import tr
from widgets import Section, button, info, select, slider, switch


def _audio(s):
    return s.get("audio") or {}


def _clickclick(s):
    return _audio(s).get("clickclick") or {}


def _surround_value(s):
    val = str(_audio(s).get("surround_id") or _audio(s).get("surround_profile") or "Stereo")
    return "Stereo" if val in ("Keiner", "none", "disable", "Aktiv", "") else val


def _surround_options(s):
    profs = _audio(s).get("surround_profiles") or []
    if profs:
        return [(str(p.get("id")), str(p.get("label") or p.get("id"))) for p in profs if p.get("id")]
    return [
        ("Stereo", "Stereo (Surround deaktiviert)"),
        ("hear", "MIT KEMAR Reference (1994)"),
        ("sadie_kemar", "SADIE II KEMAR HATS (2018)"),
        ("sadie_ku100", "SADIE II Neumann KU 100"),
        ("oal_dflt", "OpenAL Soft (Standard)"),
        ("oal+", "OpenAL Soft (Wide)"),
        ("oal+++", "OpenAL Soft (Maximum)"),
        ("oal_cia0", "OpenAL Soft CIA Preset 0"),
    ]


def _default_name(items, key="name"):
    for item in items or []:
        if isinstance(item, dict) and (item.get("is_default") or item.get("default")) and item.get(key):
            return str(item[key])
    for item in items or []:
        if isinstance(item, dict) and item.get(key):
            return str(item[key])
    return "—"


def _options(items):
    """(Wert, Beschriftung) für ein Auswahlfeld — der Wert ist die Geräte-ID."""
    return [(str(item.get("id")), str(item.get("name") or item.get("id")))
            for item in (items or []) if item.get("id") is not None]


def _default_id(items):
    for item in items or []:
        if item.get("is_default") or item.get("default"):
            return str(item.get("id"))
    return None


def build(window, status) -> Gtk.Widget:
    from window import PageCtx

    ctx = PageCtx(window, "audio")
    root = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=T.SPACE["xxl"])

    sinks = _audio(status).get("sinks")
    sources = _audio(status).get("sources")

    output = Section(
        "p.audio.output.title",
        rows=[
            select("default-sink", "p.audio.output.default",
                   options=_options(sinks),
                   value=lambda s: _default_id(_audio(s).get("sinks")),
                   action="audio_set_default",
                   args=lambda s, v: (v,),
                   icon="audio-speakers-symbolic"),
            slider("volume", "p.audio.output.volume",
                   min=0, max=100, step=1, suffix=" %",
                   value=lambda s: round(float(_audio(s).get("volume") or 0) * 100),
                   action="audio_set_volume",
                   args=lambda s, v: ("sink", round(float(v) / 100.0, 2)),
                   icon="audio-volume-high-symbolic"),
            switch("mute", "p.audio.output.mute",
                   value=lambda s: bool(_audio(s).get("volume_muted")),
                   action="audio_toggle_mute",
                   icon="audio-volume-muted-symbolic"),
            button("cycle", "p.audio.output.cycle",
                   label="p.audio.output.cycle.label",
                   action="audio_cycle_sink",
                   icon="media-skip-forward-symbolic"),
        ],
    )

    source = Section(
        "p.audio.input.title",
        rows=[
            select("default-source", "p.audio.input.default",
                   options=_options(sources),
                   value=lambda s: _default_id(_audio(s).get("sources")),
                   action="audio_set_default",
                   args=lambda s, v: (v,),
                   icon="audio-input-microphone-symbolic"),
            slider("mic-volume", "p.audio.input.volume",
                   min=0, max=100, step=1, suffix=" %",
                   value=lambda s: round(float(_audio(s).get("mic_volume") or 0) * 100),
                   action="audio_set_volume",
                   args=lambda s, v: ("source", round(float(v) / 100.0, 2)),
                   icon="audio-input-microphone-symbolic"),
            switch("mic-mute", "p.audio.input.mute",
                   value=lambda s: bool(_audio(s).get("mic_muted")),
                   action="audio_toggle_mic_mute",
                   icon="microphone-disabled-symbolic"),
            button("source-cycle", "p.audio.input.cycle",
                   label="p.audio.output.cycle.label",
                   action="audio_cycle_source",
                   icon="media-skip-forward-symbolic"),
        ],
    )

    surround = Section(
        "p.audio.surround.title",
        description="p.audio.surround.description",
        rows=[
            select("surround-profile", "p.audio.surround.profile",
                   options=_surround_options(status),
                   value=_surround_value,
                   action="audio_set_surround",
                   args=lambda s, v: (v,),
                   icon="audio-headphones-symbolic"),
        ],
    )

    cc_presets = [str(p) for p in (_clickclick(status).get("presets") or []) if p]
    if not cc_presets and _clickclick(status).get("preset"):
        cc_presets = [str(_clickclick(status).get("preset"))]
    preset_options = [(p, p.replace("_", " ").title()) for p in cc_presets] or [("balonix_cream", "Balonix Cream")]

    clickclick = Section(
        "p.audio.clickclick.title",
        description="p.audio.clickclick.description",
        rows=[
            switch("cc-active", "p.audio.clickclick.active",
                   description="p.audio.clickclick.active.description",
                   value=lambda s: bool(_clickclick(s).get("running")),
                   action="clickclick_set_active",
                   args=lambda s, v: ("true" if v else "false",),
                   icon="input-keyboard-symbolic"),
            select("cc-preset", "p.audio.clickclick.preset",
                   options=preset_options,
                   enabled=lambda s: bool(_clickclick(s).get("running")),
                   value=lambda s: str(_clickclick(s).get("preset") or ""),
                   action="clickclick_set_preset",
                   args=lambda s, v: (v,)),
            slider("cc-volume", "p.audio.clickclick.volume",
                   min=10, max=150, step=5, suffix=" %",
                   enabled=lambda s: bool(_clickclick(s).get("running")),
                   value=lambda s: int(round(float(_clickclick(s).get("volume") or 0.75) * 100)),
                   action="clickclick_set_volume",
                   args=lambda s, v: (str(int(v)),),
                   icon="audio-volume-medium-symbolic"),
            switch("cc-humanize", "p.audio.clickclick.humanize",
                   description="p.audio.clickclick.humanize.description",
                   enabled=lambda s: bool(_clickclick(s).get("running")),
                   value=lambda s: bool(_clickclick(s).get("humanize", True)),
                   action="clickclick_set_humanize",
                   args=lambda s, v: ("true" if v else "false",)),
            switch("cc-mice", "p.audio.clickclick.mice",
                   description="p.audio.clickclick.mice.description",
                   enabled=lambda s: bool(_clickclick(s).get("running")),
                   value=lambda s: bool(_clickclick(s).get("mice", True)),
                   action="clickclick_set_mice",
                   args=lambda s, v: ("true" if v else "false",),
                   icon="input-mouse-symbolic"),
            switch("cc-events", "p.audio.clickclick.events",
                   description="p.audio.clickclick.events.description",
                   value=lambda s: bool(_clickclick(s).get("events_enabled", True)),
                   action="clickclick_set_events",
                   args=lambda s, v: ("true" if v else "false",),
                   icon="preferences-desktop-sound-symbolic"),
            slider("cc-event-volume", "p.audio.clickclick.event_volume",
                   min=10, max=150, step=5, suffix=" %",
                   enabled=lambda s: bool(_clickclick(s).get("events_enabled", True)),
                   value=lambda s: int(round(float(_clickclick(s).get("event_volume") or 0.65) * 100)),
                   action="clickclick_set_event_volume",
                   args=lambda s, v: (str(int(v)),),
                   icon="audio-volume-low-symbolic"),
            select("cc-routing", "p.audio.clickclick.routing",
                   options=[
                       ("direct", "p.audio.clickclick.routing.direct"),
                       ("surround", "p.audio.clickclick.routing.surround"),
                       ("default", "p.audio.clickclick.routing.default"),
                   ],
                   enabled=lambda s: bool(_clickclick(s).get("running")),
                   value=lambda s: str(_clickclick(s).get("sink_mode") or "direct"),
                   action="clickclick_set_routing",
                   args=lambda s, v: (v,)),
        ],
    )

    latency = Section(
        "p.audio.latency.title",
        description="p.audio.latency.description",
        rows=[
            select("quantum", "p.audio.latency.quantum",
                   options=[(128, "128"), (256, "256"), (512, "512"), (1024, "1024")],
                   value=lambda s: _audio(s).get("quantum"),
                   action="audio_set_latency",
                   icon="preferences-system-time-symbolic"),
            info("latency-ms", "p.audio.latency.ms",
                 value=lambda s: _latency_text(_audio(s).get("quantum")),
                 mono=True),
        ],
    )

    for section in (output, source, surround, clickclick, latency):
        root.append(section.build(status, ctx))
    return root


def _latency_text(quantum):
    try:
        q = float(quantum)
        return f"{q / 48.0:.1f} ms"
    except (TypeError, ValueError):
        return "—"
