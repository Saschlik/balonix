#!/usr/bin/env python3
"""
BalonixOS Settings Backend — System, Security, Hardware, Generations & Identity Domain.
"""

import sys
import os
import re
import glob
import json
import shlex
import shutil
import datetime
from .common import (
    BALONIX_DIR, BALONIX_PERSONAL_DIR, CONFIG_DIR, SESSION_RESTORE_FILE,
    SystemInfoDomain, resolve_orchestrator, run_cmd, unique_paths
)


def _parse_sbctl_status_json(raw: str):
    """Parse `sbctl status --json` output into `(state, enabled)` or None."""
    if not raw:
        return None
    try:
        data = json.loads(raw)
    except Exception:
        return None
    if not isinstance(data, dict):
        return None
    # sbctl >= 0.14 emits `secure_boot` (older schemas sometimes used `enabled`).
    if data.get("secure_boot") or data.get("enabled"):
        return "enabled", True
    if data.get("setup_mode"):
        return "setup", False
    if data.get("installed"):
        return "disabled", False
    return None


def _read_efivar_secure_boot(efivars_dir: str = "/sys/firmware/efi/efivars"):
    """Read kernel EFI variables (`SecureBoot-*` / `SetupMode-*`) as a zero-subprocess fallback."""
    sb_paths = sorted(glob.glob(os.path.join(efivars_dir, "SecureBoot-*")))
    if not sb_paths:
        return None
    try:
        with open(sb_paths[0], "rb") as fh:
            raw = fh.read()
    except OSError:
        return None
    if len(raw) < 5:
        return None
    if raw[4] == 1:
        return "enabled", True
    if raw[4] == 0:
        sm_paths = sorted(glob.glob(os.path.join(efivars_dir, "SetupMode-*")))
        if sm_paths:
            try:
                with open(sm_paths[0], "rb") as fh:
                    sm = fh.read()
                if len(sm) >= 5 and sm[4] == 1:
                    return "setup", False
            except OSError:
                pass
        return "disabled", False
    return None


def _read_secure_boot_status():
    """Determine Secure Boot state from sbctl, bootctl, or kernel EFI variables."""
    parsed = _parse_sbctl_status_json(run_cmd("sbctl status --json 2>/dev/null"))
    if parsed is not None:
        return parsed

    text = run_cmd("bootctl status 2>/dev/null")
    for line in text.splitlines():
        if "Secure Boot:" in line:
            low = line.lower()
            if "enabled" in low:
                return "enabled", True
            if "setup" in low:
                return "setup", False
            if "disabled" in low:
                return "disabled", False

    efivar_state = _read_efivar_secure_boot()
    if efivar_state is not None:
        return efivar_state
    return "unknown", False


def _is_apparmor_configured_for_next_boot(
    kernel_params_path: str = "/run/current-system/kernel-params",
) -> bool:
    """Check whether AppArmor is already enabled in the current NixOS generation's kernel cmdline."""
    try:
        with open(kernel_params_path, "r", encoding="utf-8") as fh:
            tokens = fh.read().split()
    except OSError:
        return False
    for tok in tokens:
        if tok == "apparmor=1":
            return True
        if tok.startswith("lsm=") and "apparmor" in tok[4:].split(","):
            return True
    return False


PRIVACY_STATE_PATH = os.path.expanduser("~/.local/share/balonix/state/privacy_blockout.json")
_INTERNAL_APP_IDS = {
    "org.balonix.settings2",
    "org.balonix.settings",
    "org.balonix.clipboard",
    "balonix-shell",
    "ags",
    "gjs",
}


def _discover_installed_desktop_apps():
    """Dynamically discover all real installed desktop applications (Zero Hardcoding)."""
    app_dirs = [
        os.path.expanduser("~/.local/share/applications"),
        os.path.expanduser("~/.nix-profile/share/applications"),
        "/run/current-system/sw/share/applications",
        "/var/lib/flatpak/exports/share/applications",
    ]
    found = []
    seen_ids = set()
    for app_dir in app_dirs:
        if not os.path.isdir(app_dir):
            continue
        try:
            entries = sorted(os.listdir(app_dir))
        except OSError:
            continue
        for entry in entries:
            if not entry.endswith(".desktop"):
                continue
            stem = entry[: -len(".desktop")]
            path = os.path.join(app_dir, entry)
            try:
                with open(path, "r", encoding="utf-8", errors="ignore") as fh:
                    text = fh.read()
            except OSError:
                continue
            in_main = False
            no_display = False
            app_type = "Application"
            name_de = ""
            name_default = ""
            wm_class = ""
            for raw_line in text.splitlines():
                line = raw_line.strip()
                if line.startswith("["):
                    in_main = (line == "[Desktop Entry]")
                    continue
                if not in_main or not line or line.startswith("#") or "=" not in line:
                    continue
                k, v = line.split("=", 1)
                k = k.strip()
                v = v.strip()
                if k in ("NoDisplay", "Hidden") and v.lower() == "true":
                    no_display = True
                elif k == "Type":
                    app_type = v
                elif k == "Name[de]" and not name_de:
                    name_de = v
                elif k == "Name" and not name_default:
                    name_default = v
                elif k == "StartupWMClass" and not wm_class:
                    wm_class = v
            if no_display or app_type != "Application":
                continue
            label = name_de or name_default or stem
            # Prefer reverse-DNS stem for native Wayland apps, else StartupWMClass if provided
            app_id = stem if "." in stem else (wm_class or stem)
            norm = app_id.lower()
            if not app_id or norm in _INTERNAL_APP_IDS or norm in seen_ids:
                continue
            seen_ids.add(norm)
            found.append({
                "app_id": app_id,
                "label": label,
                "desktop_id": entry,
                "wm_class": wm_class,
            })
    found.sort(key=lambda item: (item["label"].lower(), item["app_id"].lower()))
    return found


def _discover_open_niri_windows(installed_apps=None):
    """Query currently open Wayland windows from Niri IPC (`niri msg -j windows`)."""
    raw = run_cmd("niri msg -j windows 2>/dev/null", timeout=2)
    if not raw:
        return []
    try:
        windows = json.loads(raw)
    except Exception:
        return []
    if not isinstance(windows, list):
        return []

    label_lookup = {}
    for item in (installed_apps or []):
        aid = str(item.get("app_id") or "").lower()
        wmc = str(item.get("wm_class") or "").lower()
        stem = str(item.get("desktop_id") or "")[: -len(".desktop")].lower()
        lbl = str(item.get("label") or "")
        if aid and lbl:
            label_lookup[aid] = lbl
        if wmc and lbl:
            label_lookup[wmc] = lbl
        if stem and lbl:
            label_lookup[stem] = lbl

    open_list = []
    seen = set()
    for win in windows:
        if not isinstance(win, dict):
            continue
        app_id = str(win.get("app_id") or "").strip()
        if not app_id:
            continue
        norm = app_id.lower()
        if norm in _INTERNAL_APP_IDS or norm in seen:
            continue
        seen.add(norm)
        title = str(win.get("title") or "").strip()
        label = label_lookup.get(norm) or app_id
        open_list.append({
            "app_id": app_id,
            "label": label,
            "title": title,
        })
    return open_list


def _read_privacy_blockout_apps():
    """Load user-configured Privacy Block-Out apps from state file (never seeding fake apps)."""
    if os.path.exists(PRIVACY_STATE_PATH):
        try:
            with open(PRIVACY_STATE_PATH, "r", encoding="utf-8") as f:
                loaded = json.load(f)
            if isinstance(loaded, list):
                return [
                    a for a in loaded
                    if isinstance(a, dict) and str(a.get("app_id") or "").strip()
                ]
        except Exception:
            pass
    try:
        os.makedirs(os.path.dirname(PRIVACY_STATE_PATH), exist_ok=True)
        with open(PRIVACY_STATE_PATH, "w", encoding="utf-8") as f:
            json.dump([], f)
    except Exception:
        pass
    return []


def sync_privacy_blockout_rules(apps):
    """Persist Privacy Block-Out list and sync Niri `block-out-from \"screen-capture\"` rules."""
    clean_apps = []
    seen = set()
    for a in (apps or []):
        if not isinstance(a, dict):
            continue
        aid = str(a.get("app_id") or "").strip()
        if not aid or aid.lower() in seen:
            continue
        seen.add(aid.lower())
        clean_apps.append({
            "app_id": aid,
            "label": str(a.get("label") or aid).strip(),
            "category": str(a.get("category") or "Screen-Capture Schutz").strip(),
            "blocked": bool(a.get("blocked", True)),
        })

    try:
        os.makedirs(os.path.dirname(PRIVACY_STATE_PATH), exist_ok=True)
        with open(PRIVACY_STATE_PATH, "w", encoding="utf-8") as f:
            json.dump(clean_apps, f, indent=2, ensure_ascii=False)
    except Exception:
        pass

    rules_path = os.path.join(BALONIX_DIR, "configs", "niri", "source", "window-rules.kdl")
    if os.path.exists(rules_path):
        try:
            with open(rules_path, "r", encoding="utf-8") as f:
                content = f.read()
            begin_marker = "// BEGIN BALONIX PRIVACY BLOCKOUT"
            end_marker = "// END BALONIX PRIVACY BLOCKOUT"
            lines = [
                begin_marker,
                "// Deklarativer Compositor-Schutz (GPU-Schwärzung für Screenshots & KI)",
            ]
            for a in clean_apps:
                if not a.get("blocked"):
                    continue
                safe_id = "".join(
                    c for c in a["app_id"]
                    if c.isalnum() or c in (".", "-", "_")
                )
                if not safe_id:
                    continue
                lines.append(
                    f'window-rule {{\n    match app-id="{safe_id}"\n    block-out-from "screen-capture"\n}}'
                )
            lines.append(end_marker)
            block = "\n".join(lines)
            if begin_marker in content and end_marker in content:
                start = content.index(begin_marker)
                end = content.index(end_marker) + len(end_marker)
                if end >= start:
                    updated = content[:start] + block + content[end:]
                else:
                    updated = content.rstrip() + "\n\n" + block + "\n"
            else:
                updated = content.rstrip() + "\n\n" + block + "\n"
            with open(rules_path, "w", encoding="utf-8") as f:
                f.write(updated)
        except Exception:
            pass

    run_cmd("niri msg action load-config-file 2>/dev/null")
    return clean_apps


def get_privacy_security_status():
    """Retrieve firewall status, 4-level architecture security metrics, and permissions."""
    fw_active = (run_cmd("systemctl is-active firewall.service 2>/dev/null") == "active" or
                 bool(run_cmd("nft list tables 2>/dev/null")))
    agenix_dirs = unique_paths(
        os.path.join(BALONIX_PERSONAL_DIR, "level0-secrets", "agenix"),
        os.path.join(BALONIX_DIR, "level0-secrets", "agenix"),
    )
    age_set = set()
    for agenix_dir in agenix_dirs:
        if os.path.isdir(agenix_dir):
            for fname in os.listdir(agenix_dir):
                if fname.endswith(".age"):
                    age_set.add(fname)
    age_files = sorted(age_set)

    luks_active = bool(run_cmd("lsblk -o TYPE 2>/dev/null | grep -i crypt"))
    tpm2_available = os.path.exists("/dev/tpmrm0") or os.path.exists("/dev/tpm0")
    apparmor_active = False
    try:
        with open("/sys/module/apparmor/parameters/enabled", "r", encoding="utf-8") as f:
            apparmor_active = f.read().strip() == "Y"
    except OSError:
        pass
    apparmor_pending_reboot = (not apparmor_active) and _is_apparmor_configured_for_next_boot()
    bwrap_available = bool(shutil.which("bwrap"))
    app_sandbox_available = bool(shutil.which("balonix-app-sandbox"))
    podman_available = bool(shutil.which("podman"))
    fido2_available = bool(shutil.which("fido2-token"))
    wireguard_available = bool(shutil.which("wg"))
    sb_state, sb_enabled = _read_secure_boot_status()
    installed_apps = _discover_installed_desktop_apps()
    open_windows = _discover_open_niri_windows(installed_apps)
    privacy_apps = _read_privacy_blockout_apps()

    return {
        "firewallActive": fw_active,
        "luksEncrypted": luks_active,
        "tpm2Available": tpm2_available,
        "apparmorActive": apparmor_active,
        "apparmorPendingReboot": apparmor_pending_reboot,
        "secureBoot": sb_state,
        "secureBootEnabled": sb_enabled,
        "agenixSecretsCount": len(age_files),
        "ageFiles": age_files,
        "sandboxAvailable": bwrap_available,
        "appSandboxAvailable": app_sandbox_available,
        "podmanAvailable": podman_available,
        "fido2Available": fido2_available,
        "wireguardAvailable": wireguard_available,
        "privacyApps": privacy_apps,
        "openWindows": open_windows,
        "installedApps": installed_apps,
        "portalCamera": True,
        "portalMicrophone": True,
        "portalScreenCast": True,
    }


def get_hardware_status():
    """Query GPU power limit, temps, CPU load, RAM usage, and uptime."""
    if SystemInfoDomain:
        return SystemInfoDomain.get_hardware_status()

    gpu_power = run_cmd("nvidia-smi --query-gpu=power.limit --format=csv,noheader,nounits 2>/dev/null | cut -d. -f1")
    if not gpu_power:
        gpu_power = "290"
    gpu_temp = run_cmd("nvidia-smi --query-gpu=temperature.gpu --format=csv,noheader 2>/dev/null")
    if not gpu_temp:
        gpu_temp = "--"
    gpu_mem = run_cmd("nvidia-smi --query-gpu=memory.used,memory.total --format=csv,noheader,nounits 2>/dev/null")

    cpu_load = "--"
    try:
        with open("/proc/loadavg", "r") as f:
            cpu_load = f.read().split()[0]
    except Exception:
        pass

    ram_used_pct = "--"
    try:
        with open("/proc/meminfo", "r") as f:
            lines = f.readlines()
            mem_total = 0
            mem_avail = 0
            for line in lines:
                if line.startswith("MemTotal:"):
                    mem_total = int(line.split()[1])
                elif line.startswith("MemAvailable:"):
                    mem_avail = int(line.split()[1])
            if mem_total > 0:
                used = mem_total - mem_avail
                ram_used_pct = f"{int(round((used / mem_total) * 100))}%"
    except Exception:
        pass

    uptime_str = "--"
    try:
        with open("/proc/uptime", "r") as f:
            uptime_seconds = float(f.read().split()[0])
            hours = int(uptime_seconds // 3600)
            minutes = int((uptime_seconds % 3600) // 60)
            uptime_str = f"{hours}h {minutes}m"
    except Exception:
        pass

    return {
        "gpuPower": f"{gpu_power}W",
        "gpuTemp": f"{gpu_temp}°C",
        "gpuMemory": gpu_mem if gpu_mem else "--",
        "cpuLoad": cpu_load,
        "ramUsage": ram_used_pct,
        "uptime": uptime_str
    }


def get_nixos_status():
    """Retrieve current NixOS generation number and full generation history."""
    if SystemInfoDomain:
        return SystemInfoDomain.get_nixos_status()

    profiles_dir = "/nix/var/nix/profiles"
    current_gen_num = None
    gen = "--"
    try:
        target = os.readlink(os.path.join(profiles_dir, "system"))
        m = re.search(r"system-([0-9]+)-link", target)
        if m:
            current_gen_num = int(m.group(1))
            gen = f"Gen {current_gen_num}"
    except Exception:
        pass

    generations = []
    if os.path.exists(profiles_dir):
        for fname in os.listdir(profiles_dir):
            m = re.match(r"^system-(\d+)-link$", fname)
            if m:
                g_num = int(m.group(1))
                fpath = os.path.join(profiles_dir, fname)
                try:
                    stat = os.lstat(fpath)
                    dt = datetime.datetime.fromtimestamp(stat.st_mtime)

                    kernel_ver = ""
                    klink = os.path.join(fpath, "kernel")
                    if os.path.islink(klink):
                        ktarget = os.readlink(klink)
                        km = re.search(r"linux-(zen-[\d\.]+|[\d\.]+)", ktarget)
                        if km:
                            kernel_ver = km.group(1)

                    generations.append({
                        "number": g_num,
                        "current": (g_num == current_gen_num),
                        "date": dt.strftime("%d.%m.%Y %H:%M"),
                        "timestamp": stat.st_mtime,
                        "kernel": kernel_ver or "Linux"
                    })
                except Exception:
                    pass

    generations.sort(key=lambda g: g["number"], reverse=True)

    return {
        "generation": gen,
        "current_generation": current_gen_num,
        "total_generations": len(generations),
        "generations": generations[:30]
    }


def get_ledger_status():
    """Ledger in zwei Zonen — so wie das System jetzt wirklich funktioniert.

    `settings/` gehört dem Menschen: Änderungen dort brauchen einen Rebuild.
    `state/generated/` gehört der App: Änderungen dort sind **sofort live**
    (Niri lädt sie per Include). Vorher sah der Ledger nur `settings/` und war
    damit blind für alles, was die Einstellungs-App selbst schreibt.
    """
    real_personal = os.path.realpath(BALONIX_PERSONAL_DIR)
    real_os = os.path.realpath(BALONIX_DIR)
    repo_dirs = [real_personal]
    if real_os != real_personal:
        repo_dirs.append(real_os)

    status_chunks = []
    diff_chunks = []
    changed_files = []
    seen_files = set()

    for repo_dir in repo_dirs:
        if not os.path.isdir(repo_dir):
            continue
        st_out = run_cmd(
            f"git -C {shlex.quote(repo_dir)} status --porcelain settings/ 2>/dev/null",
            timeout=4,
        )
        df_out = run_cmd(
            f"git -C {shlex.quote(repo_dir)} diff settings/ 2>/dev/null",
            timeout=4,
        )
        if st_out.strip():
            status_chunks.append(st_out)
            for line in st_out.splitlines():
                if line.strip():
                    parts = line.strip().split(maxsplit=1)
                    if len(parts) == 2:
                        fpath = parts[1]
                        if fpath not in seen_files:
                            seen_files.add(fpath)
                            changed_files.append(fpath)
        if df_out.strip():
            diff_chunks.append(df_out)

    diff_out = "\n".join(diff_chunks)
    has_changes = bool(status_chunks or diff_chunks)

    # Zone 2: generierte, bereits aktive Einstellungen
    live_files = []
    live_dir = os.path.join(BALONIX_DIR, "state", "generated")
    try:
        for name in sorted(os.listdir(live_dir)):
            path = os.path.join(live_dir, name)
            if name.endswith((".bak", ".tmp")) or not os.path.isfile(path):
                continue
            live_files.append({
                "name": name,
                "modified": datetime.datetime.fromtimestamp(os.path.getmtime(path)).strftime("%d.%m.%Y %H:%M"),
            })
    except OSError:
        pass

    return {
        "hasChanges": has_changes,
        "changedFiles": changed_files,
        "diff": diff_out,
        "liveFiles": live_files,
        "liveCount": len(live_files),
    }


def get_session_restore_status():
    """Returns whether the interactive reboot session restore popup is enabled."""
    try:
        if os.path.exists(SESSION_RESTORE_FILE):
            with open(SESSION_RESTORE_FILE, "r", encoding="utf-8") as f:
                data = json.load(f)
                return {"enabled": data.get("enabled", True)}
    except Exception:
        pass
    return {"enabled": True}


def set_session_restore_enabled(enabled: bool):
    """Saves session restore preference to ~/.config/balonix/session_restore.json."""
    os.makedirs(CONFIG_DIR, exist_ok=True)
    try:
        with open(SESSION_RESTORE_FILE, "w", encoding="utf-8") as f:
            json.dump({"enabled": enabled}, f, indent=2)
    except Exception as e:
        print(f"[SettingsBackend] Error saving session restore setting: {e}", file=sys.stderr)


def get_locale_status():
    """Retrieve language, region, timezone, clock format, and accessibility settings."""
    locale_file = os.path.join(CONFIG_DIR, "locale.json")
    cfg = {
        "language": "de",
        "region": "de_DE.UTF-8",
        "timezone": "Europe/Berlin",
        "clock_24h": True,
        "clock_seconds": False,
        "clock_show_date": True,
        "high_contrast": False,
        "large_text": False,
        "reduce_motion": False,
    }
    if os.path.exists(locale_file):
        try:
            with open(locale_file, "r", encoding="utf-8") as f:
                loaded = json.load(f)
                if isinstance(loaded, dict):
                    cfg.update(loaded)
        except Exception:
            pass
    tz = run_cmd("timedatectl show -p Timezone --value 2>/dev/null")
    if tz:
        cfg["timezone"] = tz
    return cfg


def get_storage_status():
    """Retrieve mounted filesystems and disk usage statistics."""
    mounts = []
    raw_df = run_cmd("df -h --output=source,fstype,size,used,avail,pcent,target -x tmpfs -x devtmpfs -x efivarfs -x squashfs 2>/dev/null")
    seen_targets = set()
    for line in raw_df.splitlines()[1:]:
        parts = line.split()
        if len(parts) >= 7:
            src, fstype, size, used, avail, pcent, target = parts[0], parts[1], parts[2], parts[3], parts[4], parts[5], parts[6]
            if target in seen_targets:
                continue
            seen_targets.add(target)
            pct_val = 0
            try:
                pct_val = int(pcent.rstrip("%"))
            except ValueError:
                pass
            mounts.append({
                "device": src,
                "fstype": fstype,
                "size": size,
                "used": used,
                "avail": avail,
                "percent": pct_val,
                "mountpoint": target,
            })
    return {"mounts": mounts[:10]}


def get_os_identity_status():
    """Retrieve OS, Kernel, Desktop, and Host identity."""
    ident = None
    if SystemInfoDomain:
        try:
            res = SystemInfoDomain.get_os_identity()
            if isinstance(res, dict):
                ident = dict(res)
        except Exception:
            pass
    if ident is None:
        kernel = run_cmd("uname -r 2>/dev/null") or "Linux"
        hostname = run_cmd("hostname 2>/dev/null") or "balonix-desktop"
        ident = {
            "os_name": "BalonixOS (NixOS Derivative)",
            "kernel": kernel,
            "hostname": hostname,
            "compositor": "Niri (Wayland)",
            "shell": "AGS/Astal + GTK4/Libadwaita",
        }
    ident["osRepoPath"] = os.path.realpath(BALONIX_DIR)
    ident["personalRepoPath"] = os.path.realpath(BALONIX_PERSONAL_DIR)
    return ident
