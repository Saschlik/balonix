# ==============================================================================
# BalonixOS — Universal Interactive Fish Configuration
# ==============================================================================
# Automatically applies Matugen Material 3 colors, sets Starship config, and
# keeps interactive Fish clean, quiet, and readable across Light & Dark mode.
# ==============================================================================

status is-interactive; or return

# Silence default Fish greeting for a calm terminal startup
set -g fish_greeting ""
# Ensure nested Fish inside Bash does not display a Bash pill in Starship
set -e BALONIX_SHELL

# Readable man pages & pager colors (inheriting Ghostty's calibrated ANSI palette)
set -q MANROFFOPT; or set -gx MANROFFOPT "-c"
set -q LESS_TERMCAP_mb; or set -gx LESS_TERMCAP_mb (printf '\e[1;31m')
set -q LESS_TERMCAP_md; or set -gx LESS_TERMCAP_md (printf '\e[1;34m')
set -q LESS_TERMCAP_me; or set -gx LESS_TERMCAP_me (printf '\e[0m')
set -q LESS_TERMCAP_so; or set -gx LESS_TERMCAP_so (printf '\e[7m')
set -q LESS_TERMCAP_se; or set -gx LESS_TERMCAP_se (printf '\e[0m')
set -q LESS_TERMCAP_us; or set -gx LESS_TERMCAP_us (printf '\e[4;36m')
set -q LESS_TERMCAP_ue; or set -gx LESS_TERMCAP_ue (printf '\e[0m')

function __balonix_format_duration --argument-names ms
    test -n "$ms"; or return
    test "$ms" -ge 1000 2>/dev/null; or return

    set -l tenths (math --scale=0 "($ms + 50) / 100")
    if test "$tenths" -lt 600
        set -l sec (math --scale=0 "$tenths / 10")
        set -l rem (math --scale=0 "$tenths % 10")
        printf '%d.%ds' "$sec" "$rem"
        return
    end

    set -l total_sec (math --scale=0 "($ms + 500) / 1000")
    if test "$total_sec" -lt 3600
        set -l mins (math --scale=0 "$total_sec / 60")
        set -l secs (math --scale=0 "$total_sec % 60")
        printf '%dm %02ds' "$mins" "$secs"
        return
    end

    set -l total_min (math --scale=0 "($ms + 30000) / 60000")
    set -l hours (math --scale=0 "$total_min / 60")
    set -l mins (math --scale=0 "$total_min % 60")
    printf '%dh %02dm' "$hours" "$mins"
end

function __balonix_mark_cmd_ran --on-event fish_postexec
    set -g __balonix_cmd_ran 1
end

function __balonix_apply_fish_theme --on-event fish_prompt --description "Sync BalonixOS Matugen theme & Starship config"
    if set -q __balonix_cmd_ran
        set -e __balonix_cmd_ran
        set -l formatted (__balonix_format_duration "$CMD_DURATION")
        if test -n "$formatted"
            set -gx BALONIX_DURATION "$formatted"
        else
            set -e BALONIX_DURATION
        end
    else
        set -e BALONIX_DURATION
    end

    set -l override_starship "$HOME/.config/balonix/overrides/starship.toml"
    set -l matugen_starship "$HOME/.config/matugen/generated/starship.toml"
    set -l fallback_starship "$HOME/.config/starship.toml"
    if test -r "$override_starship"
        set -gx STARSHIP_CONFIG "$override_starship"
    else if test -r "$matugen_starship"
        set -gx STARSHIP_CONFIG "$matugen_starship"
    else if test -r "$fallback_starship"
        set -gx STARSHIP_CONFIG "$fallback_starship"
    end

    set -l theme_file "$HOME/.config/matugen/generated/fish-colors.fish"
    if test -r "$theme_file"
        set -l mtime (command stat -c %Y "$theme_file" 2>/dev/null; or echo "")
        if test -z "$mtime" -o "$mtime" != "$__balonix_fish_theme_mtime"
            set -g __balonix_fish_theme_mtime "$mtime"
            source "$theme_file"
        end
    end
end

# Apply immediately on shell startup so the very first prompt uses the active theme
__balonix_apply_fish_theme

# External user overrides (never overwritten by BalonixOS updates)
if test -r "$HOME/.config/balonix/overrides/config.fish"
    source "$HOME/.config/balonix/overrides/config.fish"
end
