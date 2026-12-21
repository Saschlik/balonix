"""Focus / Pomodoro tab mixin for Balonix Uhr."""

from __future__ import annotations

import time

import cairo
import gi

gi.require_version("Gtk", "4.0")
from gi.repository import Gtk

import state as st
from ui_helpers import _clear_box, _draw_progress_ring


class PomodoroTabMixin:
    """Builds and controls the Focus / Pomodoro timer page."""

    def _build_pomodoro_page(self):
        box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=16)
        box.set_margin_top(18)
        box.set_margin_bottom(22)
        box.set_margin_start(22)
        box.set_margin_end(22)
        box.set_valign(Gtk.Align.CENTER)

        phase_row = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=8)
        phase_row.set_halign(Gtk.Align.CENTER)
        self._pomo_phase_btns: dict[str, Gtk.Button] = {}
        for ph, key in (("work", "pomo_work"), ("short_break", "pomo_short"), ("long_break", "pomo_long")):
            btn = Gtk.Button(label=self._t[key])
            btn.add_css_class("clock-chip")
            btn.connect("clicked", lambda _b, p=ph: self._set_pomo_phase(p))
            phase_row.append(btn)
            self._pomo_phase_btns[ph] = btn
        box.append(phase_row)

        overlay = Gtk.Overlay()
        overlay.set_halign(Gtk.Align.CENTER)
        overlay.set_valign(Gtk.Align.CENTER)
        overlay.set_size_request(210, 210)

        self._pomo_ring = Gtk.DrawingArea()
        setattr(self._pomo_ring, "_is_pomo_ring", True)
        self._pomo_ring.set_size_request(210, 210)
        self._pomo_ring.set_draw_func(self._draw_pomo_ring)
        self._ring_widgets.append(self._pomo_ring)
        overlay.set_child(self._pomo_ring)

        center_col = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=4)
        center_col.set_halign(Gtk.Align.CENTER)
        center_col.set_valign(Gtk.Align.CENTER)

        self._pomo_digits_lbl = Gtk.Label(label="25:00")
        self._pomo_digits_lbl.add_css_class("clock-hero-digits")
        center_col.append(self._pomo_digits_lbl)

        self._pomo_phase_lbl = Gtk.Label(label=self._t["pomo_work"])
        self._pomo_phase_lbl.add_css_class("clock-subtitle")
        center_col.append(self._pomo_phase_lbl)
        overlay.add_overlay(center_col)
        box.append(overlay)

        self._pomo_dots_row = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=8)
        self._pomo_dots_row.set_halign(Gtk.Align.CENTER)
        box.append(self._pomo_dots_row)

        ctrl_row = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=10)
        ctrl_row.set_halign(Gtk.Align.CENTER)

        self._pomo_toggle_btn = Gtk.Button(label=self._t["sw_start"])
        self._pomo_toggle_btn.add_css_class("clock-btn-primary")
        self._pomo_toggle_btn.connect("clicked", lambda _b: self._toggle_pomo())
        ctrl_row.append(self._pomo_toggle_btn)

        skip_btn = Gtk.Button(label=self._t["pomo_skip"])
        skip_btn.add_css_class("clock-btn-secondary")
        skip_btn.connect("clicked", lambda _b: self._skip_pomo_phase())
        ctrl_row.append(skip_btn)

        reset_btn = Gtk.Button(label=self._t["reset"])
        reset_btn.add_css_class("clock-btn-secondary")
        reset_btn.connect("clicked", lambda _b: self._reset_pomo())
        ctrl_row.append(reset_btn)
        box.append(ctrl_row)

        cfg_card = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=10)
        cfg_card.add_css_class("clock-card")
        cfg_card.set_halign(Gtk.Align.CENTER)

        dur_row = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=8)
        dur_lbl = Gtk.Label(label=f"{self._t['pomo_duration']}:")
        dur_lbl.add_css_class("clock-subtitle")
        dur_row.append(dur_lbl)
        self._pomo_dur_btns: dict[int, Gtk.Button] = {}
        for mins in (15, 25, 45, 50):
            b = Gtk.Button(label=f"{mins}m")
            b.add_css_class("clock-chip")
            b.connect("clicked", lambda _b, m=mins: self._set_pomo_work_mins(m))
            dur_row.append(b)
            self._pomo_dur_btns[mins] = b
        cfg_card.append(dur_row)

        self._pomo_dnd_btn = Gtk.Button(label=self._t["pomo_dnd"])
        self._pomo_dnd_btn.add_css_class("clock-chip")
        self._pomo_dnd_btn.connect("clicked", lambda _b: self._toggle_pomo_dnd())
        cfg_card.append(self._pomo_dnd_btn)

        box.append(cfg_card)
        self._stack.add_named(box, "pomodoro")

    def _pomo_phase_total_secs(self, pomo: dict) -> int:
        return st.pomodoro_phase_total_secs(pomo)

    def _draw_pomo_ring(self, area: Gtk.DrawingArea, cr: cairo.Context, w: int, h: int):
        pomo = self._state.get("pomodoro", {})
        total = float(self._pomo_phase_total_secs(pomo))
        now = int(time.time())
        rem = (
            max(0, int(pomo.get("end_epoch") or 0) - now)
            if pomo.get("running")
            else int(pomo.get("remaining_secs") or int(total))
        )
        _draw_progress_ring(area, cr, w, h, rem / total, 9.0)

    def _update_pomodoro_dynamic(self):
        pomo = self._state.get("pomodoro", {})
        now = int(time.time())
        rem = (
            max(0, int(pomo.get("end_epoch") or 0) - now)
            if pomo.get("running")
            else int(pomo.get("remaining_secs") or self._pomo_phase_total_secs(pomo))
        )
        self._pomo_digits_lbl.set_label(st.format_countdown(rem))
        self._pomo_ring.queue_draw()

    def _refresh_pomodoro_ui(self):
        pomo = self._state.get("pomodoro", {})
        ph = pomo.get("phase", "work")
        for key, btn in self._pomo_phase_btns.items():
            if key == ph:
                btn.add_css_class("active")
            else:
                btn.remove_css_class("active")

        phase_name = {
            "work": self._t["pomo_work"],
            "short_break": self._t["pomo_short"],
            "long_break": self._t["pomo_long"],
        }.get(ph, self._t["pomo_work"])
        cycle = int(pomo.get("cycle") or 1)
        total_cycles = int(pomo.get("cycles_before_long") or 4)
        self._pomo_phase_lbl.set_label(f"{phase_name} · {self._t['pomo_cycle']} {cycle}/{total_cycles}")
        self._pomo_toggle_btn.set_label(self._t["pause"] if pomo.get("running") else self._t["sw_start"])

        work_m = int(pomo.get("work_mins") or 25)
        for m, btn in self._pomo_dur_btns.items():
            if m == work_m:
                btn.add_css_class("active")
            else:
                btn.remove_css_class("active")

        if pomo.get("focus_dnd"):
            self._pomo_dnd_btn.add_css_class("active")
        else:
            self._pomo_dnd_btn.remove_css_class("active")

        _clear_box(self._pomo_dots_row)
        for idx in range(1, total_cycles + 1):
            dot = Gtk.Box()
            dot.add_css_class("clock-cycle-dot")
            if idx <= cycle:
                dot.add_css_class("done")
            self._pomo_dots_row.append(dot)

        self._update_pomodoro_dynamic()

    def _set_pomo_phase(self, phase: str):
        pomo = self._state["pomodoro"]
        if pomo.get("running") and pomo.get("focus_dnd"):
            st.set_focus_dnd(False)
        pomo["phase"] = phase
        pomo["running"] = False
        pomo["end_epoch"] = 0
        pomo["ringing"] = False
        pomo["fired_epoch"] = 0
        pomo["remaining_secs"] = self._pomo_phase_total_secs(pomo)
        self._save()
        self._refresh_pomodoro_ui()

    def _set_pomo_work_mins(self, mins: int):
        pomo = self._state["pomodoro"]
        pomo["work_mins"] = mins
        if not pomo.get("running") and pomo.get("phase") == "work":
            pomo["remaining_secs"] = mins * 60
        self._save()
        self._refresh_pomodoro_ui()

    def _toggle_pomo_dnd(self):
        pomo = self._state["pomodoro"]
        pomo["focus_dnd"] = not bool(pomo.get("focus_dnd"))
        if pomo.get("running") and pomo.get("phase") == "work":
            st.set_focus_dnd(bool(pomo["focus_dnd"]))
        self._save()
        self._refresh_pomodoro_ui()

    def _toggle_pomo(self):
        now = int(time.time())
        pomo = self._state["pomodoro"]
        if pomo.get("running"):
            rem = max(0, int(pomo.get("end_epoch") or 0) - now)
            pomo["running"] = False
            pomo["remaining_secs"] = rem
            pomo["end_epoch"] = 0
            if pomo.get("focus_dnd"):
                st.set_focus_dnd(False)
        else:
            rem = int(pomo.get("remaining_secs") or 0)
            if rem <= 0:
                rem = self._pomo_phase_total_secs(pomo)
            pomo["running"] = True
            pomo["remaining_secs"] = rem
            pomo["end_epoch"] = now + rem
            pomo["ringing"] = False
            pomo["fired_epoch"] = 0
            if pomo.get("focus_dnd") and pomo.get("phase") == "work":
                st.set_focus_dnd(True)
        self._save()
        self._refresh_pomodoro_ui()

    def _skip_pomo_phase(self):
        pomo = self._state["pomodoro"]
        cycle = int(pomo.get("cycle") or 1)
        max_cycles = int(pomo.get("cycles_before_long") or 4)
        ph = pomo.get("phase", "work")
        if ph == "work":
            next_ph = "long_break" if cycle >= max_cycles else "short_break"
        else:
            pomo["cycle"] = 1 if ph == "long_break" else min(max_cycles, cycle + 1)
            next_ph = "work"
        if pomo.get("focus_dnd"):
            st.set_focus_dnd(False)
        self._set_pomo_phase(next_ph)

    def _reset_pomo(self):
        pomo = self._state["pomodoro"]
        if pomo.get("focus_dnd"):
            st.set_focus_dnd(False)
        st.reset_pomodoro(pomo)
        self._save()
        self._refresh_pomodoro_ui()
