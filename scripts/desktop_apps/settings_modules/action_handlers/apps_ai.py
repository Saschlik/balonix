"""Applications, Balo AI, MCP, Calendar/Notes, DND, and Session Restore action handlers."""

import json
import os
import re
import shlex
import shutil
import subprocess

from ..apps_ai import search_nix_packages
from ..common import (
    BALONIX_DIR, CALENDAR_EVENTS_FILE, CONFIG_DIR, FLAKE_TARGET_DIR,
    SCRIPTS_DIR, resolve_orchestrator, run_cmd,
)
from ..system import set_session_restore_enabled
from .helpers import _ensure_writable_mimeapps, _mutate_persona


def _act_session_restore_toggle(args):
    if args:
        val = str(args[0]).strip().lower() in ["true", "1", "yes"]
        set_session_restore_enabled(val)


def _act_test_session_restore(_args):
    script = os.path.join(SCRIPTS_DIR, "desktop_apps", "balonix_session_restore.py")
    subprocess.Popen(
        ["python3", script, "--test"],
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )


def _act_apps_set_default_browser(args):
    if args:
        desktop_id = re.sub(r"[^a-zA-Z0-9_.\-]", "", args[0])
        if desktop_id.endswith(".desktop"):
            _ensure_writable_mimeapps()
            run_cmd(["xdg-settings", "set", "default-web-browser", desktop_id])
            run_cmd(["xdg-mime", "default", desktop_id, "x-scheme-handler/http", "x-scheme-handler/https", "text/html"])


def _act_apps_set_default_file_manager(args):
    if args:
        desktop_id = re.sub(r"[^a-zA-Z0-9_.\-]", "", args[0])
        if desktop_id.endswith(".desktop"):
            _ensure_writable_mimeapps()
            run_cmd(["xdg-mime", "default", desktop_id, "inode/directory"])


def _act_apps_set_default_editor(args):
    if args:
        desktop_id = re.sub(r"[^a-zA-Z0-9_.\-]", "", args[0])
        if desktop_id.endswith(".desktop"):
            _ensure_writable_mimeapps()
            run_cmd([
                "xdg-mime", "default", desktop_id,
                "text/plain", "text/x-nix", "application/x-nix",
                "text/markdown", "application/json",
            ])


def _act_apps_nix_search(args):
    if args:
        search_nix_packages(args[0])


def _act_apps_nix_install(args):
    if args:
        pkg_name = args[0].strip()
        if not re.match(r"^[a-zA-Z0-9_.\-]+$", pkg_name) or pkg_name.startswith("-"):
            return
        runner = os.path.join(SCRIPTS_DIR, "launcher", "balonix_job_runner.py")
        if os.path.exists(runner) and pkg_name:
            intent = {
                "version": "1",
                "skill": "InstallApplications",
                "params": {
                    "apps": [pkg_name],
                    "scope": "user",
                },
            }
            intent_json = json.dumps(intent)
            subprocess.run([
                "python3", runner, "start",
                "--title", f"Installiere {pkg_name}",
                "--type", "package_install",
                "--harness-intent", intent_json,
            ], capture_output=True, text=True, timeout=5)


def _act_apps_nix_uninstall(args):
    if args:
        pkg_name = args[0].strip()
        if not re.match(r"^[a-zA-Z0-9_.\-]+$", pkg_name) or pkg_name.startswith("-"):
            return
        runner = os.path.join(SCRIPTS_DIR, "launcher", "balonix_job_runner.py")
        if os.path.exists(runner) and pkg_name:
            intent = {
                "version": "1",
                "skill": "UninstallApplications",
                "params": {
                    "apps": [pkg_name],
                    "scope": "user",
                },
            }
            intent_json = json.dumps(intent)
            subprocess.run([
                "python3", runner, "start",
                "--title", f"Deinstalliere {pkg_name}",
                "--type", "package_uninstall",
                "--harness-intent", intent_json,
            ], capture_output=True, text=True, timeout=5)


def _act_apps_nix_rebuild(_args):
    runner = os.path.join(SCRIPTS_DIR, "launcher", "balonix_job_runner.py")
    sudo_wrapper = os.path.join(SCRIPTS_DIR, "desktop_apps", "balonix-sudo")
    flake_dir = os.path.realpath(FLAKE_TARGET_DIR)
    cmd_str = (
        f"{shlex.quote(sudo_wrapper)} --action 'System-Aktivierung' "
        f"--reason 'Neue NixOS-Generation mit deklarierten Anwendungen aktivieren' "
        f"nixos-rebuild test --flake {shlex.quote(flake_dir)}#desktop"
    )
    if os.path.exists(runner):
        subprocess.run([
            "python3", runner, "start",
            "--title", "System-Aktivierung (Rebuild Test)",
            "--type", "system_rebuild",
            "--cmd", cmd_str,
        ], capture_output=True, text=True, timeout=5)
    else:
        run_cmd(cmd_str)


def _act_dnd_toggle_calendar_auto(_args):
    os.makedirs(CONFIG_DIR, exist_ok=True)
    current_data = {}
    if os.path.exists(CALENDAR_EVENTS_FILE):
        try:
            with open(CALENDAR_EVENTS_FILE, "r", encoding="utf-8") as f:
                current_data = json.load(f)
        except Exception:
            current_data = {}
    if not isinstance(current_data, dict):
        current_data = {"events": current_data}
    if "settings" not in current_data or not isinstance(current_data["settings"], dict):
        current_data["settings"] = {}
    cur_val = current_data["settings"].get("dndAutomationEnabled", True)
    current_data["settings"]["dndAutomationEnabled"] = not cur_val
    try:
        with open(CALENDAR_EVENTS_FILE, "w", encoding="utf-8") as f:
            json.dump(current_data, f, indent=2, ensure_ascii=False)
    except Exception:
        pass


def _act_calendar_sync_now(_args):
    sync_script = os.path.join(SCRIPTS_DIR, "calendar", "sync_calendar.py")
    if os.path.exists(sync_script):
        run_cmd(f"python3 {sync_script} sync", timeout=12)


def _act_notes_sync_now(_args):
    try:
        from balo_engine.domains.calendar_notes import CalendarNotesDomain
        CalendarNotesDomain.sync_notes_vault()
    except Exception:
        pass


def _act_calendar_add_source(args):
    if len(args) >= 2:
        name, url = args[0], args[1]
        color = args[2] if len(args) > 2 else "primary"
        provider = args[3] if len(args) > 3 else "ical"
        user = args[4] if len(args) > 4 else ""
        token = args[5] if len(args) > 5 else ""
        try:
            from balo_engine.domains.calendar_notes import CalendarNotesDomain
            CalendarNotesDomain.connect_sync_source(provider, name, url, color, user, token)
        except Exception:
            sync_script = os.path.join(SCRIPTS_DIR, "calendar", "sync_calendar.py")
            if os.path.exists(sync_script):
                run_cmd(f"python3 {sync_script} add {shlex.quote(name)} {shlex.quote(url)} {shlex.quote(color)}")


def _act_calendar_remove_source(args):
    if args:
        sid = args[0]
        try:
            from balo_engine.domains.calendar_notes import CalendarNotesDomain
            CalendarNotesDomain.remove_sync_source(sid)
        except Exception:
            sync_script = os.path.join(SCRIPTS_DIR, "calendar", "sync_calendar.py")
            if os.path.exists(sync_script):
                run_cmd(f"python3 {sync_script} remove {shlex.quote(sid)}")


def _act_open_balonix_space(args):
    view_mode = args[0] if args else "calendar"
    space_script = os.path.join(SCRIPTS_DIR, "desktop_apps", "balonix-space")
    if os.path.exists(space_script):
        subprocess.Popen(["setsid", "python3", space_script, view_mode], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


def _act_open_onboarding(_args):
    onb_bin = shutil.which("balonix-onboarding")
    live_main = os.path.join(BALONIX_DIR, "experience", "onboarding", "main.py")
    if onb_bin:
        cmd = ["uwsm", "app", "--", onb_bin] if shutil.which("uwsm") else [onb_bin]
        subprocess.Popen(cmd, start_new_session=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    elif os.path.exists(live_main):
        subprocess.Popen(["python3", live_main], start_new_session=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


def _act_open_nix_shelf(args):
    tab = str(args[0]).strip().lower() if args else "discover"
    if tab not in ("discover", "categories", "search", "installed"):
        tab = "discover"
    shelf_bin = shutil.which("nix-shelf")
    local_bin = os.path.expanduser("~/nix-shelf/bin/nix-shelf")
    extra_arg = [f"--tab={tab}"] if tab != "discover" else []
    if shelf_bin:
        cmd = ["uwsm", "app", "--", shelf_bin, *extra_arg] if shutil.which("uwsm") else [shelf_bin, *extra_arg]
        subprocess.Popen(cmd, start_new_session=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    elif os.path.isfile(local_bin) and os.access(local_bin, os.X_OK):
        subprocess.Popen([local_bin, *extra_arg], start_new_session=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    elif shutil.which("nix"):
        subprocess.Popen(
            ["nix", "run", "github:Saschlik/nix-shelf", "--", *extra_arg],
            start_new_session=True,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )


def _act_ai_set_persona_field(args):
    if len(args) >= 2:
        field_key = args[0]
        field_val = args[1]
        try:
            _mutate_persona(lambda p: p.__setitem__(field_key, field_val))
        except Exception:
            pass


def _act_ai_toggle_talent(args):
    if args:
        talent_key = args[0]
        explicit_val = args[1].lower() in ("true", "1", "on") if len(args) > 1 else None

        def _toggle_talent(p_data):
            talents = p_data.setdefault("talents", {"search": True, "niri": True, "execute": True, "declare": True, "mcp": True})
            if explicit_val is None:
                talents[talent_key] = not talents.get(talent_key, True)
            else:
                talents[talent_key] = explicit_val

        try:
            _mutate_persona(_toggle_talent)
        except Exception:
            pass


def _act_ai_set_stt_field(args):
    if len(args) >= 2:
        field_key = args[0]
        field_val = args[1]
        if isinstance(field_val, str):
            if field_val.lower() == "true":
                field_val = True
            elif field_val.lower() == "false":
                field_val = False

        def _set_stt(p_data):
            stt_data = p_data.setdefault("stt", {"enabled": True, "model": "small", "language": "auto", "auto_pause_media": True})
            stt_data[field_key] = field_val

        try:
            _mutate_persona(_set_stt)
        except Exception:
            pass


def _act_ai_set_tts_field(args):
    if len(args) >= 2:
        field_key = args[0]
        field_val = args[1]
        if isinstance(field_val, str):
            if field_val.lower() == "true":
                field_val = True
            elif field_val.lower() == "false":
                field_val = False
            elif field_key == "speed":
                try:
                    field_val = round(max(0.7, min(1.6, float(field_val))), 2)
                except ValueError:
                    field_val = 1.0

        def _set_tts(p_data):
            tts_data = p_data.setdefault(
                "tts",
                {
                    "enabled": True,
                    "voice": "de_DE-thorsten-medium",
                    "speed": 1.0,
                    "auto_speak_on_voice": True,
                    "auto_pause_media": False,
                },
            )
            tts_data[field_key] = field_val

        try:
            _mutate_persona(_set_tts)
        except Exception:
            pass


def _act_ai_tts_test(_args):
    voice_bin = shutil.which("balonix-voice")
    orch_bin = shutil.which("balonixos-orchestrator")
    sample = "Hallo, hier spricht Balo mit der lokalen deutschen Piper-Stimme. Komplett offline und ohne Grafikspeicher."
    cmd = (
        [voice_bin, "speak", sample]
        if voice_bin
        else ([orch_bin, "voice", "speak", sample] if orch_bin else None)
    )
    if cmd:
        try:
            subprocess.Popen(
                cmd,
                stdout=subprocess.DEVNULL,
                stderr=subprocess.DEVNULL,
                start_new_session=True,
            )
        except Exception:
            pass


def _act_ai_tts_stop(_args):
    voice_bin = shutil.which("balonix-voice")
    orch_bin = shutil.which("balonixos-orchestrator")
    cmd = (
        [voice_bin, "stop"]
        if voice_bin
        else ([orch_bin, "voice", "stop"] if orch_bin else None)
    )
    if cmd:
        try:
            subprocess.Popen(
                cmd,
                stdout=subprocess.DEVNULL,
                stderr=subprocess.DEVNULL,
                start_new_session=True,
            )
        except Exception:
            pass


def _act_ai_add_index_folder(args):
    if args:
        folder_path = args[0].strip()
        norm = os.path.expanduser(folder_path).lower()
        if any(s in norm for s in ["level0-secrets", "agenix", ".ssh", ".gnupg", ".aws", "/etc"]):
            return

        def _add_folder(p_data):
            folders = p_data.setdefault("indexed_folders", ["~/Notizen", "~/Dokumente", "~/Projekte", "~/balonixOS/docs"])
            if folder_path and folder_path not in folders:
                folders.append(folder_path)

        try:
            _mutate_persona(_add_folder)
        except Exception:
            pass


def _act_ai_remove_index_folder(args):
    if args:
        folder_path = args[0].strip()

        def _remove_folder(p_data):
            folders = p_data.get("indexed_folders", [])
            p_data["indexed_folders"] = [f for f in folders if f != folder_path]

        try:
            _mutate_persona(_remove_folder)
        except Exception:
            pass


def _act_ai_reindex_now(_args):
    try:
        from balo_engine.domains.calendar_notes import CalendarNotesDomain
        CalendarNotesDomain.sync_notes_vault()
    except Exception:
        pass
    idx_bin = shutil.which("balo-indexer")
    if idx_bin:
        subprocess.Popen([idx_bin, "--once"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    run_cmd("notify-send -a 'Balo Wissen' -i 'system-search-symbolic' 'Wissens-Index aktualisiert' 'Dokumente, Kalender und ~/Notizen wurden neu indiziert.'")


def _act_mcp_toggle_server(args):
    if args:
        srv_id = args[0]
        en_val = (args[1].lower() in ("true", "1", "on")) if len(args) > 1 else None
        try:
            from balo_engine.mcp_hub import MCPHub
            MCPHub.toggle_server(srv_id, enabled=en_val)
        except Exception:
            pass


def _act_mcp_add_server(args):
    if len(args) >= 2:
        srv_id = args[0]
        srv_name = args[1]
        transport = args[2] if len(args) > 2 else "stdio"
        cmd_str = args[3] if len(args) > 3 else ""
        endpoint = args[4] if len(args) > 4 else ""
        desc = args[5] if len(args) > 5 else ""
        sandboxed = (args[6].lower() in ("true", "1", "on")) if len(args) > 6 else True
        allow_net = (args[7].lower() in ("true", "1", "on")) if len(args) > 7 else True
        cmd_parts = shlex.split(cmd_str) if cmd_str.strip() else []
        bin_cmd = cmd_parts[0] if cmd_parts else ""
        bin_args = cmd_parts[1:] if len(cmd_parts) > 1 else []
        try:
            from balo_engine.mcp_hub import MCPHub
            MCPHub.add_or_update_server(
                server_id=srv_id,
                name=srv_name,
                transport=transport,
                command=bin_cmd,
                args=bin_args,
                endpoint=endpoint,
                description=desc,
                sandboxed=sandboxed,
                allow_network=allow_net,
            )
        except Exception:
            pass


def _act_mcp_remove_server(args):
    if args:
        try:
            from balo_engine.mcp_hub import MCPHub
            MCPHub.remove_server(args[0])
        except Exception:
            pass


def _act_notify_test(_args):
    run_cmd("notify-send -a 'BalonixOS Systemsteuerung' -i 'dialog-information' 'System-Test' 'Das Benachrichtigungs- und Kontrollzentrum funktioniert einwandfrei!'")


def _act_clear_agent_history(_args):
    h_file = os.path.expanduser("~/.local/state/balonix/agent_history.json")
    try:
        if os.path.exists(h_file):
            os.remove(h_file)
    except Exception:
        pass


def _act_cancel_agent_task(_args):
    runner = os.path.join(SCRIPTS_DIR, "launcher", "balonix_job_runner.py")
    if os.path.exists(runner):
        run_cmd(f"python3 {runner} cancel")


def _act_ai_set_harness_config(args):
    if len(args) >= 2:
        cfg_key = str(args[0]).strip()
        cfg_val = str(args[1]).strip()
        orch = resolve_orchestrator()
        if orch and cfg_key:
            run_cmd([orch, "harness", "config-set", cfg_key, cfg_val], timeout=4)


def _act_ai_undo_last(_args):
    orch = resolve_orchestrator()
    if orch:
        out = run_cmd([orch, "harness", "undo"], timeout=6)
        msg = ""
        if out:
            try:
                res = json.loads(out)
                msg = res.get("message") or res.get("error") or ""
            except Exception:
                msg = out
        if msg:
            run_cmd(["notify-send", "-a", "Balo Undo", "-i", "edit-undo-symbolic", "BalonixOS Undo", msg])


HANDLERS = {
    "session_restore_toggle": _act_session_restore_toggle,
    "test_session_restore": _act_test_session_restore,
    "apps_set_default_browser": _act_apps_set_default_browser,
    "apps_set_default_file_manager": _act_apps_set_default_file_manager,
    "apps_set_default_editor": _act_apps_set_default_editor,
    "apps_nix_search": _act_apps_nix_search,
    "apps_nix_install": _act_apps_nix_install,
    "apps_nix_uninstall": _act_apps_nix_uninstall,
    "apps_nix_rebuild": _act_apps_nix_rebuild,
    "dnd_toggle_calendar_auto": _act_dnd_toggle_calendar_auto,
    "calendar_sync_now": _act_calendar_sync_now,
    "notes_sync_now": _act_notes_sync_now,
    "calendar_add_source": _act_calendar_add_source,
    "calendar_remove_source": _act_calendar_remove_source,
    "open_balonix_space": _act_open_balonix_space,
    "open_onboarding": _act_open_onboarding,
    "open_nix_shelf": _act_open_nix_shelf,
    "ai_set_persona_field": _act_ai_set_persona_field,
    "ai_toggle_talent": _act_ai_toggle_talent,
    "ai_set_stt_field": _act_ai_set_stt_field,
    "ai_set_tts_field": _act_ai_set_tts_field,
    "ai_tts_test": _act_ai_tts_test,
    "ai_tts_stop": _act_ai_tts_stop,
    "ai_add_index_folder": _act_ai_add_index_folder,
    "ai_remove_index_folder": _act_ai_remove_index_folder,
    "ai_reindex_now": _act_ai_reindex_now,
    "mcp_toggle_server": _act_mcp_toggle_server,
    "mcp_add_server": _act_mcp_add_server,
    "mcp_remove_server": _act_mcp_remove_server,
    "notify_test": _act_notify_test,
    "clear_agent_history": _act_clear_agent_history,
    "cancel_agent_task": _act_cancel_agent_task,
    "ai_set_harness_config": _act_ai_set_harness_config,
    "ai_undo_last": _act_ai_undo_last,
}
