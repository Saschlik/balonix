#!/usr/bin/env python3
"""
BalonixOS Settings Backend — Network, Bluetooth, VPN & Printers Domain.
"""

import os
import re
import socket
import struct
from .common import HOME_DIR, run_cmd


def get_wifi_status():
    """Retrieve Wi-Fi status, SSID, IP, available networks, Ethernet interfaces, and DNS."""
    radio = run_cmd("nmcli radio wifi 2>/dev/null")
    enabled = (radio == "enabled")
    ssid = "Off"
    ip = ""
    networks = []
    if enabled:
        active_ssid = run_cmd("nmcli -t -f active,ssid dev wifi 2>/dev/null | grep '^yes' | cut -d: -f2")
        ssid = active_ssid if active_ssid else "Not connected"
        ip = run_cmd("ip -brief address show scope global 2>/dev/null | grep -v 'lo' | awk '{print $3}' | head -n1")
        raw_nets = run_cmd("nmcli -t -f ACTIVE,SSID,SIGNAL,SECURITY dev wifi list --rescan no 2>/dev/null")
        seen_ssids = set()
        for line in raw_nets.splitlines():
            parts = line.split(":")
            if len(parts) >= 4:
                is_act = (parts[0] == "yes")
                net_ssid = parts[1].strip()
                sig = parts[2].strip()
                sec = parts[3].strip() or "Open"
                if net_ssid and net_ssid not in seen_ssids:
                    seen_ssids.add(net_ssid)
                    networks.append({
                        "ssid": net_ssid,
                        "signal": int(sig) if sig.isdigit() else 0,
                        "security": sec,
                        "active": is_act,
                    })
        networks.sort(key=lambda x: (not x["active"], -x["signal"]))

    # Ethernet / Wired interfaces
    ethernet = []
    raw_links = run_cmd("ip -brief address show 2>/dev/null")
    for line in raw_links.splitlines():
        parts = line.split()
        if len(parts) >= 2:
            ifname = parts[0]
            state = parts[1]
            addrs = parts[2:] if len(parts) > 2 else []
            if ifname != "lo" and not ifname.startswith(("wl", "docker", "veth", "br-", "virbr", "zt", "tun")):
                ethernet.append({
                    "interface": ifname,
                    "state": state,
                    "address": addrs[0] if addrs else "No IP",
                })

    # Active DNS servers
    dns_servers = []
    try:
        if os.path.exists("/etc/resolv.conf"):
            with open("/etc/resolv.conf", "r", encoding="utf-8", errors="ignore") as rf:
                for line in rf:
                    line = line.strip()
                    if line.startswith("nameserver "):
                        dns_servers.append(line.split()[1])
    except Exception:
        pass

    hostname = run_cmd("hostname 2>/dev/null") or "balonix-desktop"
    gateway = run_cmd("ip route show default 2>/dev/null | awk '{print $3}' | head -n1")

    return {
        "enabled": enabled,
        "ssid": ssid,
        "ip": ip,
        "networks": networks[:15],
        "ethernet": ethernet,
        "dns": dns_servers,
        "hostname": hostname,
        "gateway": gateway,
    }


def _parse_bt_battery(mac: str) -> int | None:
    """Read Bluetooth battery percentage via `bluetoothctl info <mac>` if reported."""
    info = run_cmd(f"bluetoothctl info {mac} 2>/dev/null")
    m = re.search(r"Battery Percentage:.*?\((\d+)\)", info)
    if m:
        val = int(m.group(1))
        if 0 <= val <= 100:
            return val
    return None


def get_bluetooth_status():
    """Retrieve Bluetooth power, connected device (with battery), paired and discovered devices."""
    show_out = run_cmd("bluetoothctl show 2>/dev/null")
    enabled = ("Powered: yes" in show_out)
    discoverable = ("Discoverable: yes" in show_out)
    device = "Off"
    paired_devices = []
    available_devices = []
    if enabled:
        devs_raw = run_cmd("bluetoothctl devices 2>/dev/null")
        paired_raw = run_cmd("bluetoothctl devices Paired 2>/dev/null") or devs_raw
        conn_raw = run_cmd("bluetoothctl devices Connected 2>/dev/null")

        connected_macs = set()
        for cline in conn_raw.splitlines():
            cparts = cline.split(maxsplit=2)
            if len(cparts) >= 2:
                connected_macs.add(cparts[1])

        paired_macs = set()
        active_labels = []
        for dline in paired_raw.splitlines():
            dparts = dline.split(maxsplit=2)
            if len(dparts) >= 3 and dparts[0] == "Device":
                mac = dparts[1]
                name = dparts[2]
                paired_macs.add(mac)
                is_conn = (mac in connected_macs)
                battery = _parse_bt_battery(mac) if is_conn else None
                if is_conn:
                    active_labels.append(f"{name} ({battery} %)" if battery is not None else name)
                paired_devices.append({
                    "mac": mac,
                    "name": name,
                    "connected": is_conn,
                    "battery": battery,
                })

        for dline in devs_raw.splitlines():
            dparts = dline.split(maxsplit=2)
            if len(dparts) >= 3 and dparts[0] == "Device":
                mac = dparts[1]
                name = dparts[2]
                if mac not in paired_macs:
                    available_devices.append({"mac": mac, "name": name})

        if active_labels:
            device = ", ".join(active_labels)
        else:
            dev_name = run_cmd("bluetoothctl info 2>/dev/null | grep 'Name:' | cut -d: -f2")
            device = dev_name.strip() if dev_name else "Active (No device)"

    return {
        "enabled": enabled,
        "discoverable": discoverable,
        "device": device,
        "pairedDevices": paired_devices,
        "availableDevices": available_devices[:6],
    }


def get_vpn_remote_status():
    """Retrieve SSH server and VPN (NordVPN, WireGuard) statuses."""
    ssh_active = (run_cmd("systemctl is-active sshd 2>/dev/null") == "active")

    ssh_keys = []
    ssh_dir = os.path.join(HOME_DIR, ".ssh")
    if os.path.exists(ssh_dir):
        for f in sorted(os.listdir(ssh_dir)):
            if f.endswith(".pub"):
                try:
                    with open(os.path.join(ssh_dir, f), "r", encoding="utf-8", errors="ignore") as kf:
                        raw_pub = kf.read().strip()
                        parts = raw_pub.split()
                        key_type = parts[0] if len(parts) > 0 else "key"
                        comment = parts[2] if len(parts) > 2 else f
                        ssh_keys.append({
                            "file": f,
                            "type": key_type,
                            "comment": comment,
                            "publicKey": raw_pub,
                        })
                except Exception:
                    pass

    vpn_active = (run_cmd("systemctl is-active openvpn-nordvpn.service 2>/dev/null") == "active")
    wg_interfaces = run_cmd("ip -brief link show type wireguard 2>/dev/null | awk '{print $1}'").splitlines()

    return {
        "sshActive": ssh_active,
        "sshPort": 22,
        "sshPasswordAuth": False,
        "sshKeys": ssh_keys,
        "vpnActive": vpn_active,
        "wireguardInterfaces": [w.strip() for w in wg_interfaces if w.strip()],
    }


def _decode_chunked(body: bytes) -> bytes:
    """Decode an HTTP/1.1 Transfer-Encoding: chunked body."""
    out = bytearray()
    pos = 0
    while pos < len(body):
        nl = body.find(b"\r\n", pos)
        if nl == -1:
            break
        size_hex = body[pos:nl].split(b";", 1)[0].strip()
        if not size_hex:
            break
        chunk_len = int(size_hex, 16)
        pos = nl + 2
        if chunk_len == 0:
            break
        out.extend(body[pos:pos + chunk_len])
        pos += chunk_len + 2
    return bytes(out)


def _ipp_call(sock_path: str, op_id: int, req_attrs: list[str]) -> tuple[int, list[dict]]:
    """Send a minimal IPP 1.1 request over CUPS's local Unix domain socket."""
    attrs = bytearray(
        b"\x01"
        b"\x47\x00\x12attributes-charset\x00\x05utf-8"
        b"\x48\x00\x1battributes-natural-language\x00\x05en-us"
    )
    for idx, attr_name in enumerate(req_attrs):
        ab = attr_name.encode("ascii")
        if idx == 0:
            attrs += b"\x44" + struct.pack(">H", 20) + b"requested-attributes" + struct.pack(">H", len(ab)) + ab
        else:
            attrs += b"\x44\x00\x00" + struct.pack(">H", len(ab)) + ab

    ipp_req = struct.pack(">HHI", 0x0101, op_id, 1) + bytes(attrs) + b"\x03"
    http_req = (
        f"POST / HTTP/1.1\r\n"
        f"Host: localhost\r\n"
        f"Content-Type: application/ipp\r\n"
        f"Content-Length: {len(ipp_req)}\r\n"
        f"Connection: close\r\n\r\n"
    ).encode("ascii") + ipp_req

    with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as s:
        s.settimeout(0.25)
        s.connect(sock_path)
        s.sendall(http_req)
        chunks = []
        while True:
            chunk = s.recv(4096)
            if not chunk:
                break
            chunks.append(chunk)

    raw = b"".join(chunks)
    hdr_bytes, body = raw.split(b"\r\n\r\n", 1)
    if b"transfer-encoding: chunked" in hdr_bytes.lower():
        body = _decode_chunked(body)

    if len(body) < 8:
        raise ValueError("Truncated IPP response")

    _ver, status, _req_id = struct.unpack(">HHI", body[:8])
    pos = 8
    objs = []
    cur = None
    cur_group = None
    last_name = ""

    while pos < len(body):
        tag = body[pos]
        pos += 1
        if tag == 0x03:  # end-of-attributes-tag
            break
        if tag in (0x01, 0x02, 0x04, 0x05):
            cur_group = tag
            if tag == 0x04:
                cur = {}
                objs.append(cur)
            last_name = ""
            continue
        if pos + 2 > len(body):
            break
        nlen = struct.unpack(">H", body[pos:pos + 2])[0]
        pos += 2
        name = body[pos:pos + nlen].decode("utf-8", errors="replace") if nlen else last_name
        pos += nlen
        if name:
            last_name = name
        if pos + 2 > len(body):
            break
        vlen = struct.unpack(">H", body[pos:pos + 2])[0]
        pos += 2
        val_raw = body[pos:pos + vlen]
        pos += vlen
        if cur_group == 0x04 and cur is not None and name not in cur:
            if tag in (0x21, 0x23) and vlen == 4:
                cur[name] = struct.unpack(">i", val_raw)[0]
            elif tag == 0x22 and vlen == 1:
                cur[name] = bool(val_raw[0])
            else:
                cur[name] = val_raw.decode("utf-8", errors="replace")

    return status, objs


def _query_cups_socket_printers(sock_path: str = "/run/cups/cups.sock") -> tuple[bool, list[dict]]:
    """Query printers + default printer directly via CUPS Unix socket (< 1 ms vs ~1s lpstat)."""
    st_def, def_objs = _ipp_call(sock_path, 0x4001, ["printer-name"])
    def_name = ""
    if st_def <= 0x00FF and def_objs:
        def_name = str(def_objs[0].get("printer-name") or "")

    st_prt, prt_objs = _ipp_call(
        sock_path,
        0x4002,
        ["printer-name", "printer-state", "printer-state-reasons"],
    )
    printers = []
    # 0x0406 = client-error-not-found (no configured printers, CUPS is still up)
    if st_prt == 0x0406:
        return True, printers
    if st_prt > 0x00FF:
        raise RuntimeError(f"IPP CUPS-Get-Printers returned status 0x{st_prt:04x}")

    state_map = {3: "Ready", 4: "Printing", 5: "Stopped"}
    for obj in prt_objs:
        name = str(obj.get("printer-name") or "").strip()
        if not name:
            continue
        p_state = obj.get("printer-state")
        reason = str(obj.get("printer-state-reasons") or "")
        if "paused" in reason:
            state = "Stopped"
        else:
            state = state_map.get(p_state, "Active")
        printers.append({
            "id": name,
            "name": name.replace("_", " "),
            "state": state,
            "isDefault": (name == def_name),
        })
    return True, printers


def get_printer_status():
    """Retrieve printers from CUPS via direct IPP Unix socket (fallback: lpstat)."""
    sock_path = "/run/cups/cups.sock"
    if os.path.exists(sock_path):
        try:
            cups_active, printers = _query_cups_socket_printers(sock_path)
            return {
                "cupsActive": cups_active,
                "printers": printers,
            }
        except Exception:
            pass

    cups_active = (run_cmd("systemctl is-active cups 2>/dev/null") == "active") or os.path.exists(sock_path)
    printers = []
    raw = run_cmd("lpstat -p -d 2>/dev/null")
    lines = raw.splitlines()
    def_name = ""
    for line in lines:
        if "system default destination:" in line:
            def_name = line.split(":")[-1].strip()
            break

    for line in lines:
        if line.startswith("printer "):
            parts = line.split()
            if len(parts) >= 2:
                name = parts[1]
                if "idle" in line:
                    state = "Ready"
                elif "printing" in line:
                    state = "Printing"
                elif "disabled" in line or "stopped" in line or "paused" in line:
                    state = "Stopped"
                else:
                    state = "Active"
                is_def = (name == def_name)
                clean_name = name.replace("_", " ")
                printers.append({
                    "id": name,
                    "name": clean_name,
                    "state": state,
                    "isDefault": is_def
                })

    return {
        "cupsActive": cups_active,
        "printers": printers
    }
