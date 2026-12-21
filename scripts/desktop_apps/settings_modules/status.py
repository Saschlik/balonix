#!/usr/bin/env python3
"""
BalonixOS Settings Backend — Full Status Aggregator.
"""

import os
import sys
import subprocess
from concurrent.futures import ThreadPoolExecutor

from .common import BALONIX_DIR
from . import rebuild
from .nix_engine import get_nix_modules_status
from .display import get_display_status
from .audio import get_audio_status
from .input_devices import get_input_status, get_niri_layout_status
from .network import (
    get_wifi_status, get_bluetooth_status, get_vpn_remote_status, get_printer_status
)
from .system import (
    get_privacy_security_status, get_hardware_status, get_storage_status,
    get_os_identity_status, get_nixos_status, get_ledger_status,
    get_session_restore_status, get_locale_status
)
from .apps_ai import (
    get_applications_status, get_theme_status, get_dnd_status, get_ai_status
)


def get_full_status():
    """Aggregate all subsystems into a single JSON object."""
    reload_flag = os.path.expanduser("~/.cache/balonix/reload_settings_ui.flag")
    if os.path.exists(reload_flag):
        try:
            target_page = "system"
            with open(reload_flag, "r", encoding="utf-8") as rf:
                tp = rf.read().strip()
                if tp:
                    target_page = tp
            os.remove(reload_flag)
            ppid = os.getppid()
            main_py = os.path.join(BALONIX_DIR, "experience", "settings", "main.py")
            if ppid > 1:
                subprocess.Popen(
                    ["/bin/sh", "-c", f"kill -15 {ppid} 2>/dev/null; sleep 0.4; exec '{sys.executable}' '{main_py}' '{target_page}'"],
                    start_new_session=True,
                    stdout=subprocess.DEVNULL,
                    stderr=subprocess.DEVNULL,
                )
        except Exception:
            pass
    tasks = {
        "locale": get_locale_status,
        "wifi": get_wifi_status,
        "bluetooth": get_bluetooth_status,
        "vpnRemote": get_vpn_remote_status,
        "printers": get_printer_status,
        "privacy": get_privacy_security_status,
        "applications": get_applications_status,
        "theme": get_theme_status,
        "audio": get_audio_status,
        "display": get_display_status,
        "niriLayout": get_niri_layout_status,
        "input": get_input_status,
        "dnd": get_dnd_status,
        "hardware": get_hardware_status,
        "storage": get_storage_status,
        "osIdentity": get_os_identity_status,
        "ai": get_ai_status,
        "nixos": get_nixos_status,
        "ledger": get_ledger_status,
        "sessionRestore": get_session_restore_status,
        # Takt `generation`: was auf eine neue Systemgeneration wartet und ob
        # die Übernahme gerade läuft (ADR-0012).
        "rebuild": rebuild.status,
        # Nix ↔ GUI: Modulare Nix-Sektionen und Blöcke aus settings/modules/
        "nixModules": get_nix_modules_status,
    }
    results = {}
    with ThreadPoolExecutor(max_workers=8) as pool:
        futures = {key: pool.submit(fn) for key, fn in tasks.items()}
        for key, fut in futures.items():
            results[key] = fut.result()
    return results
