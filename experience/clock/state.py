"""
Balonix Uhr — Shared Local State Store & System Timer Bridge

Reads and atomically writes `$XDG_DATA_HOME/balonix/state/clock_state.json` (0o600),
and exposes safe read/cancel helpers for active Balo `scheduled_actions.json` and
`time_tracker.json` entries.
"""

from __future__ import annotations

import copy
import datetime as dt
import json
import os
import shutil
import subprocess
import time
import uuid

SOUND_CANDIDATES = (
    "/run/current-system/sw/share/sounds/freedesktop/stereo/alarm-clock-elapsed.oga",
    "/run/current-system/sw/share/sounds/freedesktop/stereo/complete.oga",
)

DEFAULT_WORLD_CLOCKS = [
    {"tz": "Europe/Berlin", "city": "Berlin"},
    {"tz": "Europe/Zurich", "city": "Zürich"},
    {"tz": "Europe/London", "city": "London"},
    {"tz": "America/New_York", "city": "New York"},
    {"tz": "Asia/Tokyo", "city": "Tokio"},
]


def get_state_dir() -> str:
    xdg = os.environ.get("XDG_DATA_HOME", "").strip()
    base = xdg if xdg else os.path.join(os.path.expanduser("~"), ".local", "share")
    return os.path.join(base, "balonix", "state")


def get_clock_state_path() -> str:
    return os.path.join(get_state_dir(), "clock_state.json")


def get_scheduled_actions_path() -> str:
    return os.path.join(get_state_dir(), "scheduled_actions.json")


def get_time_tracker_path() -> str:
    return os.path.join(get_state_dir(), "time_tracker.json")


def default_state() -> dict:
    return {
        "version": 1,
        "timers": [],
        "pomodoro": {
            "phase": "work",
            "cycle": 1,
            "work_mins": 25,
            "short_break_mins": 5,
            "long_break_mins": 15,
            "cycles_before_long": 4,
            "running": False,
            "end_epoch": 0,
            "remaining_secs": 25 * 60,
            "focus_dnd": True,
            "ringing": False,
            "fired_epoch": 0,
        },
        "alarms": [],
        "stopwatch": {
            "running": False,
            "started_epoch_ms": 0,
            "accumulated_ms": 0,
            "laps": [],
        },
        "world_clocks": copy.deepcopy(DEFAULT_WORLD_CLOCKS),
    }


def _normalize_state(raw: object) -> dict:
    base = default_state()
    if not isinstance(raw, dict):
        return base

    if isinstance(raw.get("timers"), list):
        base["timers"] = [t for t in raw["timers"] if isinstance(t, dict)]

    if isinstance(raw.get("pomodoro"), dict):
        pomo = dict(base["pomodoro"])
        pomo.update(raw["pomodoro"])
        if pomo.get("phase") not in ("work", "short_break", "long_break"):
            pomo["phase"] = "work"
        base["pomodoro"] = pomo

    if isinstance(raw.get("alarms"), list):
        base["alarms"] = [a for a in raw["alarms"] if isinstance(a, dict)]

    if isinstance(raw.get("stopwatch"), dict):
        sw = dict(base["stopwatch"])
        sw.update(raw["stopwatch"])
        if not isinstance(sw.get("laps"), list):
            sw["laps"] = []
        base["stopwatch"] = sw

    if isinstance(raw.get("world_clocks"), list) and len(raw["world_clocks"]) > 0:
        base["world_clocks"] = [
            c for c in raw["world_clocks"] if isinstance(c, dict) and c.get("tz")
        ] or copy.deepcopy(DEFAULT_WORLD_CLOCKS)

    return base


def _atomic_write_json(path: str, payload: object) -> None:
    parent = os.path.dirname(path)
    os.makedirs(parent, mode=0o700, exist_ok=True)
    tmp = f"{path}.{os.getpid()}.{int(time.time() * 1000)}.tmp"
    text = json.dumps(payload, ensure_ascii=False, indent=2) + "\n"
    fd = os.open(tmp, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
    try:
        os.write(fd, text.encode("utf-8"))
    finally:
        os.close(fd)
    os.chmod(tmp, 0o600)
    os.replace(tmp, path)


def load_state() -> dict:
    path = get_clock_state_path()
    try:
        with open(path, "r", encoding="utf-8") as fh:
            return _normalize_state(json.loads(fh.read()))
    except Exception:
        return default_state()


def save_state(state: dict) -> dict:
    normalized = _normalize_state(state)
    _atomic_write_json(get_clock_state_path(), normalized)
    return normalized


def ensure_state_exists() -> dict:
    path = get_clock_state_path()
    if os.path.exists(path):
        return load_state()
    return save_state(default_state())


def trigger_alert(title: str, body: str) -> None:
    """Plays alert sound asynchronously and sends desktop notification."""
    sound_file = next((p for p in SOUND_CANDIDATES if os.path.exists(p)), None)
    if sound_file:
        for player, args in (
            ("pw-play", [sound_file]),
            ("paplay", [sound_file]),
            ("mpv", ["--no-video", "--really-quiet", sound_file]),
        ):
            exe = shutil.which(player)
            if exe:
                try:
                    subprocess.Popen(
                        [exe, *args],
                        stdin=subprocess.DEVNULL,
                        stdout=subprocess.DEVNULL,
                        stderr=subprocess.DEVNULL,
                        start_new_session=True,
                    )
                    break
                except Exception:
                    pass

    notify_bin = shutil.which("notify-send")
    if notify_bin:
        try:
            subprocess.Popen(
                [notify_bin, "-a", "Balonix Uhr", title, body],
                stdin=subprocess.DEVNULL,
                stdout=subprocess.DEVNULL,
                stderr=subprocess.DEVNULL,
                start_new_session=True,
            )
        except Exception:
            pass


def set_focus_dnd(enabled: bool) -> None:
    repo_root = os.path.normpath(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", ".."))
    ipc_script = os.path.join(repo_root, "configs", "astal", "astal-ipc.sh")
    if not os.path.exists(ipc_script):
        return
    try:
        subprocess.Popen(
            ["bash", ipc_script, "set-dnd", "on" if enabled else "off"],
            stdin=subprocess.DEVNULL,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
            start_new_session=True,
        )
    except Exception:
        pass


def format_countdown(total_secs: int) -> str:
    secs = max(0, int(total_secs))
    h = secs // 3600
    m = (secs % 3600) // 60
    s = secs % 60
    if h > 0:
        return f"{h}:{m:02d}:{s:02d}"
    return f"{m:02d}:{s:02d}"


def format_stopwatch(ms: int) -> str:
    clamped = max(0, int(ms))
    total_secs = clamped // 1000
    cs = (clamped % 1000) // 10
    h = total_secs // 3600
    m = (total_secs % 3600) // 60
    s = total_secs % 60
    if h > 0:
        return f"{h}:{m:02d}:{s:02d}.{cs:02d}"
    return f"{m:02d}:{s:02d}.{cs:02d}"


def describe_schedule_target(target: object) -> str:
    if not isinstance(target, dict):
        return "Balo-Timer"
    kind = str(target.get("kind", ""))
    mapping = {
        "flow_protection": lambda t: (
            "Flow-Protection"
            if t.get("action") == "enable"
            else ("Flow-Auto" if t.get("action") == "auto" else "Flow-Schutz aus")
        ),
        "notify": lambda t: str(t.get("message") or "Erinnerung"),
        "volume_percent": lambda t: f"Lautstärke {t.get('percent', '')}%",
        "volume_delta": lambda t: f"Lautstärke {t.get('delta_percent', 0):+d}%",
        "volume_mute": lambda t: "Ton aus" if t.get("mute") else "Ton an",
        "nightlight_kelvin": lambda t: f"Nachtlicht {t.get('kelvin', '')}K",
        "nightlight_off": lambda _t: "Nachtlicht aus",
        "brightness_percent": lambda t: f"Helligkeit {t.get('percent', '')}%",
        "theme_mode": lambda t: "Dark Mode" if t.get("dark") else "Light Mode",
        "dnd": lambda t: "Bitte nicht stören" if t.get("enabled") else "DND aus",
        "power": lambda t: f"System: {t.get('action', '')}",
        "app_control": lambda t: f"App: {t.get('app_name', '')}",
        "media_verb": lambda t: f"Medien: {t.get('verb', '')}",
    }
    fn = mapping.get(kind)
    return fn(target) if fn else "Balo-Timer"


def load_external_balo_timers(now_epoch: int | None = None) -> list[dict]:
    now = int(time.time()) if now_epoch is None else now_epoch
    items: list[dict] = []

    sched_path = get_scheduled_actions_path()
    try:
        with open(sched_path, "r", encoding="utf-8") as fh:
            jobs = json.loads(fh.read())
        if isinstance(jobs, list):
            for job in jobs:
                if not isinstance(job, dict):
                    continue
                rec = job.get("recurrence") or {}
                if rec.get("kind") != "once":
                    continue
                next_ep = int(job.get("next_run_epoch") or 0)
                rem = next_ep - now
                if 0 < rem <= 43200:
                    items.append(
                        {
                            "source": "schedule",
                            "id": int(job.get("id") or 0),
                            "label": describe_schedule_target(job.get("target")),
                            "remaining_secs": rem,
                            "end_epoch": next_ep,
                            "created_epoch": int(job.get("created_at_epoch") or now),
                            "time_label": str(job.get("local_time_label") or ""),
                        }
                    )
    except Exception:
        pass

    tt_path = get_time_tracker_path()
    try:
        with open(tt_path, "r", encoding="utf-8") as fh:
            tt = json.loads(fh.read())
        active = tt.get("active") if isinstance(tt, dict) else None
        if isinstance(active, dict) and active.get("target_minutes"):
            target_mins = int(active["target_minutes"])
            started = int(active.get("started_epoch") or 0)
            end_ep = started + target_mins * 60
            rem = end_ep - now
            if target_mins > 0 and rem > 0:
                items.append(
                    {
                        "source": "time_tracker",
                        "id": 0,
                        "label": str(active.get("project") or "Fokus-Timer"),
                        "remaining_secs": rem,
                        "end_epoch": end_ep,
                        "created_epoch": started,
                        "time_label": f"{target_mins} Min",
                    }
                )
    except Exception:
        pass

    return items


def cancel_scheduled_job(job_id: int) -> bool:
    """Cancels a job in `scheduled_actions.json` matching Rust `ScheduleStore`."""
    sched_path = get_scheduled_actions_path()
    if not os.path.exists(sched_path):
        return False
    lock_path = os.path.join(get_state_dir(), ".scheduled_actions.lock")
    pid_str = str(os.getpid())
    acquired = False
    for _ in range(30):
        try:
            fd = os.open(lock_path, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
            os.write(fd, pid_str.encode("utf-8"))
            os.close(fd)
            acquired = True
            break
        except FileExistsError:
            try:
                with open(lock_path, "r", encoding="utf-8") as lf:
                    holder = int(lf.read().strip())
                if holder != os.getpid() and not os.path.exists(f"/proc/{holder}"):
                    os.unlink(lock_path)
                    continue
            except Exception:
                pass
            time.sleep(0.01)
    if not acquired:
        return False

    try:
        with open(sched_path, "r", encoding="utf-8") as fh:
            jobs = json.loads(fh.read())
        if not isinstance(jobs, list):
            return False
        filtered = [j for j in jobs if not (isinstance(j, dict) and int(j.get("id", -1)) == job_id)]
        if len(filtered) != len(jobs):
            _atomic_write_json(sched_path, filtered)
            return True
        return False
    except Exception:
        return False
    finally:
        try:
            os.unlink(lock_path)
        except Exception:
            pass


def stop_time_tracker() -> bool:
    """Stops active entry in `time_tracker.json` cleanly, recording elapsed session."""
    tt_path = get_time_tracker_path()
    try:
        with open(tt_path, "r", encoding="utf-8") as fh:
            data = json.loads(fh.read())
        if not isinstance(data, dict) or not isinstance(data.get("active"), dict):
            return False
        active = data["active"]
        now = int(time.time())
        started = int(active.get("started_epoch") or now)
        dur = max(0, now - started)
        sessions = data.get("sessions")
        if not isinstance(sessions, list):
            sessions = []
        sessions.append(
            {
                "project": active.get("project", "Fokus"),
                "started_epoch": started,
                "ended_epoch": now,
                "duration_secs": dur,
            }
        )
        data["active"] = None
        data["sessions"] = sessions
        _atomic_write_json(tt_path, data)
        return True
    except Exception:
        return False


def tick_state(state: dict, trigger_notifications: bool = True) -> tuple[dict, bool]:
    """
    Advances timer/pomodoro/alarm alerts on the in-memory state dict.
    Returns `(state, changed)` where `changed` indicates the JSON should be saved.
    """
    now = int(time.time())
    now_dt = dt.datetime.now()
    today_str = now_dt.strftime("%Y-%m-%d")
    changed = False
    pending_alerts: list[tuple[str, str]] = []

    # 1. Timers
    for t in state.get("timers", []):
        status = t.get("status")
        end_ep = int(t.get("end_epoch") or 0)
        fired_ep = int(t.get("fired_epoch") or 0)
        if status == "running" and end_ep > 0 and now >= end_ep:
            t["status"] = "finished"
            t["remaining_secs"] = 0
            if fired_ep == 0:
                t["ringing"] = True
                t["fired_epoch"] = now
                if trigger_notifications:
                    label = str(t.get("label") or "Timer")
                    pending_alerts.append((f"⏰ {label} abgelaufen", "Timer in Balonix Uhr ist fertig."))
            changed = True
        elif t.get("ringing") and fired_ep > 0 and (now - fired_ep) > 45:
            t["ringing"] = False
            changed = True

    # 2. Pomodoro
    pomo = state.get("pomodoro", {})
    if pomo.get("running") and int(pomo.get("end_epoch") or 0) > 0:
        end_ep = int(pomo["end_epoch"])
        if now >= end_ep:
            pomo["running"] = False
            pomo["remaining_secs"] = 0
            if int(pomo.get("fired_epoch") or 0) == 0:
                pomo["ringing"] = True
                pomo["fired_epoch"] = now
                phase = pomo.get("phase", "work")
                if pomo.get("focus_dnd") and phase == "work":
                    set_focus_dnd(False)
                if trigger_notifications:
                    msg = (
                        "Fokus-Einheit abgeschlossen — Zeit für eine Pause!"
                        if phase == "work"
                        else "Pause beendet — bereit für die nächste Einheit!"
                    )
                    pending_alerts.append(("🍅 Balonix Fokus", msg))
            changed = True
    elif pomo.get("ringing") and int(pomo.get("fired_epoch") or 0) > 0:
        if (now - int(pomo["fired_epoch"])) > 45:
            pomo["ringing"] = False
            changed = True

    # 3. Alarms
    weekday = now_dt.weekday()  # 0=Mon..6=Sun
    for alarm in state.get("alarms", []):
        if not alarm.get("enabled"):
            if alarm.get("ringing"):
                alarm["ringing"] = False
                changed = True
            continue
        snooze_ep = int(alarm.get("snooze_until_epoch") or 0)
        if snooze_ep > 0 and now >= snooze_ep:
            alarm["snooze_until_epoch"] = 0
            alarm["ringing"] = True
            alarm["fired_epoch"] = now
            alarm["last_fired_date"] = today_str
            changed = True
            if trigger_notifications:
                pending_alerts.append(
                    (
                        f"⏰ Wecker: {alarm.get('label') or 'Schlummern beendet'}",
                        f"{now_dt.strftime('%H:%M')} Uhr",
                    )
                )
            continue

        days = alarm.get("days") or []
        day_matches = len(days) == 0 or weekday in days
        if (
            day_matches
            and int(alarm.get("hour", -1)) == now_dt.hour
            and int(alarm.get("minute", -1)) == now_dt.minute
            and alarm.get("last_fired_date") != today_str
        ):
            alarm["last_fired_date"] = today_str
            alarm["ringing"] = True
            alarm["fired_epoch"] = now
            if len(days) == 0:
                alarm["enabled"] = False
            changed = True
            if trigger_notifications:
                pending_alerts.append(
                    (
                        f"⏰ Wecker {int(alarm['hour']):02d}:{int(alarm['minute']):02d}",
                        str(alarm.get("label") or "Balonix Uhr"),
                    )
                )
        elif alarm.get("ringing") and int(alarm.get("fired_epoch") or 0) > 0:
            if (now - int(alarm["fired_epoch"])) > 45:
                alarm["ringing"] = False
                changed = True

    if changed:
        save_state(state)

    for title, body in pending_alerts:
        trigger_alert(title, body)

    return state, changed


def make_timer(duration_secs: int, label: str = "") -> dict:
    now = int(time.time())
    secs = max(1, int(duration_secs))
    clean_label = (label or "").strip() or f"Timer ({format_countdown(secs)})"
    return {
        "id": uuid.uuid4().hex[:8],
        "label": clean_label,
        "duration_secs": secs,
        "remaining_secs": secs,
        "end_epoch": now + secs,
        "status": "running",
        "ringing": False,
        "fired_epoch": 0,
        "created_epoch": now,
    }


def make_alarm(hour: int, minute: int, label: str = "", days: list[int] | None = None) -> dict:
    return {
        "id": uuid.uuid4().hex[:8],
        "hour": max(0, min(23, int(hour))),
        "minute": max(0, min(59, int(minute))),
        "label": (label or "").strip() or "Wecker",
        "enabled": True,
        "days": sorted({d for d in (days or []) if 0 <= d <= 6}),
        "ringing": False,
        "last_fired_date": "",
        "snooze_until_epoch": 0,
        "fired_epoch": 0,
    }


def has_any_ringing(state: dict) -> bool:
    if any(t.get("ringing") for t in state.get("timers", [])):
        return True
    if state.get("pomodoro", {}).get("ringing"):
        return True
    if any(a.get("ringing") for a in state.get("alarms", [])):
        return True
    return False


def acknowledge_all_ringing(state: dict, snooze_mins: int = 0) -> dict:
    now = int(time.time())
    for t in state.get("timers", []):
        if t.get("ringing"):
            t["ringing"] = False
    pomo = state.get("pomodoro", {})
    if pomo.get("ringing"):
        pomo["ringing"] = False
    for a in state.get("alarms", []):
        if a.get("ringing"):
            a["ringing"] = False
            if snooze_mins > 0:
                a["enabled"] = True
                a["snooze_until_epoch"] = now + snooze_mins * 60
    return save_state(state)


def pomodoro_phase_total_secs(pomo: dict) -> int:
    """Returns total duration in seconds for the active Pomodoro phase."""
    ph = pomo.get("phase", "work")
    if ph == "short_break":
        return max(1, int(pomo.get("short_break_mins") or 5)) * 60
    if ph == "long_break":
        return max(1, int(pomo.get("long_break_mins") or 15)) * 60
    return max(1, int(pomo.get("work_mins") or 25)) * 60


def reset_pomodoro(pomo: dict) -> dict:
    """Resets the Pomodoro session to Focus cycle 1 while preserving user settings."""
    pomo["phase"] = "work"
    pomo["cycle"] = 1
    pomo["running"] = False
    pomo["end_epoch"] = 0
    pomo["ringing"] = False
    pomo["fired_epoch"] = 0
    pomo["remaining_secs"] = pomodoro_phase_total_secs(pomo)
    return pomo
