#!/usr/bin/env python3
"""
BalonixOS Settings Backend — Audio Domain (PipeWire, HRTF & ClickClick).
"""

import sys
import os
import re
from .common import BALONIX_DIR, AudioDomain, run_cmd


def _discover_clickclick_presets():
    """Discover installed ClickClick sound preset directory names dynamically."""
    search_dirs = [
        os.path.expanduser("~/.config/clickclick/presets"),
        os.path.join(BALONIX_DIR, "scripts", "clickclick", "presets"),
        "/usr/local/share/clickclick/presets",
        "/usr/share/clickclick/presets",
    ]
    names = []
    seen = set()
    for base in search_dirs:
        if not os.path.isdir(base):
            continue
        try:
            for entry in sorted(os.listdir(base)):
                full = os.path.join(base, entry)
                if os.path.isdir(full) and entry not in seen:
                    seen.add(entry)
                    names.append(entry)
        except OSError:
            continue
    return names


def _read_bool_file(path, default=False):
    if os.path.exists(path):
        try:
            with open(path, "r") as f:
                return f.read().strip().lower() in ("true", "1", "on", "yes")
        except Exception:
            pass
    return default


def _read_float_file(path, default):
    if os.path.exists(path):
        try:
            with open(path, "r") as f:
                return float(f.read().strip())
        except Exception:
            pass
    return default


def get_clickclick_status():
    """Retrieve ClickClick keyboard & desktop event acoustics status."""
    config_dir = os.path.expanduser("~/.config/clickclick")
    daemon_running = False
    pid_file = os.path.join(config_dir, "daemon.pid")
    if os.path.exists(pid_file):
        try:
            with open(pid_file, "r") as f:
                pid_str = f.read().strip()
            if pid_str.isdigit() and os.path.exists(f"/proc/{pid_str}"):
                daemon_running = True
        except Exception:
            pass
    if not daemon_running:
        daemon_running = bool(run_cmd(r"pgrep -f '(^|/)((\.)?clickclickd(-wrapped)?|clickclick_rs)( |$)' 2>/dev/null"))
    active_preset = "balonix_cream"
    active_file = os.path.join(config_dir, "active_preset.txt")
    if os.path.exists(active_file):
        try:
            with open(active_file, "r") as f:
                active_preset = f.read().strip()
        except Exception:
            pass
    volume = _read_float_file(os.path.join(config_dir, "volume.txt"), 0.75)
    event_volume = _read_float_file(os.path.join(config_dir, "event_volume.txt"), 0.65)
    humanize = _read_bool_file(os.path.join(config_dir, "humanize.txt"), True)
    sink_mode = "direct"
    sink_file = os.path.join(config_dir, "sink_mode.txt")
    if os.path.exists(sink_file):
        try:
            with open(sink_file, "r") as f:
                sink_mode = f.read().strip().lower()
        except Exception:
            pass
    mice_file = os.path.join(config_dir, "enable_mice.txt")
    if not os.path.exists(mice_file):
        mice_file = os.path.join(config_dir, "mice.txt")
    mice = _read_bool_file(mice_file, True)
    input_enabled = _read_bool_file(os.path.join(config_dir, "enabled.txt"), daemon_running)
    events_enabled = _read_bool_file(os.path.join(config_dir, "enable_events.txt"), True)
    presets = _discover_clickclick_presets()
    if active_preset and active_preset not in presets:
        presets.insert(0, active_preset)
    return {
        "running": daemon_running and input_enabled,
        "daemon_running": daemon_running,
        "preset": active_preset,
        "presets": presets,
        "volume": volume,
        "event_volume": event_volume,
        "events_enabled": events_enabled,
        "humanize": humanize,
        "mice": mice,
        "sink_mode": sink_mode
    }


def get_audio_status():
    """Retrieve PipeWire volume, mic gain, mute states, devices, active HRTF, and quantum latency."""
    cc = get_clickclick_status()

    quantum = 512
    try:
        out = run_cmd("pw-metadata -n settings 0 clock.force-quantum")
        m = re.search(r"value:'(\d+)'", out)
        if m and int(m.group(1)) > 0:
            quantum = int(m.group(1))
        else:
            out_q = run_cmd("pw-metadata -n settings 0 clock.quantum")
            m_q = re.search(r"value:'(\d+)'", out_q)
            if m_q and int(m_q.group(1)) > 0:
                quantum = int(m_q.group(1))
    except Exception:
        pass

    if AudioDomain:
        st = AudioDomain.get_status()
        surr_id = AudioDomain.get_active_surround_id()
        surr_prof = st.get("surround_profile", "Stereo")
        surr_list = AudioDomain.get_surround_profiles()
        return {
            "volume": st["volume"],
            "volume_muted": st["volume_muted"],
            "volumeMuted": st["volume_muted"],
            "mic_volume": st["mic_volume"],
            "micVolume": st["mic_volume"],
            "mic_muted": st["mic_muted"],
            "micMuted": st["mic_muted"],
            "sinks": st["sinks"],
            "sources": st["sources"],
            "quantum": quantum,
            "surround_id": surr_id,
            "surround_profile": surr_prof,
            "surround_profiles": surr_list,
            "activeSurround": surr_prof,
            "surround_active": surr_id not in ("Stereo", "Keiner", "none", "disable", ""),
            "clickclick": cc
        }

    vol = 0.5
    mic_vol = 0.5
    vol_muted = False
    mic_muted = False
    surround = "Keiner"

    vol_out = run_cmd("wpctl get-volume @DEFAULT_AUDIO_SINK@ 2>/dev/null")
    if vol_out:
        if "[MUTED]" in vol_out:
            vol_muted = True
        m = re.search(r"Volume:\s*([0-9\.]+)", vol_out)
        if m:
            try:
                vol = float(m.group(1))
            except ValueError:
                pass

    mic_out = run_cmd("wpctl get-volume @DEFAULT_AUDIO_SOURCE@ 2>/dev/null")
    if mic_out:
        if "[MUTED]" in mic_out:
            mic_muted = True
        m = re.search(r"Volume:\s*([0-9\.]+)", mic_out)
        if m:
            try:
                mic_vol = float(m.group(1))
            except ValueError:
                pass

    sinks = []
    sources = []
    status_out = run_cmd("wpctl status 2>/dev/null")
    in_sinks = False
    in_sources = False
    for line in status_out.splitlines():
        if "Sinks:" in line:
            in_sinks = True
            in_sources = False
            continue
        elif "Sources:" in line:
            in_sinks = False
            in_sources = True
            continue
        elif in_sinks or in_sources:
            if any(h in line for h in ["Filters:", "Streams:", "Video", "Settings"]):
                in_sinks = False
                in_sources = False
                continue
            m = re.search(r"([* ]?)\s*(\d+)\.\s+(.*?)\s+\[vol:", line)
            if m:
                is_def = "*" in m.group(1)
                dev_id = int(m.group(2))
                name = m.group(3).strip()
                item = {"id": dev_id, "name": name, "is_default": is_def}
                if in_sinks:
                    sinks.append(item)
                else:
                    sources.append(item)

    fc_conf = os.path.expanduser("~/.config/pipewire/filter-chain.conf")
    if os.path.exists(fc_conf):
        try:
            with open(fc_conf, "r") as f:
                content = f.read()
                if "oal_dflt" in content:
                    surround = "oal_dflt"
                elif "oal+++" in content:
                    surround = "oal+++"
                elif "oal+" in content:
                    surround = "oal+"
                elif "hear" in content:
                    surround = "hear"
                elif "oal_cia0" in content:
                    surround = "oal_cia0"
                else:
                    surround = "Aktiv"
        except Exception:
            pass

    return {
        "volume": min(1.0, max(0.0, vol)),
        "volume_muted": vol_muted,
        "volumeMuted": vol_muted,
        "mic_volume": min(1.0, max(0.0, mic_vol)),
        "micVolume": mic_vol,
        "mic_muted": mic_muted,
        "micMuted": mic_muted,
        "sinks": sinks,
        "sources": sources,
        "quantum": quantum,
        "surround_profile": surround,
        "activeSurround": surround,
        "surround_active": surround not in ("Keiner", "Stereo", "none", "disable"),
        "clickclick": cc
    }


def audio_cycle_sink():
    """Cycle to next audio output sink via PipeWire wpctl."""
    if AudioDomain:
        AudioDomain.cycle_sink()
        return

    status = get_audio_status()
    sinks = status.get("sinks", [])
    if not sinks:
        run_cmd('notify-send -u low -a "Audio" "Audio-Ausgang" "Keine Geräte gefunden"')
        return

    if len(sinks) == 1:
        s = sinks[0]
        run_cmd(f"wpctl set-default {s['id']}")
        s_name = s['name']
        run_cmd(f'notify-send -a "Audio" "Aktiver Ausgang" "{s_name}"')
        return

    cur_idx = -1
    for i, s in enumerate(sinks):
        if s.get("is_default"):
            cur_idx = i
            break

    next_idx = (cur_idx + 1) % len(sinks)
    target = sinks[next_idx]
    run_cmd(f"wpctl set-default {target['id']}")
    t_name = target['name']
    run_cmd(f'notify-send -a "Audio" "Ausgang gewechselt" "{t_name}"')


def audio_cycle_source():
    """Cycle to next audio input microphone via PipeWire wpctl."""
    if AudioDomain:
        AudioDomain.cycle_source()
        return

    status = get_audio_status()
    sources = status.get("sources", [])
    if not sources:
        run_cmd('notify-send -u low -a "Audio" "Mikrofon" "Keine Mikrofone gefunden"')
        return

    if len(sources) == 1:
        s = sources[0]
        run_cmd(f"wpctl set-default {s['id']}")
        s_name = s['name']
        run_cmd(f'notify-send -a "Audio" "Aktives Mikrofon" "{s_name}"')
        return

    cur_idx = -1
    for i, s in enumerate(sources):
        if s.get("is_default"):
            cur_idx = i
            break

    next_idx = (cur_idx + 1) % len(sources)
    target = sources[next_idx]
    run_cmd(f"wpctl set-default {target['id']}")
    t_name = target['name']
    run_cmd(f'notify-send -a "Audio" "Mikrofon gewechselt" "{t_name}"')
