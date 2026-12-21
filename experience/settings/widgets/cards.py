"""GTK4 / Libadwaita section, card, and layout containers for BalonixOS Settings 2.0."""

from __future__ import annotations

import gi

gi.require_version("Gtk", "4.0")
gi.require_version("Gdk", "4.0")
gi.require_version("Adw", "1")
from gi.repository import Adw, Gdk, Gtk, Pango

import tokens as T
from i18n import tr, tr_maybe
from .spec import _esc


class Section:
    """Sektion = Adw.PreferencesGroup mit Titel, Beschreibung und Zeilen."""

    def __init__(self, title, rows, description=None):
        self.title = title
        self.description = description
        self.rows = rows

    def build(self, status, ctx) -> Adw.PreferencesGroup:
        import widgets as _widgets_pkg

        group = Adw.PreferencesGroup()
        group.set_title(_esc(tr_maybe(self.title)))
        if self.description:
            group.set_description(_esc(tr_maybe(self.description)))
        for spec in self.rows:
            group.add(_widgets_pkg.build_row(spec, status, ctx))
        return group


class GridSection(Gtk.Box):
    """Titel + Beschreibung + FlowBox-Raster mit 8/12/16-Rhythmus."""

    def __init__(self, title, cards, description=None):
        super().__init__(orientation=Gtk.Orientation.VERTICAL, spacing=0)

        title_label = Gtk.Label(label=tr(title), xalign=0)
        title_label.add_css_class("b-title")
        self.append(title_label)

        if description:
            desc = Gtk.Label(label=tr(description), xalign=0)
            desc.add_css_class("caption")
            desc.add_css_class("dim-label")
            desc.set_wrap(True)
            desc.set_lines(2)
            desc.set_margin_top(T.SPACE["sm"])      # 8
            self.append(desc)

        self.flow = Gtk.FlowBox()
        self.flow.set_homogeneous(True)
        self.flow.set_column_spacing(T.SPACE["lg"])  # 16
        self.flow.set_row_spacing(T.SPACE["lg"])     # 16
        self.flow.set_min_children_per_line(1)
        self.flow.set_max_children_per_line(3)
        self.flow.set_selection_mode(Gtk.SelectionMode.NONE)
        self.flow.set_activate_on_single_click(False)
        self.flow.set_valign(Gtk.Align.START)
        self.flow.set_margin_top(T.SPACE["md"])      # 12
        for card in cards:
            card.set_halign(Gtk.Align.FILL)
            card.set_valign(Gtk.Align.FILL)
            self.flow.append(card)
            fb_child = card.get_parent()
            if fb_child is not None:
                fb_child.set_focusable(False)
        self.append(self.flow)

    def set_columns(self, n: int):
        self.flow.set_max_children_per_line(max(1, n))


class Card(Gtk.Box):
    """Karte: Fläche außen, Padding INNEN — 20 px rundum, 8 px zwischen Zeilen."""

    PAD = T.SPACE["lg"] + T.SPACE["xs"]   # 20

    def __init__(self, title=None, subtitle=None):
        super().__init__(orientation=Gtk.Orientation.VERTICAL, spacing=0)
        self.add_css_class("b-card")

        self.inner = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=T.SPACE["sm"])
        self.inner.set_margin_top(self.PAD)
        self.inner.set_margin_bottom(self.PAD)
        self.inner.set_margin_start(self.PAD)
        self.inner.set_margin_end(self.PAD)
        self.append(self.inner)

        self.title_label = None
        self.subtitle = None
        if title:
            self.title_label = Gtk.Label(label=title, xalign=0)
            self.title_label.add_css_class("b-item")
            self.inner.append(self.title_label)
        if subtitle:
            self.subtitle = Gtk.Label(label=subtitle, xalign=0)
            self.subtitle.add_css_class("caption")
            self.subtitle.add_css_class("dim-label")
            self.subtitle.set_wrap(True)
            self.subtitle.set_lines(2)
            self.inner.append(self.subtitle)

    def append_content(self, widget):
        self.inner.append(widget)

    def append(self, child):
        """Schutzgeländer: In eine Karte darf nur die gepolsterte Innenbox."""
        inner = getattr(self, "inner", None)
        if inner is None or child is inner:
            super().append(child)
            return
        raise RuntimeError("Card: append_content() benutzen — sonst fehlt das Padding")


class _ClickableCard(Gtk.Box):
    """Kachel mit Klick, Hover und Tastaturbedienung — bewusst KEIN Gtk.Button."""

    def __init__(self, css_class):
        super().__init__(orientation=Gtk.Orientation.VERTICAL, spacing=0)
        self.add_css_class(css_class)
        self.set_hexpand(True)
        self.set_focusable(True)
        try:
            self.set_cursor(Gdk.Cursor.new_from_name("pointer"))
        except Exception:
            pass
        self._click_cb = None

        click = Gtk.GestureClick()
        click.connect("released", lambda *_a: self._activate())
        self.add_controller(click)

        motion = Gtk.EventControllerMotion()
        motion.connect("enter", lambda *_a: self.add_css_class("hover"))
        motion.connect("leave", lambda *_a: self.remove_css_class("hover"))
        self.add_controller(motion)

        keys = Gtk.EventControllerKey()
        keys.connect("key-pressed", self._on_key)
        self.add_controller(keys)

        self.connect("notify::focus-visible", self._on_focus)

    def set_on_click(self, callback):
        self._click_cb = callback

    def set_accessible_label(self, text):
        try:
            self.update_property([Gtk.AccessibleProperty.LABEL], [text])
        except Exception:
            pass

    def _activate(self):
        if self._click_cb:
            self._click_cb()

    def _on_key(self, _controller, keyval, _code, _mods):
        if keyval in (Gdk.KEY_Return, Gdk.KEY_KP_Enter, Gdk.KEY_space):
            self._activate()
            return True
        return False

    def _on_focus(self, *_args):
        if self.get_focus_visible():
            self.add_css_class("focus-visible")
        else:
            self.remove_css_class("focus-visible")


class StatCard(_ClickableCard):
    """Klickbare Statuskachel: Wert groß, Label, Kontext klein."""

    def __init__(self, label, value, detail=None, on_click=None, icon=None):
        super().__init__("b-stat-card")

        box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=T.SPACE["xs"])
        box.set_margin_top(T.SPACE["lg"] + T.SPACE["xs"])
        box.set_margin_bottom(T.SPACE["lg"] + T.SPACE["xs"])
        box.set_margin_start(T.SPACE["lg"] + T.SPACE["xs"])
        box.set_margin_end(T.SPACE["lg"] + T.SPACE["xs"])
        box.set_halign(Gtk.Align.FILL)
        box.set_hexpand(True)

        head = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=T.SPACE["sm"])
        if icon:
            img = Gtk.Image.new_from_icon_name(icon)
            img.set_pixel_size(14)
            img.add_css_class("dim-label")
            head.append(img)
        cap = Gtk.Label(label=label, xalign=0)
        cap.add_css_class("caption")
        cap.add_css_class("dim-label")
        cap.set_hexpand(True)
        head.append(cap)
        box.append(head)

        val = Gtk.Label(label=value, xalign=0)
        val.add_css_class("b-stat-value")
        val.set_ellipsize(Pango.EllipsizeMode.END)
        box.append(val)
        self.value_label = val

        self.detail_label = None
        if detail:
            det = Gtk.Label(label=detail, xalign=0)
            det.add_css_class("caption")
            det.add_css_class("dim-label")
            det.set_ellipsize(Pango.EllipsizeMode.END)
            box.append(det)
            self.detail_label = det

        self.append(box)
        self.set_accessible_label(label)
        if on_click:
            self.set_on_click(on_click)
        else:
            self.set_sensitive(False)

    def set_value(self, text):
        self.value_label.set_text(str(text))

    def set_detail(self, text):
        if self.detail_label is not None:
            self.detail_label.set_text(str(text))


class NavCard(_ClickableCard):
    """Kategorie-Kachel: Icon-Badge, Titel, Kurzzeile. Klick = Navigation."""

    def __init__(self, title, subtitle=None, icon=None, on_click=None):
        super().__init__("b-nav-card")

        box = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=T.SPACE["md"])
        box.set_margin_top(T.SPACE["lg"] + T.SPACE["xs"])
        box.set_margin_bottom(T.SPACE["lg"] + T.SPACE["xs"])
        box.set_margin_start(T.SPACE["lg"] + T.SPACE["xs"])
        box.set_margin_end(T.SPACE["lg"] + T.SPACE["xs"])
        box.set_halign(Gtk.Align.FILL)
        box.set_hexpand(True)

        if icon:
            badge = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL)
            badge.add_css_class("b-icon-badge")
            badge.set_valign(Gtk.Align.CENTER)
            badge.set_halign(Gtk.Align.CENTER)
            badge.set_size_request(40, 40)
            img = Gtk.Image.new_from_icon_name(icon)
            icon_px = T.LAYOUT["icon"]
            img.set_pixel_size(icon_px)
            inner_pad = max(0, (40 - icon_px) // 2)
            img.set_margin_top(inner_pad)
            img.set_margin_bottom(inner_pad)
            img.set_margin_start(inner_pad)
            img.set_margin_end(inner_pad)
            badge.append(img)
            box.append(badge)

        text = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=T.SPACE["xs"])
        text.set_hexpand(True)
        text.set_valign(Gtk.Align.CENTER)

        title_label = Gtk.Label(label=title, xalign=0)
        title_label.add_css_class("b-item")
        title_label.set_ellipsize(Pango.EllipsizeMode.END)
        text.append(title_label)

        if subtitle:
            sub = Gtk.Label(label=subtitle, xalign=0)
            sub.add_css_class("caption")
            sub.add_css_class("dim-label")
            sub.set_lines(2)
            sub.set_ellipsize(Pango.EllipsizeMode.END)
            sub.set_wrap(True)
            text.append(sub)

        box.append(text)
        self.append(box)
        self.set_accessible_label(title)
        if on_click:
            self.set_on_click(on_click)


class PillChip(Gtk.Button):
    """Kapsel-Chip für Schnellzugriff. Aktiv = Akzentfläche + invertierte Schrift."""

    def __init__(self, label, icon=None, on_click=None, active=False):
        super().__init__()
        self.add_css_class("b-chip")
        box = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=T.SPACE["sm"])
        if icon:
            self._icon = Gtk.Image.new_from_icon_name(icon)
            self._icon.set_pixel_size(16)
            box.append(self._icon)
        self._label = Gtk.Label(label=label)
        self._label.add_css_class("caption-heading")
        box.append(self._label)
        box.set_margin_start(T.SPACE["sm"])
        box.set_margin_end(T.SPACE["sm"])
        self.set_child(box)
        self.set_active(active)
        if on_click:
            self.connect("clicked", lambda _b: on_click())

    def set_active(self, active: bool):
        if active:
            self.add_css_class("active")
        else:
            self.remove_css_class("active")


class PageIntro(Gtk.Box):
    """Optionaler Seitenkopf (nur wo der HeaderBar-Titel nicht reicht)."""

    def __init__(self, headline, subtitle=None):
        super().__init__(orientation=Gtk.Orientation.VERTICAL, spacing=T.SPACE["sm"])
        self.headline = Gtk.Label(label=headline, xalign=0)
        self.headline.add_css_class("b-headline")
        self.append(self.headline)
        self.subtitle = None
        if subtitle:
            self.subtitle = Gtk.Label(label=subtitle, xalign=0)
            self.subtitle.add_css_class("caption")
            self.subtitle.add_css_class("dim-label")
            self.subtitle.set_wrap(True)
            self.subtitle.set_lines(2)
            self.append(self.subtitle)


class ChipRow(Gtk.Box):
    """Titel + umbrechende Kapsel-Chips (Schnellzugriff)."""

    def __init__(self, title, chips):
        super().__init__(orientation=Gtk.Orientation.VERTICAL, spacing=0)
        label = Gtk.Label(label=tr(title), xalign=0)
        label.add_css_class("b-title")
        self.append(label)

        self.flow = Gtk.FlowBox()
        self.flow.set_selection_mode(Gtk.SelectionMode.NONE)
        self.flow.set_activate_on_single_click(False)
        self.flow.set_column_spacing(T.SPACE["sm"])
        self.flow.set_row_spacing(T.SPACE["sm"])
        self.flow.set_min_children_per_line(1)
        self.flow.set_max_children_per_line(6)
        self.flow.set_homogeneous(False)
        self.flow.set_valign(Gtk.Align.START)
        self.flow.set_margin_top(T.SPACE["md"])
        for chip in chips:
            self.flow.append(chip)
            fb_child = chip.get_parent()
            if fb_child is not None:
                fb_child.set_focusable(False)
        self.append(self.flow)


def page_container(child, pad=None) -> Gtk.Widget:
    """Einheitlicher Seitenrahmen: Scrollbar, Clamp 1000 px, 32er-Rhythmus."""
    pad = pad if pad is not None else T.LAYOUT["page_pad"]
    clamp = Adw.Clamp()
    clamp.set_maximum_size(T.LAYOUT["content_max"])
    clamp.set_tightening_threshold(600)

    box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=T.SPACE["xxl"])  # 32
    box.set_margin_top(pad)
    box.set_margin_bottom(T.SPACE["huge"] + T.SPACE["xxl"])
    box.set_margin_start(pad)
    box.set_margin_end(pad)
    box.append(child)
    clamp.set_child(box)

    scroll = Gtk.ScrolledWindow(vexpand=True, hexpand=True)
    scroll.set_policy(Gtk.PolicyType.NEVER, Gtk.PolicyType.AUTOMATIC)
    scroll.set_child(clamp)
    return scroll


class RebuildPill(Gtk.Box):
    """Schwebende Aktions-Pille für anstehende deklarative NixOS-Änderungen."""

    def __init__(self, window):
        super().__init__(orientation=Gtk.Orientation.HORIZONTAL, spacing=T.SPACE["md"])
        self.window = window
        self._on_build_system = False
        self.add_css_class("b-floating-pill")
        self.set_halign(Gtk.Align.CENTER)
        self.set_valign(Gtk.Align.END)
        self.set_margin_bottom(T.SPACE["xl"])
        self.set_visible(False)

        self.spinner = Gtk.Spinner()
        self.spinner.set_size_request(18, 18)
        self.append(self.spinner)

        self.icon = Gtk.Image.new_from_icon_name("software-update-available-symbolic")
        self.icon.set_pixel_size(18)
        self.append(self.icon)

        self.label = Gtk.Label(label="")
        self.label.add_css_class("b-item")
        self.label.set_ellipsize(Pango.EllipsizeMode.END)
        self.append(self.label)

        self.apply_btn = Gtk.Button()
        self.apply_btn.add_css_class("suggested-action")
        self.apply_btn.set_label(tr("p.system.pill.apply"))
        self.apply_btn.connect("clicked", self._on_apply)
        self.append(self.apply_btn)

        self.details_btn = Gtk.Button()
        self.details_btn.add_css_class("flat")
        self.details_btn.set_label(tr("p.system.pill.details"))
        self.details_btn.connect(
            "clicked", lambda _b: self.window.set_view_mode("build", route="system")
        )
        self.append(self.details_btn)

    def _on_apply(self, _btn):
        self.window.act("rebuild_start")

    def sync_context(self, route: str, view_mode: str):
        self._on_build_system = (route == "system" and view_mode == "build")
        self.details_btn.set_visible(not self._on_build_system)

    def update(self, rebuild_info: dict):
        if not isinstance(rebuild_info, dict):
            self.set_visible(False)
            return

        state_info = rebuild_info.get("state") or {}
        state = state_info.get("state", "idle")
        pending = rebuild_info.get("pending") or []
        count = len(pending)

        if state == "running":
            self.spinner.set_visible(True)
            self.spinner.start()
            self.icon.set_visible(False)
            self.label.set_text(tr("p.system.pill.running"))
            self.apply_btn.set_visible(False)
            self.details_btn.set_visible(not self._on_build_system)
            self.set_visible(True)
        elif count > 0:
            self.spinner.stop()
            self.spinner.set_visible(False)
            self.icon.set_visible(True)
            if count == 1:
                self.label.set_text(tr("p.system.pill.pending_one"))
            else:
                self.label.set_text(tr("p.system.pill.pending_many").replace("{count}", str(count)))
            self.apply_btn.set_visible(True)
            self.apply_btn.set_sensitive(True)
            self.details_btn.set_visible(not self._on_build_system)
            self.set_visible(True)
        else:
            self.spinner.stop()
            self.set_visible(False)
