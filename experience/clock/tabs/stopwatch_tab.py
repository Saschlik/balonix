"""Stopwatch tab mixin for Balonix Uhr."""

from __future__ import annotations

import time

import gi

gi.require_version("Gtk", "4.0")
from gi.repository import GLib, Gtk

import state as st
from ui_helpers import _clear_box, _copy_clipboard


class StopwatchTabMixin:
    """Builds and controls the millisecond stopwatch & lap splits."""

    def _build_stopwatch_page(self):
        box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=16)
        box.set_margin_top(22)
        box.set_margin_bottom(22)
        box.set_margin_start(20)
        box.set_margin_end(20)

        hero = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=14)
        hero.add_css_class("clock-card")

        self._sw_digits_lbl = Gtk.Label(label="00:00.00")
        self._sw_digits_lbl.add_css_class("clock-hero-digits")
        self._sw_digits_lbl.set_halign(Gtk.Align.CENTER)
        hero.append(self._sw_digits_lbl)

        btn_row = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=10)
        btn_row.set_halign(Gtk.Align.CENTER)

        self._sw_start_btn = Gtk.Button(label=self._t["sw_start"])
        self._sw_start_btn.add_css_class("clock-btn-primary")
        self._sw_start_btn.connect("clicked", lambda _b: self._toggle_stopwatch())
        btn_row.append(self._sw_start_btn)

        self._sw_lap_btn = Gtk.Button(label=self._t["sw_lap"])
        self._sw_lap_btn.add_css_class("clock-btn-secondary")
        self._sw_lap_btn.connect("clicked", lambda _b: self._lap_stopwatch())
        btn_row.append(self._sw_lap_btn)

        reset_btn = Gtk.Button(label=self._t["sw_reset"])
        reset_btn.add_css_class("clock-btn-secondary")
        reset_btn.connect("clicked", lambda _b: self._reset_stopwatch())
        btn_row.append(reset_btn)

        self._sw_copy_btn = Gtk.Button(label=self._t["sw_copy"])
        self._sw_copy_btn.add_css_class("clock-btn-secondary")
        self._sw_copy_btn.connect("clicked", lambda _b: self._copy_stopwatch_laps())
        btn_row.append(self._sw_copy_btn)

        hero.append(btn_row)
        box.append(hero)

        laps_head = Gtk.Label(label=self._t["sw_laps"])
        laps_head.add_css_class("clock-eyebrow")
        laps_head.set_xalign(0)
        box.append(laps_head)

        scroll = Gtk.ScrolledWindow(hscrollbar_policy=Gtk.PolicyType.NEVER, vscrollbar_policy=Gtk.PolicyType.AUTOMATIC)
        scroll.set_vexpand(True)
        self._sw_laps_box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=6)
        scroll.set_child(self._sw_laps_box)
        box.append(scroll)

        self._stack.add_named(box, "stopwatch")

    def _current_stopwatch_ms(self) -> int:
        sw = self._state.get("stopwatch", {})
        acc = int(sw.get("accumulated_ms") or 0)
        if sw.get("running") and int(sw.get("started_epoch_ms") or 0) > 0:
            now_ms = int(time.time() * 1000)
            return acc + max(0, now_ms - int(sw["started_epoch_ms"]))
        return acc

    def _sync_stopwatch_tick(self):
        sw = self._state.get("stopwatch", {})
        should_run = bool(sw.get("running")) and self._current_tab == "stopwatch"
        if should_run and self._sw_tick_id is None:
            self._sw_tick_id = GLib.timeout_add(33, self._on_sw_tick)
        elif not should_run and self._sw_tick_id is not None:
            GLib.source_remove(self._sw_tick_id)
            self._sw_tick_id = None

    def _on_sw_tick(self):
        if self._current_tab != "stopwatch" or not self._state.get("stopwatch", {}).get("running"):
            self._sw_tick_id = None
            return GLib.SOURCE_REMOVE
        self._sw_digits_lbl.set_label(st.format_stopwatch(self._current_stopwatch_ms()))
        return GLib.SOURCE_CONTINUE

    def _refresh_stopwatch_ui(self):
        sw = self._state.get("stopwatch", {})
        running = bool(sw.get("running"))
        self._sw_digits_lbl.set_label(st.format_stopwatch(self._current_stopwatch_ms()))
        self._sw_start_btn.set_label(self._t["sw_stop"] if running else self._t["sw_start"])
        self._sw_lap_btn.set_sensitive(running)

        _clear_box(self._sw_laps_box)
        laps = sw.get("laps") or []
        self._sw_copy_btn.set_sensitive(len(laps) > 0)
        if not laps:
            empty = Gtk.Label(label=self._t["sw_empty"])
            empty.add_css_class("clock-subtitle")
            empty.set_xalign(0)
            self._sw_laps_box.append(empty)
            return

        splits = [int(l.get("split_ms") or 0) for l in laps]
        min_split = min(splits) if len(splits) >= 2 else -1
        max_split = max(splits) if len(splits) >= 2 else -1

        for lap in laps:
            row = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=12)
            row.add_css_class("clock-lap-row")
            num_lbl = Gtk.Label(label=f"#{lap.get('num', 1)}")
            num_lbl.add_css_class("clock-title")
            row.append(num_lbl)

            sp_ms = int(lap.get("split_ms") or 0)
            if sp_ms == min_split:
                b = Gtk.Label(label=self._t["sw_fastest"])
                b.add_css_class("clock-badge-accent")
                row.append(b)
            elif sp_ms == max_split:
                b = Gtk.Label(label=self._t["sw_slowest"])
                b.add_css_class("clock-badge-danger")
                row.append(b)

            spacer = Gtk.Box()
            spacer.set_hexpand(True)
            row.append(spacer)

            split_lbl = Gtk.Label(label=f"+{st.format_stopwatch(sp_ms)}")
            split_lbl.add_css_class("clock-mono-badge")
            row.append(split_lbl)

            tot_lbl = Gtk.Label(label=st.format_stopwatch(int(lap.get("total_ms") or 0)))
            tot_lbl.add_css_class("clock-subtitle")
            row.append(tot_lbl)
            self._sw_laps_box.append(row)

    def _toggle_stopwatch(self):
        sw = self._state["stopwatch"]
        now_ms = int(time.time() * 1000)
        if sw.get("running"):
            sw["accumulated_ms"] = self._current_stopwatch_ms()
            sw["started_epoch_ms"] = 0
            sw["running"] = False
        else:
            sw["started_epoch_ms"] = now_ms
            sw["running"] = True
        self._save()
        self._refresh_stopwatch_ui()
        self._sync_stopwatch_tick()

    def _lap_stopwatch(self):
        sw = self._state["stopwatch"]
        if not sw.get("running"):
            return
        total = self._current_stopwatch_ms()
        laps = sw.get("laps") or []
        prev_total = int(laps[0]["total_ms"]) if laps else 0
        laps.insert(0, {
            "num": len(laps) + 1,
            "split_ms": max(0, total - prev_total),
            "total_ms": total,
        })
        sw["laps"] = laps
        self._save()
        self._refresh_stopwatch_ui()

    def _reset_stopwatch(self):
        self._state["stopwatch"] = {
            "running": False,
            "started_epoch_ms": 0,
            "accumulated_ms": 0,
            "laps": [],
        }
        self._save()
        self._refresh_stopwatch_ui()
        self._sync_stopwatch_tick()

    def _copy_stopwatch_laps(self):
        laps = self._state.get("stopwatch", {}).get("laps") or []
        if not laps:
            return
        lines = [
            f"#{l['num']}\t+{st.format_stopwatch(l['split_ms'])}\t{st.format_stopwatch(l['total_ms'])}"
            for l in reversed(laps)
        ]
        _copy_clipboard("\n".join(lines))
        self._sw_copy_btn.set_label(self._t["sw_copied"])
        GLib.timeout_add(1600, lambda: self._sw_copy_btn.set_label(self._t["sw_copy"]) or False)
