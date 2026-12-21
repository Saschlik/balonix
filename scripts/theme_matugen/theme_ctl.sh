#!/usr/bin/env bash
# ==============================================================================
# THEME CONTROLLER (theme_ctl)
# ==============================================================================
# Description: Centralized state manager for System Theming.
#              Handles Matugen config, Physical Directory Swaps, and Wallpaper updates.
#
# Ecosystem:   Arch Linux / Niri / UWSM
#
# Architecture:
#   1. INTERNAL STATE: Reads/Writes to ~/.config/balonix/settings/balo_theme/state.conf
#   2. PUBLIC STATE:   Writes 0/1 state to ~/.config/balonix/settings/balo_theme/state
#   3. LOCKING:        Uses file locking (flock) to prevent directory move race conditions.
#   4. DIRECTORY OPS:  Swaps stored folders into 'active_theme' directory.
#
# Usage:
#   theme_ctl set --mode dark --type scheme-vibrant
#   theme_ctl random
#   theme_ctl refresh
#   theme_ctl get
# ==============================================================================

set -euo pipefail

# --- CONFIGURATION ---
# Updated: State now lives in the Balo settings directory
readonly STATE_DIR="${HOME}/.config/balonix/settings/balo_theme"
readonly STATE_FILE="${STATE_DIR}/state.conf"

# --- LOCK FILE SETUP ---
# Use XDG_RUNTIME_DIR for secure, user-specific locking.
# Fallback to a secure /tmp directory if needed.
_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
if [[ ! -d "$_RUNTIME_DIR" ]]; then
    _RUNTIME_DIR="/tmp/balonix-runtime-$(id -u)"
    if [[ ! -d "$_RUNTIME_DIR" ]]; then
        mkdir -p "$_RUNTIME_DIR"
        chmod 700 "$_RUNTIME_DIR"
    fi
    # Security check: Ensure we own the directory
    if [[ ! -O "$_RUNTIME_DIR" ]]; then
        echo "ERROR: Runtime directory $_RUNTIME_DIR is not owned by current user!" >&2
        exit 1
    fi
fi
readonly LOCK_FILE="${_RUNTIME_DIR}/theme_ctl.lock"

readonly PUBLIC_STATE_FILE="${STATE_DIR}/state"
readonly TRACK_LIGHT="${STATE_DIR}/light_wal"
readonly TRACK_DARK="${STATE_DIR}/dark_wal"
readonly BASE_PICTURES="${HOME}/Pictures"
readonly WALLPAPER_ROOT="${BASE_PICTURES}/wallpapers"
readonly ACTIVE_THEME_DIR="${WALLPAPER_ROOT}/active_theme"
readonly DEFAULT_MODE="dark"
readonly DEFAULT_TYPE="scheme-tonal-spot"
readonly DEFAULT_CONTRAST="disable"
readonly DEFAULT_AUTO="false"
readonly FLOCK_TIMEOUT_SEC=30
readonly DAEMON_POLL_INTERVAL=0.1
readonly DAEMON_POLL_LIMIT=50

# --- STATE VARIABLES (populated by read_state) ---
THEME_MODE=""
MATUGEN_TYPE=""
MATUGEN_CONTRAST=""
AUTO_THEME=""

# --- CLEANUP TRACKING ---
_TEMP_FILE=""

cleanup() {
    [[ -n "${_TEMP_FILE:-}" && -e "$_TEMP_FILE" ]] && rm -f "$_TEMP_FILE"
    return 0
}
trap cleanup EXIT

# --- HELPER FUNCTIONS ---

log() { printf '\033[1;34m::\033[0m %s\n' "$*"; }
err() { printf '\033[1;31mERROR:\033[0m %s\n' "$*" >&2; }
die() { err "$@"; exit 1; }

trim_trailing() {
    local str="$1"
    printf '%s' "${str%"${str##*[![:space:]]}"}"
}

check_deps() {
    local cmd
    local -a missing=()
    
    command -v awww &>/dev/null || missing+=("awww")

    for cmd in matugen flock find sort; do
        command -v "$cmd" &>/dev/null || missing+=("$cmd")
    done
    (( ${#missing[@]} == 0 )) || die "Missing required commands: ${missing[*]}"
}

# --- STATE MANAGEMENT ---

# --- STATE MANAGEMENT ---

update_public_state() {
    local mode="$1"
    local state_val

    [[ -d "$STATE_DIR" ]] || mkdir -p "$STATE_DIR"

    if [[ "$mode" == "light" ]]; then
        state_val=1
    else
        state_val=0
    fi

    printf '%s\n' "$state_val" > "${PUBLIC_STATE_FILE}.tmp"
    mv -f "${PUBLIC_STATE_FILE}.tmp" "$PUBLIC_STATE_FILE"
}

read_state() {
    THEME_MODE="$DEFAULT_MODE"
    MATUGEN_TYPE="$DEFAULT_TYPE"
    MATUGEN_CONTRAST="$DEFAULT_CONTRAST"
    AUTO_THEME="$DEFAULT_AUTO"

    [[ -f "$STATE_FILE" ]] || return 0

    local key value
    while IFS='=' read -r key value || [[ -n "$key" ]]; do
        [[ -z "$key" || "${key:0:1}" == "#" ]] && continue

        # Strict quote stripping: only strip if both start and end match
        if [[ ${#value} -ge 2 ]]; then
            if [[ "${value:0:1}" == '"' && "${value: -1}" == '"' ]]; then
                value="${value:1:-1}"
            elif [[ "${value:0:1}" == "'" && "${value: -1}" == "'" ]]; then
                value="${value:1:-1}"
            fi
        fi

        case "$key" in
            THEME_MODE)       THEME_MODE="$value" ;;
            MATUGEN_TYPE)     MATUGEN_TYPE="$value" ;;
            MATUGEN_CONTRAST) MATUGEN_CONTRAST="$value" ;;
            AUTO_THEME)       AUTO_THEME="$value" ;;
        esac
    done < "$STATE_FILE"
}

init_state() {
    [[ -d "$STATE_DIR" ]] || mkdir -p "$STATE_DIR"

    if [[ ! -s "$STATE_FILE" ]]; then
        log "Initializing new state file at ${STATE_FILE}..."
        printf '%s\n' \
            "# Balo Theme State File" \
            "THEME_MODE=${DEFAULT_MODE}" \
            "MATUGEN_TYPE=${DEFAULT_TYPE}" \
            "MATUGEN_CONTRAST=${DEFAULT_CONTRAST}" \
            "AUTO_THEME=${DEFAULT_AUTO}" \
            > "$STATE_FILE"
    fi

    read_state
    update_public_state "$THEME_MODE"
}

update_state_key() {
    local target_key="$1" new_value="$2"
    local found=0 line

    _TEMP_FILE=$(mktemp "${STATE_DIR}/state.conf.XXXXXX")

    if [[ -s "$STATE_FILE" ]]; then
        while IFS= read -r line || [[ -n "$line" ]]; do
            if [[ "$line" == "${target_key}="* ]]; then
                printf '%s=%s\n' "$target_key" "$new_value"
                found=1
            else
                printf '%s\n' "$line"
            fi
        done < "$STATE_FILE" > "$_TEMP_FILE"
    fi

    (( found )) || printf '%s=%s\n' "$target_key" "$new_value" >> "$_TEMP_FILE"

    mv -f "$_TEMP_FILE" "$STATE_FILE"
    _TEMP_FILE=""

    if [[ "$target_key" == "THEME_MODE" ]]; then
        update_public_state "$new_value"
    fi
}

# --- DIRECTORY MANAGER ---

move_directories() {
    local target_mode="$1"
    local stored_light="${BASE_PICTURES}/light"
    local stored_dark="${BASE_PICTURES}/dark"

    log "Reconciling directories for mode: ${target_mode}"

    # Ensure storage directories exist
    [[ -d "$stored_dark" ]]  || mkdir -p "$stored_dark"
    [[ -d "$stored_light" ]] || mkdir -p "$stored_light"

    # Idempotency Check: 
    # If active_theme is NOT empty, we see if it already contains the correct mode's wallpapers.
    # We judge this by which 'stored' directory is currently empty.
    if [[ -d "$ACTIVE_THEME_DIR" && -n "$(ls -A "$ACTIVE_THEME_DIR")" ]]; then
        if [[ "$target_mode" == "dark" ]]; then
             if [[ -d "$stored_light" && -n "$(ls -A "$stored_light")" ]]; then
                 log "Info: Already in Dark mode (light stored). Skipping swap."
                 return 0
             fi
        else
             if [[ -d "$stored_dark" && -n "$(ls -A "$stored_dark")" ]]; then
                 log "Info: Already in Light mode (dark stored). Skipping swap."
                 return 0
             fi
        fi
    fi
    
    # Check if the INCOMING directory has wallpapers. If not, don't swap.
    local incoming_dir
    [[ "$target_mode" == "dark" ]] && incoming_dir="$stored_dark" || incoming_dir="$stored_light"
    
    if [[ ! -d "$incoming_dir" ]] || [[ -z "$(ls -A "$incoming_dir")" ]]; then
         log "WARN: No wallpapers found in '$incoming_dir'. Skipping directory swap."
         return 0
    fi

    (
        flock -w "$FLOCK_TIMEOUT_SEC" -x 200 || die "Could not acquire directory lock"

        if [[ "$target_mode" == "dark" ]]; then
            # Move active to light (if active exists)
            if [[ -d "$ACTIVE_THEME_DIR" && -n "$(ls -A "$ACTIVE_THEME_DIR")" ]]; then
                rm -rf "$stored_light"
                mv "$ACTIVE_THEME_DIR" "$stored_light"
                mkdir -p "$ACTIVE_THEME_DIR"
            fi
            # Move dark to active
            rmdir "$ACTIVE_THEME_DIR" || rm -rf "$ACTIVE_THEME_DIR"
            mv "$stored_dark" "$ACTIVE_THEME_DIR"
            mkdir -p "$stored_dark"
        else
            # Move active to dark
            if [[ -d "$ACTIVE_THEME_DIR" && -n "$(ls -A "$ACTIVE_THEME_DIR")" ]]; then
                rm -rf "$stored_dark"
                mv "$ACTIVE_THEME_DIR" "$stored_dark"
                mkdir -p "$ACTIVE_THEME_DIR"
            fi
            # Move light to active
            rmdir "$ACTIVE_THEME_DIR" || rm -rf "$ACTIVE_THEME_DIR"
            mv "$stored_light" "$ACTIVE_THEME_DIR"
            mkdir -p "$stored_light"
        fi
    ) 200>"$LOCK_FILE"
}

# --- WALLPAPER & MATUGEN LOGIC ---

# --- WALLPAPER & MATUGEN LOGIC ---

wait_for_process() {
    local proc_name="$1"
    local attempts=0
    while ! pgrep -f "$proc_name" &>/dev/null; do
        (( ++attempts > DAEMON_POLL_LIMIT )) && return 1
        sleep "$DAEMON_POLL_INTERVAL"
    done
    return 0
}

ensure_swww_running() {
    [[ -z "${WAYLAND_DISPLAY:-}" ]] && { log "No Wayland display active. Skipping swww..."; return 0; }
    
    # Check if awww-daemon is running
    pgrep -f "awww-daemon" &>/dev/null && return 0

    local daemon_name="awww-daemon"

    log "Starting ${daemon_name}..."

    if systemctl --user cat ${daemon_name}.service &>/dev/null; then
        systemctl --user start ${daemon_name}.service
        sleep 0.3
        pgrep -x "${daemon_name}" &>/dev/null && return 0
    fi

    if command -v uwsm-app &>/dev/null; then
        uwsm-app -- ${daemon_name} --format xrgb &
        disown
    else
        ${daemon_name} --format xrgb &
        disown
    fi

    wait_for_process "${daemon_name}" || die "${daemon_name} failed to start"
}

select_next_wallpaper() {
    local track_file
    if [[ "$THEME_MODE" == "light" ]]; then
        track_file="$TRACK_LIGHT"
    else
        track_file="$TRACK_DARK"
    fi

    local -a wallpapers
    mapfile -d '' wallpapers < <(
        find "${ACTIVE_THEME_DIR}" -type f \( -iname "*.jpg" -o -iname "*.jpeg" -o -iname "*.png" -o -iname "*.webp" -o -iname "*.gif" \) -print0 | sort -z -V
    )

    # Fallback: check parent root if active theme is empty
    if (( ${#wallpapers[@]} == 0 )); then
        mapfile -d '' wallpapers < <(
            find "${WALLPAPER_ROOT}" -maxdepth 1 -type f \( -iname "*.jpg" -o -iname "*.jpeg" -o -iname "*.png" -o -iname "*.webp" -o -iname "*.gif" \) -print0 | sort -z -V
        )
    fi

    # Fallback 2: bundled Balonix default wallpaper from repository assets
    if (( ${#wallpapers[@]} == 0 )); then
        local repo_default="${BALONIX_DIR:-$HOME/balonixOS}/assets/wallpapers/balonix_default.jpg"
        if [[ -f "$repo_default" ]]; then
            wallpapers=("$repo_default")
        fi
    fi

    (( ${#wallpapers[@]} > 0 )) || return 1

    local last_wal=""
    [[ -f "$track_file" ]] && last_wal=$(<"$track_file")

    local next_index=0

    if [[ -n "$last_wal" ]]; then
        local i
        for i in "${!wallpapers[@]}"; do
            if [[ "${wallpapers[$i]##*/}" == "$last_wal" ]]; then
                next_index=$(( i + 1 ))
                break
            fi
        done
    fi

    (( next_index >= ${#wallpapers[@]} )) && next_index=0

    local selected="${wallpapers[$next_index]}"

    mkdir -p "${track_file%/*}"
    printf '%s' "${selected##*/}" > "$track_file"

    printf '%s' "$selected"
}

apply_random_wallpaper() {
    local wallpaper
    wallpaper=$(select_next_wallpaper) || die "No wallpapers found in ${ACTIVE_THEME_DIR}"

    log "Selected: ${wallpaper##*/}"

    ensure_swww_running
    
    local swww_bin="awww"

    if [[ -n "${WAYLAND_DISPLAY:-}" ]]; then
        ${swww_bin} img "$wallpaper" \
            --transition-type grow \
            --transition-duration 2 \
            --transition-fps 60 || log "WARN: ${swww_bin} img failed, continuing..."
    else
        log "No Wayland display active. Skipping ${swww_bin} img..."
    fi

    generate_colors "$wallpaper"
}

regenerate_current() {
    local swww_output current_wallpaper resolved_wallpaper filename

    if [[ -z "${WAYLAND_DISPLAY:-}" ]]; then
        log "No Wayland display active. Cannot query swww. Generating colors from a random wallpaper..."
        apply_random_wallpaper
        return 0
    fi

    ensure_swww_running

    local swww_bin="awww"

    swww_output=$(${swww_bin} query 2>&1 | head -n 1) || true
    [[ -n "$swww_output" ]] || die "${swww_bin} returned empty output"

    current_wallpaper="${swww_output##*image: }"
    current_wallpaper=$(trim_trailing "$current_wallpaper")

    if [[ "$current_wallpaper" == "$swww_output" ]]; then
        log "No wallpaper currently active. Setting random wallpaper..."
        apply_random_wallpaper
        return 0
    fi

    resolved_wallpaper="$current_wallpaper"

    # Resolve wallpaper if directory swap moved the file
    if [[ ! -f "$resolved_wallpaper" ]]; then
        filename="${current_wallpaper##*/}"

        if [[ -f "${BASE_PICTURES}/dark/${filename}" ]]; then
            resolved_wallpaper="${BASE_PICTURES}/dark/${filename}"
        elif [[ -f "${BASE_PICTURES}/light/${filename}" ]]; then
            resolved_wallpaper="${BASE_PICTURES}/light/${filename}"
        fi
    fi

    [[ -f "$resolved_wallpaper" ]] || die "Image file does not exist: ${current_wallpaper}"

    if [[ "$resolved_wallpaper" != "$current_wallpaper" ]]; then
        log "Wallpaper moved; resolved to: ${resolved_wallpaper}"
    else
        log "Current wallpaper: ${resolved_wallpaper##*/}"
    fi

    generate_colors "$resolved_wallpaper"
}

generate_colors() {
    local img="$1"
    read_state
    local type="$MATUGEN_TYPE"
    local contrast="$MATUGEN_CONTRAST"

    # Optimization for Light Mode
    if [[ "$THEME_MODE" == "light" ]]; then
        # If type is default or tonal-spot, use vibrant for better light mode aesthetics
        if [[ "$type" == "$DEFAULT_TYPE" || "$type" == "scheme-tonal-spot" ]]; then
            type="scheme-vibrant"
        fi
        # If contrast is default or 0, increase it for readability
        if [[ "$contrast" == "$DEFAULT_CONTRAST" || "$contrast" == "0" || "$contrast" == "disable" ]]; then
            contrast="0.1"
        fi
    fi

    log "Matugen: Mode=[${THEME_MODE}] Type=[${type}] Contrast=[${contrast}]"

    local -a cmd=(matugen --mode "$THEME_MODE")
    [[ "$type" != "disable" ]]     && cmd+=(--type "$type")
    [[ "$contrast" != "disable" ]] && cmd+=(--contrast "$contrast")
    # Force non-interactive color selection (pick first candidate)
    cmd+=(image --source-color-index 0 "$img")

    "${cmd[@]}" || die "Matugen generation failed"

    sync_desktop_theme
}

sync_desktop_theme() {
    local mode="${THEME_MODE:-dark}"
    local prefer_dark="0"
    local gtk_theme="adw-gtk3"
    local color_scheme="prefer-light"

    if [[ "$mode" == "dark" ]]; then
        prefer_dark="1"
        gtk_theme="adw-gtk3-dark"
        color_scheme="prefer-dark"
    fi

    log "Syncing desktop theme for mode [${mode}]: color-scheme=${color_scheme}, gtk-theme=${gtk_theme}, prefer-dark=${prefer_dark}"

    ensure_writable() {
        local target_file="$1"
        if [[ -L "$target_file" ]]; then
            local real_path
            real_path=$(readlink -f "$target_file")
            rm -f "$target_file"
            cp "$real_path" "$target_file"
            chmod 644 "$target_file"
        fi
    }

    # 1. Update gsettings for GNOME / GTK4 / Libadwaita / XDG Desktop Portal / Firefox / Chromium
    if command -v gsettings &>/dev/null; then
        gsettings set org.gnome.desktop.interface color-scheme "$color_scheme" 2>/dev/null || true
        gsettings set org.gnome.desktop.interface gtk-theme "Default" 2>/dev/null || true
        sleep 0.05
        gsettings set org.gnome.desktop.interface gtk-theme "$gtk_theme" 2>/dev/null || true
    fi

    # 2. Update GTK 3.0 & GTK 4.0 settings.ini
    local dir
    for dir in "${HOME}/.config/gtk-3.0" "${HOME}/.config/gtk-4.0"; do
        mkdir -p "$dir"
        local settings_file="${dir}/settings.ini"
        ensure_writable "$settings_file"
        if [[ -f "$settings_file" ]]; then
            if grep -q "^gtk-application-prefer-dark-theme=" "$settings_file"; then
                sed -i "s/^gtk-application-prefer-dark-theme=.*/gtk-application-prefer-dark-theme=${prefer_dark}/" "$settings_file"
            else
                echo "gtk-application-prefer-dark-theme=${prefer_dark}" >> "$settings_file"
            fi

            if grep -q "^gtk-theme-name=" "$settings_file"; then
                sed -i "s/^gtk-theme-name=.*/gtk-theme-name=${gtk_theme}/" "$settings_file"
            else
                echo "gtk-theme-name=${gtk_theme}" >> "$settings_file"
            fi
        else
            cat <<EOF > "$settings_file"
[Settings]
gtk-theme-name=${gtk_theme}
gtk-application-prefer-dark-theme=${prefer_dark}
EOF
        fi
    done

    # 3. Update xsettingsd configuration if present
    local xsettings_conf="${HOME}/.config/xsettingsd/xsettingsd.conf"
    if [[ -f "$xsettings_conf" || -L "$xsettings_conf" ]]; then
        ensure_writable "$xsettings_conf"
        sed -i "s|Net/ThemeName .*|Net/ThemeName \"${gtk_theme}\"|" "$xsettings_conf" || true
        if grep -q "Gtk/ApplicationPreferDarkTheme" "$xsettings_conf"; then
            sed -i "s|Gtk/ApplicationPreferDarkTheme .*|Gtk/ApplicationPreferDarkTheme ${prefer_dark}|" "$xsettings_conf" || true
        else
            echo "Gtk/ApplicationPreferDarkTheme ${prefer_dark}" >> "$xsettings_conf"
        fi
        if grep -q "Net/ColorScheme" "$xsettings_conf"; then
            sed -i "s|Net/ColorScheme .*|Net/ColorScheme \"${color_scheme}\"|" "$xsettings_conf" || true
        else
            echo "Net/ColorScheme \"${color_scheme}\"" >> "$xsettings_conf"
        fi
        pkill -HUP xsettingsd 2>/dev/null || true
    fi

    # 4. Notify AGS/Astal (Balonix Shell) via the Astal IO client
    if command -v astal >/dev/null 2>&1; then
        astal -i balonix-shell theme-reload 2>/dev/null || true
    elif [[ -x /run/current-system/sw/bin/astal ]]; then
        /run/current-system/sw/bin/astal -i balonix-shell theme-reload 2>/dev/null || true
    fi
}



# --- CLI HANDLER ---

usage() {
    cat <<'EOF'
Usage: theme_ctl [COMMAND] [OPTIONS]

Commands:
  set       Update settings and apply changes.
              --mode <light|dark>
              --type <scheme-*|disable>
              --contrast <num|disable>
              --defaults  Reset all settings to defaults
              --no-wall   Prevent wallpaper change (e.g., during refresh)
  toggle    Switch between light and dark mode.
  random    Cycle to next wallpaper (chronological/natural sort) and apply theme.
  refresh   Regenerate colors for current wallpaper.
  enable-auto Enable auto theme switching (AUTO_THEME=true)
  get       Show current configuration.

Examples:
  theme_ctl set --mode dark --type scheme-vibrant
  theme_ctl set --no-wall --mode light
  theme_ctl random
  theme_ctl refresh
EOF
}

cmd_get() {
    if [[ -f "$STATE_FILE" ]]; then
        cat "$STATE_FILE"
    else
        printf '# State file not found\n'
    fi
    printf '\n# Public State (%s):\n' "$PUBLIC_STATE_FILE"
    if [[ -f "$PUBLIC_STATE_FILE" ]]; then
        cat "$PUBLIC_STATE_FILE"
    else
        printf 'N/A\n'
    fi
}

cmd_set() {
    local do_refresh=0 mode_changed=0 same_mode_requested=0 skip_wall=0 keep_auto=0

    while (( $# > 0 )); do
        case "$1" in
            --mode)
                [[ -n "${2:-}" ]] || die "--mode requires a value"
                [[ "$2" == "light" || "$2" == "dark" ]] || die "--mode must be 'light' or 'dark'"

                if [[ "$THEME_MODE" != "$2" ]]; then
                    update_state_key "THEME_MODE" "$2"
                    mode_changed=1
                else
                    same_mode_requested=1
                fi
                shift 2
                ;;
            --type)
                [[ -n "${2:-}" ]] || die "--type requires a value"
                update_state_key "MATUGEN_TYPE" "$2"
                do_refresh=1
                shift 2
                ;;
            --contrast)
                [[ -n "${2:-}" ]] || die "--contrast requires a value"
                update_state_key "MATUGEN_CONTRAST" "$2"
                do_refresh=1
                shift 2
                ;;
            --defaults)
                update_state_key "THEME_MODE" "$DEFAULT_MODE"
                update_state_key "MATUGEN_TYPE" "$DEFAULT_TYPE"
                update_state_key "MATUGEN_CONTRAST" "$DEFAULT_CONTRAST"
                mode_changed=1
                shift
                ;;
            --no-wall)
                skip_wall=1
                shift
                ;;
            --keep-auto)
                keep_auto=1
                shift
                ;;
            --help) usage; exit 0 ;;
            *) die "Unknown option: $1" ;;
        esac
    done

    read_state

    # 0. Action: Update Auto State
    # If explicit --keep-auto is passed, we leave it alone.
    # Otherwise, MANUAL intervention implies disabling auto-theme.
    if [[ $keep_auto -eq 0 ]]; then
        if [[ "$AUTO_THEME" != "false" ]]; then
            log "Disabling Auto-Theme (Manual override detected)"
            update_state_key "AUTO_THEME" "false"
        fi
    fi

    # 1. Action: Wallpaper Shuffle & Swap (Standard use)
    # CRITICAL FIX: Only move directories if mode ACTUALLY changed.
    # Moving on same mode causes corruption (swapping with empty storage).
    if (( mode_changed )) && (( ! skip_wall )); then
        move_directories "$THEME_MODE"
    fi
    
    # Apply wallpaper if mode changed OR random shuffle requested (implicit in usage, but handled by apply_random_wallpaper)
    # If mode didn't change, we just want new wallpaper (if not skipped)
    if (( ! skip_wall )); then
         apply_random_wallpaper
    fi

    # 3. Action: Color Refresh (Settings changed or user forced same-mode refresh)
    if (( do_refresh || same_mode_requested || mode_changed )); then
        regenerate_current
    fi
}

cmd_toggle() {
    read_state
    if [[ "$THEME_MODE" == "dark" ]]; then
         cmd_set --mode light
    else
         cmd_set --mode dark
    fi
}


cmd_enable_auto() {
    log "Enabling Auto-Theme switching..."
    update_state_key "AUTO_THEME" "true"
}

cmd_disable_auto() {
    log "Disabling Auto-Theme switching..."
    update_state_key "AUTO_THEME" "false"
}


# --- MAIN ---

check_deps
init_state

case "${1:-}" in
    set)
        shift
        cmd_set "$@"
        ;;
    light)
        cmd_set --mode light
        ;;
    dark)
        cmd_set --mode dark
        ;;
    toggle)
        cmd_toggle
        ;;
    enable-auto)
        cmd_enable_auto
        ;;
    disable-auto)
        cmd_disable_auto
        ;;
    random)
        # CRITICAL FIX: Do NOT move directories on random.
        # Random implies staying in current mode and just picking new wallpaper.
        apply_random_wallpaper
        ;;
    refresh|apply)
        regenerate_current
        ;;
    get)
        cmd_get
        ;;
    -h|--help|help)
        usage
        ;;
    "")
        usage
        exit 1
        ;;
    *)
        die "Unknown command: $1"
        ;;
esac
