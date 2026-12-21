"""Alarms tab mixin for Balonix Uhr."""

from __future__ import annotations

import datetime as dt

import gi

gi.require_version("Gtk", "4.0")
from gi.repository import Gtk

import state as st
from catalog import WEEKDAYS_SHORT
from ui_helpers import _clear_box


class AlarmTabMixin:
    """Builds and controls alarms & ETA calculation."""

    def _build_alarm_page(self):
        scroll = Gtk.ScrolledWindow(hscrollbar_policy=Gtk.PolicyType.NEVER, vscrollbar_policy=Gtk.PolicyType.AUTOMATIC)
        box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=16)
        box.set_margin_top(14)
        box.set_margin_bottom(22)
        box.set_margin_start(20)
        box.set_margin_end(20)
        scroll.set_child(box)

        creator = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=12)
        creator.add_css_class("clock-card")

        lbl = Gtk.Label(label=self._t["new_alarm"])
        lbl.add_css_class("clock-eyebrow")
        lbl.set_xalign(0)
        creator.append(lbl)

        self._a_hour = 7
        self._a_minute = 30
        self._a_days: set[int] = set()

        time_row = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=10)
        time_row.set_halign(Gtk.Align.START)

        def make_clock_spinner(getter, setter, max_val: int):
            wrap = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=6)
            wrap.add_css_class("clock-stepper-box")
            m_btn = Gtk.Button(label="−")
            m_btn.add_css_class("clock-btn-icon")
            v_lbl = Gtk.Label(label=f"{getter():02d}")
            v_lbl.add_css_class("clock-stepper-val")
            v_lbl.set_xalign(0.5)
            p_btn = Gtk.Button(label="+")
            p_btn.add_css_class("clock-btn-icon")

            def adj(d: int):
                nv = (getter() + d) % (max_val + 1)
                setter(nv)
                v_lbl.set_label(f"{nv:02d}")

            m_btn.connect("clicked", lambda _b: adj(-1))
            p_btn.connect("clicked", lambda _b: adj(1))
            wrap.append(m_btn)
            wrap.append(v_lbl)
            wrap.append(p_btn)
            return wrap

        time_row.append(make_clock_spinner(lambda: self._a_hour, lambda v: setattr(self, "_a_hour", v), 23))
        colon = Gtk.Label(label=":")
        colon.add_css_class("clock-card-digits")
        time_row.append(colon)
        time_row.append(make_clock_spinner(lambda: self._a_minute, lambda v: setattr(self, "_a_minute", v), 59))
        creator.append(time_row)

        days_row = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=6)
        self._day_btns: dict[int, Gtk.Button] = {}
        for d_idx, d_name in enumerate(WEEKDAYS_SHORT[self._lang]):
            b = Gtk.Button(label=d_name)
            b.add_css_class("clock-day-pill")
            b.connect("clicked", lambda _b, idx=d_idx: self._toggle_new_alarm_day(idx))
            days_row.append(b)
            self._day_btns[d_idx] = b
        creator.append(days_row)

        entry_row = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=10)
        self._alarm_label_entry = Gtk.Entry()
        self._alarm_label_entry.set_placeholder_text(self._t["alarm_label_ph"])
        self._alarm_label_entry.add_css_class("clock-entry")
        self._alarm_label_entry.set_hexpand(True)
        self._alarm_label_entry.connect("activate", lambda _e: self._add_alarm())
        entry_row.append(self._alarm_label_entry)

        add_btn = Gtk.Button(label=self._t["alarm_add"])
        add_btn.add_css_class("clock-btn-primary")
        add_btn.connect("clicked", lambda _b: self._add_alarm())
        entry_row.append(add_btn)
        creator.append(entry_row)
        box.append(creator)

        list_lbl = Gtk.Label(label=self._t["alarms_list"])
        list_lbl.add_css_class("clock-eyebrow")
        list_lbl.set_xalign(0)
        box.append(list_lbl)

        self._alarms_list_box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=10)
        box.append(self._alarms_list_box)

        self._stack.add_named(scroll, "alarm")

    def _toggle_new_alarm_day(self, day_idx: int):
        btn = self._day_btns[day_idx]
        if day_idx in self._a_days:
            self._a_days.remove(day_idx)
            btn.remove_css_class("active")
        else:
            self._a_days.add(day_idx)
            btn.add_css_class("active")

    def _add_alarm(self):
        label = self._alarm_label_entry.get_text().strip()
        self._alarm_label_entry.set_text("")
        alarm = st.make_alarm(self._a_hour, self._a_minute, label, sorted(self._a_days))
        self._state["alarms"].append(alarm)
        self._state["alarms"].sort(key=lambda a: (int(a.get("hour", 0)), int(a.get("minute", 0))))
        self._save()
        self._rebuild_alarm_cards()

    def _format_alarm_eta(self, alarm: dict) -> str:
        days = alarm.get("days") or []
        names = WEEKDAYS_SHORT[self._lang]
        if len(days) == 7:
            rec_str = self._t["alarm_daily"]
        elif len(days) == 0:
            rec_str = self._t["alarm_once"]
        else:
            rec_str = ", ".join(names[d] for d in days if 0 <= d < 7)

        if not alarm.get("enabled"):
            return f"{alarm.get('label') or self._t['tab_alarm']} · {rec_str}"

        now_dt = dt.datetime.now()
        ah = int(alarm.get("hour", 0))
        am = int(alarm.get("minute", 0))
        for offset in range(0, 8):
            cand = (now_dt + dt.timedelta(days=offset)).replace(hour=ah, minute=am, second=0, microsecond=0)
            if cand <= now_dt:
                continue
            if len(days) == 0 or cand.weekday() in days:
                mins = int((cand - now_dt).total_seconds() // 60)
                h, m = divmod(mins, 60)
                d, h = divmod(h, 24)
                if d > 0:
                    eta = f"in {d}d {h}h"
                elif h > 0:
                    eta = f"in {h}h {m}m"
                else:
                    eta = f"in {max(1, m)}m"
                return f"{alarm.get('label') or self._t['tab_alarm']} · {rec_str} · {eta}"
        return f"{alarm.get('label') or self._t['tab_alarm']} · {rec_str}"

    def _update_alarm_etas(self):
        for alarm in self._state.get("alarms", []):
            lbl = getattr(self, "_alarm_sub_refs", {}).get(str(alarm.get("id", "")))
            if lbl:
                lbl.set_label(self._format_alarm_eta(alarm))

    def _rebuild_alarm_cards(self):
        _clear_box(self._alarms_list_box)
        self._alarm_sub_refs: dict[str, Gtk.Label] = {}
        alarms = self._state.get("alarms", [])
        if not alarms:
            empty = Gtk.Label(label=self._t["no_alarms"])
            empty.add_css_class("clock-subtitle")
            empty.set_xalign(0)
            self._alarms_list_box.append(empty)
            return

        for alarm in alarms:
            aid = str(alarm.get("id", ""))
            card = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=12)
            card.add_css_class("clock-card")

            col = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=2)
            col.set_hexpand(True)

            t_lbl = Gtk.Label(label=f"{int(alarm.get('hour', 0)):02d}:{int(alarm.get('minute', 0)):02d}")
            t_lbl.add_css_class("clock-card-digits")
            t_lbl.set_xalign(0)
            col.append(t_lbl)

            sub = Gtk.Label(label=self._format_alarm_eta(alarm))
            sub.add_css_class("clock-subtitle")
            sub.set_xalign(0)
            col.append(sub)
            card.append(col)
            self._alarm_sub_refs[aid] = sub

            en = bool(alarm.get("enabled"))
            tog = Gtk.Button(label=self._t["alarm_on"] if en else self._t["alarm_off"])
            tog.add_css_class("clock-btn-secondary")
            if en:
                tog.add_css_class("active")
            tog.set_valign(Gtk.Align.CENTER)
            tog.connect("clicked", lambda _b, alarm_id=aid: self._toggle_alarm(alarm_id))
            card.append(tog)

            del_b = Gtk.Button(label="✕")
            del_b.add_css_class("clock-btn-danger")
            del_b.set_valign(Gtk.Align.CENTER)
            del_b.connect("clicked", lambda _b, alarm_id=aid: self._delete_alarm(alarm_id))
            card.append(del_b)

            self._alarms_list_box.append(card)

    def _toggle_alarm(self, aid: str):
        for a in self._state.get("alarms", []):
            if str(a.get("id")) == aid:
                a["enabled"] = not bool(a.get("enabled"))
                a["ringing"] = False
                a["snooze_until_epoch"] = 0
                if a["enabled"]:
                    a["last_fired_date"] = ""
                break
        self._save()
        self._rebuild_alarm_cards()

    def _delete_alarm(self, aid: str):
        self._state["alarms"] = [a for a in self._state.get("alarms", []) if str(a.get("id")) != aid]
        self._save()
        self._rebuild_alarm_cards()
