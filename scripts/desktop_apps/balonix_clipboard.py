#!/usr/bin/env python3
"""
BalonixOS — Designer Clipboard & Farblabor (GTK4 / Libadwaita)
High-performance clipboard history manager with dedicated color lab features
for media designers (swatch cards, hex/rgb conversion, screen color picker).
"""

import os
import sys
import re
import shlex
import subprocess

# ── Dynamic Typelib Environment Setup ──────────────────────────────────────────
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
gi.require_version("Gdk", "4.0")
gi.require_version("GdkPixbuf", "2.0")
from gi.repository import Gtk, Adw, GLib, Gdk, GdkPixbuf

HEX_RE = re.compile(r"^#?([A-Fa-f0-9]{6}|[A-Fa-f0-9]{3}|[A-Fa-f0-9]{8})$")
RGB_RE = re.compile(r"^rgba?\(\s*(\d{1,3})\s*,\s*(\d{1,3})\s*,\s*(\d{1,3})(?:\s*,\s*([0-9.]+))?\s*\)$", re.IGNORECASE)
IMAGE_RE = re.compile(r"^\[\[\s*binary data\s+([0-9.]+\s*\w+)\s+(\w+)(?:\s+(\d+x\d+))?\s*\]\]", re.IGNORECASE)

# Ignored secrets/passwords patterns
SENSITIVE_PATTERNS = [
    re.compile(r"^(BW_SESSION|AGE-SECRET-KEY|-----BEGIN|eyJ[A-Za-z0-9-_]{20,})"),
    re.compile(r"(ghp_[A-Za-z0-9]{30,}|glpat-[A-Za-z0-9\-_]{20,})"),
]

CSS_STYLE = """
.clipboard-window {
    background-color: @window_bg_color;
}
.clip-card {
    background-color: shade(@window_bg_color, 1.25);
    border-radius: 14px;
    padding: 10px 14px;
    margin: 4px 8px;
    border: none;
    outline: none;
    transition: background-color 120ms ease-out;
}
.clip-card:hover {
    background-color: shade(@window_bg_color, 1.42);
}
.clip-card:focus-visible {
    box-shadow: inset 0 0 0 2px @accent_color;
}
.color-swatch {
    border-radius: 10px;
    min-width: 44px;
    min-height: 44px;
    border: none;
}
.color-badge {
    border-radius: 999px;
    background-color: alpha(@accent_color, 0.16);
    color: @accent_color;
    font-size: 11px;
    font-weight: 600;
    padding: 2px 8px;
}
.image-thumb {
    border-radius: 8px;
    background-color: shade(@window_bg_color, 1.15);
}
.image-badge {
    border-radius: 999px;
    background-color: alpha(@accent_color, 0.16);
    color: @accent_color;
    font-size: 11px;
    font-weight: 600;
    padding: 2px 8px;
}
.clip-action-btn {
    border-radius: 999px;
    border: none;
    outline: none;
    font-size: 12px;
    padding: 4px 10px;
}
.clip-action-btn:hover {
    background-color: shade(@window_bg_color, 1.4);
}
.primary-pill-btn {
    border-radius: 999px;
    background-color: @accent_color;
    color: @accent_fg_color;
    font-weight: 600;
    padding: 6px 14px;
    border: none;
    outline: none;
}
.primary-pill-btn:hover {
    background-color: shade(@accent_color, 1.15);
}
"""


def parse_color(text: str):
    text = text.strip()
    m_hex = HEX_RE.match(text)
    if m_hex:
        raw = m_hex.group(1)
        if len(raw) == 3:
            r = int(raw[0] * 2, 16)
            g = int(raw[1] * 2, 16)
            b = int(raw[2] * 2, 16)
        elif len(raw) >= 6:
            r = int(raw[0:2], 16)
            g = int(raw[2:4], 16)
            b = int(raw[4:6], 16)
        else:
            return None
        hex_val = f"#{r:02x}{g:02x}{b:02x}".upper()
        return {
            "hex": hex_val,
            "rgb": f"rgb({r}, {g}, {b})",
            "css": hex_val,
            "r": r, "g": g, "b": b,
        }

    m_rgb = RGB_RE.match(text)
    if m_rgb:
        r, g, b = int(m_rgb.group(1)), int(m_rgb.group(2)), int(m_rgb.group(3))
        r = max(0, min(255, r))
        g = max(0, min(255, g))
        b = max(0, min(255, b))
        hex_val = f"#{r:02x}{g:02x}{b:02x}".upper()
        return {
            "hex": hex_val,
            "rgb": f"rgb({r}, {g}, {b})",
            "css": f"rgb({r}, {g}, {b})",
            "r": r, "g": g, "b": b,
        }
    return None


class ClipboardWindow(Adw.ApplicationWindow):
    def __init__(self, app):
        super().__init__(application=app)
        self.set_title("Designer Clipboard & Farblabor")
        self.add_css_class("clipboard-window")
        self.set_default_size(620, 520)
        self.set_resizable(False)

        self._load_css()
        self.items = []
        self._filtered_items = []
        self._thumb_cache = {}

        root = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=0)
        self.set_content(root)

        # Header Bar
        header = Adw.HeaderBar()
        header.set_show_end_title_buttons(True)
        title_widget = Adw.WindowTitle(title="Designer Clipboard", subtitle="Farblabor & Verlauf")
        header.set_title_widget(title_widget)

        # Hyprpicker Button (Color picker)
        picker_btn = Gtk.Button()
        picker_btn.set_icon_name("applications-graphics-symbolic")
        picker_btn.set_tooltip_text("Farbe vom Bildschirm aufnehmen (Hyprpicker)")
        picker_btn.add_css_class("flat")
        picker_btn.connect("clicked", self._on_color_pick)
        header.pack_start(picker_btn)

        # Wipe Button
        wipe_btn = Gtk.Button()
        wipe_btn.set_icon_name("user-trash-symbolic")
        wipe_btn.set_tooltip_text("Zwischenablage leeren")
        wipe_btn.add_css_class("flat")
        wipe_btn.connect("clicked", self._on_wipe)
        header.pack_end(wipe_btn)

        root.append(header)

        # Search Bar
        search_box = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=8)
        search_box.set_margin_start(16)
        search_box.set_margin_end(16)
        search_box.set_margin_top(12)
        search_box.set_margin_bottom(8)

        self.search_entry = Gtk.SearchEntry()
        self.search_entry.set_hexpand(True)
        self.search_entry.set_placeholder_text("Zwischenablage durchsuchen oder Farbcode eingeben…")
        self.search_entry.connect("search-changed", self._on_search)
        self.search_entry.connect("activate", self._on_search_activate)
        search_box.append(self.search_entry)

        root.append(search_box)

        # Scrollable List
        self.scrolled = Gtk.ScrolledWindow()
        self.scrolled.set_vexpand(True)
        self.scrolled.set_policy(Gtk.PolicyType.NEVER, Gtk.PolicyType.AUTOMATIC)

        self.listbox = Gtk.ListBox()
        self.listbox.set_selection_mode(Gtk.SelectionMode.SINGLE)
        self.listbox.connect("row-activated", self._on_row_activated)
        self.scrolled.set_child(self.listbox)
        root.append(self.scrolled)

        self._setup_shortcuts()
        self._load_clipboard_history()

    def _load_css(self):
        provider = Gtk.CssProvider()
        provider.load_from_data(CSS_STYLE.encode("utf-8"))
        Gtk.StyleContext.add_provider_for_display(
            Gdk.Display.get_default(),
            provider,
            Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION,
        )

    def _get_image_thumbnail(self, item: dict, max_w=76, max_h=52):
        item_id = item["id"]
        if item_id in self._thumb_cache:
            return self._thumb_cache[item_id]
        try:
            p = subprocess.Popen(["cliphist", "decode"], stdin=subprocess.PIPE, stdout=subprocess.PIPE)
            raw, _ = p.communicate(input=item["line"].encode("utf-8"), timeout=2)
            loader = GdkPixbuf.PixbufLoader()
            loader.write(raw)
            loader.close()
            pb = loader.get_pixbuf()
            if pb:
                w, h = pb.get_width(), pb.get_height()
                scale = min(max_w / max(1, w), max_h / max(1, h), 1.0)
                tw = max(1, int(w * scale))
                th = max(1, int(h * scale))
                scaled = pb.scale_simple(tw, th, GdkPixbuf.InterpType.BILINEAR)
                tex = Gdk.Texture.new_for_pixbuf(scaled)
                self._thumb_cache[item_id] = tex
                return tex
        except Exception:
            pass
        self._thumb_cache[item_id] = None
        return None

    def _setup_shortcuts(self):
        controller = Gtk.ShortcutController()
        controller.set_scope(Gtk.ShortcutScope.MANAGED)
        # Esc to close
        trig_esc = Gtk.ShortcutTrigger.parse_string("Escape")
        act_esc = Gtk.CallbackAction.new(lambda *_: self.close() or True)
        controller.add_shortcut(Gtk.Shortcut.new(trig_esc, act_esc))
        self.add_controller(controller)

    def _load_clipboard_history(self):
        try:
            out = subprocess.check_output(["cliphist", "list"], text=True, timeout=3)
            lines = out.strip().splitlines()
        except Exception:
            lines = []

        self.items = []
        for line in lines[:100]:
            parts = line.split("\t", 1)
            if not parts:
                continue
            item_id = parts[0].strip()
            preview = parts[1].strip() if len(parts) > 1 else ""

            # Check privacy blacklist
            if any(p.search(preview) for p in SENSITIVE_PATTERNS):
                continue

            color = parse_color(preview)
            image_info = None
            m_img = IMAGE_RE.match(preview)
            if m_img:
                image_info = {
                    "size": m_img.group(1),
                    "format": m_img.group(2).upper(),
                    "dims": m_img.group(3) or "",
                }

            self.items.append({
                "id": item_id,
                "preview": preview,
                "color": color,
                "image_info": image_info,
                "line": line,
            })

        self._filter_and_render("")

    def _filter_and_render(self, query: str):
        query = query.strip().lower()
        self._filtered_items = []
        while child := self.listbox.get_first_child():
            self.listbox.remove(child)

        for item in self.items:
            matches_img = item["image_info"] and ("bild" in query or "image" in query or item["image_info"]["format"].lower() in query)
            if not query or query in item["preview"].lower() or (item["color"] and query in item["color"]["hex"].lower()) or matches_img:
                self._filtered_items.append(item)
                row = self._create_row(item)
                self.listbox.append(row)

        if not self._filtered_items:
            empty_box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=8)
            empty_box.set_valign(Gtk.Align.CENTER)
            empty_box.set_margin_top(48)
            empty_label = Gtk.Label(label="Keine passenden Einträge in der Zwischenablage")
            empty_label.add_css_class("dim-label")
            empty_box.append(empty_label)
            self.listbox.append(empty_box)

    def _create_row(self, item) -> Gtk.ListBoxRow:
        row = Gtk.ListBoxRow()
        row.item_data = item
        row.add_css_class("clip-card")

        box = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=12)

        color_info = item["color"]
        if color_info:
            # Color swatch widget
            swatch = Gtk.DrawingArea()
            swatch.add_css_class("color-swatch")
            swatch.set_content_width(44)
            swatch.set_content_height(44)
            r, g, b = color_info["r"] / 255.0, color_info["g"] / 255.0, color_info["b"] / 255.0

            def draw_func(_area, cr, width, height):
                cr.rectangle(0, 0, width, height)
                cr.set_source_rgb(r, g, b)
                cr.fill()

            swatch.set_draw_func(draw_func)
            box.append(swatch)

            # Details
            vbox = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=2)
            vbox.set_hexpand(True)

            top_row = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=8)
            hex_lbl = Gtk.Label(label=color_info["hex"], xalign=0)
            hex_lbl.add_css_class("heading")
            top_row.append(hex_lbl)

            badge = Gtk.Label(label="FARBE")
            badge.add_css_class("color-badge")
            top_row.append(badge)
            vbox.append(top_row)

            rgb_lbl = Gtk.Label(label=color_info["rgb"], xalign=0)
            rgb_lbl.add_css_class("dim-label")
            vbox.append(rgb_lbl)

            box.append(vbox)

            # Action buttons for quick copy
            btn_box = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=6)

            rgb_btn = Gtk.Button(label="RGB")
            rgb_btn.add_css_class("clip-action-btn")
            rgb_btn.connect("clicked", lambda _b, c=color_info["rgb"]: self._copy_and_exit(c))
            btn_box.append(rgb_btn)

            hex_btn = Gtk.Button(label="HEX")
            hex_btn.add_css_class("clip-action-btn")
            hex_btn.connect("clicked", lambda _b, c=color_info["hex"]: self._copy_and_exit(c))
            btn_box.append(hex_btn)

            box.append(btn_box)

        elif item.get("image_info"):
            img_info = item["image_info"]
            thumb_tex = self._get_image_thumbnail(item)
            if thumb_tex:
                thumb_img = Gtk.Image.new_from_paintable(thumb_tex)
                thumb_img.add_css_class("image-thumb")
                box.append(thumb_img)
            else:
                ph_icon = Gtk.Image.new_from_icon_name("image-x-generic-symbolic")
                ph_icon.set_pixel_size(36)
                ph_icon.add_css_class("dim-label")
                box.append(ph_icon)

            vbox = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=2)
            vbox.set_hexpand(True)

            top_row = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=8)
            title_lbl = Gtk.Label(label=f"Bild ({img_info['format']})", xalign=0)
            title_lbl.add_css_class("heading")
            top_row.append(title_lbl)

            if img_info["dims"]:
                badge = Gtk.Label(label=img_info["dims"])
                badge.add_css_class("image-badge")
                top_row.append(badge)
            vbox.append(top_row)

            sub_lbl = Gtk.Label(label=f"{img_info['size']} · Klick zum Kopieren", xalign=0)
            sub_lbl.add_css_class("dim-label")
            vbox.append(sub_lbl)

            box.append(vbox)

        else:
            # Text Preview
            icon = Gtk.Image.new_from_icon_name("edit-copy-symbolic")
            icon.set_pixel_size(20)
            icon.add_css_class("dim-label")
            box.append(icon)

            text_lbl = Gtk.Label(label=item["preview"], xalign=0)
            text_lbl.set_wrap(True)
            text_lbl.set_lines(2)
            text_lbl.set_hexpand(True)
            text_lbl.set_ellipsize(gi.repository.Pango.EllipsizeMode.END)
            box.append(text_lbl)

        # Delete single item button
        del_btn = Gtk.Button()
        del_btn.set_icon_name("edit-delete-symbolic")
        del_btn.add_css_class("flat")
        del_btn.set_tooltip_text("Aus Zwischenablage entfernen")
        del_btn.connect("clicked", lambda _b, it=item: self._delete_item(it))
        box.append(del_btn)

        row.set_child(box)
        return row

    def _on_search(self, entry):
        self._filter_and_render(entry.get_text())

    def _on_search_activate(self, _entry):
        if self._filtered_items:
            self._select_item(self._filtered_items[0])

    def _on_row_activated(self, _listbox, row):
        item = getattr(row, "item_data", None)
        if item:
            self._select_item(item)

    def _select_item(self, item):
        try:
            cmd = ["wl-copy"]
            if item.get("image_info"):
                fmt = item["image_info"]["format"].lower()
                cmd.extend(["--type", f"image/{fmt}"])
            p1 = subprocess.Popen(["cliphist", "decode"], stdin=subprocess.PIPE, stdout=subprocess.PIPE)
            p2 = subprocess.Popen(cmd, stdin=p1.stdout)
            p1.stdin.write(item["line"].encode("utf-8"))
            p1.stdin.close()
            p2.wait(timeout=3)
            p1.wait(timeout=3)
        except Exception:
            pass
        self.close()

    def _copy_and_exit(self, text: str):
        try:
            subprocess.run(["wl-copy", text], check=True)
        except Exception:
            pass
        self.close()

    def _delete_item(self, item):
        try:
            p = subprocess.Popen(["cliphist", "delete"], stdin=subprocess.PIPE, text=True)
            p.communicate(input=item["line"])
        except Exception:
            pass
        self._load_clipboard_history()

    def _on_color_pick(self, _btn):
        self.close()
        try:
            subprocess.Popen(["hyprpicker", "-a"])
        except Exception:
            pass

    def _on_wipe(self, _btn):
        try:
            subprocess.run(["cliphist", "wipe"], check=True)
            subprocess.run(["wl-copy", "--clear"], check=True)
        except Exception:
            pass
        self._load_clipboard_history()


def main():
    app = Adw.Application(application_id="org.balonix.Clipboard")

    def on_activate(app):
        win = ClipboardWindow(app)
        win.present()

    app.connect("activate", on_activate)
    return app.run(sys.argv)


if __name__ == "__main__":
    sys.exit(main())
