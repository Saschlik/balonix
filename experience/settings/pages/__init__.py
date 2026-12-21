"""
BalonixOS Settings 2.0 — Seiten-Registry (Lader)

Ein Seitenmodul exportiert:
    ICON: str                     optional, sonst aus registry
    def build(window, status) -> Gtk.Widget

Seiten bekommen den VOLLEN Status (alle 20 Domains). Das Backend liefert ihn
ohnehin bei jedem `status`- und jedem `action`-Aufruf zurück — deshalb gibt es
kein Nachladen pro Domain und keinen Polling-Rebuild.
"""

import importlib

import gi

gi.require_version("Gtk", "4.0")
gi.require_version("Adw", "1")
from gi.repository import Adw, Gtk

import nix_sections
import registry
from i18n import tr
from widgets import page_container


def load(cat_id: str, window, status: dict, pad=None) -> Gtk.Widget:
    meta = registry.CATEGORIES.get(cat_id)
    if not meta:
        return placeholder(cat_id)
    try:
        view_mode = getattr(window, "view_mode", "live")
        module = importlib.import_module(f"pages.{meta['module']}")
        if view_mode == "build":
            if cat_id in ("home", "apps", "system"):
                widget = module.build(window, status or {})
                if cat_id != "home":
                    nix_sections.append_for_category(cat_id, widget, window, status or {})
            else:
                widget = nix_sections.build_for_category(cat_id, window, status or {})
        else:
            widget = module.build(window, status or {})
        return page_container(widget, pad=pad)
    except Exception as exc:  # sichtbarer Fehler statt leerer Bildschirm
        import traceback

        traceback.print_exc()
        return error_page(cat_id, str(exc))


def placeholder(cat_id: str) -> Gtk.Widget:
    meta = registry.CATEGORIES.get(cat_id, {})
    page = Adw.StatusPage()
    page.set_icon_name(meta.get("icon", "preferences-system-symbolic"))
    page.set_title(tr("placeholder.coming.title"))
    page.set_description(tr("placeholder.coming"))
    return page_container(page, pad=24)


def error_page(cat_id: str, message: str) -> Gtk.Widget:
    page = Adw.StatusPage()
    page.set_icon_name("dialog-warning-symbolic")
    page.set_title(cat_id)
    page.set_description(message[:300])
    return page_container(page, pad=24)
