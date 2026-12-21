#!/usr/bin/env python3
import subprocess
import json
import re
import os
import sys

# Constants
_balonix_dir = os.environ.get("BALONIX_DIR", "/etc/balonix") if os.path.isdir("/etc/balonix") else os.path.expanduser("~/balonixOS")
MONITORS_KDL_PATH = os.path.join(_balonix_dir, "configs/niri/source/monitors.kdl")
NIRI_MSG_CMD = ["niri", "msg", "outputs"]

def run_command(command, capture_stderr=True):
    """Run a shell command and return its output."""
    try:
        stderr_dest = subprocess.PIPE if capture_stderr else None
        result = subprocess.run(command, stdout=subprocess.PIPE, stderr=stderr_dest, text=True, check=True)
        return result.stdout.strip()
    except subprocess.CalledProcessError as e:
        print(f"Error running command {' '.join(command)}: {e}")
        return None

def parse_niri_outputs():
    """Parse output from `niri msg outputs` into a structured dictionary."""
    output = run_command(NIRI_MSG_CMD)
    if not output:
        return {}

    monitors = {}
    current_monitor = None

    # Pre-compile regex
    output_re = re.compile(r'^Output "(.*)" \((.*)\)$')
    mode_re = re.compile(r'(\d+x\d+)\s+@\s+([\d\.]+)\s+Hz')
    avail_re = re.compile(r'^(\d+x\d+@[\d\.]+)')

    for line in output.splitlines():
        if not line:
            continue

        # Match output header (Early character check to bypass expensive regex)
        if line[0] == 'O':
            match_output = output_re.match(line)
            if match_output:
                name, port = match_output.groups()
                current_monitor = port  # Use port as the unique identifier key
                monitors[current_monitor] = {
                    "name": name,
                    "port": port,
                    "modes": [],
                    "current_mode": None,
                    "scale": 1.0,
                    "position": {"x": 0, "y": 0},
                    "transform": "normal"
                }
                continue

        if current_monitor:
            stripped_line = line.lstrip()
            if not stripped_line:
                continue

            first_char = stripped_line[0]
            # Match properties
            if first_char == 'C' and stripped_line.startswith("Current mode:"):
                # Extract resolution and refresh rate
                match_mode = mode_re.search(stripped_line)
                if match_mode:
                    res, rate = match_mode.groups()
                    monitors[current_monitor]["current_mode"] = f"{res}@{rate}"
            elif first_char == 'S' and stripped_line.startswith("Scale:"):
                monitors[current_monitor]["scale"] = float(stripped_line.split(":", 1)[1].strip())
            elif first_char == 'L' and stripped_line.startswith("Logical position:"):
                pos_str = stripped_line.split(":", 1)[1].strip()
                x_str, y_str = pos_str.split(',')
                monitors[current_monitor]["position"] = {"x": int(x_str.strip()), "y": int(y_str.strip())}
            elif first_char == 'T' and stripped_line.startswith("Transform:"):
                monitors[current_monitor]["transform"] = stripped_line.split(":", 1)[1].strip()
            elif first_char.isdigit():
                 # Available modes
                 match_avail = avail_re.match(stripped_line)
                 if match_avail:
                     monitors[current_monitor]["modes"].append(match_avail.group(1))

    return monitors

def gum_choose(options, header="Choose an option:"):
    """Use gum to let user choose from a list of options."""
    cmd = ["gum", "choose", "--header", header] + options
    return run_command(cmd, capture_stderr=False)

def gum_input(header="Enter value:", placeholder="", value=""):
    """Use gum to get text input."""
    cmd = ["gum", "input", "--header", header, "--placeholder", placeholder, "--value", str(value)]
    return run_command(cmd, capture_stderr=False)

def read_kdl():
    """Read the KDL file."""
    if not os.path.exists(MONITORS_KDL_PATH):
        return []
    with open(MONITORS_KDL_PATH, 'r') as f:
        return f.readlines()

def write_kdl(lines):
    """Write lines to the KDL file."""
    with open(MONITORS_KDL_PATH, 'w') as f:
        f.writelines(lines)

def update_kdl_config(monitor_port, config):
    """Update or add a monitor configuration in the KDL file."""
    lines = read_kdl()
    new_lines = []
    in_block = False
    block_found = False
    
    # Simple parser to find and replace/remove the block for this monitor
    for line in lines:
        if line.strip().startswith(f'output "{monitor_port}"'):
            in_block = True
            block_found = True
            # Skip this block, we will append the new one later or replace it now?
            # Strategy: valid lines are copied. The block for this monitor is skipped.
            # We will append the new block at the end (or keep structure if complex, but simple append is safe for now)
            continue
        
        if in_block:
            if line.strip() == "}":
                in_block = False
            continue
        
        new_lines.append(line)

    # Convert transform textual description to degrees if possible, or use as is
    # Niri config expects: "90", "180", "270", "flipped", "flipped-90", etc.
    # The `niri msg outputs` gives "normal", "90° counter-clockwise", etc.
    # We need to map `niri msg outputs` strings to config strings if we were reading from it,
    # but here we are using the user selected config.
    
    # Construct new block
    block = []
    block.append(f'\noutput "{monitor_port}" {{\n')
    if config.get("mode"):
        block.append(f'    mode "{config["mode"]}"\n')
    if config.get("scale"):
        block.append(f'    scale {config["scale"]}\n')
    if config.get("transform"):
        block.append(f'    transform "{config["transform"]}"\n')
    
    pos = config.get("position")
    if pos:
        block.append(f'    position x={pos["x"]} y={pos["y"]}\n')
        
    block.append("}\n")
    
    new_lines.extend(block)
    write_kdl(new_lines)
    print(f"Updated configuration for {monitor_port}")

def main():
    if not os.path.exists(MONITORS_KDL_PATH):
        print(f"Config file not found: {MONITORS_KDL_PATH}")
        # Create dir if not exists
        os.makedirs(os.path.dirname(MONITORS_KDL_PATH), exist_ok=True)
        # Create empty file
        with open(MONITORS_KDL_PATH, 'w') as f:
            f.write("// Niri Monitor Config\n")

    monitors = parse_niri_outputs()
    if not monitors:
        print("No monitors found via niri msg outputs.")
        sys.exit(1)

    # 1. Select Monitor
    monitor_options = [f"{m['port']} ({m['name']})" for m in monitors.values()]
    
    choice = gum_choose(monitor_options, "Select Monitor to Configure:")
    
    if not choice:
        print("No monitor selected.")
        sys.exit(0)
        
    selected_port = choice.split(" ")[0]
    monitor = monitors[selected_port]

    # 2. Select Action
    actions = ["Set Mode", "Set Scale", "Set Position", "Set Check/Rotation", "Save & Apply"]
    
    # Store temporary config
    current_config = {
        "mode": monitor["current_mode"],
        "scale": monitor["scale"],
        "position": monitor["position"],
        "transform": "normal" # Default assumption, strict parsing of existing transform is hard without a proper mapping
    }

    while True:
        action = gum_choose(actions, f"Configuring {selected_port}:")
        
        if not action:
            break
            
        if action == "Set Mode":
            mode = gum_choose(monitor["modes"], "Select Mode:")
            if mode:
                current_config["mode"] = mode
                
        elif action == "Set Scale":
            scale = gum_input("Enter Scale (e.g. 1.0, 1.25, 1.5):", value=current_config["scale"])
            if scale:
                try:
                    current_config["scale"] = float(scale)
                except ValueError:
                    print("Invalid scale.")
                    
        elif action == "Set Position":
            x = gum_input("Enter X Position:", value=current_config["position"]["x"])
            y = gum_input("Enter Y Position:", value=current_config["position"]["y"])
            if x and y:
                try:
                    current_config["position"]["x"] = int(x)
                    current_config["position"]["y"] = int(y)
                except ValueError:
                    print("Invalid coordinates.")
                    
        elif action == "Set Check/Rotation":
            transforms = ["normal", "90", "180", "270", "flipped", "flipped-90", "flipped-180", "flipped-270"]
            t = gum_choose(transforms, "Select Transform:")
            if t:
                current_config["transform"] = t
                
        elif action == "Save & Apply":
            update_kdl_config(selected_port, current_config)
            print("Configuration saved to monitors.kdl")
            # Notify niri to reload config if possible, or just warn user
            print("Please reload niri config (Win+Shift+C) or run `niri msg action load-config-file` to apply changes.")
            break

if __name__ == "__main__":
    main()
