#!/usr/bin/env python3
# ── BalonixOS — Stylus → Mouse Bridge (Level 3) ─────────────────────────
#
# Betreibt ein Grafiktablett im "Maus-Modus": Der Stift bewegt den Zeiger
# **relativ** wie eine echte Maus (kein absolutes Springen, keine Streckung,
# keine Monitor-Zuordnung). Damit funktioniert er auch in Programmen ohne
# Tablet-Unterstützung (z. B. Zed, Electron-Apps, Spiele).
#
# Im "Tablet-Modus" läuft dieser Prozess nicht. Dann erhält Niri die
# Stift-Eingaben direkt über libinput — absolut, mit Druckstufe, Neigung und
# Stift-Tasten für Krita, GIMP, Inkscape usw.
#
# Umschalten: scripts/desktop_apps/tablet_mode.sh
#
# Technik:
#   * Das Tablet-Event-Gerät wird exklusiv gegriffen (EVIOCGRAB), damit keine
#     Doppel-Eingaben entstehen (Niri sieht den Stift dann nicht mehr).
#   * Über /dev/uinput wird ein relatives Zeigegerät erzeugt (REL_X/REL_Y).
#   * Ein zweites uinput-Gerät liefert das Mausrad für den Scroll-Button.
#   * Ereignisse werden pro SYN-Frame ausgewertet. Dadurch können die
#     Null-Koordinaten, die viele Tablets beim Verlassen der Reichweite
#     mitsenden, sauber verworfen werden (kein Zeiger-Sprung).
#   * Bewusst nur Python-Standardbibliothek, damit der Modus-Wechsel ohne
#     System-Rebuild funktioniert.

from __future__ import annotations

import argparse
import fcntl
import glob
import json
import os
import select
import signal
import struct
import sys
import time

# ── evdev-Konstanten ────────────────────────────────────────────────────
EV_SYN = 0x00
EV_KEY = 0x01
EV_REL = 0x02
EV_ABS = 0x03

SYN_REPORT = 0x00

ABS_X = 0x00
ABS_Y = 0x01
ABS_PRESSURE = 0x18
ABS_DISTANCE = 0x19

REL_X = 0x00
REL_Y = 0x01
REL_HWHEEL = 0x06
REL_WHEEL = 0x08

BTN_LEFT = 0x110
BTN_RIGHT = 0x111
BTN_MIDDLE = 0x112
BTN_TOOL_PEN = 0x140
BTN_TOOL_RUBBER = 0x141
BTN_TOUCH = 0x14A
BTN_STYLUS = 0x14B
BTN_STYLUS2 = 0x14C

BUS_VIRTUAL = 0x06

# Standard-Geschwindigkeit: Pixel pro Millimeter Stiftbewegung.
DEFAULT_SPEED = 40.0
# Fallback, falls das Gerät keine Auflösung meldet (Einheiten pro mm).
DEFAULT_UNITS_PER_MM = 100

# Sprünge über dieser Strecke (Tablet-Einheiten) gelten als Diskontinuität
# (z. B. Null-Koordinaten beim Verlassen der Reichweite) und werden verworfen.
MAX_DELTA_UNITS = 1500

# Pause zwischen zwei Bewegungs-Frames, ab der neu referenziert wird.
# Verhindert Sprünge, wenn der Stift unbemerkt außer Reichweite war.
BASELINE_TIMEOUT = 0.25

# ── ioctl-Helfer ────────────────────────────────────────────────────────
_IOC_READ = 2
_IOC_WRITE = 1


def _ioc(direction: int, type_: str, nr: int, size: int) -> int:
    return (direction << 30) | (size << 16) | (ord(type_) << 8) | nr


def _eviocgbit(ev: int, length: int = 96) -> int:
    return _ioc(_IOC_READ, "E", 0x20 + ev, length)


def _eviocgname(length: int = 256) -> int:
    return _ioc(_IOC_READ, "E", 0x06, length)


def _eviocgabs(code: int) -> int:
    return _ioc(_IOC_READ, "E", 0x40 + code, 24)


EVIOCGRAB = _ioc(_IOC_WRITE, "E", 0x90, 4)

UI_DEV_CREATE = _ioc(0, "U", 1, 0)
UI_DEV_DESTROY = _ioc(0, "U", 2, 0)
UI_DEV_SETUP = _ioc(_IOC_WRITE, "U", 3, 92)
UI_SET_EVBIT = _ioc(_IOC_WRITE, "U", 100, 4)
UI_SET_KEYBIT = _ioc(_IOC_WRITE, "U", 101, 4)
UI_SET_RELBIT = _ioc(_IOC_WRITE, "U", 102, 4)

INPUT_EVENT = struct.Struct("llHHi")
ABSINFO = struct.Struct("iiiiii")

UINPUT_DEVICE = "/dev/uinput"


# ── Geräte-Erkennung ────────────────────────────────────────────────────
def _bit_set(bits: bytes, code: int) -> bool:
    index = code // 8
    return index < len(bits) and bool((bits[index] >> (code % 8)) & 1)


def _device_name(fd: int) -> str:
    buf = bytearray(256)
    try:
        fcntl.ioctl(fd, _eviocgname(256), buf)
    except OSError:
        return ""
    return buf.split(b"\x00", 1)[0].decode("utf-8", "replace")


def find_tablet(device: str | None = None) -> tuple[int, str, str] | None:
    """Sucht das erste Event-Gerät mit Stift-Fähigkeiten (ABS_X/Y + BTN_TOOL_PEN)."""
    candidates = [device] if device else sorted(glob.glob("/dev/input/event*"))
    for path in candidates:
        try:
            fd = os.open(path, os.O_RDONLY | os.O_NONBLOCK)
        except OSError:
            continue

        try:
            abs_bits = bytearray(96)
            key_bits = bytearray(96)
            fcntl.ioctl(fd, _eviocgbit(EV_ABS), abs_bits)
            fcntl.ioctl(fd, _eviocgbit(EV_KEY), key_bits)
        except OSError:
            os.close(fd)
            continue

        is_tablet = (
            _bit_set(bytes(abs_bits), ABS_X)
            and _bit_set(bytes(abs_bits), ABS_Y)
            and (
                _bit_set(bytes(key_bits), BTN_TOOL_PEN)
                or _bit_set(bytes(key_bits), BTN_TOOL_RUBBER)
            )
        )
        if is_tablet:
            return fd, path, _device_name(fd)

        os.close(fd)

    return None


def read_absinfo(fd: int, code: int) -> tuple[int, int, int]:
    """Gibt (Minimum, Maximum, Auflösung in Einheiten/mm) zurück."""
    buf = bytearray(ABSINFO.size)
    fcntl.ioctl(fd, _eviocgabs(code), buf)
    _, minimum, maximum, _, _, resolution = ABSINFO.unpack(bytes(buf))
    return minimum, maximum, resolution


# ── Einstellungen ───────────────────────────────────────────────────────
def load_settings(path: str | None) -> dict:
    """Liest die Maus-Modus-Einstellungen (JSON). Fehlende Datei = Standard."""
    if not path:
        return {}
    try:
        with open(path, "r", encoding="utf-8") as handle:
            data = json.load(handle)
    except (OSError, json.JSONDecodeError):
        return {}
    return data if isinstance(data, dict) else {}


# ── uinput ──────────────────────────────────────────────────────────────
def _create_device(name: str, product: int) -> int:
    fd = os.open(UINPUT_DEVICE, os.O_WRONLY | os.O_NONBLOCK)
    setup = struct.pack(
        "HHHH80sI",
        BUS_VIRTUAL,
        0x1209,
        product,
        1,
        name.encode("utf-8")[:79],
        0,
    )
    fcntl.ioctl(fd, UI_DEV_SETUP, setup)
    return fd


def create_pointer(name: str) -> int:
    """Relatives Zeigegerät (Stiftspitze + Stift-Tasten)."""
    fd = _create_device(name, 0x0001)

    fcntl.ioctl(fd, UI_SET_EVBIT, EV_SYN)
    fcntl.ioctl(fd, UI_SET_EVBIT, EV_KEY)
    fcntl.ioctl(fd, UI_SET_EVBIT, EV_REL)

    for code in (BTN_LEFT, BTN_RIGHT, BTN_MIDDLE):
        fcntl.ioctl(fd, UI_SET_KEYBIT, code)

    for code in (REL_X, REL_Y):
        fcntl.ioctl(fd, UI_SET_RELBIT, code)

    fcntl.ioctl(fd, UI_DEV_CREATE)
    return fd


def create_scroll_device(name: str) -> int:
    """Reines Mausrad-Gerät für den Scroll-Button."""
    fd = _create_device(name, 0x0002)

    fcntl.ioctl(fd, UI_SET_EVBIT, EV_SYN)
    fcntl.ioctl(fd, UI_SET_EVBIT, EV_KEY)
    fcntl.ioctl(fd, UI_SET_EVBIT, EV_REL)

    for code in (BTN_LEFT, BTN_RIGHT, BTN_MIDDLE):
        fcntl.ioctl(fd, UI_SET_KEYBIT, code)

    for code in (REL_X, REL_Y, REL_WHEEL, REL_HWHEEL):
        fcntl.ioctl(fd, UI_SET_RELBIT, code)

    fcntl.ioctl(fd, UI_DEV_CREATE)
    return fd


def emit(fd: int, event_type: int, code: int, value: int) -> None:
    os.write(fd, INPUT_EVENT.pack(0, 0, event_type, code, value))


def scroll_ticks(accum: float, step: int) -> tuple[int, float]:
    """Wandelt angesammelte Stiftbewegung in ganze Mausrad-Rasten um.

    Gibt (Rasten, Rest) zurück. `step` ist die Strecke in Tablet-Einheiten,
    die einer Raste entspricht.
    """
    if step <= 0:
        return 0, accum
    ticks = int(accum / step)
    return ticks, accum - ticks * step


def delta_units(value: int, last: int | None) -> int:
    """Bewegung seit dem letzten Wert — große Sprünge gelten als Diskontinuität."""
    if last is None:
        return 0
    delta = value - last
    if abs(delta) > MAX_DELTA_UNITS:
        return 0
    return delta


def motion_scale(speed_px_per_mm: float, units_per_mm: int) -> float:
    """Rechnet Pixel pro Millimeter in Pixel pro Tablet-Einheit um."""
    if units_per_mm <= 0:
        units_per_mm = DEFAULT_UNITS_PER_MM
    return speed_px_per_mm / float(units_per_mm)


# ── Hauptprogramm ───────────────────────────────────────────────────────
def main() -> int:
    parser = argparse.ArgumentParser(
        description="Betreibt ein Grafiktablett als relative Maus (BalonixOS)."
    )
    parser.add_argument(
        "--settings",
        default=None,
        help="JSON-Datei mit Maus-Modus-Einstellungen (settings/tablet_mouse.json).",
    )
    parser.add_argument(
        "--device",
        default=None,
        help="Event-Gerät erzwingen (Standard: automatische Erkennung).",
    )
    parser.add_argument(
        "--upper-button",
        default=None,
        choices=["scroll", "middle", "right", "none"],
        help="Aktion der oberen Stifttaste im Maus-Modus.",
    )
    parser.add_argument(
        "--speed",
        type=float,
        default=None,
        help="Geschwindigkeit in Pixel pro Millimeter Stiftbewegung (Standard: 40).",
    )
    parser.add_argument(
        "--scroll-step",
        type=int,
        default=None,
        help="Tablet-Einheiten pro Mausrad-Raste beim Scrollen (Standard: 300).",
    )
    parser.add_argument(
        "--scroll-invert",
        action="store_true",
        default=None,
        help="Scroll-Richtung umdrehen.",
    )
    parser.add_argument(
        "--debug",
        action="store_true",
        help="Rohe Ereignisse auf stderr protokollieren.",
    )
    args = parser.parse_args()

    settings = load_settings(args.settings)

    found = find_tablet(args.device)
    if not found:
        print("Kein Grafiktablett gefunden.", file=sys.stderr)
        return 1

    tablet_fd, tablet_path, tablet_name = found

    try:
        _, _, x_res = read_absinfo(tablet_fd, ABS_X)
        _, _, y_res = read_absinfo(tablet_fd, ABS_Y)
    except OSError as error:
        print(f"Tablet-Achsen nicht lesbar: {error}", file=sys.stderr)
        os.close(tablet_fd)
        return 1

    raw_speed = args.speed
    if raw_speed is None:
        raw_speed = settings.get("speed")
    if raw_speed is None:
        raw_speed = os.environ.get("BALONIX_TABLET_SPEED", DEFAULT_SPEED)
    try:
        speed = max(1.0, float(raw_speed))
    except (TypeError, ValueError):
        speed = DEFAULT_SPEED

    scale_x = motion_scale(speed, x_res)
    scale_y = motion_scale(speed, y_res)

    upper = (
        args.upper_button
        or settings.get("upper_button")
        or os.environ.get("BALONIX_TABLET_UPPER_BUTTON")
        or "scroll"
    )
    if upper not in ("scroll", "middle", "right", "none"):
        upper = "scroll"

    raw_step = args.scroll_step
    if raw_step is None:
        raw_step = settings.get("scroll_step")
    if raw_step is None:
        raw_step = os.environ.get("BALONIX_TABLET_SCROLL_STEP", "300")
    try:
        scroll_step = max(1, int(raw_step))
    except (TypeError, ValueError):
        scroll_step = 300

    if args.scroll_invert is not None:
        scroll_invert = args.scroll_invert
    elif "scroll_invert" in settings:
        scroll_invert = bool(settings.get("scroll_invert"))
    else:
        scroll_invert = os.environ.get("BALONIX_TABLET_SCROLL_INVERT", "") == "1"
    scroll_dir = -1 if scroll_invert else 1

    try:
        uinput_fd = create_pointer("Balonix Stylus Mouse")
        scroll_fd = create_scroll_device("Balonix Stylus Scroll")
    except OSError as error:
        print(f"/dev/uinput nicht verfügbar: {error}", file=sys.stderr)
        os.close(tablet_fd)
        return 1

    # Kurz warten, damit libinput die neuen Geräte registrieren kann.
    time.sleep(0.3)

    try:
        fcntl.ioctl(tablet_fd, EVIOCGRAB, 1)
    except OSError as error:
        print(f"Tablet konnte nicht exklusiv gegriffen werden: {error}", file=sys.stderr)
        fcntl.ioctl(uinput_fd, UI_DEV_DESTROY)
        fcntl.ioctl(scroll_fd, UI_DEV_DESTROY)
        os.close(uinput_fd)
        os.close(scroll_fd)
        os.close(tablet_fd)
        return 1

    print(
        f"Maus-Modus aktiv: {tablet_name} ({tablet_path}) → relativ, {speed:.0f} px/mm",
        flush=True,
    )

    running = True

    def stop(_signum, _frame):
        nonlocal running
        running = False

    signal.signal(signal.SIGTERM, stop)
    signal.signal(signal.SIGINT, stop)

    held: set[int] = set()
    buffer = b""
    frame: list[tuple[int, int, int]] = []

    # Scroll-Modus: obere Stifttaste halten, Stift bewegen → Mausrad.
    scroll_mode = False
    last_x: int | None = None
    last_y: int | None = None
    accum_x = 0.0
    accum_y = 0.0

    # Reichweite: Tablets senden beim Verlassen oft Null-Koordinaten.
    out_of_range = False
    last_motion_time = 0.0

    def release_all() -> None:
        for code in list(held):
            emit(uinput_fd, EV_KEY, code, 0)
        held.clear()
        emit(uinput_fd, EV_SYN, SYN_REPORT, 0)

    def press(code: int) -> None:
        if code not in held:
            emit(uinput_fd, EV_KEY, code, 1)
            held.add(code)

    def release(code: int) -> None:
        if code in held:
            emit(uinput_fd, EV_KEY, code, 0)
            held.discard(code)

    def scroll_axis(accum: float, wheel_code: int) -> float:
        ticks, accum = scroll_ticks(accum, scroll_step)
        if ticks:
            emit(scroll_fd, EV_REL, wheel_code, ticks * scroll_dir)
            emit(scroll_fd, EV_SYN, SYN_REPORT, 0)
        return accum

    def reset_tracking() -> None:
        nonlocal last_x, last_y, accum_x, accum_y
        last_x = None
        last_y = None
        accum_x = 0.0
        accum_y = 0.0

    def flush_frame() -> None:
        nonlocal scroll_mode, last_x, last_y, accum_x, accum_y, out_of_range
        nonlocal last_motion_time

        if not frame:
            return

        # Nach einer Pause neu referenzieren (kein Sprung nach Stift-Pause).
        now = time.monotonic()
        if now - last_motion_time > BASELINE_TIMEOUT:
            last_x = None
            last_y = None
            accum_x = 0.0
            accum_y = 0.0
        last_motion_time = now

        leaving = any(
            et == EV_KEY and c in (BTN_TOOL_PEN, BTN_TOOL_RUBBER) and v == 0
            for et, c, v in frame
        )
        entering = any(
            et == EV_KEY and c in (BTN_TOOL_PEN, BTN_TOOL_RUBBER) and v == 1
            for et, c, v in frame
        )
        # Sicherheitsnetz: Berührung oder Druck bedeutet immer "in Reichweite".
        touching = any(
            (et == EV_KEY and c == BTN_TOUCH and v == 1)
            or (et == EV_ABS and c == ABS_PRESSURE and v > 0)
            for et, c, v in frame
        )
        if entering or touching:
            out_of_range = False
        if leaving:
            out_of_range = True

        # Beim Verlassen der Reichweite keine Bewegung mehr übernehmen.
        skip_motion = leaving or out_of_range

        if args.debug:
            print(f"frame {frame} skip_motion={skip_motion}", file=sys.stderr, flush=True)

        for et, c, v in frame:
            if et == EV_ABS:
                if c == ABS_X:
                    if skip_motion:
                        continue
                    delta = delta_units(v, last_x)
                    last_x = v
                    if scroll_mode:
                        accum_x += delta
                        accum_x = scroll_axis(accum_x, REL_HWHEEL)
                    else:
                        accum_x += delta * scale_x
                elif c == ABS_Y:
                    if skip_motion:
                        continue
                    delta = delta_units(v, last_y)
                    last_y = v
                    if scroll_mode:
                        accum_y += delta
                        accum_y = scroll_axis(accum_y, REL_WHEEL)
                    else:
                        accum_y += delta * scale_y
            elif et == EV_KEY:
                if c == BTN_TOUCH:
                    if v:
                        press(BTN_LEFT)
                    else:
                        release(BTN_LEFT)
                elif c == BTN_STYLUS:
                    if v:
                        press(BTN_RIGHT)
                    else:
                        release(BTN_RIGHT)
                elif c == BTN_STYLUS2:
                    if upper == "scroll":
                        scroll_mode = bool(v)
                        reset_tracking()
                    elif upper == "middle":
                        if v:
                            press(BTN_MIDDLE)
                        else:
                            release(BTN_MIDDLE)
                    elif upper == "right":
                        if v:
                            press(BTN_RIGHT)
                        else:
                            release(BTN_RIGHT)
                elif c in (BTN_TOOL_PEN, BTN_TOOL_RUBBER) and not v:
                    release_all()
                    scroll_mode = False
                    reset_tracking()

        # Relative Bewegung als ganze Pixel ausgeben.
        if not scroll_mode and not skip_motion:
            dx = int(accum_x)
            dy = int(accum_y)
            if dx:
                accum_x -= dx
                emit(uinput_fd, EV_REL, REL_X, dx)
            if dy:
                accum_y -= dy
                emit(uinput_fd, EV_REL, REL_Y, dy)

        frame.clear()
        emit(uinput_fd, EV_SYN, SYN_REPORT, 0)

    try:
        while running:
            try:
                ready, _, _ = select.select([tablet_fd], [], [], 0.2)
            except InterruptedError:
                continue
            if not ready:
                continue

            try:
                chunk = os.read(tablet_fd, 4096)
            except BlockingIOError:
                continue
            except OSError:
                break
            if not chunk:
                break

            buffer += chunk
            while len(buffer) >= INPUT_EVENT.size:
                _, _, event_type, code, value = INPUT_EVENT.unpack_from(buffer)
                buffer = buffer[INPUT_EVENT.size :]

                if event_type == EV_SYN and code == SYN_REPORT:
                    flush_frame()
                else:
                    frame.append((event_type, code, value))
    finally:
        release_all()
        try:
            fcntl.ioctl(tablet_fd, EVIOCGRAB, 0)
        except OSError:
            pass
        for fd in (uinput_fd, scroll_fd):
            try:
                fcntl.ioctl(fd, UI_DEV_DESTROY)
            except OSError:
                pass
            os.close(fd)
        os.close(tablet_fd)
        print("Maus-Modus beendet.", flush=True)

    return 0


if __name__ == "__main__":
    sys.exit(main())
