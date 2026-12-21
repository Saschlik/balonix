"""Shared GTK4 / Cairo helper functions for Balonix Uhr."""

from __future__ import annotations

import math
import shutil
import subprocess

import cairo
import gi

gi.require_version("Gtk", "4.0")
gi.require_version("Gdk", "4.0")
from gi.repository import Gdk, Gtk

import theme


def _clear_box(box: Gtk.Box) -> None:
    child = box.get_first_child()
    while child is not None:
        nxt = child.get_next_sibling()
        box.remove(child)
        child = nxt


def _copy_clipboard(text: str) -> None:
    try:
        disp = Gdk.Display.get_default()
        if disp:
            cb = disp.get_clipboard()
            if hasattr(cb, "set"):
                cb.set(text)
    except Exception:
        pass
    wl_copy = shutil.which("wl-copy")
    if wl_copy:
        try:
            subprocess.Popen(
                [wl_copy],
                stdin=subprocess.PIPE,
                stdout=subprocess.DEVNULL,
                stderr=subprocess.DEVNULL,
                start_new_session=True,
            ).communicate(input=text.encode("utf-8"), timeout=1)
        except Exception:
            pass


def _draw_progress_ring(
    area: Gtk.DrawingArea, cr: cairo.Context, w: int, h: int, progress: float, line_w: float
) -> None:
    cx = w / 2.0
    cy = h / 2.0
    radius = max(8.0, min(w, h) / 2.0 - line_w)
    clamped = max(0.0, min(1.0, progress))

    track_rgba = theme.get_palette_rgba("surface_container_highest", (0.28, 0.28, 0.32, 1.0))
    accent_rgba = theme.get_palette_rgba("primary", (0.85, 0.72, 0.50, 1.0))

    cr.set_line_width(line_w)
    cr.set_line_cap(cairo.LineCap.ROUND)

    # Track circle
    cr.set_source_rgba(*track_rgba)
    cr.arc(cx, cy, radius, 0, 2.0 * math.pi)
    cr.stroke()

    # Active progress arc starting from 12 o'clock (-pi/2)
    if clamped > 0.002:
        cr.set_source_rgba(*accent_rgba)
        start_angle = -math.pi / 2.0
        end_angle = start_angle + 2.0 * math.pi * clamped
        cr.arc(cx, cy, radius, start_angle, end_angle)
        cr.stroke()
