"""Network, Bluetooth, VPN, Printer, and SSH action handlers."""

import os
import re
import shlex
import subprocess

from ..common import HOME_DIR, run_cmd


def _act_vpn_toggle(_args):
    run_cmd("vpn-toggle")


def _act_network_toggle_wifi(args):
    current = (run_cmd("nmcli radio wifi 2>/dev/null") == "enabled")
    target = "off" if current else "on"
    if args and args[0] in ["on", "off"]:
        target = args[0]
    run_cmd(f"nmcli radio wifi {target}")


def _act_network_rescan_wifi(_args):
    run_cmd("nmcli dev wifi rescan 2>/dev/null")


def _act_network_connect_wifi(args):
    if args:
        ssid = args[0]
        pwd = args[1] if len(args) > 1 else ""
        if pwd:
            run_cmd(f"nmcli dev wifi connect {shlex.quote(ssid)} password {shlex.quote(pwd)} 2>/dev/null", timeout=15)
        else:
            run_cmd(f"nmcli dev wifi connect {shlex.quote(ssid)} 2>/dev/null", timeout=15)


def _act_network_toggle_bluetooth(args):
    current = bool(run_cmd("bluetoothctl show 2>/dev/null | grep 'Powered: yes'"))
    target = "off" if current else "on"
    if args and args[0] in ["on", "off"]:
        target = args[0]
    run_cmd(f"bluetoothctl power {target}")


def _act_bluetooth_connect(args):
    if args and re.fullmatch(r"[0-9A-Fa-f]{2}(:[0-9A-Fa-f]{2}){5}", str(args[0])):
        mac = args[0]
        run_cmd(f"bluetoothctl connect {shlex.quote(mac)} 2>/dev/null", timeout=8)


def _act_bluetooth_disconnect(args):
    if args and re.fullmatch(r"[0-9A-Fa-f]{2}(:[0-9A-Fa-f]{2}){5}", str(args[0])):
        mac = args[0]
        run_cmd(f"bluetoothctl disconnect {shlex.quote(mac)} 2>/dev/null", timeout=5)


def _act_bluetooth_scan(_args):
    run_cmd("bluetoothctl --timeout 4 scan on 2>/dev/null", timeout=6)


def _act_bluetooth_pair(args):
    if args and re.fullmatch(r"[0-9A-Fa-f]{2}(:[0-9A-Fa-f]{2}){5}", str(args[0])):
        mac = shlex.quote(args[0])
        run_cmd(f"bluetoothctl pair {mac} 2>/dev/null", timeout=10)
        run_cmd(f"bluetoothctl trust {mac} 2>/dev/null", timeout=4)
        run_cmd(f"bluetoothctl connect {mac} 2>/dev/null", timeout=8)


def _act_printer_print_test(args):
    if args:
        printer_id = re.sub(r"[^a-zA-Z0-9_\-]", "", args[0])
        if printer_id:
            try:
                subprocess.run(
                    ["lp", "-d", printer_id],
                    input="BalonixOS Testseite - Druckersystem CUPS funktioniert einwandfrei.\n".encode("utf-8"),
                    capture_output=True,
                    check=True,
                    timeout=5,
                )
            except Exception:
                pass


def _act_printer_print_file(args):
    if args:
        printer_id = args[0] if (len(args) > 1 and args[0]) else None
        file_path = args[1] if len(args) > 1 else args[0]
        if os.path.exists(file_path):
            safe_id = re.sub(r"[^a-zA-Z0-9_\-]", "", printer_id) if printer_id else None
            cmd = ["lp"]
            if safe_id:
                cmd.extend(["-d", safe_id])
            cmd.append(os.path.abspath(file_path))
            subprocess.run(cmd, capture_output=True, timeout=10)
            fname = os.path.basename(file_path)
            target_name = safe_id or "Standarddrucker"
            subprocess.run(
                ["notify-send", "-i", "printer", "--", "Drucker",
                 f"Druckauftrag für '{fname}' an {target_name} gesendet"],
                capture_output=True,
                timeout=2,
            )


def _act_printer_open_cups(_args):
    subprocess.Popen(
        ["xdg-open", "http://localhost:631"],
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )


def _act_printer_set_default(args):
    if args:
        pid = re.sub(r"[^a-zA-Z0-9_\-\.]", "", str(args[0]))
        if pid:
            run_cmd(["lpoptions", "-d", pid])


def _act_ssh_generate_key(_args):
    ssh_dir = os.path.join(HOME_DIR, ".ssh")
    os.makedirs(ssh_dir, mode=0o700, exist_ok=True)
    key_file = os.path.join(ssh_dir, "id_ed25519")
    if not os.path.exists(key_file):
        run_cmd(f"ssh-keygen -t ed25519 -f {shlex.quote(key_file)} -N '' -C 'balonix' 2>/dev/null")


def _act_ssh_copy_key(args):
    if args:
        fname = os.path.basename(str(args[0]))
        key_path = os.path.join(HOME_DIR, ".ssh", fname)
        if fname.endswith(".pub") and os.path.isfile(key_path):
            try:
                with open(key_path, "r", encoding="utf-8") as kf:
                    pub_text = kf.read().strip()
                if pub_text:
                    subprocess.run(["wl-copy"], input=pub_text, text=True, capture_output=True, timeout=3)
                    run_cmd(["notify-send", "-a", "BalonixOS SSH", "-i", "edit-copy-symbolic", "SSH-Schlüssel kopiert", fname])
            except Exception:
                pass


HANDLERS = {
    "vpn_toggle": _act_vpn_toggle,
    "network_toggle_wifi": _act_network_toggle_wifi,
    "network_rescan_wifi": _act_network_rescan_wifi,
    "network_connect_wifi": _act_network_connect_wifi,
    "network_toggle_bluetooth": _act_network_toggle_bluetooth,
    "bluetooth_connect": _act_bluetooth_connect,
    "bluetooth_disconnect": _act_bluetooth_disconnect,
    "bluetooth_scan": _act_bluetooth_scan,
    "bluetooth_pair": _act_bluetooth_pair,
    "printer_print_test": _act_printer_print_test,
    "printer_print_file": _act_printer_print_file,
    "printer_open_cups": _act_printer_open_cups,
    "printer_set_default": _act_printer_set_default,
    "ssh_generate_key": _act_ssh_generate_key,
    "ssh_copy_key": _act_ssh_copy_key,
}
