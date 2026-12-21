"""Live-Werte — der billige Pfad neben dem Vollstatus.

Warum überhaupt getrennt?
    `get_full_status()` braucht gemessen **~1,8 s** (nix-Generationen,
    Druckerqueue, Bluetooth-Scan). Als Sekundentakt wäre das unbrauchbar.
    Die Werte, die sich sichtbar live ändern, kosten dagegen fast nichts:
        wpctl get-volume      14 ms
        pactl get-sink-volume  2 ms
        /sys, /proc            0 ms
        brightnessctl          2 ms
        ip -4 addr             3 ms

Wie es aktualisiert
    Der Monitor liest im Hintergrundthread und schiebt die Fragmente über
    `GLib.idle_add` ins Fenster. Dort werden **nur die gebundenen Labels**
    überschrieben (`window.apply_live`) — kein Seiten-Neubau, also kein
    Fokusverlust, kein Scroll-Sprung, kein Flackern.

Zwei Auslöser
    1. Takt: alle INTERVAL_MS (Standard 1000 ms) für /proc- und sysfs-Werte.
    2. Ereignis: `pactl subscribe` meldet Sink-Änderungen sofort
       (Lautstärke über Tasten/Fremd-Apps), Entprellung 120 ms.

Fehlerverhalten
    Jede Quelle ist einzeln gekapselt. Fällt pactl aus, bleiben die
    übrigen Werte live; das Fragment fehlt einfach und der letzte Wert
    bleibt stehen (kein „—"-Flackern).
"""

import os
import re
import subprocess
import threading

import gi

gi.require_version("GLib", "2.0")
from gi.repository import GLib

INTERVAL_MS = 1000
DEBOUNCE_MS = 120

_prev_cpu = {}
_has_backlight: bool | None = None
_net_cache: tuple[int, dict | None] = (0, None)
_tick_counter = 0


# ── Einzelquellen ───────────────────────────────────────────────────────────
def _run(cmd, timeout=1.5):
    try:
        res = subprocess.run(cmd, capture_output=True, text=True, timeout=timeout)
        return res.stdout.strip()
    except Exception:
        return ""


def _audio():
    """Lautstärke 0.0–1.0 + Mute aus einer einzigen wpctl-Abfrage (14 ms)."""
    out = _run(["wpctl", "get-volume", "@DEFAULT_AUDIO_SINK@"])
    match = re.search(r"Volume:\s*([0-9.]+)", out)
    if not match:
        return None
    return {"volume": float(match.group(1)), "volume_muted": "[MUTED]" in out}


def _cpu_temp():
    """Höchste plausible CPU-Temperatur aus hwmon (0 ms, kein Prozess)."""
    best = None
    base = "/sys/class/hwmon"
    try:
        entries = os.listdir(base)
    except OSError:
        return None
    for entry in entries:
        path = os.path.join(base, entry)
        name = ""
        try:
            with open(os.path.join(path, "name"), encoding="utf-8") as handle:
                name = handle.read().strip().lower()
        except OSError:
            continue
        if name not in ("coretemp", "k10temp", "zenpower", "cpu"):
            continue
        try:
            files = os.listdir(path)
        except OSError:
            continue
        for file in files:
            if not re.fullmatch(r"temp\d+_input", file):
                continue
            try:
                with open(os.path.join(path, file), encoding="utf-8") as handle:
                    value = int(handle.read().strip()) / 1000.0
            except (OSError, ValueError):
                continue
            if 5.0 < value < 115.0 and (best is None or value > best):
                best = value
    return None if best is None else round(best, 1)


def _cpu_load():
    """/proc/stat-Delta zwischen zwei Aufrufen (stateful, 0 ms)."""
    try:
        with open("/proc/stat", encoding="utf-8") as handle:
            fields = handle.readline().split()[1:]
        values = [int(v) for v in fields]
    except (OSError, ValueError):
        return None
    idle = values[3] + (values[4] if len(values) > 4 else 0)
    total = sum(values)
    prev = _prev_cpu.get("v")
    _prev_cpu["v"] = (idle, total)
    if not prev:
        return None
    d_idle, d_total = idle - prev[0], total - prev[1]
    if d_total <= 0:
        return None
    return round(100.0 * (1.0 - d_idle / d_total), 0)


_EPHEMERAL_FS = frozenset(
    {"tmpfs", "devtmpfs", "rootfs", "overlay", "ramfs", "squashfs", "efivarfs"}
)


def _storage():
    """Belegung des echten Haupt-Dateisystems (ignoriert impermanentes /-tmpfs)."""
    mounts = {}
    try:
        with open("/proc/mounts", encoding="utf-8") as handle:
            for line in handle:
                parts = line.split()
                if len(parts) >= 3 and parts[2] != "rootfs":
                    mounts[parts[1]] = parts[2]
    except OSError:
        pass

    target = "/"
    for candidate in ("/", "/home", "/nix", "/persist"):
        fs = mounts.get(candidate)
        if fs and fs not in _EPHEMERAL_FS:
            target = candidate
            break
    fstype = mounts.get(target, "")

    try:
        stat = os.statvfs(target)
    except OSError:
        return None
    total_gib = stat.f_blocks * stat.f_frsize / (1024 ** 3)
    free_gib = stat.f_bavail * stat.f_frsize / (1024 ** 3)
    return {
        "avail": f"{free_gib:.0f}G",
        "size": f"{total_gib:.0f}G",
        "fstype": fstype,
        "usedPct": round(100.0 * (1.0 - free_gib / total_gib)) if total_gib else 0,
    }


def _brightness():
    global _has_backlight
    if _has_backlight is None:
        try:
            _has_backlight = bool(os.listdir("/sys/class/backlight"))
        except OSError:
            _has_backlight = False
    if not _has_backlight:
        return None
    out = _run(["brightnessctl", "-m"])
    # Format: gerät,klasse,aktuell,prozent,max
    parts = out.split(",")
    if len(parts) >= 4:
        try:
            return int(parts[3].rstrip("%"))
        except ValueError:
            return None
    return None


def _network():
    """Aktive Verbindung (SSID bzw. Ethernet) + deren IPv4.

    Bewusst NICHT über die Default-Route: bei aktivem VPN ist das `tun0`,
    die Kachel würde dann „tun0“ statt des WLAN-Namens zeigen.
    """
    out = _run(["nmcli", "-t", "-f", "NAME,DEVICE,TYPE", "connection", "show", "--active"])
    for line in out.splitlines():
        # nmcli maskiert Doppelpunkte im Namen als '\:' → von rechts trennen
        parts = line.rsplit(":", 2)
        if len(parts) != 3:
            continue
        name, device, ctype = (p.replace("\\:", ":") for p in parts)
        if ctype not in ("802-11-wireless", "802-3-ethernet", "wifi", "ethernet"):
            continue
        address = ""
        addr_out = _run(["ip", "-4", "-o", "addr", "show", "dev", device])
        match = re.search(r"inet\s+([0-9.]+)/", addr_out)
        if match:
            address = match.group(1)
        return {"netLive": {"value": name, "detail": address,
                            "device": device, "type": ctype}}
    return None


def read():
    """Alle billigen Fragmente als verschachteltes dict (Teil-Status)."""
    global _tick_counter, _net_cache
    _tick_counter += 1
    frag = {}
    audio = _audio()
    if audio:
        frag["audio"] = audio
    hardware = {}
    temp = _cpu_temp()
    if temp is not None:
        hardware["cpu_temp_c"] = temp
    load = _cpu_load()
    if load is not None:
        hardware["cpu_util_pct"] = load
    if hardware:
        frag["hardware"] = hardware
    storage = _storage()
    if storage:
        frag["storage"] = {"mounts": [storage]}
    brightness = _brightness()
    if brightness is not None:
        frag["display"] = {"brightness": brightness}
    if _tick_counter == 1 or (_tick_counter - _net_cache[0]) >= 4:
        _net_cache = (_tick_counter, _network())
    network = _net_cache[1]
    if network:
        frag.update(network)
    return frag


# ── Monitor ─────────────────────────────────────────────────────────────────
class LiveMonitor:
    """Takt + Ereignisse; schreibt ausschließlich über `window.apply_live`."""

    def __init__(self, window):
        self.window = window
        self._timer = None
        self._debounce = None
        self._busy = False

    def start(self):
        self._timer = GLib.timeout_add(INTERVAL_MS, self._tick)
        self._spawn_pipewire_watch()
        self._tick()
        return False

    def stop(self):
        if self._timer:
            GLib.source_remove(self._timer)
            self._timer = None

    # Takt
    def _tick(self):
        if not self._busy:
            self._busy = True
            threading.Thread(target=self._worker, daemon=True).start()
        return True

    def _worker(self):
        try:
            frag = read()
        except Exception:
            frag = {}
        GLib.idle_add(self._deliver, frag)
        return False

    def _deliver(self, frag):
        self._busy = False
        if frag:
            try:
                self.window.apply_live(frag)
            except Exception:
                pass
        return False

    # Ereignis: PipeWire meldet Sink-Änderungen (Tasten, andere Apps)
    def _poke(self):
        if self._debounce:
            GLib.source_remove(self._debounce)
        self._debounce = GLib.timeout_add(DEBOUNCE_MS, self._fire)

    def _fire(self):
        self._debounce = None
        self._tick()
        return False

    def _spawn_pipewire_watch(self):
        def watch():
            try:
                proc = subprocess.Popen(
                    ["pactl", "subscribe"],
                    stdout=subprocess.PIPE,
                    stderr=subprocess.DEVNULL,
                    text=True,
                )
            except Exception:
                return
            try:
                for line in proc.stdout:
                    if "sink" in line or "server" in line:
                        GLib.idle_add(self._poke)
            except Exception:
                return

        threading.Thread(target=watch, daemon=True).start()


def start(window):
    """Vom Fenster aufrufen, sobald die Oberfläche steht."""
    monitor = LiveMonitor(window)
    monitor.start()
    return monitor
