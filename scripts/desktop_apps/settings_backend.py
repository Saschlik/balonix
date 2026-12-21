#!/usr/bin/env python3
"""
BalonixOS Settings Backend — Facade & CLI Entrypoint.
Delegates subsystem queries and actions to settings_modules.
"""

import os
import sys
import json

# Ensure settings_modules is importable regardless of current working directory
SCRIPT_DIR = os.path.dirname(os.path.abspath(__file__))
if SCRIPT_DIR not in sys.path:
    sys.path.insert(0, SCRIPT_DIR)

from settings_modules import (
    get_full_status,
    handle_action,
    get_display_status,
    get_audio_status,
    get_input_status,
    get_niri_layout_status,
    get_wifi_status,
    get_bluetooth_status,
    get_vpn_remote_status,
    get_printer_status,
    get_privacy_security_status,
    get_hardware_status,
    get_storage_status,
    get_os_identity_status,
    get_nixos_status,
    get_ledger_status,
    get_session_restore_status,
    get_locale_status,
    get_applications_status,
    get_theme_status,
    get_dnd_status,
    get_ai_status,
)


def main():
    if len(sys.argv) > 1:
        cmd = sys.argv[1]
        if cmd == "status":
            print(json.dumps(get_full_status()))
            return
        elif cmd == "action":
            if len(sys.argv) > 2:
                action = sys.argv[2]
                args = sys.argv[3:]
                handle_action(action, args)
                return
            else:
                print(json.dumps({"error": "Missing action name"}))
                return
        elif cmd == "query" and len(sys.argv) > 2:
            domain = sys.argv[2]
            domain_map = {
                "display": get_display_status,
                "audio": get_audio_status,
                "input": get_input_status,
                "niri_layout": get_niri_layout_status,
                "wifi": get_wifi_status,
                "bluetooth": get_bluetooth_status,
                "vpn": get_vpn_remote_status,
                "printers": get_printer_status,
                "privacy": get_privacy_security_status,
                "hardware": get_hardware_status,
                "storage": get_storage_status,
                "identity": get_os_identity_status,
                "nixos": get_nixos_status,
                "ledger": get_ledger_status,
                "session_restore": get_session_restore_status,
                "locale": get_locale_status,
                "apps": get_applications_status,
                "theme": get_theme_status,
                "dnd": get_dnd_status,
                "ai": get_ai_status,
            }
            getter = domain_map.get(domain)
            if getter:
                print(json.dumps(getter()))
            else:
                print(json.dumps({"error": f"Unknown domain: {domain}"}))
            return

    print(json.dumps(get_full_status()))


if __name__ == "__main__":
    main()
