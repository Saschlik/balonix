"""
BalonixOS Vision Domain
Multimodal desktop capture, active-window screenshotting, and vision analysis.
Enforces SecretShield to strictly prevent capturing sensitive applications.
"""

import os
import sys
import json
import base64
import subprocess
from typing import Dict, Any, Optional, Tuple

from balo_engine.config import SENSITIVE_APP_IDS, RUNTIME_DIR
from balo_engine.context import ContextEngine


class VisionDomain:
    """Manages Wayland/Niri screen capture, window capture, and multimodal preparation."""

    SNAPSHOT_DIR = os.path.join(RUNTIME_DIR, "vision")

    @classmethod
    def _ensure_dir(cls) -> str:
        os.makedirs(cls.SNAPSHOT_DIR, mode=0o700, exist_ok=True)
        return cls.SNAPSHOT_DIR

    @classmethod
    def capture_window(
        cls,
        downscale: bool = True,
        max_dim: int = 1024,
        quality: int = 80,
    ) -> Dict[str, Any]:
        """
        Captures the currently focused window in Niri.
        Enforces SecretShield against sensitive application IDs.
        """
        cls._ensure_dir()
        focused = ContextEngine.get_focused_window()

        app_id = focused.get("app_id", "").lower()
        title = focused.get("title", "")

        # Level 0 Security: SecretShield
        if any(sens in app_id for sens in SENSITIVE_APP_IDS):
            return {
                "success": False,
                "error": f"SecretShield aktiv: Erfassen von sicherheitsrelevanten Fenstern ('{app_id}') ist blockiert.",
                "security_block": True,
            }

        # Query Niri for focused window or output
        output_file = os.path.join(cls.SNAPSHOT_DIR, "focused_window.jpg")

        # In Niri, we can determine active output or use grim with geometry/output
        active_output = ContextEngine.get_active_output()

        try:
            # First attempt: Capture active output with grim, optionally downscaling via magick
            # Safe process pipeline without shell=True
            grim_cmd = ["grim", "-o", active_output, "-"] if active_output else ["grim", "-"]
            magick_cmd = [
                "magick", "-", "-resize", f"{int(max_dim)}x{int(max_dim)}>",
                "-quality", str(int(quality)), f"jpg:{output_file}"
            ]
            
            p1 = subprocess.Popen(grim_cmd, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
            p2 = subprocess.Popen(magick_cmd, stdin=p1.stdout, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
            if p1.stdout:
                p1.stdout.close()
            _, err2 = p2.communicate(timeout=5)
            p1.wait(timeout=5)

            if p2.returncode != 0 or not os.path.exists(output_file):
                # Fallback: Capture full screen without -o
                p1 = subprocess.Popen(["grim", "-"], stdout=subprocess.PIPE, stderr=subprocess.PIPE)
                p2 = subprocess.Popen(magick_cmd, stdin=p1.stdout, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
                if p1.stdout:
                    p1.stdout.close()
                _, err2 = p2.communicate(timeout=5)
                p1.wait(timeout=5)

            if not os.path.exists(output_file):
                return {"success": False, "error": f"Screenshot fehlgeschlagen: {err2.decode('utf-8', errors='ignore') if err2 else ''}"}

            file_size_kb = round(os.path.getsize(output_file) / 1024, 1)

            return {
                "success": True,
                "path": output_file,
                "app_id": app_id,
                "title": title,
                "output": active_output,
                "size_kb": file_size_kb,
                "format": "jpeg",
            }
        except Exception as e:
            return {"success": False, "error": str(e)}

    @classmethod
    def capture_screen(
        cls,
        output_name: Optional[str] = None,
        max_dim: int = 1280,
        quality: int = 80,
    ) -> Dict[str, Any]:
        """Captures an entire monitor or active monitor. Enforces SecretShield."""
        cls._ensure_dir()
        focused = ContextEngine.get_focused_window()
        app_id = focused.get("app_id", "").lower()
        if any(sens in app_id for sens in SENSITIVE_APP_IDS):
            return {
                "success": False,
                "error": f"SecretShield aktiv: Erfassen des Bildschirms mit sensibler App ('{app_id}') ist blockiert.",
                "security_block": True,
            }

        target_output = output_name or ContextEngine.get_active_output()
        # Sanitize output name
        safe_target = "".join(c for c in target_output if c.isalnum() or c in "-_")
        output_file = os.path.join(cls.SNAPSHOT_DIR, f"screen_{safe_target or 'default'}.jpg")

        try:
            grim_cmd = ["grim", "-o", target_output, "-"] if target_output else ["grim", "-"]
            magick_cmd = [
                "magick", "-", "-resize", f"{int(max_dim)}x{int(max_dim)}>",
                "-quality", str(int(quality)), f"jpg:{output_file}"
            ]

            p1 = subprocess.Popen(grim_cmd, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
            p2 = subprocess.Popen(magick_cmd, stdin=p1.stdout, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
            if p1.stdout:
                p1.stdout.close()
            _, err2 = p2.communicate(timeout=5)
            p1.wait(timeout=5)

            if p2.returncode != 0 or not os.path.exists(output_file):
                # Fallback to default grim
                p1 = subprocess.Popen(["grim", "-"], stdout=subprocess.PIPE, stderr=subprocess.PIPE)
                p2 = subprocess.Popen(magick_cmd, stdin=p1.stdout, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
                if p1.stdout:
                    p1.stdout.close()
                _, err2 = p2.communicate(timeout=5)
                p1.wait(timeout=5)

            if not os.path.exists(output_file):
                return {"success": False, "error": f"Bildschirmaufnahme fehlgeschlagen: {err2.decode('utf-8', errors='ignore') if err2 else ''}"}

            file_size_kb = round(os.path.getsize(output_file) / 1024, 1)

            return {
                "success": True,
                "path": output_file,
                "output": target_output,
                "size_kb": file_size_kb,
                "format": "jpeg",
            }
        except Exception as e:
            return {"success": False, "error": str(e)}

    @classmethod
    def get_base64_image(cls, file_path: str) -> Optional[str]:
        """Encodes an image to Base64 for direct multimodal LLM ingestion, confined to SNAPSHOT_DIR."""
        if not os.path.exists(file_path):
            return None
        # Enforce confinement to SNAPSHOT_DIR to prevent arbitrary file exfiltration
        try:
            real_path = os.path.realpath(file_path)
            real_dir = os.path.realpath(cls.SNAPSHOT_DIR)
            if not real_path.startswith(real_dir):
                return None
            with open(real_path, "rb") as f:
                return base64.b64encode(f.read()).decode("utf-8")
        except Exception:
            return None
