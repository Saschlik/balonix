"""GTK4 / Libadwaita row factory for BalonixOS Settings 2.0."""

from __future__ import annotations

import math

import gi

gi.require_version("Gtk", "4.0")
gi.require_version("Gdk", "4.0")
gi.require_version("Adw", "1")
from gi.repository import Adw, Gdk, GLib, Gtk, Pango

import tokens as T
from i18n import tr, tr_maybe
from .spec import _args, _enabled, _label, _opts, _val, format_value


def _hex_to_rgba(hex_str: str) -> Gdk.RGBA:
    rgba = Gdk.RGBA()
    s = str(hex_str or "#89b4fa").strip().strip("\"'")
    if not s.startswith("#"):
        s = "#" + s
    if len(s) == 9:
        try:
            r = int(s[1:3], 16)
            g = int(s[3:5], 16)
            b = int(s[5:7], 16)
            a = round(int(s[7:9], 16) / 255.0, 3)
            if rgba.parse(f"rgba({r},{g},{b},{a})"):
                return rgba
        except Exception:
            pass
    if not rgba.parse(s):
        rgba.parse("#89b4fa")
    return rgba


def _parse_swatch_rgba(text: str):
    """Parst einen Hex-/CSS-Farbwert für Swatch-Vorschauen (ohne Dummy-Fallback)."""
    s = str(text or "").strip().strip("\"'")
    if not s or s in ("—", "-"):
        return None
    if len(s) == 9 and s.startswith("#"):
        try:
            r = int(s[1:3], 16)
            g = int(s[3:5], 16)
            b = int(s[5:7], 16)
            a = round(int(s[7:9], 16) / 255.0, 3)
            rgba = Gdk.RGBA()
            if rgba.parse(f"rgba({r},{g},{b},{a})"):
                return rgba
        except Exception:
            return None
    rgba = Gdk.RGBA()
    return rgba if rgba.parse(s) else None


def _rgba_to_hex(rgba: Gdk.RGBA, with_alpha: bool = False) -> str:
    r = max(0, min(255, int(round(rgba.red * 255))))
    g = max(0, min(255, int(round(rgba.green * 255))))
    b = max(0, min(255, int(round(rgba.blue * 255))))
    if with_alpha:
        a = max(0, min(255, int(round(rgba.alpha * 255))))
        return f"#{r:02x}{g:02x}{b:02x}{a:02x}"
    return f"#{r:02x}{g:02x}{b:02x}"


def _make_row(spec, with_icon=True):
    row = Adw.ActionRow()
    row.set_use_markup(False)
    row.set_title(_label(spec, "title"))
    if spec.get("description"):
        row.set_subtitle(_label(spec, "description"))
    if with_icon and spec.get("icon"):
        img = Gtk.Image.new_from_icon_name(spec["icon"])
        img.set_pixel_size(T.LAYOUT["icon"])
        row.add_prefix(img)
    return row


def _prefix_icon(row, spec):
    if spec.get("icon"):
        img = Gtk.Image.new_from_icon_name(spec["icon"])
        img.set_pixel_size(T.LAYOUT["icon"])
        row.add_prefix(img)


def _bind_value(ctx, widget, spec, apply, status=None):
    """Bindet eine Zeile an Live-Werte — nur wenn `value` ein Aufruf ist."""
    getter = spec.get("value")
    if ctx is None or not callable(getter) or not hasattr(ctx, "bind"):
        return

    def setter(current):
        widget._live_suppress = True
        try:
            apply(getter(current))
        except Exception:
            pass
        finally:
            widget._live_suppress = False

    ctx.bind(setter)
    if status is not None:
        setter(status)


def _configure_row_lines(row, lines: int = 2) -> None:
    """Erlaubt bis zu `lines` Zeilen für lange deutsche Titel/Untertitel."""
    if hasattr(row, "set_title_lines"):
        row.set_title_lines(lines)
    if hasattr(row, "set_subtitle_lines"):
        row.set_subtitle_lines(lines)


def build_row(spec, status, ctx) -> Gtk.Widget:
    row = _build_row(spec, status, ctx)
    _configure_row_lines(row, 2)
    try:
        row.set_sensitive(_enabled(spec, status))
        if callable(spec.get("enabled")) and ctx is not None and hasattr(ctx, "bind"):
            ctx.bind(lambda s, r=row, sp=spec: r.set_sensitive(_enabled(sp, s)))
    except Exception:
        pass
    return row


def _build_row(spec, status, ctx) -> Gtk.Widget:
    kind = spec["kind"]

    if kind == "switch":
        row = Adw.SwitchRow()
        row.set_use_markup(False)
        row.set_title(_label(spec, "title"))
        if spec.get("description"):
            row.set_subtitle(_label(spec, "description"))
        _prefix_icon(row, spec)
        row.set_active(bool(_val(spec.get("value"), status, False)))
        row.set_sensitive(_enabled(spec, status))

        def on_switch(r, _pspec):
            if getattr(r, "_live_suppress", False):
                return
            active = r.get_active()
            payload = _args(spec, status, active, ())
            if spec.get("action"):
                ctx.act(spec["action"], *payload, domain=ctx.domain)

        row.connect("notify::active", on_switch)
        _bind_value(ctx, row, spec, lambda v: row.set_active(bool(v)), status=status)

        if spec.get("secondary_action") and spec.get("secondary_icon"):
            sec_btn = Gtk.Button.new_from_icon_name(spec["secondary_icon"])
            sec_btn.set_valign(Gtk.Align.CENTER)
            sec_btn.add_css_class("circular")
            sec_btn.add_css_class(spec.get("secondary_style") or "flat")
            if spec.get("secondary_tooltip"):
                sec_btn.set_tooltip_text(tr_maybe(spec["secondary_tooltip"]))

            def on_sec_click(_b):
                payload = _args({"args": spec.get("secondary_args")}, status, None, ())
                ctx.act(spec["secondary_action"], *payload, domain=ctx.domain)

            sec_btn.connect("clicked", on_sec_click)
            row.add_suffix(sec_btn)
        return row

    if kind == "select":
        options = _opts(spec.get("options"), status)
        values = [v for v, _ in options]
        labels = [
            str(lbl) if (spec.get("literal") or str(lbl).endswith(".desktop")) else tr_maybe(lbl)
            for _, lbl in options
        ]
        row = Adw.ComboRow()
        row.set_use_markup(False)
        row.set_title(_label(spec, "title"))
        if spec.get("description"):
            row.set_subtitle(_label(spec, "description"))
        _prefix_icon(row, spec)
        row.set_model(Gtk.StringList.new(labels))
        current = _val(spec.get("value"), status, None)
        if current in values:
            row.set_selected(values.index(current))
        row.set_sensitive(_enabled(spec, status))

        def on_select(r, _pspec):
            if getattr(r, "_live_suppress", False):
                return
            idx = r.get_selected()
            if idx == Gtk.INVALID_LIST_POSITION or idx >= len(values):
                return
            payload = _args(spec, status, values[idx], (values[idx],))
            if spec.get("action"):
                ctx.act(spec["action"], *payload, domain=ctx.domain)

        row.connect("notify::selected", on_select)
        _bind_value(
            ctx, row, spec,
            lambda v: row.set_selected(values.index(v)) if v in values else None,
            status=status,
        )
        return row

    if kind == "slider":
        row = Adw.ActionRow()
        row.set_use_markup(False)
        row.set_title(_label(spec, "title"))
        if spec.get("description"):
            row.set_subtitle(_label(spec, "description"))
        _prefix_icon(row, spec)
        row.set_sensitive(_enabled(spec, status))

        box = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=T.SPACE["sm"])
        box.set_valign(Gtk.Align.CENTER)

        step = float(spec["step"])
        scale = Gtk.Scale.new_with_range(
            Gtk.Orientation.HORIZONTAL, float(spec["min"]), float(spec["max"]), step
        )
        scale.set_draw_value(False)
        scale.set_size_request(120, -1)
        scale.set_value(float(_val(spec.get("value"), status, spec["min"])))
        value_label = Gtk.Label()
        value_label.add_css_class("numeric")
        value_label.add_css_class("dim-label")
        value_label.set_width_chars(6)
        value_label.set_xalign(1.0)

        def paint(v):
            value_label.set_text(format_value(v, spec, step))

        paint(scale.get_value())
        box.append(scale)
        box.append(value_label)
        row.add_suffix(box)

        timer = {"id": None}

        def commit(v):
            payload = _args(spec, status, v, (int(round(v)),))
            if spec.get("action"):
                ctx.act(spec["action"], *payload, domain=ctx.domain)
            timer["id"] = None
            return GLib.SOURCE_REMOVE

        def on_change(s):
            if getattr(s, "_live_suppress", False):
                return
            paint(s.get_value())
            if timer["id"]:
                GLib.source_remove(timer["id"])
            timer["id"] = GLib.timeout_add(GLib.PRIORITY_DEFAULT, 220, commit, s.get_value())

        scale.connect("value-changed", on_change)

        def apply_live(v):
            scale.set_value(float(v))
            paint(scale.get_value())

        _bind_value(ctx, scale, spec, apply_live, status=status)
        return row

    if kind == "spin":
        row = Adw.SpinRow.new_with_range(
            float(spec["min"]), float(spec["max"]), float(spec["step"])
        )
        row.set_use_markup(False)
        row.set_title(_label(spec, "title"))
        if spec.get("description"):
            row.set_subtitle(_label(spec, "description"))
        row.set_value(float(_val(spec.get("value"), status, spec["min"])))

        def on_spin(r, _pspec):
            payload = _args(spec, status, r.get_value(), (int(r.get_value()),))
            if spec.get("action"):
                ctx.act(spec["action"], *payload, domain=ctx.domain)

        row.connect("notify::value", on_spin)
        return row

    if kind == "info":
        row = _make_row(spec)
        val = _val(spec.get("value"), status, tr("common.unknown"))
        label = Gtk.Label(label=str(val))
        label.add_css_class("dim-label")
        label.set_ellipsize(Pango.EllipsizeMode.MIDDLE)
        label.set_max_width_chars(34)
        label.set_valign(Gtk.Align.CENTER)
        if spec.get("mono"):
            label.add_css_class("monospace")
            label.add_css_class("caption")

        swatch_area = None
        if spec.get("swatch"):
            swatch_area = Gtk.DrawingArea()
            swatch_area.add_css_class("b-color-swatch")
            swatch_area.set_content_width(20)
            swatch_area.set_content_height(20)
            swatch_area.set_valign(Gtk.Align.CENTER)
            swatch_area._swatch_rgba = _parse_swatch_rgba(val)

            def _draw_swatch(area, cr, width, height):
                rgba = getattr(area, "_swatch_rgba", None)
                if rgba is None:
                    return
                radius = min(width, height) / 2.0
                if radius <= 0:
                    return
                Gdk.cairo_set_source_rgba(cr, rgba)
                cr.arc(width / 2.0, height / 2.0, radius, 0.0, math.tau)
                cr.fill()

            swatch_area.set_draw_func(_draw_swatch)

            suffix_box = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=T.SPACE["sm"])
            suffix_box.set_valign(Gtk.Align.CENTER)
            suffix_box.append(swatch_area)
            suffix_box.append(label)
            row.add_suffix(suffix_box)
        else:
            row.add_suffix(label)

        def _update_info(v):
            text = str(v)
            label.set_text(text)
            if swatch_area is not None:
                swatch_area._swatch_rgba = _parse_swatch_rgba(text)
                swatch_area.queue_draw()

        _bind_value(ctx, row, spec, _update_info, status=status)
        return row

    if kind == "button":
        row = _make_row(spec)
        btn = Gtk.Button(label=tr_maybe(spec["label"]))
        btn.set_valign(Gtk.Align.CENTER)
        if spec.get("style"):
            btn.add_css_class(spec["style"])
        btn.set_sensitive(_enabled(spec, status))

        def on_click(_b):
            payload = _args(spec, status, None, ())
            if spec.get("action"):
                ctx.act(spec["action"], *payload, domain=ctx.domain)

        btn.connect("clicked", on_click)
        badge_val = _val(spec.get("badge"), status, None) if spec.get("badge") else None
        if badge_val:
            suffix_box = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=T.SPACE["md"])
            suffix_box.set_valign(Gtk.Align.CENTER)
            badge_lbl = Gtk.Label(label=str(badge_val))
            badge_lbl.add_css_class("dim-label")
            badge_lbl.add_css_class("monospace")
            badge_lbl.add_css_class("caption")
            badge_lbl.set_valign(Gtk.Align.CENTER)
            suffix_box.append(badge_lbl)
            suffix_box.append(btn)
            row.add_suffix(suffix_box)
        else:
            row.add_suffix(btn)
        row.set_activatable_widget(btn)
        return row

    if kind == "entry":
        row = Adw.ActionRow()
        row.set_use_markup(False)
        row.set_title(_label(spec, "title"))
        if spec.get("description"):
            row.set_subtitle(_label(spec, "description"))
        _prefix_icon(row, spec)
        row.set_sensitive(_enabled(spec, status))

        field = Gtk.Entry()
        field.set_text(str(_val(spec.get("value"), status, "") or ""))
        if spec.get("placeholder"):
            field.set_placeholder_text(tr_maybe(spec["placeholder"]))
        field.set_valign(Gtk.Align.CENTER)
        field.set_size_request(120, -1)
        row.add_suffix(field)

        def submit(*_a):
            text = field.get_text().strip()
            if not text:
                return
            payload = _args(spec, status, text, (text,))
            if spec.get("action"):
                ctx.act(spec["action"], *payload, domain=ctx.domain)

        field.connect("activate", submit)

        if spec.get("label"):
            btn = Gtk.Button(label=tr_maybe(spec["label"]))
            btn.add_css_class("suggested-action")
            btn.set_valign(Gtk.Align.CENTER)
            btn.connect("clicked", submit)
            row.add_suffix(btn)
        return row

    if kind == "link":
        row = _make_row(spec)
        chevron = Gtk.Image.new_from_icon_name("go-next-symbolic")
        chevron.set_pixel_size(14)
        chevron.add_css_class("dim-label")
        row.add_suffix(chevron)
        row.set_activatable(True)
        target = spec.get("target")

        def on_activate(_r):
            if target:
                ctx.navigate(target)

        row.connect("activated", on_activate)
        return row

    if kind == "expander":
        import widgets as _widgets_pkg

        row = Adw.ExpanderRow()
        row.set_use_markup(False)
        row.set_title(_label(spec, "title"))
        if spec.get("description"):
            row.set_subtitle(_label(spec, "description"))
        _prefix_icon(row, spec)
        for child in spec.get("rows") or []:
            row.add_row(_widgets_pkg.build_row(child, status, ctx))
        return row

    if kind == "color":
        row = _make_row(spec)
        with_alpha = bool(spec.get("with_alpha", False))
        cur_hex = str(_val(spec.get("value"), status, "#89b4fa") or "#89b4fa")

        box = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=T.SPACE["sm"])
        box.set_valign(Gtk.Align.CENTER)

        hex_label = Gtk.Label(label=cur_hex)
        hex_label.add_css_class("monospace")
        hex_label.add_css_class("caption")
        hex_label.add_css_class("dim-label")
        box.append(hex_label)

        dialog = Gtk.ColorDialog(with_alpha=with_alpha)
        cbtn = Gtk.ColorDialogButton(dialog=dialog)
        cbtn.set_valign(Gtk.Align.CENTER)
        cbtn.set_rgba(_hex_to_rgba(cur_hex))
        box.append(cbtn)
        row.add_suffix(box)
        row.set_activatable_widget(cbtn)

        def on_color_changed(btn, _pspec):
            if getattr(btn, "_live_suppress", False):
                return
            hex_val = _rgba_to_hex(btn.get_rgba(), with_alpha=with_alpha)
            hex_label.set_text(hex_val)
            payload = _args(spec, status, hex_val, (hex_val,))
            if spec.get("action"):
                ctx.act(spec["action"], *payload, domain=ctx.domain)

        cbtn.connect("notify::rgba", on_color_changed)

        def apply_live_color(v):
            s = str(v or "#89b4fa")
            hex_label.set_text(s)
            cbtn.set_rgba(_hex_to_rgba(s))

        _bind_value(ctx, cbtn, spec, apply_live_color, status=status)
        return row

    raise ValueError(f"unknown row kind: {kind}")
