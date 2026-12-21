"""
BalonixOS First-Boot Onboarding — Calm, Studio-Grade Setup Window (GTK4 / Libadwaita).
"""

from __future__ import annotations

import threading
import gi

gi.require_version("Gtk", "4.0")
gi.require_version("Adw", "1")
from gi.repository import Adw, GLib, Gtk

import state as onb_state

STEP_IDS = ["welcome", "desktop", "browser", "apps", "summary"]

SCHEME_CHOICES = [
    ("scheme-tonal-spot", "Tonal Spot"),
    ("scheme-vibrant", "Vibrant"),
    ("scheme-expressive", "Expressive"),
    ("scheme-neutral", "Neutral"),
    ("scheme-monochrome", "Monochrome"),
]

STRINGS = {
    "de": {
        "win_title": "BalonixOS Einrichtung",
        "skip": "Überspringen",
        "back": "Zurück",
        "next": "Weiter",
        "steps": ["Atmosphäre", "Desktop", "Browser", "Programme", "Fertig"],
        "s1_eyebrow": "SCHRITT 1 VON 5",
        "s1_title": "Willkommen bei BalonixOS",
        "s1_lead": "Richte Sprache, Lichtstimmung und Farben in Ruhe ein. Alles lässt sich später jederzeit anpassen.",
        "s1_lang": "Sprache",
        "s1_mode": "Erscheinungsbild",
        "s1_dark": "Dunkel",
        "s1_light": "Hell",
        "s1_scheme": "Farbcharakter (Matugen)",
        "s1_wallpaper": "Hintergrundbild wählen",
        "s2_eyebrow": "SCHRITT 2 VON 5",
        "s2_title": "Dein Desktop auf einen Blick",
        "s2_lead": "Drei Grundprinzipien für ruhiges Arbeiten ohne überlappende Fenster.",
        "s2_cards": [
            (
                "view-column-symbolic",
                "Niri Spalten-Workflow",
                "Fenster liegen nebeneinander auf einem Band statt sich zu verdecken.",
                ["Mod + H / L  Spalten wechseln", "Mod + R  Breite anpassen", "Mod + Q  Schließen"],
            ),
            (
                "system-search-symbolic",
                "Balo Omni-Bar",
                "Dateien finden, Apps starten oder Systemfunktionen direkt per Satz steuern — 100 % lokal.",
                ["Mod + Space  Omni-Bar öffnen", "Esc  Schließen", "Strg + Z  Änderung rückgängig"],
            ),
            (
                "emblem-ok-symbolic",
                "Sicherheitsnetz (System-Stände)",
                "Sofort-Regler gelten direkt; Apps & System-Änderungen werden als sicherer System-Stand gebaut. Vorherige Stände bleiben jederzeit im Bootmenü und per Klick zurückrollbar.",
                ["balonix test  Vorab prüfen", "balonix rollback  Sofort zurück"],
            ),
        ],
        "s3_eyebrow": "SCHRITT 3 VON 5",
        "s3_title": "Dein Browser",
        "s3_lead": "Firefox ist als Open-Source-Standard vorinstalliert. Wähle bei Bedarf weitere Browser direkt aus.",
        "s3_preinstalled": "Vorinstalliert",
        "s3_declared": "Bereits in deiner Liste",
        "s3_selected": "Ausgewählt",
        "s3_add": "Auswählen",
        "s3_default_title": "Standard-Browser für Links",
        "s3_default_desc": "Legt fest, welcher installierte Browser Web-Links öffnet.",
        "s4_eyebrow": "SCHRITT 4 VON 5",
        "s4_title": "Deine Programme",
        "s4_lead": "Keine starren Paket-Bündel. Suche direkt nach den Programmen, die du wirklich brauchst.",
        "s4_search_ph": "Programme in NixOS suchen — z. B. gimp, libreoffice, blender, vlc…",
        "s4_search_btn": "Suchen",
        "s4_topics": "Themen durchstöbern:",
        "s4_selected_lbl": "Ausgewählte Programme",
        "s4_none_selected": "Noch keine zusätzlichen Programme ausgewählt — du kannst jederzeit auch später in Settings → Apps suchen.",
        "s4_select": "+ Auswählen",
        "s4_selected": "✓ Ausgewählt",
        "s4_installed": "Bereits eingetragen",
        "s4_gaming_title": "Steam & GameMode System-Integration",
        "s4_gaming_desc": "Optionale Systemschicht (32-Bit-Vulkan/OpenGL, GameMode, Gamescope) für Spiele.",
        "s5_eyebrow": "SCHRITT 5 VON 5",
        "s5_title": "Zusammenfassung & Startklar",
        "s5_lead": "Prüfe deine Auswahl. Alles landet zentral in deiner persönlichen App-Liste — dein bisheriger System-Stand bleibt als sicherer Rückweg erhalten.",
        "s5_look": "Look & Sprache",
        "s5_look_live": "Sofort aktiv (Änderungen greifen live)",
        "s5_pkgs": "Neue Programme",
        "s5_pkgs_none": "Keine zusätzlichen Programme gewählt — dein System ist sofort startklar.",
        "s5_gaming": "Gaming System-Integration",
        "s5_gaming_on": "Wird aktiviert (Steam, GameMode, Gamescope)",
        "s5_gaming_off": "Nicht aktiviert",
        "s5_save_apply": "Speichern & System aktualisieren",
        "s5_save_only": "Nur speichern & Loslegen",
        "s5_finish": "Loslegen",
        "s5_saved_toast": "Auswahl gespeichert. System-Aktivierung läuft im Hintergrund.",
    },
    "en": {
        "win_title": "BalonixOS Welcome",
        "skip": "Skip",
        "back": "Back",
        "next": "Next",
        "steps": ["Atmosphere", "Desktop", "Browser", "Apps", "Finish"],
        "s1_eyebrow": "STEP 1 OF 5",
        "s1_title": "Welcome to BalonixOS",
        "s1_lead": "Set up language, light mood and colors at your own pace. Everything can be changed anytime.",
        "s1_lang": "Language",
        "s1_mode": "Appearance",
        "s1_dark": "Dark",
        "s1_light": "Light",
        "s1_scheme": "Color Scheme (Matugen)",
        "s1_wallpaper": "Choose Wallpaper",
        "s2_eyebrow": "STEP 2 OF 5",
        "s2_title": "Your Desktop at a Glance",
        "s2_lead": "Three principles for calm focus without overlapping windows.",
        "s2_cards": [
            (
                "view-column-symbolic",
                "Niri Column Workflow",
                "Windows sit side-by-side on a smooth ribbon instead of hiding behind each other.",
                ["Mod + H / L  Switch columns", "Mod + R  Resize width", "Mod + Q  Close"],
            ),
            (
                "system-search-symbolic",
                "Balo Omni-Bar",
                "Find files, launch apps or adjust settings with natural phrases — 100% local.",
                ["Mod + Space  Open Omni-Bar", "Esc  Close", "Ctrl + Z  Undo action"],
            ),
            (
                "emblem-ok-symbolic",
                "Safety Net (System States)",
                "Instant settings apply right away; apps & system changes build a safe system state. Previous states always remain reversible at boot or in one click.",
                ["balonix test  Preview safely", "balonix rollback  Revert anytime"],
            ),
        ],
        "s3_eyebrow": "STEP 3 OF 5",
        "s3_title": "Your Browser",
        "s3_lead": "Firefox is preinstalled as the open-source default. Pick additional browsers if you want them.",
        "s3_preinstalled": "Preinstalled",
        "s3_declared": "Already in your list",
        "s3_selected": "Selected",
        "s3_add": "Select",
        "s3_default_title": "Default Browser for Links",
        "s3_default_desc": "Controls which installed browser opens web links.",
        "s4_eyebrow": "STEP 4 OF 5",
        "s4_title": "Your Applications",
        "s4_lead": "No rigid app bundles. Search nixpkgs directly for the exact software you want.",
        "s4_search_ph": "Search NixOS packages — e.g. gimp, libreoffice, blender, vlc…",
        "s4_search_btn": "Search",
        "s4_topics": "Browse topics:",
        "s4_selected_lbl": "Selected Applications",
        "s4_none_selected": "No extra applications selected yet — you can also search anytime in Settings → Apps.",
        "s4_select": "+ Select",
        "s4_selected": "✓ Selected",
        "s4_installed": "Already declared",
        "s4_gaming_title": "Steam & GameMode System Integration",
        "s4_gaming_desc": "Optional system layer (32-bit Vulkan/OpenGL, GameMode, Gamescope) for games.",
        "s5_eyebrow": "STEP 5 OF 5",
        "s5_title": "Summary & Ready",
        "s5_lead": "Review your choices. Everything goes straight into your single personal app list — your previous system state stays saved as a safe fallback.",
        "s5_look": "Look & Language",
        "s5_look_live": "Active immediately (changes apply live)",
        "s5_pkgs": "New Applications",
        "s5_pkgs_none": "No extra applications chosen — your system is ready right away.",
        "s5_gaming": "Gaming System Integration",
        "s5_gaming_on": "Will be enabled (Steam, GameMode, Gamescope)",
        "s5_gaming_off": "Not enabled",
        "s5_save_apply": "Save & Update System",
        "s5_save_only": "Save & Finish",
        "s5_finish": "Get Started",
        "s5_saved_toast": "Selection saved. System rebuild started in background.",
    },
}


class OnboardingWindow(Adw.ApplicationWindow):
    def __init__(self, app: Adw.Application, initial_step: int = 0):
        super().__init__(application=app, title="BalonixOS Einrichtung")
        self.add_css_class("onboarding-window")
        self.set_default_size(860, 640)
        self.set_size_request(720, 540)

        self._step_idx = max(0, min(len(STEP_IDS) - 1, initial_step))
        self._lang = "de"
        self._dark_mode = True
        self._scheme = "scheme-tonal-spot"
        self._declared_pkgs: set[str] = set(onb_state.read_declared_packages())
        self._selected_pkgs: list[str] = []
        self._gaming_runtime = False
        self._status_data: dict = {}
        self._search_cancel: threading.Event | None = None
        self._last_results: list[dict] = []

        self._toast_overlay = Adw.ToastOverlay()
        self.set_content(self._toast_overlay)

        self._root_box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=0)
        self._toast_overlay.set_child(self._root_box)

        self._build_chrome()
        self._rebuild_pages()
        self._load_initial_status()

    def _t(self, key: str):
        return STRINGS.get(self._lang, STRINGS["de"])[key]

    def on_theme_reloaded(self):
        pass

    def _build_chrome(self):
        self._header = Adw.HeaderBar()
        self._header.add_css_class("flat")
        self._header.set_show_end_title_buttons(True)
        self._header.set_show_start_title_buttons(False)

        self._step_strip = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=2)
        self._step_strip.add_css_class("onb-step-strip")
        self._step_pills: list[Gtk.Button] = []
        for idx in range(len(STEP_IDS)):
            btn = Gtk.Button()
            btn.add_css_class("onb-step-pill")
            btn.connect("clicked", lambda _b, i=idx: self.go_to_step(i))
            self._step_strip.append(btn)
            self._step_pills.append(btn)
        self._header.set_title_widget(self._step_strip)

        self._skip_btn = Gtk.Button()
        self._skip_btn.add_css_class("onb-pill")
        self._skip_btn.add_css_class("subtle")
        self._skip_btn.connect("clicked", self._on_skip)
        self._header.pack_end(self._skip_btn)

        self._root_box.append(self._header)

        self._stack = Gtk.Stack()
        self._stack.set_transition_type(Gtk.StackTransitionType.SLIDE_LEFT_RIGHT)
        self._stack.set_transition_duration(240)
        self._stack.set_vexpand(True)
        self._stack.set_hexpand(True)
        self._root_box.append(self._stack)

        footer = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=12)
        footer.add_css_class("onb-footer")
        self._back_btn = Gtk.Button()
        self._back_btn.add_css_class("onb-pill")
        self._back_btn.connect("clicked", lambda _b: self.go_to_step(self._step_idx - 1))
        footer.append(self._back_btn)

        spacer = Gtk.Box()
        spacer.set_hexpand(True)
        footer.append(spacer)

        self._next_btn = Gtk.Button()
        self._next_btn.add_css_class("onb-pill")
        self._next_btn.add_css_class("primary")
        self._next_btn.connect("clicked", lambda _b: self.go_to_step(self._step_idx + 1))
        footer.append(self._next_btn)

        self._root_box.append(footer)

    def _rebuild_pages(self):
        child = self._stack.get_first_child()
        while child is not None:
            nxt = child.get_next_sibling()
            self._stack.remove(child)
            child = nxt

        self.set_title(self._t("win_title"))
        self._skip_btn.set_label(self._t("skip"))
        self._back_btn.set_label(self._t("back"))
        self._next_btn.set_label(self._t("next"))

        for idx, label in enumerate(self._t("steps")):
            self._step_pills[idx].set_label(f"{idx + 1}. {label}")

        builders = [
            self._build_step_welcome,
            self._build_step_desktop,
            self._build_step_browser,
            self._build_step_apps,
            self._build_step_summary,
        ]
        for step_id, builder in zip(STEP_IDS, builders):
            scrolled = Gtk.ScrolledWindow()
            scrolled.set_policy(Gtk.PolicyType.NEVER, Gtk.PolicyType.AUTOMATIC)
            scrolled.set_vexpand(True)
            content = builder()
            content.set_margin_start(32)
            content.set_margin_end(32)
            content.set_margin_top(16)
            content.set_margin_bottom(24)
            scrolled.set_child(content)
            self._stack.add_named(scrolled, step_id)

        self._sync_nav()

    def _sync_nav(self):
        step_id = STEP_IDS[self._step_idx]
        self._stack.set_visible_child_name(step_id)
        for idx, pill in enumerate(self._step_pills):
            pill.remove_css_class("active")
            pill.remove_css_class("done")
            if idx == self._step_idx:
                pill.add_css_class("active")
            elif idx < self._step_idx:
                pill.add_css_class("done")
        self._back_btn.set_visible(self._step_idx > 0)
        self._next_btn.set_visible(self._step_idx < len(STEP_IDS) - 1)

    def go_to_step(self, idx: int):
        clamped = max(0, min(len(STEP_IDS) - 1, idx))
        self._step_idx = clamped
        if STEP_IDS[clamped] == "summary":
            self._refresh_summary_box()
        self._sync_nav()

    def _load_initial_status(self):
        def _worker():
            data = onb_state.fetch_backend_status()
            GLib.idle_add(self._apply_status_data, data)

        threading.Thread(target=_worker, daemon=True).start()

    def _apply_status_data(self, data: dict):
        self._status_data = data or {}
        loc = self._status_data.get("locale") or {}
        lang = str(loc.get("language") or "de").lower()
        theme = self._status_data.get("theme") or {}
        self._dark_mode = str(theme.get("mode") or "dark").lower() == "dark"
        self._scheme = str(theme.get("scheme") or "scheme-tonal-spot")
        if lang in ("de", "en") and lang != self._lang:
            self._lang = lang
            self._rebuild_pages()
        else:
            self._sync_welcome_controls()
            self._refresh_default_browser_row()
        return False

    # ── Step 1: Welcome & Atmosphere ─────────────────────────────────────
    def _build_step_welcome(self) -> Gtk.Widget:
        box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=18)
        box.append(self._make_header(self._t("s1_eyebrow"), self._t("s1_title"), self._t("s1_lead")))

        # Language + Appearance Row
        top_row = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=14)
        top_row.set_homogeneous(True)

        lang_card = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=10)
        lang_card.add_css_class("onb-card")
        lang_lbl = Gtk.Label(label=self._t("s1_lang"), xalign=0)
        lang_lbl.add_css_class("onb-card-title")
        lang_card.append(lang_lbl)

        lang_pills = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=8)
        self._btn_de = Gtk.Button(label="Deutsch")
        self._btn_en = Gtk.Button(label="English")
        for code, btn in (("de", self._btn_de), ("en", self._btn_en)):
            btn.add_css_class("onb-pill")
            btn.connect("clicked", lambda _b, c=code: self._on_language(c))
            lang_pills.append(btn)
        lang_card.append(lang_pills)
        top_row.append(lang_card)

        mode_card = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=10)
        mode_card.add_css_class("onb-card")
        mode_lbl = Gtk.Label(label=self._t("s1_mode"), xalign=0)
        mode_lbl.add_css_class("onb-card-title")
        mode_card.append(mode_lbl)

        mode_pills = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=8)
        self._btn_dark = Gtk.Button(label=self._t("s1_dark"))
        self._btn_light = Gtk.Button(label=self._t("s1_light"))
        for is_dark, btn in ((True, self._btn_dark), (False, self._btn_light)):
            btn.add_css_class("onb-pill")
            btn.connect("clicked", lambda _b, d=is_dark: self._on_mode(d))
            mode_pills.append(btn)
        mode_card.append(mode_pills)
        top_row.append(mode_card)
        box.append(top_row)

        # Matugen Scheme Card
        scheme_card = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=12)
        scheme_card.add_css_class("onb-card")
        s_top = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=12)
        s_lbl = Gtk.Label(label=self._t("s1_scheme"), xalign=0)
        s_lbl.add_css_class("onb-card-title")
        s_lbl.set_hexpand(True)
        s_top.append(s_lbl)

        wp_btn = Gtk.Button(label=self._t("s1_wallpaper"))
        wp_btn.add_css_class("onb-pill")
        wp_btn.connect("clicked", lambda _b: self._run_async("theme_waypaper"))
        s_top.append(wp_btn)
        scheme_card.append(s_top)

        scheme_flow = Gtk.FlowBox()
        scheme_flow.set_selection_mode(Gtk.SelectionMode.NONE)
        scheme_flow.set_row_spacing(8)
        scheme_flow.set_column_spacing(8)
        scheme_flow.set_max_children_per_line(5)
        self._scheme_btns: dict[str, Gtk.Button] = {}
        for sid, sname in SCHEME_CHOICES:
            btn = Gtk.Button(label=sname)
            btn.add_css_class("onb-pill")
            btn.connect("clicked", lambda _b, sc=sid: self._on_scheme(sc))
            scheme_flow.append(btn)
            self._scheme_btns[sid] = btn
        scheme_card.append(scheme_flow)
        box.append(scheme_card)

        self._sync_welcome_controls()
        return box

    def _sync_welcome_controls(self):
        if hasattr(self, "_btn_de"):
            for code, btn in (("de", self._btn_de), ("en", self._btn_en)):
                btn.remove_css_class("active")
                if self._lang == code:
                    btn.add_css_class("active")
        if hasattr(self, "_btn_dark"):
            for d, btn in ((True, self._btn_dark), (False, self._btn_light)):
                btn.remove_css_class("active")
                if self._dark_mode == d:
                    btn.add_css_class("active")
        if hasattr(self, "_scheme_btns"):
            for sid, btn in self._scheme_btns.items():
                btn.remove_css_class("active")
                if self._scheme == sid:
                    btn.add_css_class("active")

    def _on_language(self, lang_code: str):
        self._lang = lang_code
        self._run_async("locale_set_field", "language", lang_code)
        self._rebuild_pages()

    def _on_mode(self, dark: bool):
        if self._dark_mode != dark:
            self._dark_mode = dark
            self._sync_welcome_controls()
            self._run_async("theme_toggle")

    def _on_scheme(self, scheme_id: str):
        self._scheme = scheme_id
        self._sync_welcome_controls()
        self._run_async("theme_set_scheme", scheme_id)

    # ── Step 2: Desktop Orientation ──────────────────────────────────────
    def _build_step_desktop(self) -> Gtk.Widget:
        box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=16)
        box.append(self._make_header(self._t("s2_eyebrow"), self._t("s2_title"), self._t("s2_lead")))

        for icon_name, title, desc, hints in self._t("s2_cards"):
            card = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=16)
            card.add_css_class("onb-card")

            badge = Gtk.Box()
            badge.add_css_class("onb-icon-badge")
            badge.set_valign(Gtk.Align.START)
            ico = Gtk.Image.new_from_icon_name(icon_name)
            ico.set_pixel_size(22)
            ico.set_halign(Gtk.Align.CENTER)
            ico.set_valign(Gtk.Align.CENTER)
            ico.set_hexpand(True)
            badge.append(ico)
            card.append(badge)

            body = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=8)
            body.set_hexpand(True)
            t_lbl = Gtk.Label(label=title, xalign=0)
            t_lbl.add_css_class("onb-card-title")
            body.append(t_lbl)

            d_lbl = Gtk.Label(label=desc, xalign=0)
            d_lbl.set_wrap(True)
            d_lbl.add_css_class("onb-card-desc")
            body.append(d_lbl)

            pills = Gtk.FlowBox()
            pills.set_selection_mode(Gtk.SelectionMode.NONE)
            pills.set_row_spacing(6)
            pills.set_column_spacing(8)
            for h in hints:
                lbl = Gtk.Label(label=h)
                lbl.add_css_class("onb-kbd-pill")
                pills.append(lbl)
            body.append(pills)
            card.append(body)
            box.append(card)
        return box

    # ── Step 3: Neutral Browser Picker ───────────────────────────────────
    def _build_step_browser(self) -> Gtk.Widget:
        box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=16)
        box.append(self._make_header(self._t("s3_eyebrow"), self._t("s3_title"), self._t("s3_lead")))

        grid = Gtk.Grid()
        grid.set_column_spacing(12)
        grid.set_row_spacing(12)
        grid.set_column_homogeneous(True)

        self._browser_btns: dict[str, tuple[Gtk.Button, Gtk.Label]] = {}
        for idx, b in enumerate(onb_state.BROWSER_CATALOG):
            bid = b["id"]
            btn = Gtk.Button()
            btn.add_css_class("onb-tile")

            inner = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=4)
            top = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=8)
            name_lbl = Gtk.Label(label=b["name"], xalign=0)
            name_lbl.add_css_class("onb-card-title")
            name_lbl.set_hexpand(True)
            top.append(name_lbl)

            status_lbl = Gtk.Label(xalign=1)
            status_lbl.add_css_class("onb-card-desc")
            top.append(status_lbl)
            inner.append(top)

            meta_lbl = Gtk.Label(label=f"{b['engine']} · {b['license']}", xalign=0)
            meta_lbl.add_css_class("onb-card-desc")
            meta_lbl.set_wrap(True)
            inner.append(meta_lbl)

            btn.set_child(inner)
            btn.connect("clicked", lambda _b, pkg=bid, pre=b["preinstalled"]: self._toggle_browser(pkg, pre))
            self._browser_btns[bid] = (btn, status_lbl)
            grid.attach(btn, idx % 2, idx // 2, 1, 1)

        box.append(grid)

        self._default_browser_box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=8)
        self._default_browser_box.add_css_class("onb-card")
        box.append(self._default_browser_box)

        self._sync_browser_cards()
        self._refresh_default_browser_row()
        return box

    def _toggle_browser(self, pkg: str, preinstalled: bool):
        if preinstalled or pkg in self._declared_pkgs:
            return
        if pkg in self._selected_pkgs:
            self._selected_pkgs.remove(pkg)
        else:
            self._selected_pkgs.append(pkg)
        self._sync_browser_cards()
        self._sync_selected_chips()

    def _sync_browser_cards(self):
        if not hasattr(self, "_browser_btns"):
            return
        for b in onb_state.BROWSER_CATALOG:
            bid = b["id"]
            btn, status_lbl = self._browser_btns[bid]
            btn.remove_css_class("selected")
            if b["preinstalled"]:
                btn.add_css_class("selected")
                status_lbl.set_text(self._t("s3_preinstalled"))
            elif bid in self._declared_pkgs:
                btn.add_css_class("selected")
                status_lbl.set_text(self._t("s3_declared"))
            elif bid in self._selected_pkgs:
                btn.add_css_class("selected")
                status_lbl.set_text(self._t("s3_selected"))
            else:
                status_lbl.set_text(self._t("s3_add"))

    def _refresh_default_browser_row(self):
        if not hasattr(self, "_default_browser_box"):
            return
        child = self._default_browser_box.get_first_child()
        while child is not None:
            nxt = child.get_next_sibling()
            self._default_browser_box.remove(child)
            child = nxt

        apps = self._status_data.get("applications") or {}
        avail = apps.get("availableBrowsers") or []
        cur = str(apps.get("defaultBrowser") or "")

        t = Gtk.Label(label=self._t("s3_default_title"), xalign=0)
        t.add_css_class("onb-card-title")
        d = Gtk.Label(label=self._t("s3_default_desc"), xalign=0)
        d.add_css_class("onb-card-desc")
        self._default_browser_box.append(t)
        self._default_browser_box.append(d)

        if not avail:
            self._default_browser_box.set_visible(False)
            return
        self._default_browser_box.set_visible(True)

        row = Gtk.FlowBox()
        row.set_selection_mode(Gtk.SelectionMode.NONE)
        row.set_column_spacing(8)
        row.set_row_spacing(8)
        for br in avail:
            bid = str(br.get("id") or "")
            bname = str(br.get("name") or bid)
            btn = Gtk.Button(label=bname)
            btn.add_css_class("onb-pill")
            if bid == cur:
                btn.add_css_class("active")
            btn.connect("clicked", lambda _b, x=bid: self._set_default_browser(x))
            row.append(btn)
        self._default_browser_box.append(row)

    def _set_default_browser(self, desktop_id: str):
        apps = self._status_data.setdefault("applications", {})
        apps["defaultBrowser"] = desktop_id
        self._refresh_default_browser_row()
        self._run_async("apps_set_default_browser", desktop_id)

    # ── Step 4: Free Application Search (No Ad-like Bundles) ─────────────
    def _build_step_apps(self) -> Gtk.Widget:
        box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=14)
        box.append(self._make_header(self._t("s4_eyebrow"), self._t("s4_title"), self._t("s4_lead")))

        search_row = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=10)
        self._search_entry = Gtk.Entry()
        self._search_entry.add_css_class("onb-entry")
        self._search_entry.set_hexpand(True)
        self._search_entry.set_placeholder_text(self._t("s4_search_ph"))
        self._search_entry.connect("activate", lambda _e: self._start_search(self._search_entry.get_text()))
        search_row.append(self._search_entry)

        self._search_spinner = Gtk.Spinner()
        self._search_spinner.set_visible(False)
        search_row.append(self._search_spinner)

        search_btn = Gtk.Button(label=self._t("s4_search_btn"))
        search_btn.add_css_class("onb-pill")
        search_btn.add_css_class("primary")
        search_btn.connect("clicked", lambda _b: self._start_search(self._search_entry.get_text()))
        search_row.append(search_btn)
        box.append(search_row)

        # Neutral topic search chips
        chips_wrap = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=6)
        topics_lbl = Gtk.Label(label=self._t("s4_topics"), xalign=0)
        topics_lbl.add_css_class("onb-card-desc")
        chips_wrap.append(topics_lbl)

        chip_flow = Gtk.FlowBox()
        chip_flow.set_selection_mode(Gtk.SelectionMode.NONE)
        chip_flow.set_column_spacing(8)
        chip_flow.set_row_spacing(8)
        for label, term in onb_state.TOPIC_CHIPS:
            cbtn = Gtk.Button(label=label)
            cbtn.add_css_class("onb-chip")
            cbtn.connect("clicked", lambda _b, q=term: self._trigger_topic_search(q))
            chip_flow.append(cbtn)
        chips_wrap.append(chip_flow)
        box.append(chips_wrap)

        # Live Search Results Container
        self._results_box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=8)
        box.append(self._results_box)

        # Selected Packages Tray
        sel_card = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=8)
        sel_card.add_css_class("onb-card")
        sel_title = Gtk.Label(label=self._t("s4_selected_lbl"), xalign=0)
        sel_title.add_css_class("onb-card-title")
        sel_card.append(sel_title)
        self._selected_flow = Gtk.FlowBox()
        self._selected_flow.set_selection_mode(Gtk.SelectionMode.NONE)
        self._selected_flow.set_column_spacing(8)
        self._selected_flow.set_row_spacing(8)
        sel_card.append(self._selected_flow)
        self._selected_empty_lbl = Gtk.Label(label=self._t("s4_none_selected"), xalign=0)
        self._selected_empty_lbl.set_wrap(True)
        self._selected_empty_lbl.add_css_class("onb-card-desc")
        sel_card.append(self._selected_empty_lbl)
        box.append(sel_card)

        # Optional Gaming Runtime Capability Switch
        gaming_card = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=12)
        gaming_card.add_css_class("onb-card")
        g_text = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=4)
        g_text.set_hexpand(True)
        g_t = Gtk.Label(label=self._t("s4_gaming_title"), xalign=0)
        g_t.add_css_class("onb-card-title")
        g_d = Gtk.Label(label=self._t("s4_gaming_desc"), xalign=0)
        g_d.add_css_class("onb-card-desc")
        g_d.set_wrap(True)
        g_text.append(g_t)
        g_text.append(g_d)
        gaming_card.append(g_text)

        self._gaming_switch = Gtk.Switch()
        self._gaming_switch.set_valign(Gtk.Align.CENTER)
        self._gaming_switch.set_active(self._gaming_runtime)
        self._gaming_switch.connect("notify::active", self._on_gaming_toggled)
        gaming_card.append(self._gaming_switch)
        box.append(gaming_card)

        self._sync_selected_chips()
        return box

    def _on_gaming_toggled(self, sw: Gtk.Switch, _pspec):
        self._gaming_runtime = bool(sw.get_active())

    def _trigger_topic_search(self, term: str):
        self._search_entry.set_text(term)
        self._start_search(term)

    def _start_search(self, query: str):
        q = str(query or "").strip()
        if self._search_cancel:
            self._search_cancel.set()
        if not q:
            self._last_results = []
            self._render_results([], None)
            self._search_spinner.stop()
            self._search_spinner.set_visible(False)
            return

        cancel = threading.Event()
        self._search_cancel = cancel
        self._search_spinner.set_visible(True)
        self._search_spinner.start()

        def _on_fast(item: dict):
            GLib.idle_add(self._handle_fast_result, cancel, item)

        def _on_full(items: list[dict], err: str | None):
            GLib.idle_add(self._handle_full_results, cancel, items, err)

        onb_state.search_nixpkgs(q, cancel_event=cancel, on_fast_match=_on_fast, on_full_results=_on_full)

    def _handle_fast_result(self, cancel: threading.Event, item: dict):
        if cancel.is_set():
            return False
        self._last_results = [item]
        self._render_results([item], None)
        return False

    def _handle_full_results(self, cancel: threading.Event, items: list[dict], err: str | None):
        if cancel.is_set():
            return False
        self._search_spinner.stop()
        self._search_spinner.set_visible(False)
        self._last_results = items
        self._render_results(items, err)
        return False

    def _render_results(self, items: list[dict], err: str | None):
        child = self._results_box.get_first_child()
        while child is not None:
            nxt = child.get_next_sibling()
            self._results_box.remove(child)
            child = nxt

        if err:
            lbl = Gtk.Label(label=err, xalign=0)
            lbl.add_css_class("onb-card-desc")
            self._results_box.append(lbl)
            return

        for item in items[:8]:
            attr = item["attr"]
            row = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=12)
            row.add_css_class("onb-result-row")

            info_box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=3)
            info_box.set_hexpand(True)
            title_row = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=8)
            n_lbl = Gtk.Label(label=attr, xalign=0)
            n_lbl.add_css_class("onb-card-title")
            n_lbl.add_css_class("onb-mono")
            title_row.append(n_lbl)
            ver = str(item.get("version") or "").strip()
            if ver:
                v_lbl = Gtk.Label(label=ver, xalign=0)
                v_lbl.add_css_class("onb-card-desc")
                title_row.append(v_lbl)
            info_box.append(title_row)

            desc = str(item.get("description") or "").strip()
            if desc:
                d_lbl = Gtk.Label(label=desc[:110], xalign=0)
                d_lbl.set_wrap(True)
                d_lbl.add_css_class("onb-card-desc")
                info_box.append(d_lbl)
            row.append(info_box)

            btn = Gtk.Button()
            btn.add_css_class("onb-pill")
            btn.set_valign(Gtk.Align.CENTER)
            if attr in self._declared_pkgs:
                btn.set_label(self._t("s4_installed"))
                btn.set_sensitive(False)
            elif attr in self._selected_pkgs:
                btn.set_label(self._t("s4_selected"))
                btn.add_css_class("active")
                btn.connect("clicked", lambda _b, p=attr: self._toggle_package(p))
            else:
                btn.set_label(self._t("s4_select"))
                btn.connect("clicked", lambda _b, p=attr: self._toggle_package(p))
            row.append(btn)
            self._results_box.append(row)

    def _toggle_package(self, pkg: str):
        if pkg in self._declared_pkgs:
            return
        if pkg in self._selected_pkgs:
            self._selected_pkgs.remove(pkg)
        else:
            self._selected_pkgs.append(pkg)
            if pkg == "steam" and hasattr(self, "_gaming_switch") and not self._gaming_runtime:
                self._gaming_switch.set_active(True)
        self._render_results(self._last_results, None)
        self._sync_selected_chips()
        self._sync_browser_cards()

    def _sync_selected_chips(self):
        if not hasattr(self, "_selected_flow"):
            return
        child = self._selected_flow.get_first_child()
        while child is not None:
            nxt = child.get_next_sibling()
            self._selected_flow.remove(child)
            child = nxt

        has_any = bool(self._selected_pkgs)
        self._selected_flow.set_visible(has_any)
        self._selected_empty_lbl.set_visible(not has_any)

        for pkg in self._selected_pkgs:
            chip = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=4)
            chip.add_css_class("onb-selected-chip")
            lbl = Gtk.Label(label=pkg)
            lbl.add_css_class("onb-mono")
            rm = Gtk.Button(label="×")
            rm.add_css_class("onb-chip-remove")
            rm.connect("clicked", lambda _b, p=pkg: self._toggle_package(p))
            chip.append(lbl)
            chip.append(rm)
            self._selected_flow.append(chip)

    # ── Step 5: Summary & Apply ──────────────────────────────────────────
    def _build_step_summary(self) -> Gtk.Widget:
        box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=16)
        box.append(self._make_header(self._t("s5_eyebrow"), self._t("s5_title"), self._t("s5_lead")))

        self._summary_box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=12)
        box.append(self._summary_box)

        self._summary_actions = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=12)
        box.append(self._summary_actions)

        self._refresh_summary_box()
        return box

    def _refresh_summary_box(self):
        if not hasattr(self, "_summary_box"):
            return
        for container in (self._summary_box, self._summary_actions):
            child = container.get_first_child()
            while child is not None:
                nxt = child.get_next_sibling()
                container.remove(child)
                child = nxt

        def _add_card(title: str, value: str):
            card = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=4)
            card.add_css_class("onb-card")
            t = Gtk.Label(label=title, xalign=0)
            t.add_css_class("onb-card-title")
            v = Gtk.Label(label=value, xalign=0)
            v.set_wrap(True)
            v.add_css_class("onb-card-desc")
            card.append(t)
            card.append(v)
            self._summary_box.append(card)

        _add_card(self._t("s5_look"), self._t("s5_look_live"))
        if self._selected_pkgs:
            _add_card(self._t("s5_pkgs"), ", ".join(self._selected_pkgs))
        else:
            _add_card(self._t("s5_pkgs"), self._t("s5_pkgs_none"))
        _add_card(
            self._t("s5_gaming"),
            self._t("s5_gaming_on") if self._gaming_runtime else self._t("s5_gaming_off"),
        )

        has_changes = bool(self._selected_pkgs) or self._gaming_runtime
        if has_changes:
            btn_apply = Gtk.Button(label=self._t("s5_save_apply"))
            btn_apply.add_css_class("onb-pill")
            btn_apply.add_css_class("primary")
            btn_apply.connect("clicked", lambda _b: self._finish(apply_rebuild=True))
            self._summary_actions.append(btn_apply)

            btn_save = Gtk.Button(label=self._t("s5_save_only"))
            btn_save.add_css_class("onb-pill")
            btn_save.connect("clicked", lambda _b: self._finish(apply_rebuild=False))
            self._summary_actions.append(btn_save)
        else:
            btn_done = Gtk.Button(label=self._t("s5_finish"))
            btn_done.add_css_class("onb-pill")
            btn_done.add_css_class("primary")
            btn_done.connect("clicked", lambda _b: self._finish(apply_rebuild=False))
            self._summary_actions.append(btn_done)

    def _finish(self, apply_rebuild: bool):
        if self._selected_pkgs:
            ok, msg = onb_state.write_declared_packages(self._selected_pkgs)
            if not ok:
                self._toast_overlay.add_toast(Adw.Toast.new(msg))
                return
        if self._gaming_runtime:
            ok, msg = onb_state.write_gaming_runtime_module(True)
            if not ok:
                self._toast_overlay.add_toast(Adw.Toast.new(msg))
                return

        onb_state.mark_completed(
            {
                "selectedPackages": list(self._selected_pkgs),
                "gamingRuntime": self._gaming_runtime,
            }
        )
        if apply_rebuild:
            onb_state.run_backend_action("apps_nix_rebuild")
            self._toast_overlay.add_toast(Adw.Toast.new(self._t("s5_saved_toast")))
            GLib.timeout_add(900, lambda: (self.close(), False)[1])
        else:
            self.close()

    def _on_skip(self, _btn):
        onb_state.mark_completed({"skipped": True})
        self.close()

    def _run_async(self, action: str, *args: str):
        threading.Thread(
            target=onb_state.run_backend_action,
            args=(action, *args),
            daemon=True,
        ).start()

    @staticmethod
    def _make_header(eyebrow: str, title: str, lead: str) -> Gtk.Widget:
        hdr = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=6)
        eb = Gtk.Label(label=eyebrow, xalign=0)
        eb.add_css_class("onb-eyebrow")
        t = Gtk.Label(label=title, xalign=0)
        t.add_css_class("onb-hero-title")
        l = Gtk.Label(label=lead, xalign=0)
        l.set_wrap(True)
        l.add_css_class("onb-lead")
        hdr.append(eb)
        hdr.append(t)
        hdr.append(l)
        return hdr
