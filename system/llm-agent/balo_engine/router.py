"""
LLMRouter for BalonixOS
Bridges requests securely over the Unix Domain Socket (/run/user/.../llm.sock).
"""

import json
import socket
from typing import Dict, Any, Optional

from balo_engine.config import LLM_SOCKET, DEFAULT_MODEL
from balo_engine.context import ContextEngine
from balo_engine.actions import ActionEngine


class LLMRouter:
    """Sends inference requests to the local LLM over a secure Unix socket."""

    @staticmethod
    def query_socket(payload: Dict[str, Any], timeout: float = 30.0) -> Optional[str]:
        """Posts an HTTP JSON request through the private Unix domain socket."""
        try:
            s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
            s.settimeout(timeout)
            s.connect(LLM_SOCKET)

            body = json.dumps(payload)
            req = (
                f"POST /api/generate HTTP/1.1\r\n"
                f"Host: localhost\r\n"
                f"Content-Type: application/json\r\n"
                f"Content-Length: {len(body)}\r\n"
                f"Connection: close\r\n\r\n"
                f"{body}"
            )
            s.sendall(req.encode("utf-8"))

            resp = b""
            while True:
                chunk = s.recv(4096)
                if not chunk:
                    break
                resp += chunk
            s.close()

            parts = resp.split(b"\r\n\r\n", 1)
            if len(parts) < 2:
                return None

            raw_body = parts[1].decode("utf-8", errors="replace")
            # Streaming responses return multiple JSON lines; if stream=False, one JSON object is returned
            try:
                data = json.loads(raw_body)
                return data.get("response", "").strip()
            except json.JSONDecodeError:
                # Aggregate lines if streamed
                full_text = []
                for line in raw_body.splitlines():
                    if line.strip():
                        try:
                            d = json.loads(line)
                            full_text.append(d.get("response", ""))
                        except Exception:
                            pass
                return "".join(full_text).strip()
        except Exception as e:
            return None

    @classmethod
    def quick_reply(cls, model: str = DEFAULT_MODEL) -> Dict[str, Any]:
        """
        Gathers context from the focused window, asks the LLM for a reply,
        and injects the response directly into the active field.
        """
        win = ContextEngine.get_focused_window()
        sel = ContextEngine.get_active_selection()

        if sel.get("shield_active"):
            ActionEngine.notify_user(
                "Sicherheits-Sperre aktiv",
                sel.get("reason", "Passwort-Fenster geschützt."),
                urgency="critical",
            )
            return {"success": False, "error": sel.get("reason")}

        marked_text = sel.get("text")
        app_id = win.get("app_id", "Desktop")
        title = win.get("title", "")

        if not marked_text:
            ActionEngine.notify_user(
                "Kein Text markiert",
                "Bitte markiere den Text im Chat oder Dokument, auf den geantwortet werden soll.",
                urgency="low",
            )
            return {"success": False, "error": "Kein Text markiert."}

        ActionEngine.notify_user("✦ Balonix Co-Pilot", f"Denke nach für '{title or app_id}'...")

        prompt = (
            f"Du bist der Balonix Desktop Co-Pilot. Der Nutzer befindet sich in der App '{app_id}' ('{title}').\n"
            f"Folgender Text ist dort markiert:\n"
            f"\"\"\"\n{marked_text}\n\"\"\"\n\n"
            f"Aufgabe: Formuliere eine präzise, freundliche und passende Antwort oder Fortsetzung auf Deutsch.\n"
            f"WICHTIG: Gib AUSSCHLIESSLICH den reinen Antworttext aus, ohne Begrüßungsfloskeln an mich, ohne Einleitung, ohne Erklärungen und ohne Anführungszeichen."
        )

        payload = {
            "model": model,
            "prompt": prompt,
            "stream": False,
            "options": {"temperature": 0.4, "num_predict": 150},
        }

        reply = cls.query_socket(payload)
        if not reply:
            ActionEngine.notify_user("Fehler", "Lokales LLM hat nicht geantwortet.", urgency="critical")
            return {"success": False, "error": "LLM hat nicht geantwortet."}

        # Inject answer into focused window
        inject_res = ActionEngine.type_into_focus(reply)
        return {
            "success": inject_res.get("success", False),
            "generated_text": reply,
            "target_app": app_id,
            "injection_result": inject_res,
        }
