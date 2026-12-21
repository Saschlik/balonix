#!/usr/bin/env python3
"""
BalonixOS — Interaktive Sitzungswiederherstellung nach Reboot (GTK4 / Libadwaita)
Fragt den Benutzer nach einem Neustart über ein modernes GTK4-Popup,
welche der vor dem Herunterfahren geöffneten Anwendungen erneut gestartet werden sollen.
"""

import os
import sys
import re
import json
import glob
import shutil
import argparse
import subprocess

def _load_gtk_adw():
    """Lädt GI-Typelibs und GTK4/Libadwaita erst, wenn tatsächlich UI angezeigt wird."""
    if "GI_TYPELIB_PATH" not in os.environ:
        wrapper_path = "/run/current-system/sw/bin/balonix-settings"
        if os.path.exists(wrapper_path):
            try:
                with open(wrapper_path, "rb") as f:
                    content = f.read().decode("latin1", errors="ignore")
                typelibs = re.findall(r"(/nix/store/[a-z0-9]+-[^:\x00]+/lib/girepository-1\.0)", content)
                if typelibs:
                    os.environ["GI_TYPELIB_PATH"] = ":".join(typelibs)
                m_mod = re.search(r"(/nix/store/[^\x00]+dconf[^\x00]+gio/modules)", content)
                if m_mod:
                    os.environ["GIO_EXTRA_MODULES"] = m_mod.group(1)
                m_pix = re.search(r"(/nix/store/[^\x00]+librsvg[^\x00]+loaders\.cache)", content)
                if m_pix:
                    os.environ["GDK_PIXBUF_MODULE_FILE"] = m_pix.group(1)
                m_xdg = re.search(r"(/nix/store/[^\x00]+gsettings-desktop-schemas[^\x00]+gtk4[^\x00]+)", content)
                if m_xdg:
                    os.environ["XDG_DATA_DIRS"] = m_xdg.group(1) + ":" + os.environ.get("XDG_DATA_DIRS", "/usr/share")
            except Exception:
                pass

    import gi
    gi.require_version("Gtk", "4.0")
    gi.require_version("Adw", "1")
    from gi.repository import Gtk, Adw, Gio
    return Gtk, Adw, Gio

CACHE_DIR = os.path.expanduser("~/.cache/balonix")
PENDING_FILE = os.path.join(CACHE_DIR, "reboot_pending_restore.json")

IGNORE_APP_IDS = {
    "quickshell",
    "org.quickshell",
    "ags",
    "balonix-shell",
    "io.Astal.balonix-shell",
    "waycorner",
    "org.balonix.SessionRestore",
    "org.balonix.Onboarding",
    "balonix_uac_dialog",
    "balonix-uac-dialog",
    "org.gnome.SettingsDaemon",
    "xdg-desktop-portal-gnome",
    "xdg-desktop-portal-gtk",
}


def find_desktop_meta(app_id: str):
    """Sucht in XDG-Pfaden nach .desktop-Dateien und liest Name & Icon aus."""
    search_dirs = [
        os.path.expanduser("~/.local/share/applications"),
        "/etc/profiles/per-user/balo/share/applications",
        "/run/current-system/sw/share/applications",
        "/var/lib/flatpak/exports/share/applications",
    ]
    candidates = [f"{app_id}.desktop", f"{app_id.lower()}.desktop"]
    if "." in app_id:
        candidates.append(f"{app_id.split('.')[-1].lower()}.desktop")

    for d in search_dirs:
        for cand in candidates:
            p = os.path.join(d, cand)
            if os.path.exists(p):
                name, icon = None, None
                try:
                    with open(p, "r", encoding="utf-8", errors="ignore") as f:
                        for line in f:
                            if line.startswith("Name=") and not name:
                                name = line.strip().split("=", 1)[1]
                            elif line.startswith("Icon=") and not icon:
                                icon = line.strip().split("=", 1)[1]
                except Exception:
                    pass
                if name:
                    return name, icon or app_id
    return None, None


def sanitize_command(app_id: str, raw_cmd: list, title: str) -> list:
    """Normalisiert rohe Nix-Store Pfade auf globale Befehle und behält Dokumentpfade."""
    if not raw_cmd:
        # Fallback auf Standardbefehl
        if app_id in ["org.pwmt.zathura", "zathura"]:
            # Falls Titel ein Dateipfad ist
            if title and os.path.exists(title):
                return ["zathura", title]
            return ["zathura"]
        if app_id in ["zen", "zen-browser"]:
            return ["zen"]
        if app_id in ["antigravity", "antigravity-ide"]:
            return ["antigravity"]
        if app_id == "org.balonix.Settings":
            return ["balonix-settings"]
        return [app_id]

    exe = os.path.basename(raw_cmd[0])
    args = raw_cmd[1:]

    # Bereinige bekannte Interpreter-Aufrufe wie 'python3 .../main.py'
    if exe.startswith("python") and args and "balonix-settings" in args[0]:
        return ["balonix-settings"]

    resolved_exe = shutil.which(exe) or exe
    return [resolved_exe] + args


def get_human_app_info(item: dict) -> dict:
    """Erstellt ein ansprechendes UI-Datenmodell für ein Anwendungsfenster."""
    app_id = item.get("app_id") or "unbekannt"
    title = item.get("title") or ""
    raw_cmd = item.get("cmdline") or item.get("cmd") or []

    desk_name, desk_icon = find_desktop_meta(app_id)
    cmd = sanitize_command(app_id, raw_cmd, title)

    # Schöne Standardnamen für bekannte Tools
    name_map = {
        "zen": ("Zen Browser", "zen"),
        "org.pwmt.zathura": ("Zathura PDF-Betrachter", "org.pwmt.zathura"),
        "antigravity": ("Google Antigravity", "antigravity"),
        "org.balonix.Settings": ("BalonixOS Systemsteuerung", "preferences-system"),
        "com.mitchellh.ghostty": ("Ghostty Terminal", "ghostty"),
        "ghostty": ("Ghostty Terminal", "ghostty"),
        "thunar": ("Thunar Dateimanager", "system-file-manager"),
        "org.gnome.Loupe": ("Loupe Bildbetrachter", "org.gnome.Loupe"),
        "mpv": ("MPV Videoplayer", "mpv"),
        "obsidian": ("Obsidian Notizen", "obsidian"),
    }

    fallback_name, fallback_icon = name_map.get(app_id, (desk_name or app_id.capitalize(), desk_icon or "application-x-executable"))
    display_name = desk_name or fallback_name
    display_icon = desk_icon or fallback_icon

    # Subtitel für Dokumente / Tabs ableiten
    subtitle = ""
    if app_id == "org.pwmt.zathura" or "zathura" in cmd[0]:
        # Dokumentname extrahieren
        if len(cmd) > 1 and os.path.isfile(cmd[1]):
            subtitle = os.path.basename(cmd[1])
        elif title:
            subtitle = os.path.basename(title)
    elif title and title != display_name:
        subtitle = title[:65] + ("…" if len(title) > 65 else "")

    return {
        "app_id": app_id,
        "name": display_name,
        "subtitle": subtitle,
        "icon": display_icon,
        "cmd": cmd,
    }


def run_restore_ui(items: list) -> int:
    Gtk, Adw, Gio = _load_gtk_adw()

    class SessionRestoreWindow(Adw.Window):
        def __init__(self, app, app_items: list):
            super().__init__(application=app)
            self.set_title("Sitzung wiederherstellen")
            self.set_default_size(540, 480)
            self.set_resizable(False)

            self.app_items = app_items
            self.check_buttons = []

            # Haupt-Container
            main_box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=0)
            self.set_content(main_box)

            # HeaderBar
            header = Adw.HeaderBar()
            header.set_show_end_title_buttons(True)
            title_widget = Gtk.Label(label="Sitzung wiederherstellen", css_classes=["heading"])
            header.set_title_widget(title_widget)
            main_box.append(header)

            # Content Box
            content_box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=16)
            content_box.set_margin_top(18)
            content_box.set_margin_bottom(18)
            content_box.set_margin_start(22)
            content_box.set_margin_end(22)
            main_box.append(content_box)

            # Info Banner
            banner_box = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=14)
            info_icon = Gtk.Image.new_from_icon_name("view-restore-symbolic")
            info_icon.set_pixel_size(36)
            banner_box.append(info_icon)

            text_vbox = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=4)
            heading_lbl = Gtk.Label(label="Vorherige Anwendungen wieder öffnen?", xalign=0.0, css_classes=["title-3"])
            sub_lbl = Gtk.Label(
                label="Beim letzten Herunterfahren waren folgende Programme geöffnet. Wähle aus, welche du jetzt wieder starten möchtest:",
                xalign=0.0,
                wrap=True,
                css_classes=["dim-label"]
            )
            text_vbox.append(heading_lbl)
            text_vbox.append(sub_lbl)
            banner_box.append(text_vbox)
            content_box.append(banner_box)

            # Schnellauswahl-Leiste
            sel_bar = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=8)
            sel_bar.set_halign(Gtk.Align.END)

            btn_select_all = Gtk.Button(label="Alle auswählen", css_classes=["flat", "caption"])
            btn_select_all.connect("clicked", self.on_select_all)
            btn_deselect_all = Gtk.Button(label="Keine auswählen", css_classes=["flat", "caption"])
            btn_deselect_all.connect("clicked", self.on_deselect_all)

            sel_bar.append(btn_select_all)
            sel_bar.append(btn_deselect_all)
            content_box.append(sel_bar)

            # Scrollbare Liste
            scrolled = Gtk.ScrolledWindow()
            scrolled.set_vexpand(True)
            scrolled.set_min_content_height(200)

            pref_group = Adw.PreferencesGroup()

            for item in self.app_items:
                row = Adw.ActionRow()
                row.set_title(item["name"])
                if item.get("subtitle"):
                    row.set_subtitle(item["subtitle"])

                # App Icon
                icon = Gtk.Image.new_from_icon_name(item["icon"])
                icon.set_pixel_size(28)
                row.add_prefix(icon)

                # Checkbox
                check = Gtk.CheckButton()
                check.set_active(True)
                check.set_valign(Gtk.Align.CENTER)
                row.add_suffix(check)
                row.set_activatable_widget(check)

                self.check_buttons.append((check, item))
                pref_group.add(row)

            scrolled.set_child(pref_group)
            content_box.append(scrolled)

            # Action Buttons am unteren Rand
            btn_box = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=12)
            btn_box.set_halign(Gtk.Align.END)
            btn_box.set_margin_top(8)

            btn_cancel = Gtk.Button(label="Verwerfen")
            btn_cancel.connect("clicked", lambda b: self.close())

            btn_restore = Gtk.Button(label="Ausgewählte öffnen", css_classes=["suggested-action", "pill"])
            btn_restore.connect("clicked", self.on_restore_clicked)

            btn_box.append(btn_cancel)
            btn_box.append(btn_restore)
            content_box.append(btn_box)

        def on_select_all(self, btn):
            for check, _ in self.check_buttons:
                check.set_active(True)

        def on_deselect_all(self, btn):
            for check, _ in self.check_buttons:
                check.set_active(False)

        def on_restore_clicked(self, btn):
            to_launch = [item for check, item in self.check_buttons if check.get_active()]
            for item in to_launch:
                cmd = item.get("cmd")
                if cmd:
                    try:
                        subprocess.Popen(cmd, start_new_session=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
                    except Exception as e:
                        print(f"[SessionRestore] Fehler beim Starten von {cmd}: {e}", file=sys.stderr)

            self.close()

    class SessionRestoreApp(Adw.Application):
        def __init__(self, app_items):
            super().__init__(application_id="org.balonix.SessionRestore", flags=Gio.ApplicationFlags.FLAGS_NONE)
            self.app_items = app_items

        def do_activate(self):
            win = SessionRestoreWindow(self, self.app_items)
            win.present()

    app = SessionRestoreApp(items)
    return app.run(None)


def get_current_running_windows() -> list:
    """Holt live alle derzeit offenen Anwendungsfenster aus Niri IPC."""
    try:
        res = subprocess.run(["niri", "msg", "--json", "windows"], capture_output=True, text=True, timeout=2.0)
        if res.returncode != 0:
            return []
        windows = json.loads(res.stdout)
        results = []
        for w in windows:
            pid = w.get("pid")
            cmdline = []
            if pid and os.path.exists(f"/proc/{pid}/cmdline"):
                try:
                    with open(f"/proc/{pid}/cmdline", "rb") as f:
                        cmdline = [x for x in f.read().decode("latin1", errors="ignore").split("\0") if x]
                except Exception:
                    pass
            results.append({
                "app_id": w.get("app_id"),
                "title": w.get("title"),
                "pid": pid,
                "cmdline": cmdline,
            })
        return results
    except Exception as e:
        print(f"[SessionRestore] Niri IPC Fehler: {e}", file=sys.stderr)
        return []


def deduplicate_and_filter(raw_items: list) -> list:
    """Filtert System-Overlays heraus und entfernt doppelte Instanzen."""
    filtered = []
    seen = set()

    for it in raw_items:
        app_id = it.get("app_id") or ""
        if not app_id or app_id in IGNORE_APP_IDS:
            continue

        info = get_human_app_info(it)
        cmd_key = tuple(info["cmd"])
        if cmd_key in seen:
            continue
        seen.add(cmd_key)
        filtered.append(info)

    return filtered


def main():
    parser = argparse.ArgumentParser(description="BalonixOS Session Restore Dialog")
    parser.add_argument("--auto", action="store_true", help="Startet automatisch bei anstehendem Reboot-Restore")
    parser.add_argument("--test", action="store_true", help="Testmodus: Zeigt Dialog mit aktuell offenen Fenstern an")
    parser.add_argument("--file", help="Stellt Sitzung aus einer bestimmten JSON-Datei wieder her")

    args = parser.parse_args()

    raw_items = []

    if args.auto:
        # Prüfen, ob der Benutzer die Abfrage in den Einstellungen deaktiviert hat
        cfg_file = os.path.expanduser("~/.config/balonix/session_restore.json")
        if os.path.exists(cfg_file):
            try:
                with open(cfg_file, "r", encoding="utf-8") as f:
                    cfg = json.load(f)
                    if not cfg.get("enabled", True):
                        if os.path.exists(PENDING_FILE):
                            try:
                                os.remove(PENDING_FILE)
                            except Exception:
                                pass
                        sys.exit(0)
            except Exception:
                pass

        if not os.path.exists(PENDING_FILE):
            sys.exit(0)
        try:
            with open(PENDING_FILE, "r", encoding="utf-8") as f:
                data = json.load(f)
            os.remove(PENDING_FILE)
            raw_items = data.get("windows", [])
        except Exception as e:
            print(f"[SessionRestore] Fehler beim Lesen von {PENDING_FILE}: {e}", file=sys.stderr)
            sys.exit(0)
    elif args.file:
        if os.path.exists(args.file):
            with open(args.file, "r", encoding="utf-8") as f:
                data = json.load(f)
            raw_items = data.get("windows", [])
    elif args.test:
        raw_items = get_current_running_windows()
        if not raw_items:
            # Beispiel-Dummy falls keine Fenster offen
            raw_items = [
                {"app_id": "zen", "title": "Zen Browser", "cmdline": ["zen"]},
                {"app_id": "org.pwmt.zathura", "title": "Beispiel_Dokument.pdf", "cmdline": ["zathura", os.path.expanduser("~/Documents/Beispiel_Dokument.pdf")]},
                {"app_id": "antigravity", "title": "Antigravity IDE", "cmdline": ["antigravity"]},
            ]

    items = deduplicate_and_filter(raw_items)
    if not items:
        print("[SessionRestore] Keine wiederherzustellenden Anwendungen vorhanden.")
        sys.exit(0)

    sys.exit(run_restore_ui(items))


if __name__ == "__main__":
    main()
