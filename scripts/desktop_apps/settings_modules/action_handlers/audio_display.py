"""Audio, ClickClick, and Display action handlers."""

import os
import re
import subprocess

from .. import state
from ..common import CONFIG_DIR, SCRIPTS_DIR, run_cmd, AudioDomain, DisplayDomain
from ..audio import audio_cycle_sink, audio_cycle_source
from ..display import (
    get_display_status, display_adjust_scale, display_rotate_active,
    update_monitor_kdl, update_monitor_position_kdl, save_monitors_layout,
    auto_align_monitors_layout, display_identify_monitors, idle_toggle,
    _read_nightlight_temp, set_monitor_icc_profile,
)


def _act_audio_set_default(args):
    if args:
        dev_id = re.sub(r"[^a-zA-Z0-9_.\-@]", "", args[0])
        if dev_id:
            run_cmd(["wpctl", "set-default", dev_id])


def _act_audio_set_latency(args):
    if args:
        try:
            quantum = int(args[0])
            if quantum in (128, 256, 512, 1024):
                run_cmd(f"pw-metadata -n settings 0 clock.force-quantum {quantum}")
                cfg_dir = os.path.expanduser("~/.config/pipewire")
                os.makedirs(cfg_dir, exist_ok=True)
                with open(os.path.join(cfg_dir, "latency.txt"), "w") as f:
                    f.write(str(quantum))
                ms = round(quantum / 48000.0 * 1000.0, 1)
                run_cmd(f'notify-send -i audio-volume-high "Audio-Latenz" "Puffergröße auf {quantum} Samples ({ms} ms) gesetzt"')
        except Exception:
            pass


def _act_audio_set_volume(args):
    # Diese Aktion rief die ALTE App bei jedem Reglerzug — nur existierte sie
    # im Backend nie. Der Lautstärkeregler war jahrelang wirkungslos, ohne
    # Fehlermeldung. Deshalb hier wirklich implementiert, mit harter Grenze.
    if len(args) >= 2:
        target = "@DEFAULT_AUDIO_SINK@"
        if args[0] == "source":
            target = "@DEFAULT_AUDIO_SOURCE@"
        try:
            level = max(0.0, min(1.0, float(args[1])))
            run_cmd(f"wpctl set-volume {target} {level:.2f}")
        except (TypeError, ValueError):
            state.log_error("audio_set_volume", f"ungültiger Pegel: {args[1]!r}")


def _act_audio_toggle_mute(args):
    target = "@DEFAULT_AUDIO_SINK@"
    if args and args[0] == "source":
        target = "@DEFAULT_AUDIO_SOURCE@"
    run_cmd(f"wpctl set-mute {target} toggle")


def _act_audio_toggle_mic_mute(_args):
    run_cmd("wpctl set-mute @DEFAULT_AUDIO_SOURCE@ toggle")


def _act_audio_set_surround(args):
    if args:
        wav_name = re.sub(r"[^a-zA-Z0-9_\-\+]", "", args[0])
        if AudioDomain:
            AudioDomain.set_surround_profile(wav_name)
        elif wav_name in ["none", "disable", "Stereo"]:
            run_cmd(f"python3 {SCRIPTS_DIR}/audio/set_surround_profile.py disable", timeout=10)
        else:
            run_cmd(f"python3 {SCRIPTS_DIR}/audio/set_surround_profile.py set {wav_name}", timeout=10)


def _act_audio_cycle_sink(_args):
    audio_cycle_sink()


def _act_audio_cycle_source(_args):
    audio_cycle_source()


def _act_clickclick_set_active(args):
    if args and str(args[0]).lower() in ("true", "1", "on"):
        run_cmd(f"{SCRIPTS_DIR}/clickclick/clickclick.sh start")
    else:
        run_cmd(f"{SCRIPTS_DIR}/clickclick/clickclick.sh stop")


def _act_clickclick_set_preset(args):
    if args:
        preset = re.sub(r"[^a-zA-Z0-9_\-]", "", args[0])
        run_cmd(f"{SCRIPTS_DIR}/clickclick/clickclick.sh preset {preset}")


def _act_clickclick_set_volume(args):
    if args:
        try:
            vol_pct = int(round(float(args[0])))
            run_cmd(f"{SCRIPTS_DIR}/clickclick/clickclick.sh volume {vol_pct}")
        except Exception:
            pass


def _act_clickclick_set_humanize(args):
    val = "on" if (args and str(args[0]).lower() in ("true", "1", "on")) else "off"
    run_cmd(f"{SCRIPTS_DIR}/clickclick/clickclick.sh humanize {val}")


def _act_clickclick_set_routing(args):
    if args:
        mode = re.sub(r"[^a-zA-Z0-9_\-]", "", args[0])
        run_cmd(f"{SCRIPTS_DIR}/clickclick/clickclick.sh sink {mode}")


def _act_clickclick_set_mice(args):
    val = "on" if (args and str(args[0]).lower() in ("true", "1", "on")) else "off"
    run_cmd(f"{SCRIPTS_DIR}/clickclick/clickclick.sh mice {val}")


def _act_clickclick_set_events(args):
    val = "on" if (args and str(args[0]).lower() in ("true", "1", "on")) else "off"
    run_cmd(f"{SCRIPTS_DIR}/clickclick/clickclick.sh events {val}")
    if val == "on":
        run_cmd(f"{SCRIPTS_DIR}/clickclick/clickclick.sh emit toggle_on")


def _act_clickclick_set_event_volume(args):
    if args:
        try:
            vol_pct = int(round(float(args[0])))
            run_cmd(f"{SCRIPTS_DIR}/clickclick/clickclick.sh event-volume {vol_pct}")
            run_cmd(f"{SCRIPTS_DIR}/clickclick/clickclick.sh emit volume_tick")
        except Exception:
            pass


def _act_display_set_scale(args):
    if args:
        scale_val = args[0].replace("%", "").strip()
        display_adjust_scale(scale_val)


def _act_display_adjust_scale(args):
    val = args[0] if args else "+"
    display_adjust_scale(val)


def _act_display_rotate(args):
    mode = args[0] if args else "cw"
    display_rotate_active(mode)


def _act_idle_toggle(_args):
    idle_toggle()


def _act_display_set_monitor_mode(args):
    if len(args) >= 2:
        port, mode_str = args[0], args[1]
        update_monitor_kdl(port, "mode", mode_str)
        run_cmd("niri msg action load-config-file")


def _act_display_set_monitor_transform(args):
    if len(args) >= 2:
        port, tf = args[0], args[1]
        update_monitor_kdl(port, "transform", tf)
        run_cmd("niri msg action load-config-file")


def _act_display_set_monitor_scale(args):
    if len(args) >= 2:
        port, scale_val = args[0], args[1]
        update_monitor_kdl(port, "scale", scale_val)
        run_cmd("niri msg action load-config-file")


def _act_display_set_monitor_position(args):
    if len(args) >= 3:
        port = args[0]
        try:
            x = int(float(args[1]))
            y = int(float(args[2]))
            update_monitor_position_kdl(port, x, y)
            run_cmd("niri msg action load-config-file")
        except (TypeError, ValueError):
            pass


def _act_display_save_layout(args):
    if args:
        save_monitors_layout(args[0])


def _act_display_auto_align(_args):
    auto_align_monitors_layout()


def _act_display_set_primary(args):
    if args:
        target_port = args[0]
        status = get_display_status()
        monitors = status.get("monitors", [])
        for m in monitors:
            m["is_primary"] = (m.get("port") == target_port)
        save_monitors_layout(monitors)


def _act_display_identify_monitors(_args):
    display_identify_monitors()


def _act_display_set_brightness(args):
    if len(args) >= 2:
        port = args[0]
        val = int(args[1])
        if DisplayDomain:
            DisplayDomain.set_brightness(port, val)
    elif len(args) == 1:
        val = int(args[0])
        if DisplayDomain:
            DisplayDomain.set_brightness("all", val)


def _act_display_step_brightness(args):
    if args:
        delta = int(args[0])
        port = args[1] if len(args) > 1 else "all"
        if DisplayDomain:
            DisplayDomain.step_brightness(delta, port)


def _act_display_set_icc_profile(args):
    if len(args) >= 2:
        set_monitor_icc_profile(args[0], args[1])


def _act_display_toggle_nightlight(_args):
    if bool(run_cmd("pgrep -x wlsunset 2>/dev/null")):
        run_cmd("pkill wlsunset")
    else:
        temp = _read_nightlight_temp()
        subprocess.Popen(
            ["uwsm", "app", "--", "wlsunset", "-T", str(temp)],
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )


def _act_display_set_nightlight_temp(args):
    if args:
        try:
            temp = max(2500, min(6500, int(float(args[0]))))
            os.makedirs(CONFIG_DIR, exist_ok=True)
            with open(os.path.join(CONFIG_DIR, "nightlight_temp.txt"), "w", encoding="utf-8") as f:
                f.write(str(temp))
            if bool(run_cmd("pgrep -x wlsunset 2>/dev/null")):
                run_cmd("pkill wlsunset")
                subprocess.Popen(
                    ["uwsm", "app", "--", "wlsunset", "-T", str(temp)],
                    stdout=subprocess.DEVNULL,
                    stderr=subprocess.DEVNULL,
                )
        except Exception as exc:
            state.log_error("display_set_nightlight_temp", exc)


HANDLERS = {
    "audio_set_default": _act_audio_set_default,
    "audio_set_latency": _act_audio_set_latency,
    "audio_set_volume": _act_audio_set_volume,
    "audio_toggle_mute": _act_audio_toggle_mute,
    "audio_toggle_mic_mute": _act_audio_toggle_mic_mute,
    "audio_set_surround": _act_audio_set_surround,
    "audio_cycle_sink": _act_audio_cycle_sink,
    "audio_cycle_source": _act_audio_cycle_source,
    "clickclick_set_active": _act_clickclick_set_active,
    "clickclick_set_preset": _act_clickclick_set_preset,
    "clickclick_set_volume": _act_clickclick_set_volume,
    "clickclick_set_humanize": _act_clickclick_set_humanize,
    "clickclick_set_routing": _act_clickclick_set_routing,
    "clickclick_set_mice": _act_clickclick_set_mice,
    "clickclick_set_events": _act_clickclick_set_events,
    "clickclick_set_event_volume": _act_clickclick_set_event_volume,
    "display_set_scale": _act_display_set_scale,
    "display_adjust_scale": _act_display_adjust_scale,
    "display_rotate": _act_display_rotate,
    "idle_toggle": _act_idle_toggle,
    "display_set_monitor_mode": _act_display_set_monitor_mode,
    "display_set_monitor_transform": _act_display_set_monitor_transform,
    "display_set_monitor_scale": _act_display_set_monitor_scale,
    "display_set_monitor_position": _act_display_set_monitor_position,
    "display_save_layout": _act_display_save_layout,
    "display_auto_align": _act_display_auto_align,
    "display_set_primary": _act_display_set_primary,
    "display_identify_monitors": _act_display_identify_monitors,
    "display_set_brightness": _act_display_set_brightness,
    "display_step_brightness": _act_display_step_brightness,
    "display_set_icc_profile": _act_display_set_icc_profile,
    "display_toggle_nightlight": _act_display_toggle_nightlight,
    "display_set_nightlight_temp": _act_display_set_nightlight_temp,
}
