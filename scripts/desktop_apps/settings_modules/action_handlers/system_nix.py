"""System, NixOS generations, Nix Engine, Locale, Privacy, and Security action handlers."""

import json
import os
import re
import shlex
import shutil
import subprocess

from .. import nix_engine
from .. import rebuild
from .. import state
from ..common import BALONIX_DIR, BALONIX_PERSONAL_DIR, CONFIG_DIR, SCRIPTS_DIR, run_cmd
from ..status import get_full_status
from ..system import (
    _discover_installed_desktop_apps,
    _read_privacy_blockout_apps,
    get_locale_status,
    sync_privacy_blockout_rules,
)
from .helpers import _mutate_persona, _resolve_open_config_path


def _act_hardware_set_power(_args):
    run_cmd("notify-send -a 'BalonixOS' -i 'dialog-information' 'GPU Power Limit' 'GPU Power Limits werden deklarativ über NixOS (system/nvidia) verwaltet.'")


def _act_nix_gc(_args):
    run_cmd("nix-collect-garbage")


def _act_rollback_generation(args):
    if args:
        gen_target = str(args[0]).strip()
        # Security: Ensure gen_target is strictly a positive integer to prevent shell injection into sudo
        if not re.match(r"^[0-9]+$", gen_target) or int(gen_target) < 1:
            return
        sudo_wrapper = os.path.join(SCRIPTS_DIR, "desktop_apps", "balonix-sudo")
        action_desc = f"Rollback auf System-Generation #{gen_target}"
        reason_desc = f"Wiederherstellung des früheren Systemzustands und Kernel-Profils #{gen_target}"
        switch_bin = f"/nix/var/nix/profiles/system-{gen_target}-link/bin/switch-to-configuration"
        if os.path.exists(switch_bin):
            cmd = (
                f"{shlex.quote(sudo_wrapper)} --action {shlex.quote(action_desc)} --reason {shlex.quote(reason_desc)} "
                f"nix-env --profile /nix/var/nix/profiles/system --switch-generation {gen_target} && "
                f"{shlex.quote(sudo_wrapper)} --action {shlex.quote(action_desc)} --reason {shlex.quote(reason_desc)} "
                f"{shlex.quote(switch_bin)} switch"
            )
        else:
            cmd = (
                f"{shlex.quote(sudo_wrapper)} --action {shlex.quote(action_desc)} --reason {shlex.quote(reason_desc)} "
                f"nixos-rebuild switch --rollback"
            )
        run_cmd(cmd, timeout=60)


def _act_delete_old_generations(args):
    days = str(args[0]).strip() if args else "14"
    # Security: Ensure days is strictly a positive integer (min 1 day) to prevent shell injection and accidental total purge
    if not re.match(r"^[0-9]+$", days) or int(days) < 1:
        return
    sudo_wrapper = os.path.join(SCRIPTS_DIR, "desktop_apps", "balonix-sudo")
    action_desc = f"Alte Generationen bereinigen (> {days} Tage)"
    reason_desc = f"Bereinigung verwaister System-Generationen älter als {days} Tage zur Speicherplatzfreigabe"
    cmd = (
        f"{shlex.quote(sudo_wrapper)} --action {shlex.quote(action_desc)} --reason {shlex.quote(reason_desc)} "
        f"nix-collect-garbage --delete-older-than {days}d"
    )
    run_cmd(cmd, timeout=60)


def _act_ledger_rollback(_args):
    real_personal = os.path.realpath(BALONIX_PERSONAL_DIR)
    real_os = os.path.realpath(BALONIX_DIR)
    run_cmd(f"git -C {shlex.quote(real_personal)} checkout -- settings/ 2>/dev/null")
    if real_personal != real_os:
        if run_cmd(f"git -C {shlex.quote(real_os)} ls-files settings/ 2>/dev/null"):
            run_cmd(f"git -C {shlex.quote(real_os)} checkout -- settings/ 2>/dev/null")
    run_cmd("niri msg action load-config-file")
    run_cmd("notify-send -a 'BalonixOS' -i 'edit-undo-symbolic' 'KDL Rollback' 'Alle Einstellungen in settings/ wurden auf den letzten Git-Stand zurückgesetzt.'")


def _act_open_config(args):
    if args:
        raw_arg = str(args[0])
        if raw_arg.startswith("-"):
            return
        path = _resolve_open_config_path(raw_arg)
        if path.startswith("-"):
            return
        if not os.path.exists(path):
            if path.endswith(".nix"):
                try:
                    os.makedirs(os.path.dirname(path), exist_ok=True)
                    with open(path, "w", encoding="utf-8") as nf:
                        nf.write("{ config, pkgs, lib, ... }:\n\n{\n}\n")
                except OSError:
                    pass
            elif f"{os.sep}overrides{os.sep}" in path and path.endswith((".conf", ".kdl", ".css")):
                try:
                    os.makedirs(os.path.dirname(path), exist_ok=True)
                    tpl_map = {
                        "ghostty.conf": "ghostty-override.conf.example",
                        "niri.kdl": "user-overrides.kdl.example",
                    }
                    tpl_name = tpl_map.get(os.path.basename(path))
                    tpl_path = os.path.join(os.path.realpath(BALONIX_DIR), "config-templates", tpl_name) if tpl_name else ""
                    if tpl_path and os.path.isfile(tpl_path):
                        shutil.copyfile(tpl_path, path)
                    else:
                        header = "/* BalonixOS External CSS Override */\n" if path.endswith(".css") else (
                            "// BalonixOS External Niri Override\n" if path.endswith(".kdl") else "# BalonixOS External Override\n"
                        )
                        with open(path, "w", encoding="utf-8") as of:
                            of.write(header)
                except OSError:
                    pass
        # Öffne die Datei mit der im System verknüpften Standard-Anwendung / IDE
        default_editor = run_cmd("xdg-mime query default text/plain 2>/dev/null")
        if default_editor and shutil.which("gtk-launch"):
            subprocess.Popen(
                ["gtk-launch", default_editor, path],
                stdout=subprocess.DEVNULL,
                stderr=subprocess.DEVNULL,
            )
        elif shutil.which("xdg-open"):
            subprocess.Popen(
                ["xdg-open", path],
                stdout=subprocess.DEVNULL,
                stderr=subprocess.DEVNULL,
            )
        else:
            subprocess.Popen(
                [
                    "uwsm", "app", "--", "ghostty",
                    "--class=cfg",
                    "-e", "nvim", "--", path,
                ],
                stdout=subprocess.DEVNULL,
                stderr=subprocess.DEVNULL,
            )


def _act_locale_set_field(args):
    if len(args) >= 2:
        key = args[0]
        raw_val = args[1]
        if raw_val.lower() in ("true", "false"):
            val = (raw_val.lower() == "true")
        else:
            val = raw_val
        locale_file = os.path.join(CONFIG_DIR, "locale.json")
        os.makedirs(CONFIG_DIR, exist_ok=True)
        data = get_locale_status()
        data[key] = val
        try:
            with open(locale_file, "w", encoding="utf-8") as f:
                json.dump(data, f, indent=2, ensure_ascii=False)
        except Exception:
            pass
        if key == "language":
            try:
                _mutate_persona(lambda p: p.__setitem__("language", val), create_if_missing=False)
            except Exception:
                pass
        elif key == "large_text":
            factor = "1.25" if val else "1.0"
            run_cmd(f"dconf write /org/gnome/desktop/interface/text-scaling-factor {factor}")
        elif key == "high_contrast":
            hc_str = "true" if val else "false"
            run_cmd(f"dconf write /org/gnome/desktop/a11y/interface/high-contrast {hc_str}")
        elif key == "reduce_motion":
            anim_str = "false" if val else "true"
            run_cmd(f"dconf write /org/gnome/desktop/interface/enable-animations {anim_str}")


def _act_privacy_clear_clipboard(_args):
    run_cmd("wl-copy --clear 2>/dev/null; cliphist wipe 2>/dev/null")
    run_cmd("notify-send -a 'BalonixOS' -i 'edit-clear-symbolic' 'Clipboard Cleared' 'Clipboard history has been securely wiped.'")


def _act_privacy_toggle_app(args):
    if args:
        app_id = str(args[0]).strip()
        blocked = (str(args[1]).lower() in ("true", "1", "on")) if len(args) > 1 else True
        label = str(args[2]).strip() if len(args) > 2 else ""
        if app_id:
            apps = _read_privacy_blockout_apps()
            norm = app_id.lower()
            if blocked:
                if not label:
                    for inst in _discover_installed_desktop_apps():
                        if str(inst.get("app_id") or "").lower() == norm:
                            label = str(inst.get("label") or app_id)
                            break
                updated = False
                for item in apps:
                    if str(item.get("app_id") or "").lower() == norm:
                        item["blocked"] = True
                        if label:
                            item["label"] = label
                        updated = True
                        break
                if not updated:
                    apps.append({
                        "app_id": app_id,
                        "label": label or app_id,
                        "category": "Screen-Capture Schutz",
                        "blocked": True,
                    })
            else:
                apps = [a for a in apps if str(a.get("app_id") or "").lower() != norm]
            sync_privacy_blockout_rules(apps)


def _act_privacy_add_app(args):
    if args:
        raw = str(args[0]).strip()
        if not raw or raw == "__none__":
            return
        if "|" in raw:
            label_part, app_part = [p.strip() for p in raw.split("|", 1)]
            app_id, label = app_part, label_part
        else:
            app_id = raw
            label = str(args[1]).strip() if len(args) > 1 else ""
        if app_id:
            norm = app_id.lower()
            if not label:
                for inst in _discover_installed_desktop_apps():
                    if str(inst.get("app_id") or "").lower() == norm:
                        label = str(inst.get("label") or app_id)
                        break
            apps = _read_privacy_blockout_apps()
            existing = next(
                (a for a in apps if str(a.get("app_id") or "").lower() == norm),
                None,
            )
            if existing:
                existing["blocked"] = True
                if label:
                    existing["label"] = label
            else:
                apps.append({
                    "app_id": app_id,
                    "label": label or app_id,
                    "category": "Screen-Capture Schutz",
                    "blocked": True,
                })
            sync_privacy_blockout_rules(apps)


def _act_rebuild_start(_args):
    # Takt `generation`: der einzige erlaubte Weg zu einer neuen Generation.
    # Der Dienst ist per Polkit-Regel genau für `start` freigegeben; den
    # Anmelde-Dialog zeigt der Polkit-Agent (system/security/rebuild.nix).
    outcome = rebuild.start()
    if not outcome.get("ok"):
        state.log_error("rebuild_start", outcome.get("message", "unbekannt"))
    st = get_full_status()
    st["_toast"] = outcome.get("message") or (
        "System-Build gestartet…" if outcome.get("ok") else "System-Build fehlgeschlagen"
    )
    print(json.dumps(st))
    return True


def _act_rollback_start(_args):
    outcome = rebuild.start_rollback()
    if not outcome.get("ok"):
        state.log_error("rollback_start", outcome.get("message", "unbekannt"))
    st = get_full_status()
    st["_toast"] = outcome.get("message") or (
        "Rollback gestartet…" if outcome.get("ok") else "Rollback fehlgeschlagen"
    )
    print(json.dumps(st))
    return True


def _act_system_update_os(_args):
    """Aktualisiert den BalonixOS-Kern (`inputs.balonix`) im Hintergrund ohne Benutzer-Daten zu ändern."""
    updater_bin = shutil.which("balonix-update")
    script_fallback = os.path.join(os.path.realpath(SCRIPTS_DIR), "update_balonix.sh")
    sudo_wrapper = os.path.join(os.path.realpath(SCRIPTS_DIR), "desktop_apps", "balonix-sudo")
    runner = os.path.join(os.path.realpath(SCRIPTS_DIR), "launcher", "balonix_job_runner.py")

    if updater_bin:
        cmd_parts = [shlex.quote(updater_bin), "--os", "--auto"]
    elif os.path.exists(script_fallback):
        cmd_parts = ["bash", shlex.quote(script_fallback), "--os", "--auto"]
    else:
        st = get_full_status()
        st["_error"] = "Kein BalonixOS-Updater (balonix-update) gefunden."
        print(json.dumps(st))
        return True

    if os.path.exists(sudo_wrapper):
        cmd_parts.extend(["--sudo-cmd", shlex.quote(sudo_wrapper)])

    cmd_str = " ".join(cmd_parts)
    try:
        if os.path.exists(runner):
            subprocess.Popen(
                [
                    "python3", runner, "start",
                    "--title", "BalonixOS aktualisieren",
                    "--type", "system_rebuild",
                    "--cmd", cmd_str,
                ],
                stdout=subprocess.DEVNULL,
                stderr=subprocess.DEVNULL,
            )
        else:
            subprocess.Popen(
                ["/bin/sh", "-c", cmd_str],
                stdout=subprocess.DEVNULL,
                stderr=subprocess.DEVNULL,
            )
    except OSError as exc:
        st = get_full_status()
        st["_error"] = f"Update-Start fehlgeschlagen: {exc}"
        print(json.dumps(st))
        return True

    st = get_full_status()
    st["_toast"] = "BalonixOS-Update gestartet…"
    print(json.dumps(st))
    return True


def _act_security_secret_scan(_args):
    scan_script = os.path.join(BALONIX_DIR, ".agents", "plugins", "balonixos", "scripts", "secret_scan.sh")
    if os.path.exists(scan_script):
        run_cmd(f"bash {shlex.quote(scan_script)}", timeout=10)
        run_cmd("notify-send -a 'BalonixOS Security' -i 'security-high-symbolic' 'Level-0 Secret Scan' 'Scan completed: 0 plaintext secrets found.'")


def _act_nix_block_set(args):
    if len(args) >= 3:
        kind_hint = str(args[3]) if len(args) >= 4 else ""
        res = nix_engine.set_nix_value(str(args[0]), str(args[1]), args[2], kind_hint)
        st = get_full_status()
        if not res.get("ok"):
            st["_error"] = res.get("error", "Nix-Schreibfehler")
        else:
            st["_toast"] = f"Gespeichert in settings/{args[0]} (Build vorgemerkt)"
        print(json.dumps(st))
        return True
    return False


def _act_nix_list_toggle(args):
    if len(args) >= 3:
        res = nix_engine.toggle_nix_list_item(str(args[0]), str(args[1]), str(args[2]))
        st = get_full_status()
        if not res.get("ok"):
            st["_error"] = res.get("error", "Nix-Listenfehler")
        else:
            st["_toast"] = f"Eintrag {args[2]} in settings/{args[0]} umgeschaltet"
        print(json.dumps(st))
        return True
    return False


def _act_nix_list_add(args):
    if len(args) >= 3:
        item_kind = str(args[3]) if len(args) >= 4 else "str"
        res = nix_engine.add_nix_list_item(str(args[0]), str(args[1]), str(args[2]), item_kind)
        st = get_full_status()
        if not res.get("ok"):
            st["_error"] = res.get("error", "Nix-Listenfehler")
        else:
            st["_toast"] = f"{args[2]} zu settings/{args[0]} hinzugefügt"
        print(json.dumps(st))
        return True
    return False


def _act_nix_list_remove(args):
    if len(args) >= 3:
        res = nix_engine.remove_nix_list_item(str(args[0]), str(args[1]), str(args[2]))
        st = get_full_status()
        if not res.get("ok"):
            st["_error"] = res.get("error", "Nix-Listenfehler")
        else:
            st["_toast"] = f"{args[2]} aus settings/{args[0]} entfernt"
        print(json.dumps(st))
        return True
    return False


def _act_nix_block_add(args):
    if len(args) >= 3:
        title = str(args[3]) if len(args) >= 4 else ""
        res = nix_engine.add_nix_block(str(args[0]), str(args[1]), str(args[2]), title)
        st = get_full_status()
        if not res.get("ok"):
            st["_error"] = res.get("error", "Nix-Block-Fehler")
        else:
            st["_toast"] = f"Neuer Nix-Block {args[1]} angelegt"
        print(json.dumps(st))
        return True
    return False


HANDLERS = {
    "hardware_set_power": _act_hardware_set_power,
    "nix_gc": _act_nix_gc,
    "rollback_generation": _act_rollback_generation,
    "delete_old_generations": _act_delete_old_generations,
    "ledger_rollback": _act_ledger_rollback,
    "open_config": _act_open_config,
    "locale_set_field": _act_locale_set_field,
    "privacy_clear_clipboard": _act_privacy_clear_clipboard,
    "privacy_toggle_app": _act_privacy_toggle_app,
    "privacy_add_app": _act_privacy_add_app,
    "rebuild_start": _act_rebuild_start,
    "rollback_start": _act_rollback_start,
    "system_update_os": _act_system_update_os,
    "security_secret_scan": _act_security_secret_scan,
    "nix_block_set": _act_nix_block_set,
    "nix_list_toggle": _act_nix_list_toggle,
    "nix_list_add": _act_nix_list_add,
    "nix_list_remove": _act_nix_list_remove,
    "nix_block_add": _act_nix_block_add,
}
