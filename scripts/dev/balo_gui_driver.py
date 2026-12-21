#!/usr/bin/env python3
"""
BalonixOS Unified GUI Test Driver & Virtual User Automation
Allows autonomous agents (Antigravity/Balo) and developers to inspect,
click, type, hotkey, and screenshot the Wayland/Niri desktop just like a real user.

Uses:
- grim: Screenshot capture per output or full virtual desktop
- wlrctl: Wayland pointer movement, clicking, and window management
- wtype: Wayland virtual keyboard text input and key combinations
- niri msg: IPC queries for outputs, windows, and window focusing
- AGS/Astal IPC: Deterministic widget/pill/launcher manipulation
"""

import sys
import os
import time
import json
import glob
import shutil
import argparse
import subprocess
from typing import Dict, Any, List, Optional, Tuple

REPO_PATH = os.path.abspath(os.path.join(os.path.dirname(__file__), "../.."))

class BaloGuiDriver:
    def __init__(self):
        self.wlrctl_bin = self._find_bin("wlrctl", ["/nix/store/*-wlrctl-*/bin/wlrctl"])
        self.wtype_bin = self._find_bin("wtype", ["/nix/store/*-wtype-*/bin/wtype"])
        self.grim_bin = self._find_bin("grim", ["/nix/store/*-grim-*/bin/grim"])
        self.ffmpeg_bin = self._find_bin("ffmpeg", ["/nix/store/*-ffmpeg-*/bin/ffmpeg"])
        self.wf_recorder_bin = self._find_bin("wf-recorder", ["/nix/store/*-wf-recorder-*/bin/wf-recorder"])
        self.niri_bin = shutil.which("niri") or "niri"
        self.astal_ipc = os.path.join(REPO_PATH, "configs/astal/astal-ipc.sh")

    def _find_bin(self, name: str, fallbacks: List[str]) -> str:
        found = shutil.which(name)
        if found:
            return found
        for pattern in fallbacks:
            matches = glob.glob(pattern)
            if matches:
                return sorted(matches, reverse=True)[0]
        return name

    def get_outputs(self) -> Dict[str, Any]:
        """Queries Niri for all connected monitors and logical coordinates."""
        try:
            res = subprocess.run([self.niri_bin, "msg", "--json", "outputs"],
                                 stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, timeout=2.0)
            if res.returncode == 0 and res.stdout.strip():
                return json.loads(res.stdout)
        except Exception as e:
            sys.stderr.write(f"Warning: Failed to query niri outputs: {e}\n")
        return {}

    def get_windows(self) -> List[Dict[str, Any]]:
        """Queries Niri for all open windows."""
        try:
            res = subprocess.run([self.niri_bin, "msg", "--json", "windows"],
                                 stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, timeout=2.0)
            if res.returncode == 0 and res.stdout.strip():
                return json.loads(res.stdout)
        except Exception as e:
            sys.stderr.write(f"Warning: Failed to query niri windows: {e}\n")
        return []

    def get_focused_window(self) -> Optional[Dict[str, Any]]:
        """Finds the currently focused or most recently active window."""
        windows = self.get_windows()
        for w in windows:
            if w.get("is_focused") and w.get("app_id") not in ("quickshell", "ags", "balonix-shell", "io.Astal.balonix-shell"):
                return w
        if windows:
            def get_ts(w):
                ft = w.get("focus_timestamp") or {}
                return (ft.get("secs", 0), ft.get("nanos", 0))
            app_wins = [w for w in windows if w.get("app_id") and w.get("app_id") not in ("quickshell", "ags", "balonix-shell", "io.Astal.balonix-shell")]
            if app_wins:
                app_wins.sort(key=get_ts, reverse=True)
                return app_wins[0]
            windows.sort(key=get_ts, reverse=True)
            return windows[0]
        return None

    def resolve_coordinates(self, x: int, y: int, output_name: Optional[str] = None) -> Tuple[int, int]:
        """Converts output-relative coordinates to global compositor coordinates."""
        if not output_name:
            return (x, y)
        outputs = self.get_outputs()
        if output_name in outputs:
            logical = outputs[output_name].get("logical", {})
            ox = logical.get("x", 0)
            oy = logical.get("y", 0)
            return (ox + x, oy + y)
        return (x, y)

    def move_pointer(self, global_x: int, global_y: int, output_name: Optional[str] = None):
        """Moves cursor to an absolute global coordinate by resetting then displacing."""
        # Reset to top-left boundary (-30000, -30000)
        subprocess.run([self.wlrctl_bin, "pointer", "move", "-30000", "-30000"],
                       stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=2.0)
        time.sleep(0.02)

        # In multi-monitor layouts with vertical offsets, direct diagonal moves
        # can cross void space and be clamped at monitor edges.
        # We navigate via an overlap corridor if output_name has a Y offset:
        corridor_y = None
        if output_name:
            outputs = self.get_outputs()
            if output_name in outputs:
                logical = outputs[output_name].get("logical", {})
                oy = logical.get("y", 0)
                oh = logical.get("height", 1080)
                corridor_y = oy + int(oh / 2)

        if corridor_y is not None and corridor_y > 0 and global_x > 0:
            subprocess.run([self.wlrctl_bin, "pointer", "move", "0", str(corridor_y)],
                           stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=2.0)
            time.sleep(0.02)
            subprocess.run([self.wlrctl_bin, "pointer", "move", str(global_x), "0"],
                           stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=2.0)
            time.sleep(0.02)
            dy = global_y - corridor_y
            subprocess.run([self.wlrctl_bin, "pointer", "move", "0", str(dy)],
                           stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=2.0)
        else:
            subprocess.run([self.wlrctl_bin, "pointer", "move", str(global_x), str(global_y)],
                           stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=2.0)

    def click(self, x: int, y: int, button: str = "left", output_name: Optional[str] = None):
        """Moves to coordinate and clicks mouse button ('left', 'right', 'middle')."""
        gx, gy = self.resolve_coordinates(x, y, output_name)
        self.move_pointer(gx, gy, output_name)
        time.sleep(0.05)
        btn_arg = button.lower()
        subprocess.run([self.wlrctl_bin, "pointer", "click", btn_arg],
                       stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=2.0)

    def double_click(self, x: int, y: int, output_name: Optional[str] = None):
        """Executes a double click at target coordinates."""
        gx, gy = self.resolve_coordinates(x, y, output_name)
        self.move_pointer(gx, gy, output_name)
        time.sleep(0.05)
        subprocess.run([self.wlrctl_bin, "pointer", "click", "left"],
                       stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=2.0)
        time.sleep(0.08)
        subprocess.run([self.wlrctl_bin, "pointer", "click", "left"],
                       stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=2.0)

    def type_text(self, text: str, delay_ms: int = 0):
        """Types a plain text string into the active window."""
        args = [self.wtype_bin]
        if delay_ms > 0:
            args.extend(["-d", str(delay_ms)])
        args.extend(["--", text])
        res = subprocess.run(args, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, timeout=5.0)
        if res.returncode != 0:
            raise RuntimeError(f"wtype failed: {res.stderr}")

    def press_key(self, key_combo: str):
        """
        Presses a key or key combination.
        Supports combos like:
        - 'Return', 'Escape', 'Tab', 'BackSpace', 'space', 'Down', 'Up'
        - 'Mod+Space', 'Ctrl+c', 'Alt+Tab', 'Super+Return', 'Ctrl+Shift+p'
        """
        parts = [p.strip() for p in key_combo.replace("-", "+").split("+")]
        key = parts[-1]
        modifiers = parts[:-1]

        mod_map = {
            "ctrl": "ctrl",
            "control": "ctrl",
            "mod": "logo",
            "super": "logo",
            "win": "logo",
            "alt": "alt",
            "shift": "shift"
        }

        wtype_mods = [mod_map[m.lower()] for m in modifiers if m.lower() in mod_map]
        
        args = [self.wtype_bin]
        for m in wtype_mods:
            args.extend(["-M", m])
        
        # Handle special key name cases
        key_arg = key
        if key.lower() == "space":
            key_arg = "space"
        elif key.lower() == "enter":
            key_arg = "Return"
        elif key.lower() == "esc":
            key_arg = "Escape"
            
        args.extend(["-k", key_arg])
        
        for m in reversed(wtype_mods):
            args.extend(["-m", m])

        res = subprocess.run(args, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, timeout=3.0)
        if res.returncode != 0:
            raise RuntimeError(f"wtype key press failed for '{key_combo}': {res.stderr}")

    def focus_window(self, query: str) -> bool:
        """Focuses a window by id, app_id, or title substring."""
        windows = self.get_windows()
        target_win = None

        # Check numeric ID
        if query.isdigit():
            qid = int(query)
            for w in windows:
                if w.get("id") == qid:
                    target_win = w
                    break

        # Check app_id or title
        if not target_win:
            q_lower = query.lower()
            for w in windows:
                app_id = (w.get("app_id") or "").lower()
                title = (w.get("title") or "").lower()
                if q_lower in app_id or q_lower in title:
                    target_win = w
                    break

        if target_win:
            win_id = target_win["id"]
            res = subprocess.run([self.niri_bin, "msg", "action", "focus-window", "--id", str(win_id)],
                                 stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=2.0)
            return res.returncode == 0

        # Fallback to wlrctl toplevel focus
        res = subprocess.run([self.wlrctl_bin, "toplevel", "focus", f"app_id:{query}"],
                             stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=2.0)
        return res.returncode == 0

    def astal_call(self, target: str, method: str, *args) -> bool:
        """Triggers an AGS/Astal IPC call via the declarative shell wrapper."""
        key = (target, method)

        if key == ("settings", "toggle"):
            subprocess.Popen(
                ["uwsm", "app", "--", "balonix-settings"],
                stdout=subprocess.DEVNULL,
                stderr=subprocess.DEVNULL,
            )
            return True

        if key == ("lock", "lock"):
            # No lock screen is planned for BalonixOS (explicit user decision).
            return False

        if key == ("launcher", "openMode"):
            mode = str(args[0]) if args else "apps"
            command = ["toggle-radial"] if mode == "system" else ["toggle-apps"]
        else:
            command = {
                ("pill", "toggleChat"): ["toggle-omni"],
                ("pill", "toggleLauncher"): ["toggle-apps"],
                ("pill", "toggleDnd"): ["toggle-dnd"],
                ("pill", "ask"): ["ask", *[str(a) for a in args]],
                ("radial", "toggle"): ["toggle-radial"],
                ("audio", "raise"): ["audio", "raise"],
                ("audio", "lower"): ["audio", "lower"],
                ("audio", "toggleMute"): ["audio", "toggleMute"],
                ("brightness", "raise"): ["brightness", "raise"],
                ("brightness", "lower"): ["brightness", "lower"],
                ("theme", "reload"): ["theme-reload"],
                ("launcher", "toggle"): ["toggle-apps"],
            }.get(key)

        if command is None:
            return False

        cmd = ["bash", self.astal_ipc, *command]
        res = subprocess.run(cmd, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, timeout=3.0)
        return res.returncode == 0

    def quickshell_call(self, target: str, method: str, *args) -> bool:
        """Deprecated alias for astal_call (kept for agent compatibility)."""
        return self.astal_call(target, method, *args)

    def take_screenshot(self, output_name: Optional[str] = None, target_path: Optional[str] = None) -> str:
        """Takes a screenshot using grim and returns the absolute file path."""
        runtime_dir = os.environ.get("XDG_RUNTIME_DIR", f"/run/user/{os.getuid()}")
        if not target_path:
            timestamp = int(time.time())
            target_path = os.path.join(runtime_dir, f"balonix_gui_screen_{timestamp}.png")
            
        args = [self.grim_bin]
        if output_name:
            args.extend(["-o", output_name])
        args.append(target_path)

        res = subprocess.run(args, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, timeout=5.0)
        if res.returncode != 0:
            raise RuntimeError(f"grim failed: {res.stderr}")
        return os.path.abspath(target_path)

    def record_gif(self, duration_s: float = 3.0, geometry: Optional[str] = None, output_name: Optional[str] = None, target_path: Optional[str] = None, fps: int = 20) -> str:
        """Records screen activity via wf-recorder and converts it to a high-quality GIF using ffmpeg."""
        runtime_dir = os.environ.get("XDG_RUNTIME_DIR", f"/run/user/{os.getuid()}")
        duration_s = max(0.5, min(15.0, float(duration_s)))
        fps = max(5, min(30, int(fps)))
        
        if not target_path:
            timestamp = int(time.time())
            target_path = os.path.join(runtime_dir, f"balonix_gui_record_{timestamp}.gif")
            
        temp_mp4 = os.path.join(runtime_dir, f"rec_temp_{int(time.time() * 1000)}.mp4")
        
        wf_cmd = [self.wf_recorder_bin, "-f", temp_mp4]
        if geometry:
            wf_cmd.extend(["-g", geometry])
        elif output_name:
            wf_cmd.extend(["-o", output_name])
            
        try:
            proc = subprocess.Popen(wf_cmd, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            time.sleep(duration_s)
            proc.terminate()
            try:
                proc.wait(timeout=2.0)
            except subprocess.TimeoutExpired:
                proc.kill()
                
            if not os.path.exists(temp_mp4) or os.path.getsize(temp_mp4) == 0:
                raise RuntimeError("wf-recorder failed to create mp4 recording")
                
            vf = f"fps={fps},scale=800:-1:flags=lanczos,split[s0][s1];[s0]palettegen[p];[s1][p]paletteuse"
            conv_cmd = [self.ffmpeg_bin, "-y", "-i", temp_mp4, "-vf", vf, target_path]
            res = subprocess.run(conv_cmd, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, timeout=12.0)
            if res.returncode != 0:
                raise RuntimeError(f"ffmpeg GIF conversion failed: {res.stderr}")
                
            return os.path.abspath(target_path)
        finally:
            if os.path.exists(temp_mp4):
                try:
                    os.remove(temp_mp4)
                except Exception:
                    pass

    def inspect_ui(self) -> Dict[str, Any]:
        """Gathers full UI hierarchy, outputs, windows, and active state."""
        outputs = self.get_outputs()
        windows = self.get_windows()
        focused = self.get_focused_window()
        return {
            "focused_window": focused,
            "window_count": len(windows),
            "windows": [
                {
                    "id": w.get("id"),
                    "app_id": w.get("app_id"),
                    "title": w.get("title"),
                    "workspace_id": w.get("workspace_id"),
                    "is_focused": w.get("is_focused"),
                    "size": w.get("layout", {}).get("window_size")
                }
                for w in windows
            ],
            "outputs": [
                {
                    "name": name,
                    "logical": data.get("logical"),
                    "model": data.get("model")
                }
                for name, data in outputs.items()
            ]
        }

def main():
    parser = argparse.ArgumentParser(description="BalonixOS GUI Test Driver & Automation")
    subparsers = parser.add_subparsers(dest="action", required=True)

    # screenshot
    p_screen = subparsers.add_parser("screenshot", help="Capture a screenshot")
    p_screen.add_argument("--output", "-o", help="Target monitor/output (e.g. HDMI-A-1)")
    p_screen.add_argument("--path", "-p", help="Target image path")

    # click
    p_click = subparsers.add_parser("click", help="Click at coordinates")
    p_click.add_argument("x", type=int, help="X coordinate")
    p_click.add_argument("y", type=int, help="Y coordinate")
    p_click.add_argument("--button", "-b", default="left", choices=["left", "right", "middle"])
    p_click.add_argument("--output", "-o", help="Relative monitor name")

    # double-click
    p_dclick = subparsers.add_parser("double-click", help="Double click at coordinates")
    p_dclick.add_argument("x", type=int, help="X coordinate")
    p_dclick.add_argument("y", type=int, help="Y coordinate")
    p_dclick.add_argument("--output", "-o", help="Relative monitor name")

    # move
    p_move = subparsers.add_parser("move", help="Move cursor to coordinates")
    p_move.add_argument("x", type=int, help="X coordinate")
    p_move.add_argument("y", type=int, help="Y coordinate")
    p_move.add_argument("--output", "-o", help="Relative monitor name")

    # type
    p_type = subparsers.add_parser("type", help="Type string into focused window")
    p_type.add_argument("text", help="Text string to type")
    p_type.add_argument("--delay", "-d", type=int, default=0, help="Delay between keys in ms")

    # key
    p_key = subparsers.add_parser("key", help="Press key or key combo (e.g. Return, Mod+Space)")
    p_key.add_argument("combo", help="Key or combo name")

    # focus
    p_focus = subparsers.add_parser("focus", help="Focus a window by id, app_id, or title")
    p_focus.add_argument("query", help="Window query")

    # astal
    p_astal = subparsers.add_parser("astal", help="Trigger AGS/Astal IPC function")
    p_astal.add_argument("target", help="AGS target (e.g. pill, launcher, audio)")
    p_astal.add_argument("method", help="Function name (e.g. toggleChat, openMode)")
    p_astal.add_argument("args", nargs="*", help="Optional arguments")

    # qs (deprecated alias)
    p_qs = subparsers.add_parser("qs", help="Deprecated alias for 'astal'")
    p_qs.add_argument("target", help="AGS target (e.g. pill, launcher, audio)")
    p_qs.add_argument("method", help="Function name (e.g. toggleChat, openMode)")
    p_qs.add_argument("args", nargs="*", help="Optional arguments")

    # inspect
    subparsers.add_parser("inspect", help="Inspect monitors and windows")

    args = parser.parse_args()
    driver = BaloGuiDriver()

    try:
        if args.action == "screenshot":
            path = driver.take_screenshot(args.output, args.path)
            print(json.dumps({"success": True, "screenshot_path": path}))
        elif args.action == "click":
            driver.click(args.x, args.y, args.button, args.output)
            print(json.dumps({"success": True, "clicked": [args.x, args.y], "button": args.button}))
        elif args.action == "double-click":
            driver.double_click(args.x, args.y, args.output)
            print(json.dumps({"success": True, "double_clicked": [args.x, args.y]}))
        elif args.action == "move":
            gx, gy = driver.resolve_coordinates(args.x, args.y, args.output)
            driver.move_pointer(gx, gy)
            print(json.dumps({"success": True, "pointer": [gx, gy]}))
        elif args.action == "type":
            driver.type_text(args.text, args.delay)
            print(json.dumps({"success": True, "typed": args.text}))
        elif args.action == "key":
            driver.press_key(args.combo)
            print(json.dumps({"success": True, "pressed": args.combo}))
        elif args.action == "focus":
            ok = driver.focus_window(args.query)
            print(json.dumps({"success": ok, "focused": args.query}))
        elif args.action in ("astal", "qs"):
            ok = driver.astal_call(args.target, args.method, *args.args)
            print(json.dumps({"success": ok, "target": args.target, "method": args.method}))
        elif args.action == "inspect":
            data = driver.inspect_ui()
            print(json.dumps(data, indent=2))
    except Exception as e:
        print(json.dumps({"success": False, "error": str(e)}))
        sys.exit(1)

if __name__ == "__main__":
    main()
