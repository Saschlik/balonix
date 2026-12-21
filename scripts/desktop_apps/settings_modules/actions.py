#!/usr/bin/env python3
"""
BalonixOS Settings Backend — Action Dispatcher Facade.
Delegates system actions triggered by the Settings UI, Astal widgets, or CLI
to modular domain handlers in ``settings_modules.action_handlers``.
"""

import json

from .action_handlers import ACTION_HANDLERS
from .action_handlers.helpers import (
    _children_of,
    _ensure_writable_mimeapps,
    _mutate_persona,
    _resolve_open_config_path,
    _restart_shell,
    _shell_pids,
    _toggle_input_flag,
    _update_tablet_mouse_settings,
)
from .status import get_full_status


def list_registered_actions() -> set[str]:
    """Return the set of all registered backend action IDs."""
    return set(ACTION_HANDLERS.keys())


def handle_action(action, args):
    """Execute a system action triggered by the Settings UI."""
    handler = ACTION_HANDLERS.get(action)
    if handler is not None:
        handled_output = handler(args)
        if handled_output is True:
            return
    print(json.dumps(get_full_status()))


__all__ = [
    "ACTION_HANDLERS",
    "list_registered_actions",
    "handle_action",
    "_ensure_writable_mimeapps",
    "_mutate_persona",
    "_resolve_open_config_path",
    "_update_tablet_mouse_settings",
    "_shell_pids",
    "_children_of",
    "_restart_shell",
    "_toggle_input_flag",
]
