"""Netzwerk & Geräte — WLAN, Bluetooth, VPN/Fernzugriff, Drucker."""

import gi

gi.require_version("Gtk", "4.0")
gi.require_version("Adw", "1")
from gi.repository import Gtk

import tokens as T
from i18n import tr
from widgets import Section, button, entry, info, select, switch


def _wifi(s):
    return s.get("wifi") or {}


def _bt(s):
    return s.get("bluetooth") or {}


def _vpn(s):
    return s.get("vpnRemote") or {}


def _printers(s):
    return s.get("printers") or {}


def _wifi_ssid_label(s) -> str:
    w = _wifi(s)
    if not bool(w.get("enabled")):
        return tr("common.off")
    ssid = str(w.get("ssid") or "").strip()
    if not ssid or ssid.lower() in ("off", "false", "disabled"):
        return "—"
    return ssid


def _wifi_ip_label(s) -> str:
    w = _wifi(s)
    ip = str(w.get("ip") or "").strip()
    if not ip:
        return "—"
    gw = str(w.get("gateway") or "").strip()
    return f"{ip} · GW {gw}" if gw else ip


def build(window, status) -> Gtk.Widget:
    from window import PageCtx

    ctx = PageCtx(window, "wifi")
    root = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=T.SPACE["xxl"])

    wifi_rows = [
        switch("wifi-on", "p.network.wifi.enable",
               value=lambda s: bool(_wifi(s).get("enabled")),
               action="network_toggle_wifi",
               args=lambda s, v: ("on" if v else "off",),
               icon="network-wireless-symbolic"),
        info("wifi-ssid", "p.network.wifi.ssid",
             value=_wifi_ssid_label, mono=True),
        info("wifi-ip", "p.network.wifi.ip",
             value=_wifi_ip_label,
             mono=True),
        info("wifi-dns", "p.network.wifi.dns",
             value=lambda s: ", ".join(_wifi(s).get("dns") or []) or "—", mono=True),
        button("rescan", "p.network.wifi.rescan",
               label="p.network.wifi.rescan.label",
               enabled=lambda s: bool(_wifi(s).get("enabled")),
               action="network_rescan_wifi",
               icon="view-refresh-symbolic"),
        entry("wifi-auth", "p.network.wifi.auth",
              placeholder="p.network.wifi.auth.placeholder",
              description="p.network.wifi.auth.description",
              enabled=lambda s: bool(_wifi(s).get("enabled")),
              action="network_connect_wifi",
              args=lambda s, v: _wifi_auth_args(v),
              label="p.network.wifi.connect",
              icon="dialog-password-symbolic"),
    ]
    networks = _wifi(status).get("networks") or []
    if networks:
        for net in networks[:6]:
            ssid = str(net.get("ssid") or net.get("name") or "")
            if not ssid:
                continue
            wifi_rows.append(
                button(
                    f"wifi-{ssid}",
                    f"{ssid}",
                    label="p.network.wifi.connect",
                    description=str(net.get("security") or ""),
                    action="network_connect_wifi",
                    args=(ssid,),
                    icon="network-wireless-symbolic",
                    literal=True,
                )
            )
    elif bool(_wifi(status).get("enabled")):
        wifi_rows.append(
            info("wifi-none", "p.network.wifi.none", value="—", icon="network-offline-symbolic")
        )

    ethernet = _wifi(status).get("ethernet") or []
    for iface in ethernet[:2]:
        wifi_rows.append(
            info(f"eth-{iface.get('interface')}", "p.network.ethernet",
                 value=str(iface.get("address") or "—"),
                 description=str(iface.get("interface") or ""),
                 mono=True,
                 icon="network-wired-symbolic")
        )

    wifi = Section("p.network.wifi.title", description="p.network.wifi.description", rows=wifi_rows)

    bt_rows = [
        switch("bt-on", "p.network.bluetooth.enable",
               value=lambda s: bool(_bt(s).get("enabled")),
               action="network_toggle_bluetooth",
               args=lambda s, v: ("on" if v else "off",),
               icon="bluetooth-symbolic"),
        info("bt-device", "p.network.bluetooth.device",
             value=lambda s: str(_bt(s).get("device") or "—")),
        button("bt-scan", "p.network.bluetooth.scan",
               label="p.network.bluetooth.scan.label",
               action="bluetooth_scan",
               icon="view-refresh-symbolic"),
    ]
    for dev in (_bt(status).get("pairedDevices") or [])[:6]:
        name = str(dev.get("name") or dev.get("mac") or "")
        mac = str(dev.get("mac") or "")
        connected = bool(dev.get("connected"))
        battery = dev.get("battery")
        if connected and battery is not None:
            desc = f"{tr('p.network.bluetooth.connected')} · {battery} % {tr('p.network.bluetooth.battery')}"
        elif connected:
            desc = tr("p.network.bluetooth.connected")
        else:
            desc = ""
        bt_rows.append(
            button(
                f"bt-{mac}",
                name,
                label="p.network.bluetooth.disconnect" if connected else "p.network.bluetooth.connect",
                description=desc,
                action="bluetooth_disconnect" if connected else "bluetooth_connect",
                args=(mac,),
                style=None if connected else "suggested-action",
                icon="bluetooth-active-symbolic" if connected else "bluetooth-symbolic",
                literal=True,
            )
        )
    for dev in (_bt(status).get("availableDevices") or [])[:4]:
        name = str(dev.get("name") or dev.get("mac") or "")
        mac = str(dev.get("mac") or "")
        bt_rows.append(
            button(
                f"bt-pair-{mac}",
                name,
                label="p.network.bluetooth.pair",
                description=mac,
                action="bluetooth_pair",
                args=(mac,),
                style="suggested-action",
                icon="bluetooth-symbolic",
                literal=True,
            )
        )
    bluetooth = Section("p.network.bluetooth.title", rows=bt_rows)

    vpn_rows = [
        switch("vpn-on", "p.network.vpn.enable",
               value=lambda s: bool(_vpn(s).get("vpnActive")),
               action="vpn_toggle",
               icon="network-vpn-symbolic"),
        info("wireguard", "p.network.vpn.wireguard",
             value=lambda s: ", ".join(_vpn(s).get("wireguardInterfaces") or []) or "0", mono=True),
        info("sshd", "p.network.vpn.sshd",
             value=lambda s: tr("common.on") if _vpn(s).get("sshActive") else tr("common.off")),
        info("ssh", "p.network.vpn.ssh",
             value=lambda s: str(len(_vpn(s).get("sshKeys") or [])), mono=True),
        button("ssh-key", "p.network.vpn.ssh.generate",
               label="p.network.vpn.ssh.generate.label",
               action="ssh_generate_key",
               icon="dialog-password-symbolic"),
    ]
    for k_item in (_vpn(status).get("sshKeys") or [])[:4]:
        kfile = str(k_item.get("file") or "")
        if not kfile:
            continue
        vpn_rows.append(
            button(
                f"ssh-copy-{kfile}",
                kfile,
                label=tr("p.network.vpn.ssh.copy"),
                description=f"{k_item.get('type', '')} · {k_item.get('comment', '')}".strip(" ·"),
                action="ssh_copy_key",
                args=(kfile,),
                icon="edit-copy-symbolic",
                literal=True,
            )
        )
    vpn = Section(
        "p.network.vpn.title",
        description="p.network.vpn.description",
        rows=vpn_rows,
    )

    printers_list = (_printers(status).get("printers") or [])
    printer_rows = [
        info("cups", "p.network.printers.cups",
             value=lambda s: tr("common.on") if _printers(s).get("cupsActive") else tr("common.off")),
    ]
    if printers_list:
        printer_rows.append(
            select(
                "printer-default",
                "p.network.printers.default",
                options=[(str(p.get("id")), str(p.get("name") or p.get("id"))) for p in printers_list if p.get("id")],
                value=lambda s: _default_printer(s),
                action="printer_set_default",
                args=lambda s, v: (v,),
                icon="printer-symbolic",
            )
        )
    for printer in printers_list[:4]:
        pid = str(printer.get("id") or "")
        printer_rows.append(
            button(
                f"pr-{pid}-test",
                str(printer.get("name") or pid),
                label="p.network.printers.test",
                description=tr("p.network.printers.default") if printer.get("isDefault") else None,
                badge=str(printer.get("state") or "") or None,
                action="printer_print_test",
                args=(pid,),
                icon="printer-symbolic",
                literal=True,
            )
        )
    printer_rows.append(
        button("cups-open", "p.network.printers.manage",
               label="p.network.printers.manage.label",
               action="printer_open_cups")
    )
    # Die alte App öffnete hier einen Dateiwähler. Ein Pfadfeld tut dasselbe,
    # ohne einen Dialog zu bauen — und lässt sich per Tab vervollständigen.
    printer_rows.append(
        entry("pr-file", "p.network.printers.file",
              placeholder="p.network.printers.file.placeholder",
              action="printer_print_file",
              label="p.network.printers.file.label",
              icon="document-send-symbolic")
    )
    printers = Section("p.network.printers.title", rows=printer_rows)

    for section in (wifi, bluetooth, vpn, printers):
        root.append(section.build(status, ctx))
    return root


def _wifi_auth_args(raw: str):
    text = str(raw).strip()
    if "|" in text:
        ssid, pwd = [p.strip() for p in text.split("|", 1)]
        return (ssid, pwd)
    return (text,)


def _default_printer(status):
    for p in (_printers(status).get("printers") or []):
        if p.get("isDefault"):
            return str(p.get("id"))
    return None
