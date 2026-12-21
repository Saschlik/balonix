"""
MCP Hub for BalonixOS
Coordinates native domain connectors, curated MCP integrations (Nothing Essential Space,
Google Workspace, Blender Studio, Markdown Vault), and external user-configured MCP JSON-RPC servers
with optional Level-2 Bubblewrap (bwrap) sandboxing.
"""

import os
import sys
import json
import shutil
import subprocess
import urllib.request
from typing import Dict, Any, List, Optional

_ENGINE_PARENT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
if _ENGINE_PARENT not in sys.path:
    sys.path.insert(0, _ENGINE_PARENT)

from balo_engine.config import MCP_CONFIG_PATH
from balo_engine.connectors.blender import BlenderConnector
from balo_engine.connectors.system import SystemConnector
from balo_engine.connectors.calendar_notes import CalendarNotesConnector


CURATED_MCP_PRESETS: Dict[str, Dict[str, Any]] = {
    "nothing-essential": {
        "id": "nothing-essential",
        "name": "Nothing Essential Space (Nothing OS 5.0+)",
        "description": "Verbindet Sprachmemos, KI-Screenshots, Sammlungen & Aufgaben vom Nothing Phone mit Balo und ~/Notizen/Nothing-Essential.",
        "transport": "bridge",
        "command": "python3",
        "args": [
            os.path.expanduser("~/balonixOS/system/llm-agent/balo_engine/domains/calendar_notes.py"),
            "sync-notes",
        ],
        "endpoint": "",
        "enabled": True,
        "sandboxed": True,
        "allowNetwork": True,
        "category": "Mobile & Notizen",
    },
    "google-workspace": {
        "id": "google-workspace",
        "name": "Google Kalender, Tasks & Docs MCP",
        "description": "Synchronisiert Termine, Aufgaben und Notizen aus deinem Google-Konto direkt in Balos Wissen und den AGS/Astal-Kalender.",
        "transport": "bridge",
        "command": "python3",
        "args": [
            os.path.expanduser("~/balonixOS/scripts/calendar/sync_calendar.py"),
            "sync",
        ],
        "endpoint": "",
        "enabled": True,
        "sandboxed": True,
        "allowNetwork": True,
        "category": "Kalender & Cloud",
    },
    "blender-studio": {
        "id": "blender-studio",
        "name": "Blender 3D & Creative Studio MCP",
        "description": "Steuert Blender-Szenen, Materialien, Kamera-Setups und Render-Queues direkt über Balo.",
        "transport": "native",
        "command": "",
        "args": [],
        "endpoint": "unix:///run/user/1000/blender-mcp.sock",
        "enabled": True,
        "sandboxed": True,
        "allowNetwork": False,
        "category": "Creative & Design",
    },
    "markdown-vault": {
        "id": "markdown-vault",
        "name": "Balonix Markdown Vault (~/Notizen)",
        "description": "Lokaler Echtzeit-Zugriff auf alle Markdown-Notizen, Projekt-Briefings und #Tags in ~/Notizen.",
        "transport": "native",
        "command": "",
        "args": [],
        "endpoint": os.path.expanduser("~/Notizen"),
        "enabled": True,
        "sandboxed": True,
        "allowNetwork": False,
        "category": "Wissen & Notizen",
    },
}


class MCPHub:
    """Central gateway for Model Context Protocol tools in BalonixOS."""

    _NATIVE_CONNECTORS = {
        "system": SystemConnector,
        "calendar_notes": CalendarNotesConnector,
        "blender": BlenderConnector,
    }

    @classmethod
    def ensure_mcp_config(cls) -> Dict[str, Any]:
        """Loads ~/.config/balonix/mcp_servers.json or initializes it with curated defaults."""
        os.makedirs(os.path.dirname(MCP_CONFIG_PATH), exist_ok=True)
        cfg: Dict[str, Any] = {"mcpServers": {}}
        if os.path.exists(MCP_CONFIG_PATH):
            try:
                with open(MCP_CONFIG_PATH, "r", encoding="utf-8") as f:
                    loaded = json.load(f)
                if isinstance(loaded, dict) and isinstance(loaded.get("mcpServers"), dict):
                    cfg = loaded
            except Exception:
                pass

        changed = False
        for preset_id, preset_def in CURATED_MCP_PRESETS.items():
            if preset_id not in cfg["mcpServers"]:
                cfg["mcpServers"][preset_id] = dict(preset_def)
                changed = True

        if changed or not os.path.exists(MCP_CONFIG_PATH):
            cls.save_mcp_config(cfg)
        return cfg

    @classmethod
    def save_mcp_config(cls, cfg: Dict[str, Any]) -> None:
        os.makedirs(os.path.dirname(MCP_CONFIG_PATH), exist_ok=True)
        with open(MCP_CONFIG_PATH, "w", encoding="utf-8") as f:
            json.dump(cfg, f, indent=2, ensure_ascii=False)

    @classmethod
    def get_servers_status(cls) -> List[Dict[str, Any]]:
        """Returns all configured MCP servers with live status for balonix-settings."""
        cfg = cls.ensure_mcp_config()
        servers = []
        for srv_id, srv in cfg.get("mcpServers", {}).items():
            item = dict(srv)
            item["id"] = srv_id
            item.setdefault("name", srv_id)
            item.setdefault("description", "Benutzerdefinierter MCP-Server")
            item.setdefault("transport", "stdio")
            item.setdefault("enabled", True)
            item.setdefault("sandboxed", True)
            item.setdefault("allowNetwork", False)
            item["isPreset"] = srv_id in CURATED_MCP_PRESETS
            servers.append(item)
        return servers

    @classmethod
    def toggle_server(cls, server_id: str, enabled: Optional[bool] = None) -> bool:
        cfg = cls.ensure_mcp_config()
        srv = cfg["mcpServers"].get(server_id)
        if not srv:
            return False
        if enabled is None:
            srv["enabled"] = not srv.get("enabled", True)
        else:
            srv["enabled"] = bool(enabled)
        cls.save_mcp_config(cfg)
        return srv["enabled"]

    @classmethod
    def add_or_update_server(
        cls,
        server_id: str,
        name: str,
        transport: str = "stdio",
        command: str = "",
        args: Optional[List[str]] = None,
        endpoint: str = "",
        description: str = "",
        sandboxed: bool = True,
        allow_network: bool = True,
    ) -> Dict[str, Any]:
        cfg = cls.ensure_mcp_config()
        clean_id = server_id.strip().lower().replace(" ", "-") or "custom-mcp"
        entry = cfg["mcpServers"].get(clean_id, {})
        entry.update({
            "id": clean_id,
            "name": name.strip() or clean_id,
            "description": description.strip() or f"Externer MCP-Server ({transport})",
            "transport": transport.strip() or "stdio",
            "command": command.strip(),
            "args": list(args or []),
            "endpoint": endpoint.strip(),
            "enabled": True,
            "sandboxed": bool(sandboxed),
            "allowNetwork": bool(allow_network),
            "category": entry.get("category", "Custom MCP"),
        })
        cfg["mcpServers"][clean_id] = entry
        cls.save_mcp_config(cfg)
        return entry

    @classmethod
    def remove_server(cls, server_id: str) -> bool:
        cfg = cls.ensure_mcp_config()
        if server_id in cfg["mcpServers"]:
            if server_id in CURATED_MCP_PRESETS:
                cfg["mcpServers"][server_id]["enabled"] = False
            else:
                del cfg["mcpServers"][server_id]
            cls.save_mcp_config(cfg)
            return True
        return False

    @classmethod
    def _wrap_in_bwrap(cls, cmd_list: List[str], allow_network: bool = False) -> List[str]:
        """Wraps an external MCP stdio command in a Level-2 Bubblewrap sandbox. Fails closed if bwrap is missing."""
        if not shutil.which("bwrap"):
            raise RuntimeError("Sicherheitsfehler: Bubblewrap (bwrap) ist nicht verfügbar — Ausführung verweigert.")
        home = os.path.expanduser("~")
        user = os.environ.get("USER", "balo")
        bwrap_cmd = [
            "bwrap",
            "--clearenv",
            "--die-with-parent",
            "--unshare-pid",
            "--unshare-ipc",
            "--unshare-uts",
            "--ro-bind", "/nix", "/nix",
            "--ro-bind", "/etc", "/etc",
            "--ro-bind", "/run/current-system", "/run/current-system",
            "--dev", "/dev",
            "--proc", "/proc",
            "--tmpfs", "/tmp",
            "--tmpfs", "/etc/ssh",
            "--tmpfs", "/run/agenix",
            "--ro-bind-try", os.path.join(home, ".config", "balonix"), os.path.join(home, ".config", "balonix"),
            "--bind-try", os.path.join(home, "Notizen"), os.path.join(home, "Notizen"),
            "--setenv", "PATH", "/run/current-system/sw/bin:/bin:/usr/bin",
            "--setenv", "HOME", home,
            "--setenv", "USER", user,
            "--setenv", "LANG", os.environ.get("LANG", "de_DE.UTF-8"),
        ]
        if not allow_network:
            bwrap_cmd.append("--unshare-net")
        bwrap_cmd.extend(cmd_list)
        return bwrap_cmd

    @classmethod
    def _query_stdio_mcp(cls, srv_def: Dict[str, Any], method: str, params: Optional[Dict[str, Any]] = None) -> Dict[str, Any]:
        """Executes a single JSON-RPC 2.0 request against an external stdio MCP server."""
        command = srv_def.get("command", "").strip()
        if not command:
            return {"error": "Kein Startbefehl für MCP-Server hinterlegt."}
        cmd_list = [command] + [str(a) for a in srv_def.get("args", [])]
        if srv_def.get("sandboxed", True):
            cmd_list = cls._wrap_in_bwrap(cmd_list, allow_network=srv_def.get("allowNetwork", False))

        init_req = {
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "protocolVersion": "2024-11-05",
                "capabilities": {},
                "clientInfo": {"name": "balonix-mcp-hub", "version": "2.0.0"},
            },
        }
        call_req = {
            "jsonrpc": "2.0",
            "id": 2,
            "method": method,
            "params": params or {},
        }
        payload = json.dumps(init_req) + "\n" + json.dumps(call_req) + "\n"
        try:
            proc = subprocess.run(
                cmd_list,
                input=payload,
                capture_output=True,
                text=True,
                timeout=6.0,
            )
            for line in reversed(proc.stdout.splitlines()):
                line = line.strip()
                if line.startswith("{") and '"jsonrpc"' in line:
                    parsed = json.loads(line)
                    if parsed.get("id") == 2:
                        return parsed.get("result", parsed)
            return {"stdout": proc.stdout.strip()[:500]}
        except Exception as e:
            return {"error": str(e)}

    @classmethod
    def list_all_tools(cls) -> List[Dict[str, Any]]:
        """Returns all available tools across native and active external MCP servers."""
        tools = []
        cfg = cls.ensure_mcp_config()
        servers = cfg.get("mcpServers", {})

        for namespace, connector in cls._NATIVE_CONNECTORS.items():
            if namespace == "blender" and not servers.get("blender-studio", {}).get("enabled", True):
                continue
            for tool in connector.get_tools_manifest():
                tool_copy = dict(tool)
                tool_copy["namespace"] = namespace
                tools.append(tool_copy)

        for srv_id, srv_def in servers.items():
            if not srv_def.get("enabled", True):
                continue
            if srv_id == "nothing-essential":
                tools.append({
                    "name": "nothing_essential_sync",
                    "namespace": "nothing-essential",
                    "description": "Synchronisiert Sprachnotizen, KI-Captures und Aufgaben aus Nothing Essential Space (Nothing OS 5.0+).",
                    "inputSchema": {"type": "object", "properties": {"query": {"type": "string"}}},
                })
            elif srv_id not in CURATED_MCP_PRESETS:
                tools.append({
                    "name": f"mcp_{srv_id.replace('-', '_')}",
                    "namespace": srv_id,
                    "description": srv_def.get("description", f"Externer MCP-Server {srv_def.get('name', srv_id)}"),
                    "inputSchema": {"type": "object", "properties": {"action": {"type": "string"}}},
                })

        return tools

    @classmethod
    def call_tool(cls, name: str, arguments: Dict[str, Any]) -> Dict[str, Any]:
        """Dispatches a tool call to the appropriate native or external MCP connector."""
        for namespace, connector in cls._NATIVE_CONNECTORS.items():
            manifest = connector.get_tools_manifest()
            if any(t["name"] == name for t in manifest):
                return connector.call_tool(name, arguments)

        if name == "nothing_essential_sync":
            from balo_engine.domains.calendar_notes import CalendarNotesDomain
            sync_res = CalendarNotesDomain.sync_notes_vault()
            q = str(arguments.get("query", ""))
            search_res = CalendarNotesDomain.search_calendar_and_notes(q)
            return {"status": "ok", "sync": sync_res, "essential_notes": search_res.get("matched_notes", [])}

        cfg = cls.ensure_mcp_config()
        for srv_id, srv_def in cfg.get("mcpServers", {}).items():
            if not srv_def.get("enabled", True):
                continue
            tool_prefix = f"mcp_{srv_id.replace('-', '_')}"
            if name == tool_prefix or name.startswith(f"{srv_id}."):
                return cls._query_stdio_mcp(srv_def, "tools/call", {"name": name, "arguments": arguments})

        return {"error": f"Tool '{name}' wurde im MCP-Katalog nicht gefunden."}

    @classmethod
    def get_lean_tools_prompt(cls) -> str:
        """
        Generates a token-lean summary of tools for local LLM system prompts,
        preventing Context Window Exhaustion.
        """
        lines = ["VERFÜGBARE MCP-WERKZEUGE & VERBUNDENE DIENSTE (JSON-Aufruf):"]
        for tool in cls.list_all_tools():
            lines.append(f"- {tool['name']} [{tool.get('namespace', 'core')}]: {tool['description']}")
        return "\n".join(lines)
