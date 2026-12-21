#!/usr/bin/env python3
"""
BalonixOS — UAC Dialog & Graphical Askpass (Libadwaita / GTK4)
Pops up a polished, modern authorization dialog explaining WHY administrator
privileges (root / sudo) are requested and prompting the user for authorization.
"""

import os
import sys
import re
import argparse

# ── Dynamic Typelib Environment Setup ──────────────────────────────────────────
# Extracts necessary paths from balonix-settings wrapper to run without nix-shell lag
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
from gi.repository import Gtk, Adw, GLib, Gdk


class BalonixUacDialog(Adw.Window):
    def __init__(self, app, action_title, reason, command_str, prompt_text):
        super().__init__(application=app)
        self.set_title("BalonixOS Administrator-Berechtigung")
        self.set_default_size(460, 360)
        self.set_resizable(False)

        # Result storage
        self.password_value = None
        self.confirmed = False

        # Main Box
        main_box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=0)
        self.set_content(main_box)

        # Header Bar
        header = Adw.HeaderBar()
        header.set_show_end_title_buttons(True)
        header.set_title_widget(Gtk.Label(label="Sicherheits-Bestätigung", css_classes=["heading"]))
        main_box.append(header)

        # Content Clamp
        clamp = Adw.Clamp(maximum_size=420)
        clamp.set_margin_top(16)
        clamp.set_margin_bottom(20)
        clamp.set_margin_start(20)
        clamp.set_margin_end(20)
        main_box.append(clamp)

        content_box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=14)
        clamp.set_child(content_box)

        # Shield & Title Row
        top_row = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=14)
        shield_icon = Gtk.Image.new_from_icon_name("security-high-symbolic")
        shield_icon.set_pixel_size(44)
        shield_icon.add_css_class("accent")
        top_row.append(shield_icon)

        title_col = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=3)
        title_col.set_valign(Gtk.Align.CENTER)
        headline = Gtk.Label(label=action_title, xalign=0)
        headline.add_css_class("title-3")
        headline.add_css_class("bold")
        title_col.append(headline)

        sub_label = Gtk.Label(
            label="Administrator-Rechte (Root) werden angefordert.",
            xalign=0
        )
        sub_label.add_css_class("caption")
        sub_label.add_css_class("dim-label")
        title_col.append(sub_label)
        top_row.append(title_col)
        content_box.append(top_row)

        # Reason & Details Group
        pref_group = Adw.PreferencesGroup()
        pref_group.set_title("Begründung & Kontext")

        reason_row = Adw.ActionRow()
        reason_row.set_title("Grund der Abfrage")
        reason_row.set_subtitle(reason)
        reason_row.set_subtitle_lines(4)
        pref_group.add(reason_row)

        if command_str:
            cmd_row = Adw.ActionRow()
            cmd_row.set_title("Auszuführender Befehl")
            cmd_row.set_subtitle(command_str)
            cmd_row.set_subtitle_lines(2)
            pref_group.add(cmd_row)

        content_box.append(pref_group)

        # Password Entry Group
        pwd_group = Adw.PreferencesGroup()
        pwd_group.set_title("Authentifizierung")

        self.pwd_entry = Gtk.PasswordEntry()
        self.pwd_entry.set_show_peek_icon(True)
        self.pwd_entry.set_placeholder_text("Passwort für Administrator (balo)")
        self.pwd_entry.connect("activate", self.on_confirm_clicked)
        pwd_group.add(self.pwd_entry)
        content_box.append(pwd_group)

        # Error / Feedback Label
        self.error_label = Gtk.Label(label="", xalign=0)
        self.error_label.add_css_class("error")
        self.error_label.set_visible(False)
        content_box.append(self.error_label)

        # Buttons Row
        btn_box = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=10)
        btn_box.set_halign(Gtk.Align.END)
        btn_box.set_margin_top(8)

        cancel_btn = Gtk.Button(label="Abbrechen")
        cancel_btn.connect("clicked", self.on_cancel_clicked)
        btn_box.append(cancel_btn)

        confirm_btn = Gtk.Button(label="Freigeben & Bestätigen")
        confirm_btn.add_css_class("suggested-action")
        confirm_btn.connect("clicked", self.on_confirm_clicked)
        btn_box.append(confirm_btn)

        content_box.append(btn_box)

        # Key Controller (Escape = Cancel)
        key_controller = Gtk.EventControllerKey()
        key_controller.connect("key-pressed", self.on_key_pressed)
        self.add_controller(key_controller)

        # Focus password entry on display
        GLib.timeout_add(100, self._focus_entry)

    def _focus_entry(self):
        self.pwd_entry.grab_focus()
        return False

    def on_key_pressed(self, controller, keyval, keycode, state):
        if keyval == Gdk.KEY_Escape:
            self.on_cancel_clicked(None)
            return True
        return False

    def on_cancel_clicked(self, widget):
        self.confirmed = False
        self.close()

    def on_confirm_clicked(self, widget):
        pwd = self.pwd_entry.get_text()
        if not pwd:
            self.error_label.set_text("Bitte gib dein Administrator-Passwort ein.")
            self.error_label.set_visible(True)
            self.pwd_entry.grab_focus()
            return
        self.password_value = pwd
        self.confirmed = True
        self.close()


class UacApplication(Adw.Application):
    def __init__(self, action, reason, command, prompt):
        super().__init__(application_id="org.balonix.UacDialog")
        self.action = action
        self.reason = reason
        self.command = command
        self.prompt = prompt
        self.win = None
        self.exit_code = 1

    def do_activate(self):
        self.win = BalonixUacDialog(
            app=self,
            action_title=self.action,
            reason=self.reason,
            command_str=self.command,
            prompt_text=self.prompt
        )
        self.win.connect("close-request", self.on_window_closed)
        self.win.present()

    def on_window_closed(self, win):
        if win.confirmed and win.password_value:
            # Print password strictly to stdout (for sudo -A / askpass pipe)
            sys.stdout.write(win.password_value + "\n")
            sys.stdout.flush()
            self.exit_code = 0
        else:
            self.exit_code = 1
        self.quit()


def main():
    parser = argparse.ArgumentParser(description="BalonixOS UAC & Askpass Dialog")
    parser.add_argument("--action", default=os.environ.get("BALONIX_UAC_ACTION", "System-Berechtigung"))
    parser.add_argument("--reason", default=os.environ.get("BALONIX_UAC_REASON", "Eine Systemänderung erfordert Administrator-Rechte."))
    parser.add_argument("--command", default=os.environ.get("BALONIX_UAC_COMMAND", ""))
    parser.add_argument("prompt", nargs="*", default=[""])

    args = parser.parse_args()
    prompt_str = " ".join(args.prompt) if args.prompt else ""

    app = UacApplication(
        action=args.action,
        reason=args.reason,
        command=args.command,
        prompt=prompt_str
    )
    app.run([])
    sys.exit(app.exit_code)


if __name__ == "__main__":
    main()
