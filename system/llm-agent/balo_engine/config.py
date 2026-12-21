"""
Configuration & Invariants for BalonixOS Agentic Desktop Engine
"""

import os

UID = os.getuid()
RUNTIME_DIR = os.environ.get("XDG_RUNTIME_DIR", f"/run/user/{UID}")
BALONIX_DIR = os.path.join(RUNTIME_DIR, "balonix")
LLM_SOCKET = os.path.join(BALONIX_DIR, "llm.sock")
ENGINE_SOCKET = os.path.join(BALONIX_DIR, "balo-engine.sock")

DEFAULT_MODEL = os.environ.get("BALONIX_MODEL", "gemma4:e2b")
FALLBACK_MODEL = "qwen2.5:0.5b"

# Level 0 Shield: Apps that must NEVER be inspected for clipboard/context
SENSITIVE_APP_IDS = {
    "keepassxc",
    "org.keepassxc.KeePassXC",
    "bitwarden",
    "com.bitwarden.desktop",
    "1password",
    "com.onepassword.OnePassword",
    "seahorse",
    "org.gnome.Seahorse",
}

# Level 3 Shield: Terminal apps that must NOT receive untrusted raw text injection
TERMINAL_APP_IDS = {
    "ghostty",
    "com.mitchellh.ghostty",
    "foot",
    "kitty",
    "alacritty",
    "org.wezfurlong.wezterm",
    "wezterm",
    "xterm",
}

MCP_CONFIG_PATH = os.path.expanduser("~/.config/balonix/mcp_servers.json")
BLENDER_SOCKET_PATH = os.path.join(RUNTIME_DIR, "blender-mcp.sock")
