"""
Balonix Uhr — Native GTK4 / Libadwaita UI (Timer, Fokus, Wecker, Stoppuhr, Weltuhr)
"""

from __future__ import annotations

import os
import time
import zoneinfo

import gi

gi.require_version("Gtk", "4.0")
gi.require_version("Adw", "1")
from gi.repository import Adw, Gio, GLib, Gtk

import state as st
from catalog import STRINGS, TAB_ALIASES, get_ui_lang, resolve_tab  # noqa: F401
from tabs import (
    AlarmTabMixin,
    PomodoroTabMixin,
    StopwatchTabMixin,
    TimerTabMixin,
    WorldTabMixin,
)


class ClockWindow(
    TimerTabMixin,
    PomodoroTabMixin,
    AlarmTabMixin,
    StopwatchTabMixin,
    WorldTabMixin,
    Adw.ApplicationWindow,
):
    """Main Balonix Uhr window combining all 5 clock tabs and live state sync."""

    def __init__(self, app: Adw.Application, initial_tab: str = "timer"):
        super().__init__(application=app)
        self._lang = get_ui_lang()
        self._t = STRINGS[self._lang]
        self._state = st.ensure_state_exists()
        self._external_timers: list[dict] = st.load_external_balo_timers()
        self._current_tab = resolve_tab(initial_tab)
        self._state_mtime = 0.0
        self._sw_tick_id: int | None = None
        self._sec_tick_id: int | None = None
        self._dir_monitor = None
        self._watch_debounce: int | None = None
        self._all_tzs = sorted(zoneinfo.available_timezones())

        self._timer_card_refs: dict[str, dict] = {}
        self._ext_card_refs: list[dict] = []
        self._ring_widgets: list[Gtk.DrawingArea] = []

        self.set_title(self._t["app_title"])
        self.add_css_class("clock-window")
        self.set_default_size(780, 650)
        self.set_size_request(560, 480)

        self.connect("close-request", self._on_close_request)

        root = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=0)
        self.set_content(root)

        header = Adw.HeaderBar()
        header.add_css_class("flat")
        header.set_show_end_title_buttons(True)

        tab_strip = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=4)
        tab_strip.add_css_class("clock-tab-strip")
        self._tab_buttons: dict[str, Gtk.Button] = {}
        for tab_id, label_key in (
            ("timer", "tab_timer"),
            ("pomodoro", "tab_pomodoro"),
            ("alarm", "tab_alarm"),
            ("stopwatch", "tab_stopwatch"),
            ("world", "tab_world"),
        ):
            btn = Gtk.Button(label=self._t[label_key])
            btn.add_css_class("clock-pill-tab")
            btn.connect("clicked", lambda _b, tid=tab_id: self.select_tab(tid))
            tab_strip.append(btn)
            self._tab_buttons[tab_id] = btn

        header.set_title_widget(tab_strip)
        root.append(header)

        self._alert_banner = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=12)
        self._alert_banner.add_css_class("clock-banner-alert")
        self._alert_banner.set_margin_start(18)
        self._alert_banner.set_margin_end(18)
        self._alert_banner.set_margin_top(6)
        self._alert_banner.set_visible(False)

        self._alert_label = Gtk.Label(label=self._t["alert_active"])
        self._alert_label.add_css_class("clock-title")
        self._alert_label.set_xalign(0)
        self._alert_label.set_hexpand(True)
        self._alert_banner.append(self._alert_label)

        self._snooze_btn = Gtk.Button(label=self._t["alert_snooze"])
        self._snooze_btn.add_css_class("clock-btn-secondary")
        self._snooze_btn.connect("clicked", lambda _b: self._dismiss_alerts(snooze=5))
        self._alert_banner.append(self._snooze_btn)

        dismiss_btn = Gtk.Button(label=self._t["alert_dismiss"])
        dismiss_btn.add_css_class("clock-btn-secondary")
        dismiss_btn.connect("clicked", lambda _b: self._dismiss_alerts(snooze=0))
        self._alert_banner.append(dismiss_btn)
        root.append(self._alert_banner)

        self._stack = Gtk.Stack()
        self._stack.set_transition_type(Gtk.StackTransitionType.CROSSFADE)
        self._stack.set_transition_duration(150)
        self._stack.set_vexpand(True)
        self._stack.set_hexpand(True)
        root.append(self._stack)

        self._build_timer_page()
        self._build_pomodoro_page()
        self._build_alarm_page()
        self._build_stopwatch_page()
        self._build_world_page()

        self.select_tab(self._current_tab)
        self._refresh_all_views()
        self._start_monitors_and_ticks()

    def on_theme_reloaded(self):
        for ring in self._ring_widgets:
            ring.queue_draw()

    def _on_close_request(self, *_args):
        if self._sec_tick_id:
            GLib.source_remove(self._sec_tick_id)
            self._sec_tick_id = None
        if self._sw_tick_id:
            GLib.source_remove(self._sw_tick_id)
            self._sw_tick_id = None
        if self._watch_debounce:
            GLib.source_remove(self._watch_debounce)
            self._watch_debounce = None
        if self._dir_monitor:
            try:
                self._dir_monitor.cancel()
            except Exception:
                pass
            self._dir_monitor = None
        return False

    def _start_monitors_and_ticks(self):
        state_dir = st.get_state_dir()
        os.makedirs(state_dir, mode=0o700, exist_ok=True)
        try:
            mon = Gio.File.new_for_path(state_dir).monitor_directory(
                Gio.FileMonitorFlags.NONE, None
            )
            mon.connect("changed", self._on_state_dir_changed)
            self._dir_monitor = mon
        except Exception:
            pass

        self._sec_tick_id = GLib.timeout_add(1000, self._on_second_tick)
        self._sync_stopwatch_tick()

    def _on_state_dir_changed(self, _mon, file_obj, *_args):
        name = file_obj.get_basename() if file_obj else ""
        if name not in ("clock_state.json", "scheduled_actions.json", "time_tracker.json"):
            return
        if self._watch_debounce:
            GLib.source_remove(self._watch_debounce)
        self._watch_debounce = GLib.timeout_add(60, self._debounced_reload_from_disk)

    def _debounced_reload_from_disk(self):
        self._watch_debounce = None
        self.refresh_from_disk()
        return GLib.SOURCE_REMOVE

    def refresh_from_disk(self):
        self._state = st.load_state()
        self._external_timers = st.load_external_balo_timers()
        self._refresh_all_views()

    def _save(self):
        self._state = st.save_state(self._state)
        self._refresh_alert_banner()

    def _on_second_tick(self):
        self._state, changed = st.tick_state(self._state, trigger_notifications=True)
        self._external_timers = st.load_external_balo_timers()
        if changed:
            self._refresh_all_views()
        else:
            self._tick_visible_labels()
        return GLib.SOURCE_CONTINUE

    def _tick_visible_labels(self):
        now = int(time.time())
        self._refresh_alert_banner()

        if self._current_tab == "timer":
            if len(self._ext_card_refs) != len(self._external_timers):
                self._rebuild_external_timer_cards()
            else:
                for idx, ext in enumerate(self._external_timers):
                    rem = max(0, int(ext["end_epoch"]) - now)
                    self._ext_card_refs[idx]["time_lbl"].set_label(st.format_countdown(rem))

            for t in self._state.get("timers", []):
                tid = str(t.get("id", ""))
                refs = self._timer_card_refs.get(tid)
                if not refs:
                    self._rebuild_timer_cards()
                    break
                rem = (
                    max(0, int(t.get("end_epoch", 0)) - now)
                    if t.get("status") == "running"
                    else int(t.get("remaining_secs", 0))
                )
                refs["time_lbl"].set_label(st.format_countdown(rem))
                refs["ring"].queue_draw()

        elif self._current_tab == "pomodoro":
            self._update_pomodoro_dynamic()

        elif self._current_tab == "alarm":
            self._update_alarm_etas()

        elif self._current_tab == "world":
            self._update_world_clocks()

    def select_tab(self, tab_id: str):
        resolved = resolve_tab(tab_id)
        self._current_tab = resolved
        for tid, btn in self._tab_buttons.items():
            if tid == resolved:
                btn.add_css_class("active")
            else:
                btn.remove_css_class("active")
        self._stack.set_visible_child_name(resolved)
        self._sync_stopwatch_tick()
        self._tick_visible_labels()

    def _refresh_alert_banner(self):
        has_alert = st.has_any_ringing(self._state)
        self._alert_banner.set_visible(has_alert)
        has_ringing_alarm = any(a.get("ringing") for a in self._state.get("alarms", []))
        self._snooze_btn.set_visible(has_ringing_alarm)

    def _dismiss_alerts(self, snooze: int = 0):
        self._state = st.acknowledge_all_ringing(self._state, snooze_mins=snooze)
        self._refresh_all_views()

    def _refresh_all_views(self):
        self._refresh_alert_banner()
        self._rebuild_timer_cards()
        self._rebuild_external_timer_cards()
        self._refresh_pomodoro_ui()
        self._rebuild_alarm_cards()
        self._refresh_stopwatch_ui()
        self._refresh_world_ui()
        self._sync_stopwatch_tick()
