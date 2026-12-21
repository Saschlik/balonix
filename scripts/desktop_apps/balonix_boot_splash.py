#!/usr/bin/env python3
"""
BalonixOS — Session Boot Splash (GTK4 + gtk4-layer-shell)

Shows a lightweight, Matugen-themed startup animation (BalonixLogo, wordmark,
NixOS · Niri · Balo step indicators, and progress rail) immediately on Niri
session start, masking AGS/Astal initialization latency and fading out cleanly
once `balonix-shell` responds to IPC (or after a hard safety timeout).
"""

import argparse
import ctypes
import json
import math
import os
import sys
import time


def _preload_layer_shell() -> None:
    """Load libgtk4-layer-shell before libwayland-client via GI_TYPELIB_PATH."""
    for entry in os.environ.get("GI_TYPELIB_PATH", "").split(":"):
        if "gtk4-layer-shell" in entry:
            so_path = entry.replace("/lib/girepository-1.0", "/lib/libgtk4-layer-shell.so")
            if os.path.exists(so_path):
                ctypes.CDLL(so_path, mode=ctypes.RTLD_GLOBAL)
                return


_preload_layer_shell()

import gi  # noqa: E402

gi.require_version("Gtk", "4.0")
gi.require_version("Gdk", "4.0")
gi.require_version("GdkPixbuf", "2.0")
gi.require_version("Gtk4LayerShell", "1.0")
from gi.repository import Gdk, GdkPixbuf, Gio, GLib, Gtk, Gtk4LayerShell  # noqa: E402


DEFAULT_COLORS = {
    "background": "#121316",
    "surface_container_high": "#22242a",
    "primary": "#7ebae4",
    "tertiary": "#b4c8e8",
    "on_surface": "#e3e2e6",
    "on_surface_variant": "#9aa0a6",
}


def load_matugen_colors() -> dict[str, str]:
    """Load live Matugen palette from astal-colors.json with safe dark fallbacks."""
    colors = dict(DEFAULT_COLORS)
    palette_path = os.path.expanduser("~/.config/matugen/generated/astal-colors.json")
    try:
        with open(palette_path, "r", encoding="utf-8") as f:
            data = json.load(f)
        if isinstance(data, dict):
            for key in DEFAULT_COLORS:
                val = data.get(key)
                if isinstance(val, str) and val.startswith("#") and len(val) in (7, 9):
                    colors[key] = val
    except OSError:
        pass
    except (ValueError, TypeError):
        pass
    return colors


def hex_to_rgba_str(hex_color: str, alpha: float) -> str:
    h = hex_color.lstrip("#")
    r = int(h[0:2], 16)
    g = int(h[2:4], 16)
    b = int(h[4:6], 16)
    return f"rgba({r}, {g}, {b}, {alpha:.3f})"


def build_logo_svg(primary: str, tertiary: str) -> bytes:
    """Return the official pure-circle 6-petal BalonixOS SVG tinted to live Matugen colors."""
    petal_d = (
        "M -87.061 -163.082 L 87.061 -163.082 L 149.185 -270.684 "
        "A 89.826 89.826 0 0 0 0.000 -370.109 A 89.826 89.826 0 0 0 -149.185 -270.684 Z "
        "M 18.432 -315.596 L 18.432 -212.234 A 12.288 12.288 0 0 0 30.720 -199.946 "
        "L 58.683 -199.946 A 12.288 12.288 0 0 0 69.325 -206.090 L 117.260 -289.116 "
        "A 52.962 52.962 0 1 0 18.432 -315.596 Z "
        "M -18.432 -315.596 A 52.962 52.962 0 1 0 -117.260 -289.116 L -69.325 -206.090 "
        "A 12.288 12.288 0 0 0 -58.683 -199.946 L -30.720 -199.946 "
        "A 12.288 12.288 0 0 0 -18.432 -212.234 Z"
    )
    svg = f"""<svg width="64" height="60" viewBox="0 0 868 811" fill="none" xmlns="http://www.w3.org/2000/svg">
  <g id="balonix-logo" transform="translate(434.000, 405.422)">
    <path fill-rule="evenodd" clip-rule="evenodd" d="{petal_d}" fill="{primary}"/>
    <path fill-rule="evenodd" clip-rule="evenodd" d="{petal_d}" fill="{primary}" transform="rotate(240)"/>
    <path fill-rule="evenodd" clip-rule="evenodd" d="{petal_d}" fill="{primary}" transform="rotate(120)"/>
    <path fill-rule="evenodd" clip-rule="evenodd" d="{petal_d}" fill="{tertiary}" transform="rotate(60)"/>
    <path fill-rule="evenodd" clip-rule="evenodd" d="{petal_d}" fill="{tertiary}" transform="rotate(180)"/>
    <path fill-rule="evenodd" clip-rule="evenodd" d="{petal_d}" fill="{tertiary}" transform="rotate(300)"/>
  </g>
</svg>"""
    return svg.encode("utf-8")


def svg_bytes_to_pixbuf(svg_bytes: bytes, size: int = 128) -> GdkPixbuf.Pixbuf | None:
    try:
        stream = Gio.MemoryInputStream.new_from_bytes(GLib.Bytes.new(svg_bytes))
        return GdkPixbuf.Pixbuf.new_from_stream_at_scale(stream, size, size, True, None)
    except Exception:
        return None


def ease_out_cubic(t: float) -> float:
    t = max(0.0, min(1.0, t))
    return 1.0 - (1.0 - t) ** 3


class SplashWindow(Gtk.Window):
    def __init__(
        self,
        app: Gtk.Application,
        monitor: Gdk.Monitor,
        colors: dict[str, str],
        logo_pixbuf: GdkPixbuf.Pixbuf | None,
    ) -> None:
        super().__init__(application=app)
        self.set_decorated(False)

        Gtk4LayerShell.init_for_window(self)
        Gtk4LayerShell.set_namespace(self, "balonix-boot-splash")
        Gtk4LayerShell.set_layer(self, Gtk4LayerShell.Layer.OVERLAY)
        Gtk4LayerShell.set_monitor(self, monitor)
        Gtk4LayerShell.set_exclusive_zone(self, -1)
        Gtk4LayerShell.set_keyboard_mode(self, Gtk4LayerShell.KeyboardMode.NONE)
        for edge in (
            Gtk4LayerShell.Edge.TOP,
            Gtk4LayerShell.Edge.BOTTOM,
            Gtk4LayerShell.Edge.LEFT,
            Gtk4LayerShell.Edge.RIGHT,
        ):
            Gtk4LayerShell.set_anchor(self, edge, True)

        self.add_css_class("splash-window")

        root = Gtk.Box(orientation=Gtk.Orientation.VERTICAL)
        root.set_hexpand(True)
        root.set_vexpand(True)
        root.set_halign(Gtk.Align.CENTER)
        root.set_valign(Gtk.Align.CENTER)

        card = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=12)
        card.set_halign(Gtk.Align.CENTER)
        card.set_valign(Gtk.Align.CENTER)
        card.add_css_class("splash-center")

        self.logo_angle = 0.0
        self.logo_area = Gtk.DrawingArea()
        self.logo_area.set_content_width(64)
        self.logo_area.set_content_height(60)
        self.logo_area.set_halign(Gtk.Align.CENTER)
        self.logo_pixbuf = logo_pixbuf
        self.logo_area.set_draw_func(self._draw_logo)
        card.append(self.logo_area)

        wordmark = Gtk.Label(label="BalonixOS")
        wordmark.add_css_class("splash-wordmark")
        card.append(wordmark)

        steps_box = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=8)
        steps_box.set_halign(Gtk.Align.CENTER)
        steps_box.add_css_class("splash-steps")

        self.step_labels: list[Gtk.Label] = []
        for idx, text in enumerate(("NixOS", "Niri", "Balo")):
            if idx > 0:
                sep = Gtk.Label(label="·")
                sep.add_css_class("splash-step-sep")
                steps_box.append(sep)
            lbl = Gtk.Label(label=text)
            lbl.add_css_class("splash-step")
            if idx == 0:
                lbl.add_css_class("is-lit")
            self.step_labels.append(lbl)
            steps_box.append(lbl)
        card.append(steps_box)

        self.progress = Gtk.ProgressBar()
        self.progress.set_fraction(0.05)
        self.progress.set_halign(Gtk.Align.CENTER)
        self.progress.add_css_class("splash-progress")
        card.append(self.progress)

        root.append(card)
        self.set_child(root)

    def _draw_logo(self, _area: Gtk.DrawingArea, cr, width: int, height: int) -> None:
        if not self.logo_pixbuf:
            return
        cr.save()
        cr.translate(width / 2.0, height / 2.0)
        cr.rotate(self.logo_angle)
        cr.translate(-width / 2.0, -height / 2.0)

        sx = width / self.logo_pixbuf.get_width()
        sy = height / self.logo_pixbuf.get_height()
        cr.scale(sx, sy)
        Gdk.cairo_set_source_pixbuf(cr, self.logo_pixbuf, 0, 0)
        cr.paint()
        cr.restore()

    def set_animation_state(self, elapsed: float, max_fill_duration: float) -> None:
        spin_progress = ease_out_cubic(min(1.0, elapsed / 0.65))
        self.logo_angle = spin_progress * (2.0 * math.pi)
        self.logo_area.queue_draw()

        fill_progress = ease_out_cubic(min(1.0, elapsed / max_fill_duration))
        self.progress.set_fraction(max(0.06, min(1.0, fill_progress)))

        if elapsed >= 0.32 and not self.step_labels[1].has_css_class("is-lit"):
            self.step_labels[1].add_css_class("is-lit")
        if elapsed >= 0.68 and not self.step_labels[2].has_css_class("is-lit"):
            self.step_labels[2].add_css_class("is-lit")


class BootSplashApp(Gtk.Application):
    def __init__(self, preview: bool, min_duration: float, max_duration: float) -> None:
        super().__init__(
            application_id="org.balonix.BootSplash",
            flags=Gio.ApplicationFlags.NON_UNIQUE,
        )
        self.preview = preview
        self.min_duration = min_duration
        self.max_duration = max_duration
        self.windows: list[SplashWindow] = []
        self.start_time = 0.0
        self.shell_ready = False
        self.fading_out = False
        self.fade_start = 0.0
        self.ping_inflight = False

    def do_activate(self) -> None:
        if not Gtk4LayerShell.is_supported():
            sys.stderr.write("balonix_boot_splash: Gtk4LayerShell not supported.\n")
            self.quit()
            return

        colors = load_matugen_colors()
        self._install_css(colors)

        svg_bytes = build_logo_svg(colors["primary"], colors["tertiary"])
        logo_pixbuf = svg_bytes_to_pixbuf(svg_bytes, size=128)

        display = Gdk.Display.get_default()
        if display is None:
            self.quit()
            return

        monitors = display.get_monitors()
        for idx in range(monitors.get_n_items()):
            mon = monitors.get_item(idx)
            if isinstance(mon, Gdk.Monitor):
                win = SplashWindow(self, mon, colors, logo_pixbuf)
                win.present()
                self.windows.append(win)

        if not self.windows:
            self.quit()
            return

        self.start_time = time.monotonic()
        GLib.timeout_add(16, self._on_tick)
        if not self.preview:
            GLib.timeout_add(150, self._poll_shell_ready)

    def _install_css(self, colors: dict[str, str]) -> None:
        bg_rgba = hex_to_rgba_str(colors["background"], 0.90)
        track_rgba = hex_to_rgba_str(colors["surface_container_high"], 0.95)
        primary = colors["primary"]
        on_surface = colors["on_surface"]
        muted = hex_to_rgba_str(colors["on_surface_variant"], 0.55)

        css = f"""
        window.splash-window {{
            background-color: {bg_rgba};
            border: none;
            box-shadow: none;
        }}
        .splash-wordmark {{
            font-size: 28px;
            font-weight: 700;
            letter-spacing: -0.02em;
            color: {on_surface};
        }}
        .splash-step, .splash-step-sep {{
            font-family: monospace;
            font-size: 12px;
            font-weight: 600;
            letter-spacing: 0.06em;
            color: {muted};
        }}
        .splash-step.is-lit {{
            color: {primary};
        }}
        progressbar.splash-progress {{
            min-width: 150px;
            min-height: 4px;
            margin-top: 6px;
            border: none;
        }}
        progressbar.splash-progress trough {{
            min-height: 4px;
            border-radius: 9999px;
            background-color: {track_rgba};
            border: none;
        }}
        progressbar.splash-progress progress {{
            min-height: 4px;
            border-radius: 9999px;
            background-color: {primary};
            border: none;
        }}
        """
        provider = Gtk.CssProvider()
        provider.load_from_data(css.encode("utf-8"))
        display = Gdk.Display.get_default()
        if display is not None:
            Gtk.StyleContext.add_provider_for_display(
                display, provider, Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION
            )

    def _poll_shell_ready(self) -> bool:
        if self.fading_out or self.shell_ready:
            return GLib.SOURCE_REMOVE
        if self.ping_inflight:
            return GLib.SOURCE_CONTINUE

        self.ping_inflight = True
        try:
            proc = Gio.Subprocess.new(
                ["astal", "-i", "balonix-shell", "request", "ping"],
                Gio.SubprocessFlags.STDOUT_PIPE | Gio.SubprocessFlags.STDERR_SILENCE,
            )
            proc.communicate_utf8_async(None, None, self._on_ping_done)
        except Exception:
            self.ping_inflight = False
        return GLib.SOURCE_CONTINUE

    def _on_ping_done(self, proc: Gio.Subprocess, res: Gio.AsyncResult) -> None:
        self.ping_inflight = False
        try:
            ok, stdout, _ = proc.communicate_utf8_finish(res)
            if ok and proc.get_successful() and stdout and "pong" in stdout:
                self.shell_ready = True
        except Exception:
            pass

    def _on_tick(self) -> bool:
        now = time.monotonic()
        elapsed = now - self.start_time

        if not self.fading_out:
            for win in self.windows:
                win.set_animation_state(elapsed, self.min_duration)

            ready_to_close = (
                (self.preview and elapsed >= self.min_duration)
                or (not self.preview and self.shell_ready and elapsed >= self.min_duration)
                or (elapsed >= self.max_duration)
            )
            if ready_to_close:
                self.fading_out = True
                self.fade_start = now
        else:
            fade_t = (now - self.fade_start) / 0.24
            if fade_t >= 1.0:
                self.quit()
                return GLib.SOURCE_REMOVE
            opacity = max(0.0, 1.0 - ease_out_cubic(fade_t))
            for win in self.windows:
                win.set_opacity(opacity)

        return GLib.SOURCE_CONTINUE


def main() -> int:
    parser = argparse.ArgumentParser(description="BalonixOS Session Boot Splash")
    parser.add_argument(
        "--preview",
        action="store_true",
        help="Run a short standalone preview without waiting for balonix-shell IPC.",
    )
    parser.add_argument(
        "--min-duration",
        type=float,
        default=1.05,
        help="Minimum splash duration in seconds (default: 1.05).",
    )
    parser.add_argument(
        "--max-duration",
        type=float,
        default=3.0,
        help="Maximum safety timeout in seconds (default: 3.0).",
    )
    args = parser.parse_args()

    app = BootSplashApp(
        preview=args.preview,
        min_duration=max(0.4, args.min_duration),
        max_duration=max(1.0, args.max_duration),
    )
    return app.run(None)


if __name__ == "__main__":
    sys.exit(main())
