# ==============================================================================
# BalonixOS — Universal Interactive Bash Configuration
# ==============================================================================
# Mirrors the BalonixOS Fish & Ghostty experience: clean history, prefix search,
# unified Starship prompt, and live Matugen Light/Dark theme synchronization.
# ==============================================================================

[[ $- == *i* ]] || return

if [[ -n "${__BALONIX_BASHRC_LOADED:-}" ]]; then
    return
fi
__BALONIX_BASHRC_LOADED=1

# Mark interactive Bash sessions for Starship's calm shell pill
export BALONIX_SHELL="bash"

# Clean history & terminal window ergonomics
export HISTCONTROL=ignoreboth:erasedups
export HISTSIZE=10000
export HISTFILESIZE=20000
shopt -s histappend checkwinsize globstar 2>/dev/null || true

# Load Fish-like Readline UX (quiet bell, colored & prefix completions)
if [[ -r "$HOME/.config/bash/inputrc" ]]; then
    bind -f "$HOME/.config/bash/inputrc" 2>/dev/null || true
fi

# Readable search, diff & man-page defaults
export MANROFFOPT="${MANROFFOPT:--c}"
alias grep='grep --color=auto'
alias diff='diff --color=auto'

__balonix_format_duration() {
    local ms="${1:-0}"
    (( ms >= 1000 )) || return 0

    local tenths=$(( (ms + 50) / 100 ))
    if (( tenths < 600 )); then
        printf '%d.%ds' $(( tenths / 10 )) $(( tenths % 10 ))
        return 0
    fi

    local total_sec=$(( (ms + 500) / 1000 ))
    if (( total_sec < 3600 )); then
        printf '%dm %02ds' $(( total_sec / 60 )) $(( total_sec % 60 ))
        return 0
    fi

    local total_min=$(( (ms + 30000) / 60000 ))
    printf '%dh %02dm' $(( total_min / 60 )) $(( total_min % 60 ))
}

__balonix_sync_bash_theme() {
    local _rc=$?

    if [[ -n "${__BALONIX_CMD_START_MS:-}" ]]; then
        local now_raw="${EPOCHREALTIME}"
        local now_ms=$(( 10#${now_raw%%[.,]*} * 1000 + 10#${now_raw##*[.,]} / 1000 ))
        local elapsed=$(( now_ms - __BALONIX_CMD_START_MS ))
        __BALONIX_CMD_START_MS=""
        local formatted
        formatted="$(__balonix_format_duration "$elapsed")"
        if [[ -n "$formatted" ]]; then
            export BALONIX_DURATION="$formatted"
        else
            unset BALONIX_DURATION
        fi
    else
        unset BALONIX_DURATION
    fi

    local override_starship="$HOME/.config/balonix/overrides/starship.toml"
    local matugen_starship="$HOME/.config/matugen/generated/starship.toml"
    local fallback_starship="$HOME/.config/starship.toml"
    if [[ -r "$override_starship" ]]; then
        export STARSHIP_CONFIG="$override_starship"
    elif [[ -r "$matugen_starship" ]]; then
        export STARSHIP_CONFIG="$matugen_starship"
    elif [[ -r "$fallback_starship" ]]; then
        export STARSHIP_CONFIG="$fallback_starship"
    fi

    local theme_file="$HOME/.config/matugen/generated/shell-colors.sh"
    if [[ -r "$theme_file" ]]; then
        local mtime
        mtime="$(stat -c %Y "$theme_file" 2>/dev/null || true)"
        if [[ -z "$mtime" || "$mtime" != "${__BALONIX_BASH_THEME_MTIME:-}" ]]; then
            __BALONIX_BASH_THEME_MTIME="$mtime"
            # shellcheck disable=SC1090
            source "$theme_file"
        fi
    fi

    return "$_rc"
}

# Measure command start time with zero forks (supports '.' and ',' decimal separators)
# Note: __BALONIX_CMD_START_MS must stay initialized (even empty) so Bash expands ${var:offset:0} in PS0
: "${__BALONIX_CMD_START_MS:=}"
if [[ "${PS0:-}" != *"__BALONIX_CMD_START_MS"* ]]; then
    PS0='${__BALONIX_CMD_START_MS:$((__BALONIX_CMD_START_MS=10#${EPOCHREALTIME%%[.,]*}*1000+10#${EPOCHREALTIME##*[.,]}/1000,0)):0}'"${PS0:-}"
fi

# Apply immediately on startup
__balonix_sync_bash_theme

# Sync before Starship draws the prompt without clobbering existing PROMPT_COMMAND or $?
case ";${PROMPT_COMMAND:-};" in
    *";__balonix_sync_bash_theme;"*) ;;
    ";;") PROMPT_COMMAND="__balonix_sync_bash_theme" ;;
    *) PROMPT_COMMAND="__balonix_sync_bash_theme;${PROMPT_COMMAND}" ;;
esac

# External user overrides (never overwritten by BalonixOS updates)
if [[ -r "$HOME/.config/balonix/overrides/bashrc" ]]; then
    # shellcheck disable=SC1091
    source "$HOME/.config/balonix/overrides/bashrc"
fi
