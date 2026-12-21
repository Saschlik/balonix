"""Action Handler Registry — aggregates all domain handler maps with duplicate detection."""

from collections.abc import Callable

from . import apps_ai, audio_display, input_devices, network_devices, niri_theme, system_nix

ACTION_HANDLERS: dict[str, Callable[[list], object]] = {}

for _mod in (audio_display, niri_theme, input_devices, network_devices, apps_ai, system_nix):
    for _action_name, _fn in _mod.HANDLERS.items():
        if _action_name in ACTION_HANDLERS:
            raise RuntimeError(f"Duplicate action handler: {_action_name}")
        ACTION_HANDLERS[_action_name] = _fn

__all__ = ["ACTION_HANDLERS"]
