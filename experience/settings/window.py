"""
BalonixOS Settings 1.0 — Fenster, Navigation, Suche, Sprache

Struktur:
    Adw.NavigationSplitView
      ├── Sidebar  (Bereiche als Eyebrow, Kategorien als Zeilen, Suche oben)
      └── Inhalt   (Header + eine Seite aus `pages/`)

Responsive läuft über Adw.Breakpoint (nativ), nicht über selbstgeschriebene
Breiten-Abfragen: < 860 sp minimiert die linke Sidebar zur Icon-Leiste (Rail),
< 680 sp zeigt eine Spalte.
"""

import os
import subprocess
import sys
import time

import gi

gi.require_version("Gtk", "4.0")
gi.require_version("Gdk", "4.0")
gi.require_version("Adw", "1")
from gi.repository import Adw, Gdk, Gio, GLib, Gtk, Pango

import backend
import registry
import tiers
import tokens as T
from i18n import get_lang, on_change, set_lang, tr
from pages import load as load_page
from widgets import GridSection, RebuildPill, page_container

LANGUAGES = (("en", "English"), ("de", "Deutsch"))


class PageCtx:
    """Was eine Seite darf: Aktionen auslösen, navigieren, Toast zeigen."""

    def __init__(self, window, domain):
        self.window = window
        self.domain = domain
        self.flags = {}
        self.on_refresh = getattr(window, "reload_page", None)

    def act(self, name, *args, domain=None):
        self.window.act(name, *args)

    def navigate(self, route):
        self.window.navigate(route)

    def toast(self, message):
        self.window.toast(message)

    def set_active_flag(self, key, value):
        self.flags[key] = value

    def bind(self, setter):
        """Live-Wert an eine gebaute Zeile binden.

        Wird bei jedem Live-Takt mit dem aktuellen Status aufgerufen.
        Seiten bauen dabei nichts neu — nur das Label/der Schalter ändert sich.
        """
        if hasattr(self.window, "live_bind"):
            self.window.live_bind(setter)


class SettingsWindow(Adw.ApplicationWindow):
    def __init__(self, app, route="home"):
        super().__init__(application=app)
        self.set_title("BalonixOS Settings")
        self.add_css_class("settings-window")
        width, height = T.LAYOUT["window_default"]
        self.set_default_size(width, height)
        min_w, min_h = T.LAYOUT["window_min"]
        self.set_size_request(min_w, min_h)

        self.status = {}
        self.route = registry.resolve(route)
        self.view_mode = "live"  # "live" (Sofort) oder "build" (Deklarativ / NixOS)
        self._rows = {}
        self._headers = []
        self._nav_labels = []
        self._bindings = []
        self._size_tier = "expanded"
        self._grid_cols = 3
        # Der Live-Takt (1 s) schreibt gebundene Zeilen aus `self.status` neu.
        # Nach einer Änderung ist dieser Stand noch alt, bis der Vollstatus
        # (~1,8 s) eintrifft — die Auswahl sprang deshalb sichtbar auf den
        # alten Wert zurück und erst danach auf den neuen. Solange ein Status
        # unterwegs ist, bleibt der Live-Takt still (`_live_until`).
        self._live_until = 0.0
        # Reihenfolge der Status-Abfragen (siehe load_status).
        self._status_seq = 0
        self._status_applied = 0

        self.toast_overlay = Adw.ToastOverlay()
        self.set_content(self.toast_overlay)

        self.split = Adw.NavigationSplitView()
        self.split.set_min_sidebar_width(T.LAYOUT["sidebar"])
        self.split.set_max_sidebar_width(300)
        self.split.set_collapsed(False)
        self._rail_mode = False
        self._search_expanded = False
        self.toast_overlay.set_child(self.split)

        self._build_sidebar()
        self._build_content()

        self._bp_medium = Adw.Breakpoint.new(
            Adw.BreakpointCondition.parse(f"max-width: {T.BREAKPOINTS['medium']}sp")
        )
        self._bp_rail = Adw.Breakpoint.new(
            Adw.BreakpointCondition.parse(f"max-width: {T.BREAKPOINTS['rail']}sp")
        )
        self._bp_compact = Adw.Breakpoint.new(
            Adw.BreakpointCondition.parse(f"max-width: {T.BREAKPOINTS['compact']}sp")
        )
        for bp in (self._bp_medium, self._bp_rail, self._bp_compact):
            self.add_breakpoint(bp)
        self.connect("notify::current-breakpoint", self._sync_responsive_tier)
        self.connect("notify::default-width", self._sync_responsive_tier)

        on_change(self._on_language_changed)
        self._install_shortcuts()
        self._initial_focus_done = False
        self.connect("map", self._on_first_map)
        self.load_status()
        self.navigate(self.route)

    # ── Kürzel ─────────────────────────────────────────────────────────────
    def _install_shortcuts(self):
        """Strg+Z nimmt den letzten Schreibvorgang in `state/` zurück (ADR-0011).

        Die Rücknahme läuft über denselben Weg wie alle anderen Änderungen:
        ein Subprozess schreibt in die Schreibzone, die Oberfläche lädt danach
        neu. Kein zweiter Zustand, den die Oberfläche selbst führen müsste.
        """
        controller = Gtk.ShortcutController()
        controller.set_scope(Gtk.ShortcutScope.MANAGED)
        trigger = Gtk.ShortcutTrigger.parse_string("<Control>z")
        action = Gtk.CallbackAction.new(self._on_undo)
        controller.add_shortcut(Gtk.Shortcut.new(trigger, action))
        search_trigger = Gtk.ShortcutTrigger.parse_string("<Control>f")
        search_action = Gtk.CallbackAction.new(self._on_focus_search)
        controller.add_shortcut(Gtk.Shortcut.new(search_trigger, search_action))
        self.add_controller(controller)

    def _on_focus_search(self, *_args):
        if self._rail_mode and not self._search_expanded:
            self._search_expanded = True
            self._apply_rail_state()
        self.search.grab_focus()
        return True

    def _on_search_key(self, _controller, keyval, _code, _mods):
        if keyval == Gdk.KEY_Escape:
            if self.search.get_text():
                self.search.set_text("")
            if self._rail_mode and self._search_expanded:
                self._search_expanded = False
                self._apply_rail_state()
                target = self._rows.get(self.route) or self.listbox
                target.grab_focus()
            return True
        return False

    def _on_search_focus_changed(self, entry, _pspec):
        if (
            not entry.has_focus()
            and self._rail_mode
            and self._search_expanded
            and not entry.get_text().strip()
        ):
            def _collapse_if_unfocused():
                if (
                    self._rail_mode
                    and self._search_expanded
                    and not self.search.has_focus()
                    and not self.search.get_text().strip()
                ):
                    self._search_expanded = False
                    self._apply_rail_state()
                return False

            GLib.timeout_add(150, _collapse_if_unfocused)

    def _on_first_map(self, *_args):
        self._sync_responsive_tier()
        if self._initial_focus_done:
            return
        self._initial_focus_done = True
        if self.search.get_text():
            return

        def _ensure_focus():
            if not self.search.get_text() and (
                self.get_focus() is None or _is_descendant(self.get_focus(), self.search)
            ):
                target = self._rows.get(self.route) or self.listbox
                target.grab_focus()
            return False

        GLib.idle_add(_ensure_focus)

    def _on_undo(self, *_args):
        repo = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
        script = os.path.join(repo, "scripts", "desktop_apps", "settings_modules", "undo.py")
        if not os.path.exists(script):
            script = os.path.join(backend.REPO_DIR, "scripts", "desktop_apps", "settings_modules", "undo.py")
        try:
            result = subprocess.run([sys.executable, script, "--last"],
                                    capture_output=True, text=True, timeout=10)
            text = (result.stdout or result.stderr or "").strip().splitlines()
            self.toast(text[0] if text else tr("p.undo.nothing"))
        except Exception as exc:
            self.toast(f"undo: {exc}"[:120])
        # Datei ist zurückgesetzt — Niri muss sie auch lesen, sonst laufen
        # Schreibzone und laufender Desktop auseinander.
        try:
            subprocess.run(["niri", "msg", "action", "load-config-file"],
                           capture_output=True, timeout=5)
        except Exception:
            pass
        self.load_status()
        self.navigate(self.route)
        return True

    # ── Sidebar ────────────────────────────────────────────────────────────
    def _build_sidebar(self):
        box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL)
        box.add_css_class("b-sidebar-box")
        self._sidebar_box = box

        header = Adw.HeaderBar()
        header.add_css_class("flat")
        header.set_show_start_title_buttons(False)
        header.set_show_end_title_buttons(False)
        self._sidebar_header = header
        title = Gtk.Label(label=tr("window.title"))
        title.add_css_class("b-item")
        header.set_title_widget(title)
        self._sidebar_title = title
        self._lang_btn = self._language_button()
        header.pack_end(self._lang_btn)
        box.append(header)

        self._rail_search_btn = Gtk.Button(icon_name="system-search-symbolic")
        self._rail_search_btn.add_css_class("b-rail-search-btn")
        self._rail_search_btn.set_halign(Gtk.Align.CENTER)
        self._rail_search_btn.set_tooltip_text(tr("window.search"))
        self._rail_search_btn.set_visible(False)
        self._rail_search_btn.connect("clicked", self._on_focus_search)
        box.append(self._rail_search_btn)

        self.search = Gtk.SearchEntry()
        self.search.set_placeholder_text(tr("window.search"))
        self.search.set_margin_top(T.SPACE["sm"])
        self.search.set_margin_bottom(T.SPACE["sm"])
        self.search.set_margin_start(T.SPACE["md"])
        self.search.set_margin_end(T.SPACE["md"])
        self.search.connect("search-changed", self._on_search)
        search_keys = Gtk.EventControllerKey()
        search_keys.connect("key-pressed", self._on_search_key)
        self.search.add_controller(search_keys)
        self.search.connect("notify::has-focus", self._on_search_focus_changed)
        box.append(self.search)

        self.listbox = Gtk.ListBox()
        self.listbox.add_css_class("navigation-sidebar")
        self.listbox.set_selection_mode(Gtk.SelectionMode.SINGLE)
        self.listbox.connect("row-activated", self._on_row_activated)

        self._populate_sidebar()

        scroll = Gtk.ScrolledWindow(vexpand=True)
        scroll.set_policy(Gtk.PolicyType.NEVER, Gtk.PolicyType.AUTOMATIC)
        scroll.set_child(self.listbox)
        box.append(scroll)

        self.split.set_sidebar(Adw.NavigationPage(child=box, title=tr("window.title")))
        self._apply_rail_state()

    def _populate_sidebar(self):
        self._rows = {}
        self._headers = []
        self._nav_labels = []
        while (child := self.listbox.get_first_child()) is not None:
            self.listbox.remove(child)

        for area_key, cats in registry.AREAS:
            head = Gtk.ListBoxRow()
            head.set_selectable(False)
            head.set_activatable(False)
            label = Gtk.Label(label=tr(area_key), xalign=0)
            label.add_css_class("b-eyebrow")
            label.set_margin_start(T.SPACE["md"])
            label.set_margin_end(T.SPACE["md"])
            label.set_margin_top(T.SPACE["md"] if self._headers else T.SPACE["sm"])
            label.set_margin_bottom(T.SPACE["xs"])
            head.set_child(label)
            self.listbox.append(head)
            self._headers.append((head, label))

            for cat_id in cats:
                row = self._nav_row(cat_id)
                self.listbox.append(row)
                self._rows[cat_id] = row

    def _nav_row(self, cat_id):
        meta = registry.CATEGORIES[cat_id]
        row = Gtk.ListBoxRow()
        row.cat_id = cat_id
        row.add_css_class("b-nav-row")
        row.set_tooltip_text(tr(f"nav.{cat_id}"))

        box = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=T.SPACE["md"])
        box.set_margin_start(T.SPACE["md"])
        box.set_margin_end(T.SPACE["md"])
        box.set_margin_top(T.SPACE["xs"])
        box.set_margin_bottom(T.SPACE["xs"])

        icon = Gtk.Image.new_from_icon_name(meta["icon"])
        icon.set_pixel_size(T.LAYOUT["icon"])
        box.append(icon)

        label = Gtk.Label(label=tr(f"nav.{cat_id}"), xalign=0)
        label.set_hexpand(True)
        label.set_ellipsize(Pango.EllipsizeMode.END)
        box.append(label)
        self._nav_labels.append(label)

        row._box = box
        row.set_child(box)
        return row

    def _sync_responsive_tier(self, *_args):
        bp = self.get_current_breakpoint() if hasattr(self, "get_current_breakpoint") else None
        if bp is getattr(self, "_bp_compact", None):
            tier, rail, cols = "compact", True, 1
        elif bp is getattr(self, "_bp_rail", None):
            tier, rail, cols = "rail", True, 2
        elif bp is getattr(self, "_bp_medium", None):
            tier, rail, cols = "medium", False, 2
        elif self.get_mapped():
            tier, rail, cols = "expanded", False, 3
        else:
            width = self.get_default_size()[0]
            if 0 < width <= T.BREAKPOINTS["compact"]:
                tier, rail, cols = "compact", True, 1
            elif 0 < width <= T.BREAKPOINTS["rail"]:
                tier, rail, cols = "rail", True, 2
            elif 0 < width <= T.BREAKPOINTS["medium"]:
                tier, rail, cols = "medium", False, 2
            else:
                tier, rail, cols = "expanded", False, 3

        self._size_tier = tier
        self._grid_cols = cols
        if rail != self._rail_mode:
            self._set_rail_mode(rail)
        else:
            self._apply_grid_columns(getattr(self, "_page_widget", None))

    def _apply_grid_columns(self, widget):
        if widget is None:
            return
        cols = getattr(self, "_grid_cols", 3)
        for grid in _iter_widgets(widget, GridSection):
            grid.set_columns(cols)

    def _set_rail_mode(self, enabled: bool):
        enabled = bool(enabled)
        if enabled == self._rail_mode:
            return
        self._rail_mode = enabled
        if not enabled:
            self._search_expanded = False
        self._apply_rail_state()
        self.reload_page()

    def _apply_rail_state(self):
        if not hasattr(self, "_sidebar_box"):
            return
        is_rail = self._rail_mode and not self._search_expanded
        if is_rail:
            self._sidebar_box.add_css_class("rail")
            self.split.set_min_sidebar_width(T.LAYOUT["sidebar_rail"])
            self.split.set_max_sidebar_width(T.LAYOUT["sidebar_rail"])
            self._sidebar_title.set_visible(False)
            if self._sidebar_header.get_title_widget() is not self._lang_btn:
                if self._lang_btn.get_parent() is not None:
                    self._sidebar_header.remove(self._lang_btn)
                self._sidebar_header.set_title_widget(self._lang_btn)
            self.search.set_visible(False)
            self._rail_search_btn.set_visible(True)
            for head, _label in self._headers:
                head.set_visible(False)
            for lbl in self._nav_labels:
                lbl.set_visible(False)
            for row in self._rows.values():
                if hasattr(row, "_box"):
                    row._box.set_halign(Gtk.Align.CENTER)
                    row._box.set_margin_start(0)
                    row._box.set_margin_end(0)
            if hasattr(self, "title_widget"):
                self.title_widget.set_subtitle("")
        else:
            self._sidebar_box.remove_css_class("rail")
            win_w = self.get_width()
            min_sb = T.LAYOUT["sidebar"]
            if self._rail_mode and self._search_expanded and win_w > 0 and win_w < 540:
                min_sb = min(min_sb, max(190, win_w - 260))
            self.split.set_min_sidebar_width(min_sb)
            self.split.set_max_sidebar_width(300)
            self._sidebar_title.set_visible(True)
            if self._sidebar_header.get_title_widget() is not self._sidebar_title:
                self._sidebar_header.set_title_widget(self._sidebar_title)
                if self._lang_btn.get_parent() is None:
                    self._sidebar_header.pack_end(self._lang_btn)
            self.search.set_visible(True)
            self._rail_search_btn.set_visible(False)
            for lbl in self._nav_labels:
                lbl.set_visible(True)
            for row in self._rows.values():
                if hasattr(row, "_box"):
                    row._box.set_halign(Gtk.Align.FILL)
                    row._box.set_margin_start(T.SPACE["md"])
                    row._box.set_margin_end(T.SPACE["md"])
            self._on_search(self.search)
            if hasattr(self, "title_widget"):
                self.title_widget.set_subtitle(tr(f"nav.{self.route}.sub"))

    def _language_button(self):
        menu = Gio.Menu()
        lang_menu = Gio.Menu()
        for code, name in LANGUAGES:
            item = Gio.MenuItem.new(name, "app.lang")
            item.set_action_and_target_value("app.lang", GLib.Variant("s", code))
            lang_menu.append_item(item)
        menu.append_submenu(tr("window.language"), lang_menu)

        btn = Gtk.MenuButton()
        btn.set_icon_name("preferences-desktop-locale-symbolic")
        btn.set_menu_model(menu)
        btn.add_css_class("flat")
        btn.set_tooltip_text(tr("window.language"))
        return btn

    def _on_search(self, entry):
        query = entry.get_text().strip().lower()
        for area_key, cats in registry.AREAS:
            any_visible = False
            for cat_id in cats:
                meta = registry.CATEGORIES[cat_id]
                haystack = " ".join(
                    [tr(f"nav.{cat_id}").lower(), tr(f"nav.{cat_id}.sub").lower()]
                    + [str(k).lower() for k in meta.get("keywords", [])]
                )
                match = not query or query in haystack
                self._rows[cat_id].set_visible(match)
                any_visible = any_visible or match
            for head, label in self._headers:
                if label.get_text().lower() == tr(area_key).lower():
                    head.set_visible(any_visible)

    def _on_row_activated(self, _listbox, row):
        cat_id = getattr(row, "cat_id", None)
        if cat_id:
            self.navigate(cat_id)
            if self._search_expanded:
                self._search_expanded = False
                if self.search.get_text():
                    self.search.set_text("")
                self._apply_rail_state()

    # ── Inhalt ─────────────────────────────────────────────────────────────
    def _build_mode_switcher(self) -> Gtk.Widget:
        box = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=2)
        box.add_css_class("b-mode-switcher")
        box.set_valign(Gtk.Align.CENTER)

        self._btn_live = Gtk.Button(label=tr("window.mode.live"))
        self._btn_live.add_css_class("active")
        self._btn_live.set_tooltip_text(tr("window.mode.live.tip"))
        self._btn_live.connect("clicked", lambda _b: self.set_view_mode("live"))

        self._btn_build = Gtk.Button(label=tr("window.mode.build"))
        self._btn_build.set_tooltip_text(tr("window.mode.build.tip"))
        self._btn_build.connect("clicked", lambda _b: self.set_view_mode("build"))

        box.append(self._btn_live)
        box.append(self._btn_build)
        return box

    def set_view_mode(self, mode: str, route: str | None = None):
        if mode not in ("live", "build"):
            return
        target = route or self.route
        if mode == self.view_mode:
            if route is not None:
                self.navigate(target, keep_scroll=False)
            return
        self.view_mode = mode
        if mode == "live":
            self._btn_live.add_css_class("active")
            self._btn_build.remove_css_class("active")
        else:
            self._btn_build.add_css_class("active")
            self._btn_live.remove_css_class("active")
        self.navigate(target, keep_scroll=False)

    def _build_content(self):
        box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL)
        self.header = Adw.HeaderBar()
        self.header.add_css_class("flat")
        self.title_widget = Adw.WindowTitle(title="", subtitle="")
        self.header.set_title_widget(self.title_widget)
        self.header.pack_end(self._build_mode_switcher())
        box.append(self.header)

        self.body = Gtk.Box(orientation=Gtk.Orientation.VERTICAL)
        self.body.set_vexpand(True)
        box.append(self.body)

        self.overlay = Gtk.Overlay()
        self.overlay.set_child(box)

        self.rebuild_pill = RebuildPill(self)
        self.overlay.add_overlay(self.rebuild_pill)

        self.content_page = Adw.NavigationPage(child=self.overlay, title=tr("window.title"))
        self.split.set_content(self.content_page)

    def navigate(self, route, keep_scroll=False):
        cat_id = registry.resolve(route)
        if cat_id not in registry.CATEGORIES:
            cat_id = "home"
        self.route = cat_id
        self._bindings = []      # alte Seite ist weg → alte Bindungen auch

        self.title_widget.set_title(tr(f"nav.{cat_id}"))
        if self._rail_mode and not self._search_expanded:
            subtitle = ""
        elif self.view_mode == "build":
            subtitle = f"{tr('window.mode.build')} · {tr(f'nav.{cat_id}.sub')}"
        else:
            subtitle = tr(f"nav.{cat_id}.sub")
        self.title_widget.set_subtitle(subtitle)
        self.content_page.set_title(tr(f"nav.{cat_id}"))

        self._apply_color_scheme()
        self.page_ctx = PageCtx(self, registry.CATEGORIES[cat_id].get("domain"))

        # Scrollposition über einen Rebuild retten (Status-/Action-Update).
        old = getattr(self, "_page_widget", None)
        scroll_offset = 0.0
        if keep_scroll and old is not None:
            for sc in _iter_widgets(old, Gtk.ScrolledWindow):
                scroll_offset = sc.get_vadjustment().get_value()
                break

        widget = load_page(cat_id, self, self.status or {}, pad=16 if self._rail_mode else 32)
        if old is not None:
            self.body.remove(old)
        self._page_widget = widget
        self.body.append(widget)
        self._apply_grid_columns(widget)

        row = self._rows.get(cat_id)
        if row is not None:
            self.listbox.select_row(row)
        if not self.search.get_text() and (
            self.get_focus() is None or _is_descendant(self.get_focus(), self.search)
        ):
            (row if row is not None else self.listbox).grab_focus()
        scrolls = list(_iter_widgets(widget, Gtk.ScrolledWindow))
        if scrolls:
            GLib.idle_add(
                lambda sc=scrolls[0], off=scroll_offset: (
                    sc.get_vadjustment().set_value(off), False
                )[1]
            )
        if hasattr(self, "rebuild_pill"):
            self.rebuild_pill.sync_context(cat_id, self.view_mode)

    def reload_page(self, keep_scroll=True):
        """Nach Status-/Action-Update: gleiche Seite neu aufbauen."""
        self.navigate(self.route, keep_scroll=keep_scroll)

    # ── Live-Werte ─────────────────────────────────────────────────────────
    def live_bind(self, setter):
        """Setter registrieren, der bei jedem Live-Takt läuft."""
        self._bindings.append(setter)

    def apply_live(self, fragment):
        """Live-Fragmente einmischen und nur gebundene Werte neu schreiben.

        Der Vollstatus kostet ~1,8 s und wird hier NICHT angefasst: es werden
        ausschließlich die Werte ersetzt, die `live.py` günstig lesen kann.
        """
        if not isinstance(fragment, dict):
            return
        if time.monotonic() < self._live_until:
            # Ein Status ist unterwegs (nach einer Änderung). Jetzt aus dem
            # alten Stand zu schreiben hieße: der Nutzer sieht seinen Klick
            # kurz zurückgenommen. Lieber einen Takt aussetzen.
            return
        _merge_status(self.status, fragment)
        if "rebuild" in fragment and hasattr(self, "rebuild_pill"):
            self.rebuild_pill.update(self.status.get("rebuild") or {})
        for setter in list(self._bindings):
            try:
                setter(self.status)
            except Exception:
                continue

    # ── Daten & Aktionen ───────────────────────────────────────────────────
    def load_status(self):
        # Jede Anfrage bekommt eine laufende Nummer. Antworten können in
        # beliebiger Reihenfolge eintreffen (eigener Thread je Aufruf) — ohne
        # Nummer überschreibt die ältere, langsamere Anfrage den neueren Wert.
        self._status_seq += 1
        token = self._status_seq
        backend.status(lambda data: self._on_status(data, token), force=True)

    def _on_status(self, data, token=0):
        if token and token < self._status_applied:
            # Eine ältere Abfrage ist nach der neueren eingetroffen: verwerfen.
            return
        self._status_applied = max(self._status_applied, token)
        if not isinstance(data, dict) or data.get("_error"):
            self.toast(str((data or {}).get("_error", "backend error")))
            return
        self.status = data
        if hasattr(self, "rebuild_pill"):
            self.rebuild_pill.update(self.status.get("rebuild") or {})
        # Frischer Stand da → der Live-Takt darf wieder schreiben.
        self._live_until = 0.0
        self.reload_page()

    def _apply_color_scheme(self):
        """Libadwaita muss wissen, ob dunkel oder hell — sonst bleibt es beim
        Standard-Schema und die eigenen Widgets passen nicht zu Matugens Farben.
        (Matugens `gtk-application-prefer-dark-theme` ignoriert Libadwaita.)"""
        mode = str((self.status.get("theme") or {}).get("mode", "")).lower()
        manager = Adw.StyleManager.get_default()
        if mode == "dark":
            manager.set_color_scheme(Adw.ColorScheme.FORCE_DARK)
        elif mode == "light":
            manager.set_color_scheme(Adw.ColorScheme.FORCE_LIGHT)
        else:
            manager.set_color_scheme(Adw.ColorScheme.DEFAULT)

    def act(self, name, *args):
        """Jede Aktion geht durch den Takt-Filter (ADR-0012).

        live/session → sofort. generation → Rückfrage, weil sie 20–120 s kostet.
        schwarze Zone → verweigert, weil die App keine Secrets schreibt.
        """
        if name.startswith("internal:"):
            self._execute(name, *args)
            return
        if tiers.is_forbidden(name):
            self.toast(tr("p.confirm.black"))
            return
        if tiers.needs_confirmation(name):
            self._confirm(name, args)
            return
        self._execute(name, *args)

    def _confirm(self, name, args):
        info = tiers.describe(name) or {}
        warning = info.get("warning") or {}
        body = (warning.get(get_lang()) or warning.get("de")
                or (tr("p.confirm.red_body") if info.get("zone") == "red"
                    else tr("p.confirm.generation_body")))
        dialog = Adw.AlertDialog.new(info.get("title") or name, body)
        dialog.add_response("cancel", tr("p.confirm.cancel"))
        dialog.add_response("apply", tr("p.confirm.apply"))
        dialog.set_response_appearance("apply", Adw.ResponseAppearance.SUGGESTED)
        dialog.set_close_response("cancel")
        dialog.set_default_response("cancel")

        def on_response(_dialog, response):
            if response == "apply":
                self._execute(name, *args)

        dialog.connect("response", on_response)
        dialog.present(self)

    def _execute(self, name, *args):
        # Interne Aktionen der UI (kein Backend-Pendant)
        if name == "internal:update_check":
            def checked(info):
                if not isinstance(info, dict) or info.get("error"):
                    self.toast(str((info or {}).get("error") or "update check failed")[:120])
                    return
                if info.get("os_update_available") and info.get("update_mode") == "2-layer-remote":
                    self.toast(tr("home.update.os_available"))
                elif info.get("behind"):
                    self.toast(tr("home.update.behind", n=int(info["behind"])))
                else:
                    self.toast(tr("home.update.uptodate"))

            backend.update_check(checked)
            return

        if name == "internal:font_picker":
            dialog = Gtk.FileDialog.new()
            dialog.set_title(tr("appearance.font.dropzone"))
            filter_font = Gtk.FileFilter()
            filter_font.set_name("Schriftarten (*.ttf, *.otf)")
            filter_font.add_pattern("*.ttf")
            filter_font.add_pattern("*.otf")
            filter_font.add_pattern("*.TTF")
            filter_font.add_pattern("*.OTF")
            filters = Gio.ListStore.new(Gtk.FileFilter)
            filters.append(filter_font)
            dialog.set_filters(filters)
            dialog.set_default_filter(filter_font)

            def on_files_opened(dlg, res):
                try:
                    files = dlg.open_multiple_finish(res)
                    if not files:
                        return
                    font_dir = os.path.expanduser("~/.local/share/fonts")
                    os.makedirs(font_dir, exist_ok=True)
                    count = 0
                    for i in range(files.get_n_items()):
                        gfile = files.get_item(i)
                        src_path = gfile.get_path()
                        if src_path and os.path.isfile(src_path):
                            fname = os.path.basename(src_path)
                            dest = os.path.join(font_dir, fname)
                            import shutil
                            shutil.copy2(src_path, dest)
                            count += 1
                    if count > 0:
                        subprocess.run(["fc-cache", "-f", font_dir], capture_output=True, timeout=10)
                        self.toast(f"{count} Schriftart(en) installiert!")
                        self.load_status()
                except Exception as exc:
                    self.toast(f"Fehler: {exc}"[:100])

            dialog.open_multiple(self, None, on_files_opened)
            return

        # Sprachwechsel sofort in der Oberfläche spiegeln (Datei schreibt das Backend).
        if name == "locale_set_field" and len(args) >= 2 and str(args[0]) == "language":
            set_lang(str(args[1]))

        if name == "internal:launch_niri_canvas":
            import shutil

            canvas_bin = shutil.which("niri-canvas")
            if not canvas_bin:
                self.toast(tr("p.devices.canvas.missing"))
                return

            try:
                if shutil.which("uwsm"):
                    subprocess.Popen(["uwsm", "app", "--", canvas_bin])
                else:
                    subprocess.Popen([canvas_bin])
            except Exception:
                self.toast(tr("p.devices.canvas.missing"))
            return

        def done(result):
            self._live_until = 0.0
            if not isinstance(result, dict) or result.get("_error"):
                self.toast(f"{name}: {str((result or {}).get('_error', 'failed'))[:120]}")
                self.reload_page()
                return
            if result.get("_toast"):
                self.toast(str(result["_toast"])[:140])
            if result.get("ok") is True:
                self.load_status()
            else:
                self.status = result
                if hasattr(self, "rebuild_pill"):
                    self.rebuild_pill.update(self.status.get("rebuild") or {})
                self.reload_page()

        # Bis der neue Vollstatus da ist, keinen Takt dazwischenfunken lassen.
        # 8 s Deckel, damit ein hängender Aufruf den Live-Takt nicht dauerhaft
        # abschaltet — danach gilt wieder der zuletzt bekannte Stand.
        self._live_until = time.monotonic() + 8.0
        backend.action(name, *args, on_done=done)

    def toast(self, message):
        toast = Adw.Toast.new(str(message))
        toast.set_timeout(3)
        self.toast_overlay.add_toast(toast)

    # ── Sprache ────────────────────────────────────────────────────────────
    def _on_language_changed(self, _code):
        self._populate_sidebar()
        if hasattr(self, "_sidebar_title"):
            self._sidebar_title.set_label(tr("window.title"))
        if hasattr(self, "_rail_search_btn"):
            self._rail_search_btn.set_tooltip_text(tr("window.search"))
        self.search.set_placeholder_text(tr("window.search"))
        if hasattr(self, "_btn_live"):
            self._btn_live.set_label(tr("window.mode.live"))
            self._btn_live.set_tooltip_text(tr("window.mode.live.tip"))
        if hasattr(self, "_btn_build"):
            self._btn_build.set_label(tr("window.mode.build"))
            self._btn_build.set_tooltip_text(tr("window.mode.build.tip"))
        self._apply_rail_state()
        self.navigate(self.route)


def _merge_status(dst, src):
    """Teil-Update einmischen, ohne Geschwister zu verlieren.

    Wichtig für `storage.mounts`: live kommt nur der erste Eintrag (/) —
    die übrigen Datenträger bleiben erhalten, statt zu verschwinden.
    """
    for key, value in src.items():
        if isinstance(value, dict) and isinstance(dst.get(key), dict):
            _merge_status(dst[key], value)
        elif isinstance(value, list) and isinstance(dst.get(key), list) \
                and value and isinstance(value[0], dict):
            for index, item in enumerate(value):
                if index < len(dst[key]) and isinstance(dst[key][index], dict):
                    _merge_status(dst[key][index], item)
                elif index >= len(dst[key]):
                    dst[key].append(item)
        else:
            dst[key] = value


def _iter_widgets(widget, cls):
    """Rekursiv alle Widgets eines Typs finden (FlowBox für Spaltenzahlen)."""
    if isinstance(widget, cls):
        yield widget
    child = widget.get_first_child()
    while child is not None:
        yield from _iter_widgets(child, cls)
        child = child.get_next_sibling()


def _is_descendant(widget, ancestor) -> bool:
    """True, wenn `widget` gleich `ancestor` oder innerhalb von `ancestor` liegt."""
    cur = widget
    while cur is not None:
        if cur is ancestor:
            return True
        cur = cur.get_parent()
    return False
