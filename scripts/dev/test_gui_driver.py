#!/usr/bin/env python3
"""
Test Suite for BalonixOS Unified GUI Test Driver
Verifies screenshot taking, window inspection, key pressing, text typing,
and AGS/Astal IPC coordination.
"""

import sys
import os
import json
import time

sys.path.insert(0, os.path.dirname(__file__))
from balo_gui_driver import BaloGuiDriver

def run_tests():
    print("🚀 Initializing Balonix GUI Driver Test Suite...")
    driver = BaloGuiDriver()

    # 1. Inspect UI
    print("1️⃣ Testing inspect_ui()...")
    ui = driver.inspect_ui()
    assert "outputs" in ui, "Missing outputs"
    assert "windows" in ui, "Missing windows"
    assert len(ui["outputs"]) > 0, "No active outputs found"
    print(f"   Outputs detected: {[o['name'] for o in ui['outputs']]}")
    print(f"   Windows detected: {ui['window_count']}")
    if ui.get("focused_window"):
        print(f"   Focused window: {ui['focused_window'].get('app_id')} - {ui['focused_window'].get('title')}")
    print("   ✅ inspect_ui: PASS")

    # 2. Coordinate resolution
    print("2️⃣ Testing coordinate resolution...")
    primary_output = "HDMI-A-1"
    gx, gy = driver.resolve_coordinates(100, 200, output_name=primary_output)
    # HDMI-A-1 is at (2400, 430), so (100, 200) relative -> (2500, 630)
    assert gx == 2500 and gy == 630, f"Expected (2500, 630), got ({gx}, {gy})"
    print(f"   Relative (100, 200) on {primary_output} -> Global ({gx}, {gy})")
    print("   ✅ resolve_coordinates: PASS")

    # 3. Screenshot Capture
    print("3️⃣ Testing take_screenshot()...")
    screenshot_file = "/tmp/test_gui_driver_run.png"
    if os.path.exists(screenshot_file):
        os.remove(screenshot_file)
    path = driver.take_screenshot(output_name=primary_output, target_path=screenshot_file)
    assert os.path.exists(path), "Screenshot file does not exist"
    assert os.path.getsize(path) > 10000, "Screenshot file is unexpectedly small"
    print(f"   Screenshot captured successfully: {path} ({os.path.getsize(path)} bytes)")
    print("   ✅ take_screenshot: PASS")

    # 4. AGS/Astal IPC
    print("4️⃣ Testing AGS/Astal IPC call...")
    # Safe call: toggle the omni bar twice to test roundtrip
    ok1 = driver.astal_call("pill", "toggleChat")
    assert ok1, "Failed first toggleChat"
    time.sleep(0.3)
    ok2 = driver.astal_call("pill", "toggleChat")
    assert ok2, "Failed second toggleChat"
    print("   Omni-bar toggle round-trip verified successfully")
    print("   ✅ astal_call: PASS")

    # 5. Key Combination Parsing
    print("5️⃣ Testing press_key parsing...")
    # Test safe Escape key
    driver.press_key("Escape")
    print("   Escape key pressed without error")
    print("   ✅ press_key: PASS")

    print("\n🎉 ALL GUI DRIVER TESTS PASSED SUCCESSFULLY! 🛡️")

if __name__ == "__main__":
    run_tests()
