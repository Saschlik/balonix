"""
BalonixOS Settings Modules Package.

Provides modularized subsystem status readers and action dispatchers for:
- display (Monitors, scale, rotation, brightness, nightlight)
- audio (Sinks, sources, volume, spatial/clickclick)
- input_devices (Mouse, touchpad, tablet, keyboard layouts)
- network (Wifi, bluetooth, vpn, printers)
- system (Hardware, storage, privacy, locale, nixos, ledger, session restore)
- apps_ai (Nix packages, flatpaks, matugen theme, DND, AI persona)
"""

from .status import get_full_status
from .actions import handle_action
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

__all__ = [
    "get_full_status",
    "handle_action",
    "get_display_status",
    "get_audio_status",
    "get_input_status",
    "get_niri_layout_status",
    "get_wifi_status",
    "get_bluetooth_status",
    "get_vpn_remote_status",
    "get_printer_status",
    "get_privacy_security_status",
    "get_hardware_status",
    "get_storage_status",
    "get_os_identity_status",
    "get_nixos_status",
    "get_ledger_status",
    "get_session_restore_status",
    "get_locale_status",
    "get_applications_status",
    "get_theme_status",
    "get_dnd_status",
    "get_ai_status",
]
