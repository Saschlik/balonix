"""Timer tab mixin for Balonix Uhr."""

from __future__ import annotations

import datetime as dt
import time

import gi

gi.require_version("Gtk", "4.0")
from gi.repository import Gtk

import state as st
from ui_helpers import _clear_box, _draw_progress_ring


class TimerTabMixin:
    """Builds and controls countdown timers & external Balo timers."""

    def _build_timer_page(self):
        scroll = Gtk.ScrolledWindow(hscrollbar_policy=Gtk.PolicyType.NEVER, vscrollbar_policy=Gtk.PolicyType.AUTOMATIC)
        box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=16)
        box.set_margin_top(14)
        box.set_margin_bottom(22)
        box.set_margin_start(20)
        box.set_margin_end(20)
        scroll.set_child(box)

        creator = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=12)
        creator.add_css_class("clock-card")

        lbl_eyebrow = Gtk.Label(label=self._t["new_timer"])
        lbl_eyebrow.add_css_class("clock-eyebrow")
        lbl_eyebrow.set_xalign(0)
        creator.append(lbl_eyebrow)

        presets_box = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=6)
        for mins, title in ((1, "1m"), (3, "3m"), (5, "5m"), (10, "10m"), (15, "15m"), (25, "25m"), (30, "30m"), (45, "45m"), (60, "60m")):
            chip = Gtk.Button(label=title)
            chip.add_css_class("clock-chip")
            chip.connect("clicked", lambda _b, m=mins: self._apply_timer_preset(m))
            presets_box.append(chip)
        creator.append(presets_box)

        self._t_hrs = 0
        self._t_mins = 10
        self._t_secs = 0

        stepper_row = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=12)
        stepper_row.set_halign(Gtk.Align.START)

        def make_stepper(unit_label: str, getter, setter, max_val: int):
            wrap = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=6)
            wrap.add_css_class("clock-stepper-box")
            minus = Gtk.Button(label="−")
            minus.add_css_class("clock-btn-icon")
            val_lbl = Gtk.Label(label=f"{getter():02d}")
            val_lbl.add_css_class("clock-stepper-val")
            val_lbl.set_xalign(0.5)
            plus = Gtk.Button(label="+")
            plus.add_css_class("clock-btn-icon")
            unit = Gtk.Label(label=unit_label)
            unit.add_css_class("clock-subtitle")

            def adjust(delta: int):
                nxt = (getter() + delta) % (max_val + 1)
                setter(nxt)
                val_lbl.set_label(f"{nxt:02d}")

            minus.connect("clicked", lambda _b: adjust(-1))
            plus.connect("clicked", lambda _b: adjust(1))
            wrap.append(minus)
            wrap.append(val_lbl)
            wrap.append(plus)
            wrap.append(unit)
            return wrap, val_lbl

        w_h, self._t_hrs_lbl = make_stepper(self._t["hours"], lambda: self._t_hrs, lambda v: setattr(self, "_t_hrs", v), 23)
        w_m, self._t_mins_lbl = make_stepper(self._t["minutes"], lambda: self._t_mins, lambda v: setattr(self, "_t_mins", v), 59)
        w_s, self._t_secs_lbl = make_stepper(self._t["seconds"], lambda: self._t_secs, lambda v: setattr(self, "_t_secs", v), 59)
        stepper_row.append(w_h)
        stepper_row.append(w_m)
        stepper_row.append(w_s)
        creator.append(stepper_row)

        action_row = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=10)
        self._timer_label_entry = Gtk.Entry()
        self._timer_label_entry.set_placeholder_text(self._t["timer_name_ph"])
        self._timer_label_entry.add_css_class("clock-entry")
        self._timer_label_entry.set_hexpand(True)
        self._timer_label_entry.connect("activate", lambda _e: self._create_custom_timer())
        action_row.append(self._timer_label_entry)

        start_btn = Gtk.Button(label=self._t["start_timer"])
        start_btn.add_css_class("clock-btn-primary")
        start_btn.connect("clicked", lambda _b: self._create_custom_timer())
        action_row.append(start_btn)
        creator.append(action_row)
        box.append(creator)

        t_head = Gtk.Label(label=self._t["running_timers"])
        t_head.add_css_class("clock-eyebrow")
        t_head.set_xalign(0)
        box.append(t_head)

        self._timers_list_box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=10)
        box.append(self._timers_list_box)

        self._ext_header = Gtk.Label(label=self._t["system_timers"])
        self._ext_header.add_css_class("clock-eyebrow")
        self._ext_header.set_xalign(0)
        box.append(self._ext_header)

        self._ext_list_box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=10)
        box.append(self._ext_list_box)

        self._stack.add_named(scroll, "timer")

    def _apply_timer_preset(self, mins: int):
        self._t_hrs = mins // 60
        self._t_mins = mins % 60
        self._t_secs = 0
        self._t_hrs_lbl.set_label(f"{self._t_hrs:02d}")
        self._t_mins_lbl.set_label(f"{self._t_mins:02d}")
        self._t_secs_lbl.set_label("00")
        self._create_custom_timer()

    def _create_custom_timer(self):
        total = self._t_hrs * 3600 + self._t_mins * 60 + self._t_secs
        if total <= 0:
            total = 60
        label = self._timer_label_entry.get_text().strip()
        self._timer_label_entry.set_text("")
        self._state["timers"].insert(0, st.make_timer(total, label))
        self._save()
        self._rebuild_timer_cards()

    def _rebuild_timer_cards(self):
        _clear_box(self._timers_list_box)
        self._timer_card_refs.clear()
        self._ring_widgets = [w for w in self._ring_widgets if getattr(w, "_is_pomo_ring", False)]

        timers = self._state.get("timers", [])
        if not timers:
            empty = Gtk.Label(label=self._t["no_timers"])
            empty.add_css_class("clock-subtitle")
            empty.set_xalign(0)
            self._timers_list_box.append(empty)
            return

        now = int(time.time())
        for timer in timers:
            tid = str(timer.get("id", ""))
            status = timer.get("status", "paused")
            end_ep = int(timer.get("end_epoch") or 0)
            rem = max(0, end_ep - now) if status == "running" else int(timer.get("remaining_secs") or 0)

            card = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=14)
            card.add_css_class("clock-card")

            ring = Gtk.DrawingArea()
            ring.set_size_request(56, 56)

            def draw_fn(area, cr, w, h, timer_id=tid):
                cur_t = next((x for x in self._state.get("timers", []) if str(x.get("id")) == timer_id), None)
                if not cur_t:
                    return
                c_dur = max(1, int(cur_t.get("duration_secs") or 1))
                c_now = int(time.time())
                c_rem = (
                    max(0, int(cur_t.get("end_epoch") or 0) - c_now)
                    if cur_t.get("status") == "running"
                    else int(cur_t.get("remaining_secs") or 0)
                )
                _draw_progress_ring(area, cr, w, h, c_rem / float(c_dur), 5.0)

            ring.set_draw_func(draw_fn)
            self._ring_widgets.append(ring)
            card.append(ring)

            info_col = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=2)
            info_col.set_valign(Gtk.Align.CENTER)
            info_col.set_hexpand(True)

            time_lbl = Gtk.Label(label=st.format_countdown(rem))
            time_lbl.add_css_class("clock-card-digits")
            time_lbl.set_xalign(0)
            info_col.append(time_lbl)

            end_str = ""
            if status == "running" and end_ep > 0:
                end_dt = dt.datetime.fromtimestamp(end_ep)
                end_str = f" · {self._t['finished_at']} {end_dt.strftime('%H:%M')}"
            elif status == "finished":
                end_str = f" · {self._t['done']}"

            sub_lbl = Gtk.Label(label=f"{timer.get('label') or 'Timer'}{end_str}")
            sub_lbl.add_css_class("clock-subtitle")
            sub_lbl.set_xalign(0)
            info_col.append(sub_lbl)
            card.append(info_col)

            ctrls = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=6)
            ctrls.set_valign(Gtk.Align.CENTER)

            plus1 = Gtk.Button(label="+1m")
            plus1.add_css_class("clock-chip")
            plus1.connect("clicked", lambda _b, timer_id=tid: self._add_timer_secs(timer_id, 60))
            ctrls.append(plus1)

            plus5 = Gtk.Button(label="+5m")
            plus5.add_css_class("clock-chip")
            plus5.connect("clicked", lambda _b, timer_id=tid: self._add_timer_secs(timer_id, 300))
            ctrls.append(plus5)

            toggle_btn = Gtk.Button(label=self._t["pause"] if status == "running" else self._t["resume"])
            toggle_btn.add_css_class("clock-btn-secondary")
            if status == "running":
                toggle_btn.add_css_class("active")
            toggle_btn.connect("clicked", lambda _b, timer_id=tid: self._toggle_timer(timer_id))
            ctrls.append(toggle_btn)

            reset_btn = Gtk.Button(label="↺")
            reset_btn.add_css_class("clock-btn-icon")
            reset_btn.set_tooltip_text(self._t["reset"])
            reset_btn.connect("clicked", lambda _b, timer_id=tid: self._reset_timer(timer_id))
            ctrls.append(reset_btn)

            del_btn = Gtk.Button(label="✕")
            del_btn.add_css_class("clock-btn-danger")
            del_btn.connect("clicked", lambda _b, timer_id=tid: self._delete_timer(timer_id))
            ctrls.append(del_btn)

            card.append(ctrls)
            self._timers_list_box.append(card)
            self._timer_card_refs[tid] = {"time_lbl": time_lbl, "ring": ring}

    def _toggle_timer(self, tid: str):
        now = int(time.time())
        for t in self._state.get("timers", []):
            if str(t.get("id")) != tid:
                continue
            if t.get("status") == "running":
                rem = max(0, int(t.get("end_epoch") or 0) - now)
                t["status"] = "paused"
                t["remaining_secs"] = rem
                t["end_epoch"] = 0
                t["ringing"] = False
            else:
                rem = int(t.get("remaining_secs") or 0)
                if rem <= 0:
                    rem = max(1, int(t.get("duration_secs") or 60))
                t["status"] = "running"
                t["remaining_secs"] = rem
                t["end_epoch"] = now + rem
                t["ringing"] = False
                t["fired_epoch"] = 0
            break
        self._save()
        self._rebuild_timer_cards()

    def _add_timer_secs(self, tid: str, extra: int):
        now = int(time.time())
        for t in self._state.get("timers", []):
            if str(t.get("id")) != tid:
                continue
            t["duration_secs"] = max(1, int(t.get("duration_secs") or 60)) + extra
            if t.get("status") == "running":
                t["end_epoch"] = max(now, int(t.get("end_epoch") or now)) + extra
                t["remaining_secs"] = max(0, int(t["end_epoch"]) - now)
            else:
                t["remaining_secs"] = int(t.get("remaining_secs") or 0) + extra
                if t.get("status") == "finished":
                    t["status"] = "paused"
            t["ringing"] = False
            t["fired_epoch"] = 0
            break
        self._save()
        self._rebuild_timer_cards()

    def _reset_timer(self, tid: str):
        for t in self._state.get("timers", []):
            if str(t.get("id")) != tid:
                continue
            dur = max(1, int(t.get("duration_secs") or 60))
            t["status"] = "paused"
            t["remaining_secs"] = dur
            t["end_epoch"] = 0
            t["ringing"] = False
            t["fired_epoch"] = 0
            break
        self._save()
        self._rebuild_timer_cards()

    def _delete_timer(self, tid: str):
        self._state["timers"] = [t for t in self._state.get("timers", []) if str(t.get("id")) != tid]
        self._save()
        self._rebuild_timer_cards()

    def _rebuild_external_timer_cards(self):
        _clear_box(self._ext_list_box)
        self._ext_card_refs.clear()
        exts = self._external_timers
        visible = len(exts) > 0
        self._ext_header.set_visible(visible)
        self._ext_list_box.set_visible(visible)
        if not visible:
            return

        now = int(time.time())
        for ext in exts:
            card = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=12)
            card.add_css_class("clock-card-raised")

            badge = Gtk.Label(
                label="Balo Zeitplan" if ext["source"] == "schedule" else "Fokus-Projekt"
            )
            badge.add_css_class("clock-badge-soft")
            badge.set_valign(Gtk.Align.CENTER)
            card.append(badge)

            info = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=2)
            info.set_hexpand(True)
            rem = max(0, int(ext["end_epoch"]) - now)
            time_lbl = Gtk.Label(label=st.format_countdown(rem))
            time_lbl.add_css_class("clock-card-digits")
            time_lbl.set_xalign(0)
            info.append(time_lbl)

            sub = Gtk.Label(label=f"{ext['label']} · {ext['time_label']}")
            sub.add_css_class("clock-subtitle")
            sub.set_xalign(0)
            info.append(sub)
            card.append(info)

            cancel_btn = Gtk.Button(label=self._t["cancel"])
            cancel_btn.add_css_class("clock-btn-danger")
            cancel_btn.set_valign(Gtk.Align.CENTER)
            if ext["source"] == "schedule":
                cancel_btn.connect("clicked", lambda _b, jid=ext["id"]: self._cancel_external_schedule(jid))
            else:
                cancel_btn.connect("clicked", lambda _b: self._stop_external_tracker())
            card.append(cancel_btn)

            self._ext_list_box.append(card)
            self._ext_card_refs.append({"time_lbl": time_lbl})

    def _cancel_external_schedule(self, job_id: int):
        st.cancel_scheduled_job(job_id)
        self._external_timers = st.load_external_balo_timers()
        self._rebuild_external_timer_cards()

    def _stop_external_tracker(self):
        st.stop_time_tracker()
        self._external_timers = st.load_external_balo_timers()
        self._rebuild_external_timer_cards()
