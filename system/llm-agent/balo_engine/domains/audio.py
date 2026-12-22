"""
BalonixOS Audio Domain (`balo_engine.domains.audio`)
Consolidated, single source of truth for:
- PipeWire sinks/sources inspection and rotation
- Volume and mute control
- FOSS 3D HRTF spatial audio profiles (OpenAL Soft & MIT KEMAR)
"""

import os
import re
import subprocess
from typing import Dict, Any, List, Optional, Tuple

# Validated FOSS 3D HRTF Profiles (OpenAL Soft, MIT KEMAR & SADIE II Apache-2.0)
PROFILE_LABELS = {
    "Stereo":           "Stereo (Surround deaktiviert)",
    "hear":             "MIT KEMAR Reference (1994)",
    "sadie_kemar":      "SADIE II KEMAR HATS (2018)",
    "sadie_kemar_room": "SADIE II KEMAR Studio Room",
    "sadie_ku100":      "SADIE II Neumann KU 100",
    "oal_dflt":         "OpenAL Soft (Standard)",
    "oal+":             "OpenAL Soft (Wide)",
    "oal++":            "OpenAL Soft (Extra Wide)",
    "oal+++":           "OpenAL Soft (Maximum)",
    "oal_cia0":         "OpenAL Soft CIA Preset 0",
    "oal_cia1":         "OpenAL Soft CIA Preset 1",
}

def _resolve_hrir_dir() -> str:
    candidates = [
        os.path.expanduser("~/.config/spatialwire/presets"),
        os.path.expanduser("~/.local/share/spatialwire/presets"),
        "/run/current-system/sw/share/spatialwire/presets",
        os.path.expanduser("~/spatialwire/presets"),
    ]
    for d in candidates:
        if os.path.isdir(d):
            return d
    return candidates[0]


HRIR_DIR = _resolve_hrir_dir()
FC_CONF = os.path.expanduser("~/.config/pipewire/filter-chain.conf")


class AudioDomain:
    """Unified PipeWire & Spatial Audio Controller for BalonixOS."""

    @staticmethod
    def _run_cmd_status(cmd: List[str], timeout: float = 2.0) -> Tuple[bool, str, str]:
        try:
            res = subprocess.run(cmd, capture_output=True, text=True, timeout=timeout)
            return res.returncode == 0, res.stdout.strip(), res.stderr.strip()
        except Exception as exc:
            return False, "", str(exc)

    @classmethod
    def _run_cmd(cls, cmd: List[str], timeout: float = 2.0) -> str:
        ok, stdout, _ = cls._run_cmd_status(cmd, timeout=timeout)
        return stdout if ok else ""

    @classmethod
    def notify(cls, title: str, message: str, urgency: str = "normal") -> None:
        try:
            subprocess.run(
                ["notify-send", "-a", "Audio", "-u", urgency, title, message],
                timeout=1.0,
            )
        except Exception:
            pass

    @classmethod
    def get_status(cls) -> Dict[str, Any]:
        """
        Retrieves the complete audio state:
        volume, mic gain, mute states, sink list, source list, and active HRTF profile.
        """
        vol = 0.5
        vol_muted = False
        mic_vol = 0.5
        mic_muted = False

        # Output volume
        vol_out = cls._run_cmd(["wpctl", "get-volume", "@DEFAULT_AUDIO_SINK@"])
        if vol_out:
            if "[MUTED]" in vol_out:
                vol_muted = True
            m = re.search(r"Volume:\s*([0-9\.]+)", vol_out)
            if m:
                try:
                    vol = float(m.group(1))
                except ValueError:
                    pass

        # Microphone volume
        mic_out = cls._run_cmd(["wpctl", "get-volume", "@DEFAULT_AUDIO_SOURCE@"])
        if mic_out:
            if "[MUTED]" in mic_out:
                mic_muted = True
            m = re.search(r"Volume:\s*([0-9\.]+)", mic_out)
            if m:
                try:
                    mic_vol = float(m.group(1))
                except ValueError:
                    pass

        # Parse sinks & sources
        sinks: List[Dict[str, Any]] = []
        sources: List[Dict[str, Any]] = []
        status_out = cls._run_cmd(["wpctl", "status"])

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
                if any(h in line for h in ["Filters:", "Streams:", "Video", "Settings", "Devices:"]):
                    in_sinks = False
                    in_sources = False
                    continue

                m = re.search(r"([* ]?)\s*(\d+)\.\s+(.*?)(?:\s+\[vol:.*\])?$", line.strip())
                if m:
                    is_def = "*" in m.group(1)
                    dev_id = int(m.group(2))
                    name = m.group(3).strip()
                    item = {"id": dev_id, "name": name, "is_default": is_def, "default": is_def}
                    if in_sinks:
                        sinks.append(item)
                    else:
                        sources.append(item)

        active_profile = cls.get_active_surround_profile()
        active_id = cls.get_active_surround_id()

        return {
            "volume": vol,
            "volume_percent": int(vol * 100),
            "volume_muted": vol_muted,
            "mic_volume": mic_vol,
            "mic_volume_percent": int(mic_vol * 100),
            "mic_muted": mic_muted,
            "sinks": sinks,
            "sources": sources,
            "surround_profile": active_profile,
            "surround_active": active_id not in ("Stereo", "Keiner", "none", "disable", ""),
        }

    @classmethod
    def set_volume(cls, value: str, target: str = "@DEFAULT_AUDIO_SINK@") -> Dict[str, Any]:
        """
        Sets or adjusts volume. Value can be '50%', '+5%', '-5%', or '0.5'.
        """
        val_str = str(value).strip()
        if val_str.endswith("%"):
            num = val_str[:-1]
            if num.startswith(("+", "-")):
                formatted = f"{float(num) / 100.0:+.2f}"
            else:
                formatted = f"{float(num) / 100.0:.2f}"
        else:
            formatted = val_str

        ok, _, err = cls._run_cmd_status(["wpctl", "set-volume", target, formatted])
        if not ok:
            return {
                "success": False,
                "target": target,
                "value": formatted,
                "error": err or "wpctl set-volume fehlgeschlagen",
            }
        return {"success": True, "target": target, "value": formatted}

    @classmethod
    def toggle_mute(cls, target: str = "@DEFAULT_AUDIO_SINK@") -> Dict[str, Any]:
        """Toggles mute state for target device."""
        ok, _, err = cls._run_cmd_status(["wpctl", "set-mute", target, "toggle"])
        if not ok:
            return {"success": False, "target": target, "error": err or "wpctl set-mute fehlgeschlagen"}
        return {"success": True, "target": target}

    @classmethod
    def cycle_sink(cls) -> Dict[str, Any]:
        """Cycles to next audio output sink and notifies user."""
        status = cls.get_status()
        sinks = status.get("sinks", [])
        if not sinks:
            cls.notify("Audio-Ausgang", "Keine Geräte gefunden.", urgency="low")
            return {"success": False, "error": "Keine Ausgänge gefunden."}

        if len(sinks) == 1:
            s = sinks[0]
            ok, _, err = cls._run_cmd_status(["wpctl", "set-default", str(s["id"])])
            if not ok:
                return {"success": False, "error": err or "wpctl set-default fehlgeschlagen"}
            cls.notify("Aktiver Ausgang", s["name"])
            return {"success": True, "current": s}

        cur_idx = 0
        for i, s in enumerate(sinks):
            if s.get("is_default"):
                cur_idx = i
                break

        next_idx = (cur_idx + 1) % len(sinks)
        target = sinks[next_idx]
        ok, _, err = cls._run_cmd_status(["wpctl", "set-default", str(target["id"])])
        if not ok:
            return {"success": False, "error": err or "wpctl set-default fehlgeschlagen"}
        cls.notify("Ausgang gewechselt", target["name"])
        return {"success": True, "previous_index": cur_idx, "current": target}

    @classmethod
    def cycle_source(cls) -> Dict[str, Any]:
        """Cycles to next audio input microphone and notifies user."""
        status = cls.get_status()
        sources = status.get("sources", [])
        if not sources:
            cls.notify("Mikrofon", "Keine Mikrofone gefunden.", urgency="low")
            return {"success": False, "error": "Keine Mikrofone gefunden."}

        if len(sources) == 1:
            s = sources[0]
            ok, _, err = cls._run_cmd_status(["wpctl", "set-default", str(s["id"])])
            if not ok:
                return {"success": False, "error": err or "wpctl set-default fehlgeschlagen"}
            cls.notify("Aktives Mikrofon", s["name"])
            return {"success": True, "current": s}

        cur_idx = 0
        for i, s in enumerate(sources):
            if s.get("is_default"):
                cur_idx = i
                break

        next_idx = (cur_idx + 1) % len(sources)
        target = sources[next_idx]
        ok, _, err = cls._run_cmd_status(["wpctl", "set-default", str(target["id"])])
        if not ok:
            return {"success": False, "error": err or "wpctl set-default fehlgeschlagen"}
        cls.notify("Mikrofon gewechselt", target["name"])
        return {"success": True, "previous_index": cur_idx, "current": target}

    @classmethod
    def set_default_sink(cls, sink_id: int) -> Dict[str, Any]:
        ok, _, err = cls._run_cmd_status(["wpctl", "set-default", str(sink_id)])
        if not ok:
            return {"success": False, "sink_id": sink_id, "error": err or "wpctl set-default fehlgeschlagen"}
        return {"success": True, "sink_id": sink_id}

    @classmethod
    def set_default_source(cls, source_id: int) -> Dict[str, Any]:
        ok, _, err = cls._run_cmd_status(["wpctl", "set-default", str(source_id)])
        if not ok:
            return {"success": False, "source_id": source_id, "error": err or "wpctl set-default fehlgeschlagen"}
        return {"success": True, "source_id": source_id}

    # ── 3D HRTF Spatial Audio ──────────────────────────────────────────

    @classmethod
    def get_surround_profiles(cls) -> List[Dict[str, str]]:
        """Returns list of all validated FOSS surround profiles."""
        profiles = [{"id": "Stereo", "label": PROFILE_LABELS["Stereo"]}]
        for pid, label in PROFILE_LABELS.items():
            if pid == "Stereo":
                continue
            wav_path = os.path.join(HRIR_DIR, f"{pid}.wav")
            if os.path.isfile(wav_path):
                profiles.append({"id": pid, "label": label})
        return profiles

    @classmethod
    def get_active_surround_id(cls) -> str:
        """Determines the currently active HRTF profile ID (e.g. 'Stereo', 'hear', 'oal_dflt')."""
        if not os.path.exists(FC_CONF):
            return "Stereo"
        try:
            with open(FC_CONF, "r") as f:
                content = f.read()
            m = re.search(r'filename\s*=\s*"([^"]+)"', content)
            if m:
                path = m.group(1)
                return os.path.splitext(os.path.basename(path))[0] or "Stereo"
        except Exception:
            pass
        return "Stereo"

    @classmethod
    def get_active_surround_profile(cls) -> str:
        """Determines the currently active HRTF profile label."""
        pid = cls.get_active_surround_id()
        return PROFILE_LABELS.get(pid, pid)

    @classmethod
    def resolve_sink(cls, query: Optional[str] = None) -> Optional[Dict[str, Any]]:
        """Intelligently resolves an audio sink by ID, name, or semantic alias (headphones, speakers)."""
        status = cls.get_status()
        sinks = status.get("sinks", [])
        if not sinks:
            return None
        if not query or query.strip() in ("", "next", "cycle", "auto", "default"):
            cur_idx = next((i for i, s in enumerate(sinks) if s.get("is_default")), 0)
            return sinks[(cur_idx + 1) % len(sinks)]

        q = query.strip().lower()
        if q.isdigit():
            qid = int(q)
            for s in sinks:
                if s["id"] == qid:
                    return s

        headphone_aliases = ["headphone", "headphones", "kopfhörer", "headset", "earphones", "earphone", "samsung", "type-c", "3.5pi", "analog"]
        speaker_aliases = ["speaker", "speakers", "boxen", "lautsprecher", "monitor", "hdmi", "dp", "displayport"]

        if any(alias in q for alias in headphone_aliases):
            for s in sinks:
                sn = s["name"].lower()
                if any(k in sn for k in ["samsung", "type-c", "analog", "headphone", "3.5"]):
                    return s

        if any(alias in q for alias in speaker_aliases):
            for s in sinks:
                sn = s["name"].lower()
                if any(k in sn for k in ["hdmi", "displayport", "speaker", "gp104", "audio controller"]):
                    return s

        for s in sinks:
            if q in s["name"].lower():
                return s

        return next((s for s in sinks if s.get("is_default")), sinks[0])

    @classmethod
    def resolve_source(cls, query: Optional[str] = None) -> Optional[Dict[str, Any]]:
        """Intelligently resolves an audio source/microphone by ID, name, or semantic alias."""
        status = cls.get_status()
        sources = status.get("sources", [])
        if not sources:
            return None
        if not query or query.strip() in ("", "next", "cycle", "auto", "default"):
            cur_idx = next((i for i, s in enumerate(sources) if s.get("is_default")), 0)
            return sources[(cur_idx + 1) % len(sources)]

        q = query.strip().lower()
        if q.isdigit():
            qid = int(q)
            for s in sources:
                if s["id"] == qid:
                    return s

        for s in sources:
            if q in s["name"].lower():
                return s

        if any(k in q for k in ["mic", "mikrofon", "trust", "usb"]):
            for s in sources:
                if any(k in s["name"].lower() for k in ["trust", "usb", "mic"]):
                    return s

        return next((s for s in sources if s.get("is_default")), sources[0])

    @classmethod
    def resolve_profile(cls, query: Optional[str] = None) -> str:
        """Resolves natural language surround requests into validated FOSS HRTF profile IDs."""
        if not query:
            return "Stereo"
        q = query.strip().lower()
        if q in ("stereo", "off", "aus", "disable", "none", "deaktivieren"):
            return "Stereo"
        if any(k in q for k in ["kemar", "mit", "reference", "hear"]):
            return "hear"
        if "sadie_kemar" in q:
            return "sadie_kemar"
        if "ku100" in q or "neumann" in q:
            return "sadie_ku100"
        if "openal" in q or "oal" in q:
            return "oal_dflt"
        if any(k in q for k in ["3d", "surround", "spatial", "raumklang"]):
            return "hear"
        for pid in PROFILE_LABELS:
            if q == pid.lower():
                return pid
        return "hear"

    @classmethod
    def switch_sink(cls, target: Optional[str] = None) -> Dict[str, Any]:
        """Switches default audio output sink to target and notifies."""
        s = cls.resolve_sink(target)
        if not s:
            cls.notify("Audio-Ausgang", "Kein passendes Audio-Gerät gefunden.", urgency="low")
            return {"success": False, "error": "Kein passendes Audio-Gerät gefunden."}
        ok, _, err = cls._run_cmd_status(["wpctl", "set-default", str(s["id"])])
        if not ok:
            return {"success": False, "sink": s, "error": err or "wpctl set-default fehlgeschlagen"}
        cls.notify("Audio-Ausgang gewechselt", s["name"])
        return {"success": True, "sink": s}

    @classmethod
    def switch_source(cls, target: Optional[str] = None) -> Dict[str, Any]:
        """Switches default audio microphone to target and notifies."""
        s = cls.resolve_source(target)
        if not s:
            cls.notify("Mikrofon", "Kein passendes Mikrofon gefunden.", urgency="low")
            return {"success": False, "error": "Kein passendes Mikrofon gefunden."}
        ok, _, err = cls._run_cmd_status(["wpctl", "set-default", str(s["id"])])
        if not ok:
            return {"success": False, "source": s, "error": err or "wpctl set-default fehlgeschlagen"}
        cls.notify("Mikrofon gewechselt", s["name"])
        return {"success": True, "source": s}

    @classmethod
    def set_surround_profile(cls, profile_id: str) -> Dict[str, Any]:
        """Activates a FOSS 3D HRTF profile or disables surround (Stereo)."""
        repo_dir = os.path.abspath(os.path.join(os.path.dirname(__file__), "../../../.."))
        helper_script = os.path.join(repo_dir, "scripts/audio/set_surround_profile.py")

        target_pid = cls.resolve_profile(profile_id)
        if target_pid == "Stereo" or profile_id.lower() in ("stereo", "disable", "off", "none"):
            res = subprocess.run(["python3", helper_script, "disable"], capture_output=True, text=True)
            if res.returncode != 0:
                return {"success": False, "profile": "Stereo", "error": res.stderr.strip() or "Fehler beim Deaktivieren"}
            cls.notify("3D Audio", "Surround deaktiviert (Stereo)")
            return {"success": True, "profile": "Stereo"}

        if target_pid not in PROFILE_LABELS:
            return {"success": False, "error": f"Ungültiges Profil '{target_pid}'."}

        res = subprocess.run(["python3", helper_script, "set", target_pid], capture_output=True, text=True)
        label = PROFILE_LABELS.get(target_pid, target_pid)
        if res.returncode == 0:
            cls.notify("3D Audio", f"Profil aktiviert: {label}")
            return {"success": True, "profile": target_pid, "label": label}
        else:
            return {"success": False, "error": res.stderr.strip() or "Fehler beim Aktivieren"}

    @classmethod
    def toggle_surround(cls) -> Dict[str, Any]:
        """Toggles between Stereo and the default 3D HRTF profile."""
        curr = cls.get_active_surround_profile()
        target = "Stereo" if curr != "Stereo" else "hear"
        return cls.set_surround_profile(target)
