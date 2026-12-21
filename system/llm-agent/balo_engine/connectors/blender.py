"""
Blender MCP Connector for BalonixOS
Controls Blender deterministically via Python IPC (bpy) instead of fragile pixel-clicking.
"""

import os
import json
import socket
import subprocess
from typing import Dict, Any, List

from balo_engine.config import BLENDER_SOCKET_PATH


class BlenderConnector:
    """Connects to Blender via Unix Domain Socket or headless Python execution."""

    @classmethod
    def get_tools_manifest(cls) -> List[Dict[str, Any]]:
        """Returns standard MCP tool specifications."""
        return [
            {
                "name": "blender_exec_python",
                "description": "Führt Python-Code direkt in Blenders bpy-Laufzeitumgebung aus.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "code": {"type": "string", "description": "Python-Befehle mit import bpy"}
                    },
                    "required": ["code"],
                },
            },
            {
                "name": "blender_add_mesh",
                "description": "Erstellt ein 3D-Primitiv in Blender (cube, cylinder, monkey, uv_sphere).",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "mesh_type": {
                            "type": "string",
                            "enum": ["cube", "cylinder", "monkey", "uv_sphere"],
                            "description": "Typ des 3D-Objekts",
                        },
                        "location": {
                            "type": "array",
                            "items": {"type": "number"},
                            "description": "[x, y, z] Koordinaten",
                        },
                    },
                    "required": ["mesh_type"],
                },
            },
            {
                "name": "blender_setup_studio_lighting",
                "description": "Richtet ein 3-Punkt-Studio-Licht (Key, Fill, Rim) und eine Kamera in Blender ein.",
                "inputSchema": {"type": "object", "properties": {}},
            },
        ]

    @classmethod
    def call_tool(cls, name: str, arguments: Dict[str, Any]) -> Dict[str, Any]:
        """Dispatches an MCP tool call."""
        if name == "blender_exec_python":
            return cls.exec_python(arguments.get("code", ""))
        elif name == "blender_add_mesh":
            mesh_type = arguments.get("mesh_type", "cube")
            loc = arguments.get("location", [0.0, 0.0, 0.0])
            code = cls._generate_mesh_code(mesh_type, loc)
            return cls.exec_python(code)
        elif name == "blender_setup_studio_lighting":
            code = (
                "import bpy\n"
                "# Key Light\n"
                "bpy.ops.object.light_add(type='AREA', location=(4, -4, 5))\n"
                "key = bpy.context.active_object\n"
                "key.data.energy = 800\n"
                "key.name = 'KeyLight'\n"
                "# Fill Light\n"
                "bpy.ops.object.light_add(type='AREA', location=(-4, -2, 3))\n"
                "fill = bpy.context.active_object\n"
                "fill.data.energy = 300\n"
                "fill.name = 'FillLight'\n"
                "# Rim Light\n"
                "bpy.ops.object.light_add(type='SPOT', location=(0, 4, 4))\n"
                "rim = bpy.context.active_object\n"
                "rim.data.energy = 500\n"
                "rim.name = 'RimLight'\n"
            )
            return cls.exec_python(code)
        else:
            return {"error": f"Unbekanntes Blender-Werkzeug: '{name}'"}

    @classmethod
    def exec_python(cls, code: str) -> Dict[str, Any]:
        """Executes python code via the Blender IPC socket or background runner."""
        # 1. Check if live Blender IPC socket exists
        if os.path.exists(BLENDER_SOCKET_PATH):
            try:
                s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
                s.settimeout(2.0)
                s.connect(BLENDER_SOCKET_PATH)
                req = json.dumps({"type": "exec", "code": code}) + "\n"
                s.sendall(req.encode())
                res = s.recv(4096).decode()
                s.close()
                return {"success": True, "output": res.strip()}
            except Exception as e:
                pass

        # 2. Check if blender binary exists on host
        try:
            res = subprocess.run(
                ["blender", "--background", "--python-expr", code],
                capture_output=True,
                text=True,
                timeout=10.0,
            )
            return {
                "success": res.returncode == 0,
                "output": res.stdout[-500:],
                "executed_mode": "headless_background",
            }
        except FileNotFoundError:
            return {
                "success": False,
                "error": "Blender ist noch nicht installiert. (Befehl zum Installieren: balo-engine install-app blender)",
                "code_prepared": code,
            }
        except Exception as e:
            return {"success": False, "error": str(e)}

    @staticmethod
    def _generate_mesh_code(mesh_type: str, loc: List[float]) -> str:
        loc_str = f"({loc[0]}, {loc[1]}, {loc[2]})"
        if mesh_type == "cube":
            return f"import bpy; bpy.ops.mesh.primitive_cube_add(location={loc_str})"
        elif mesh_type == "cylinder":
            return f"import bpy; bpy.ops.mesh.primitive_cylinder_add(location={loc_str})"
        elif mesh_type == "monkey":
            return f"import bpy; bpy.ops.mesh.primitive_monkey_add(location={loc_str})"
        elif mesh_type == "uv_sphere":
            return f"import bpy; bpy.ops.mesh.primitive_uv_sphere_add(location={loc_str})"
        return f"import bpy; bpy.ops.mesh.primitive_cube_add(location={loc_str})"
