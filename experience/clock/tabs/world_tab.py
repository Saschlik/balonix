"""World clock tab mixin for Balonix Uhr."""

from __future__ import annotations

import datetime as dt
import zoneinfo

import gi

gi.require_version("Gtk", "4.0")
from gi.repository import Gtk

from catalog import GERMAN_DAYS_FULL, GERMAN_MONTHS_FULL, _norm_search, find_tz_matches
from ui_helpers import _clear_box


class WorldTabMixin:
    """Builds and controls the World Clock & timezone search page."""

    def _build_world_page(self):
        scroll = Gtk.ScrolledWindow(hscrollbar_policy=Gtk.PolicyType.NEVER, vscrollbar_policy=Gtk.PolicyType.AUTOMATIC)
        box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=16)
        box.set_margin_top(14)
        box.set_margin_bottom(22)
        box.set_margin_start(20)
        box.set_margin_end(20)
        scroll.set_child(box)

        hero = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=4)
        hero.add_css_class("clock-card")
        hero_eyebrow = Gtk.Label(label=self._t["world_local"])
        hero_eyebrow.add_css_class("clock-eyebrow")
        hero_eyebrow.set_xalign(0)
        hero.append(hero_eyebrow)

        self._local_clock_lbl = Gtk.Label(label="00:00:00")
        self._local_clock_lbl.add_css_class("clock-hero-digits")
        self._local_clock_lbl.set_xalign(0)
        hero.append(self._local_clock_lbl)

        self._local_date_lbl = Gtk.Label(label="")
        self._local_date_lbl.add_css_class("clock-subtitle")
        self._local_date_lbl.set_xalign(0)
        hero.append(self._local_date_lbl)
        box.append(hero)

        search_row = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=8)
        self._tz_search = Gtk.Entry()
        self._tz_search.set_hexpand(True)
        self._tz_search.set_placeholder_text(self._t["world_add_ph"])
        self._tz_search.add_css_class("clock-entry")
        self._tz_search.connect("changed", lambda _e: self._on_tz_search_changed())
        self._tz_search.connect("activate", lambda _e: self._on_tz_search_activate())
        search_row.append(self._tz_search)

        self._tz_add_btn = Gtk.Button(label=self._t["world_add_btn"])
        self._tz_add_btn.add_css_class("clock-btn-primary")
        self._tz_add_btn.set_sensitive(False)
        self._tz_add_btn.connect("clicked", lambda _b: self._on_tz_search_activate())
        search_row.append(self._tz_add_btn)
        box.append(search_row)

        self._tz_top_match: tuple[str, str] | None = None
        self._tz_suggestions = Gtk.FlowBox()
        self._tz_suggestions.set_selection_mode(Gtk.SelectionMode.NONE)
        self._tz_suggestions.set_homogeneous(False)
        self._tz_suggestions.set_row_spacing(6)
        self._tz_suggestions.set_column_spacing(6)
        self._tz_suggestions.set_visible(False)
        box.append(self._tz_suggestions)

        wc_head = Gtk.Label(label=self._t["world_clocks"])
        wc_head.add_css_class("clock-eyebrow")
        wc_head.set_xalign(0)
        box.append(wc_head)

        self._world_list_box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=10)
        box.append(self._world_list_box)

        self._stack.add_named(scroll, "world")

    def _find_tz_matches(self, query: str) -> list[tuple[str, str]]:
        return find_tz_matches(query, self._all_tzs)

    def _on_tz_search_changed(self):
        q = self._tz_search.get_text().strip()
        _clear_box(self._tz_suggestions)
        self._tz_top_match = None
        if len(_norm_search(q)) < 2:
            self._tz_add_btn.set_sensitive(False)
            self._tz_suggestions.set_visible(False)
            return

        matches = self._find_tz_matches(q)
        if not matches:
            self._tz_add_btn.set_sensitive(False)
            empty_lbl = Gtk.Label(label=self._t["world_no_match"])
            empty_lbl.add_css_class("clock-subtitle")
            empty_lbl.set_xalign(0)
            empty_lbl.set_wrap(True)
            self._tz_suggestions.append(empty_lbl)
            self._tz_suggestions.set_visible(True)
            return

        self._tz_top_match = matches[0]
        self._tz_add_btn.set_sensitive(True)
        for tz, city in matches:
            chip = Gtk.Button(label=f"+ {city} ({tz})")
            chip.add_css_class("clock-chip")
            chip.connect("clicked", lambda _b, z=tz, c=city: self._add_world_clock(z, c))
            self._tz_suggestions.append(chip)
        self._tz_suggestions.set_visible(True)

    def _on_tz_search_activate(self):
        if self._tz_top_match is not None:
            tz, city = self._tz_top_match
            self._add_world_clock(tz, city)

    def _add_world_clock(self, tz: str, city: str):
        clocks = self._state.get("world_clocks", [])
        if not any(c.get("tz") == tz and str(c.get("city", "")).lower() == city.lower() for c in clocks):
            clocks.append({"tz": tz, "city": city})
            self._state["world_clocks"] = clocks
            self._save()
        self._tz_search.set_text("")
        self._tz_top_match = None
        self._tz_add_btn.set_sensitive(False)
        self._tz_suggestions.set_visible(False)
        self._refresh_world_ui()

    def _remove_world_clock(self, tz: str, city: str):
        self._state["world_clocks"] = [
            c
            for c in self._state.get("world_clocks", [])
            if not (c.get("tz") == tz and str(c.get("city", "")).lower() == city.lower())
        ]
        self._save()
        self._refresh_world_ui()

    def _update_world_clocks(self):
        now_local = dt.datetime.now().astimezone()
        self._local_clock_lbl.set_label(now_local.strftime("%H:%M:%S"))
        kw = now_local.isocalendar().week
        if self._lang == "de":
            dname = GERMAN_DAYS_FULL[now_local.weekday()]
            mname = GERMAN_MONTHS_FULL[now_local.month - 1]
            date_str = f"{dname}, {now_local.day}. {mname} {now_local.year} · KW {kw} · {now_local.tzname() or ''}"
        else:
            date_str = now_local.strftime(f"%A, %d %B %Y · W{kw} · %Z")
        self._local_date_lbl.set_label(date_str)

        local_offset = now_local.utcoffset() or dt.timedelta(0)
        for tz, refs in getattr(self, "_world_refs", []):
            try:
                z = zoneinfo.ZoneInfo(tz)
                z_now = now_local.astimezone(z)
                refs["time"].set_label(z_now.strftime("%H:%M"))
                diff_hrs = ((z_now.utcoffset() or dt.timedelta(0)) - local_offset).total_seconds() / 3600.0
                sign = "+" if diff_hrs >= 0 else ""
                diff_str = f"{sign}{int(diff_hrs) if diff_hrs.is_integer() else round(diff_hrs, 1)}h"
                day_diff = (z_now.date() - now_local.date()).days
                day_lbl = (
                    self._t["world_tomorrow"]
                    if day_diff > 0
                    else (self._t["world_yesterday"] if day_diff < 0 else self._t["world_today"])
                )
                is_day = 6 <= z_now.hour < 19
                refs["icon"].set_label("󰖙" if is_day else "󰖔")
                refs["sub"].set_label(f"{tz} · {day_lbl} ({diff_str})")
            except Exception:
                pass

    def _refresh_world_ui(self):
        _clear_box(self._world_list_box)
        self._world_refs: list[tuple[str, dict]] = []
        for entry in self._state.get("world_clocks", []):
            tz = str(entry.get("tz", ""))
            city = str(entry.get("city") or tz.split("/")[-1].replace("_", " "))
            card = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=12)
            card.add_css_class("clock-card")

            day_icon = Gtk.Label(label="󰖙")
            day_icon.add_css_class("clock-title")
            day_icon.set_valign(Gtk.Align.CENTER)
            card.append(day_icon)

            info = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=2)
            info.set_hexpand(True)
            title = Gtk.Label(label=city)
            title.add_css_class("clock-title")
            title.set_xalign(0)
            info.append(title)

            sub = Gtk.Label(label=tz)
            sub.add_css_class("clock-subtitle")
            sub.set_xalign(0)
            info.append(sub)
            card.append(info)

            time_lbl = Gtk.Label(label="--:--")
            time_lbl.add_css_class("clock-card-digits")
            time_lbl.set_valign(Gtk.Align.CENTER)
            card.append(time_lbl)

            rm_btn = Gtk.Button(label="✕")
            rm_btn.add_css_class("clock-btn-icon")
            rm_btn.set_valign(Gtk.Align.CENTER)
            rm_btn.connect("clicked", lambda _b, z=tz, c=city: self._remove_world_clock(z, c))
            card.append(rm_btn)

            self._world_list_box.append(card)
            self._world_refs.append((tz, {"time": time_lbl, "sub": sub, "icon": day_icon}))

        self._update_world_clocks()
