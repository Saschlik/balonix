#!/usr/bin/env bash
#
# Web Search Utility using YAD
# Native Wayland/GTK-based replacement for Rofi search.
#

set -euo pipefail

readonly TITLE="Websuche"
readonly APP_NAME="balonix-web-search"
readonly LOCK_FILE="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/${APP_NAME}.lock"

# --- SINGLE INSTANCE GUARD ---
exec 200>"$LOCK_FILE"
if ! flock -n 200; then
    exit 0
fi

# Ensure YAD is installed
if ! command -v yad >/dev/null 2>&1; then
    notify-send -u critical "Missing Dependency" "yad is required for the web search dialog."
    exit 1
fi

# Show YAD form
# Field 1: Engine (combobox)
# Field 2: Query (text entry)
result=$(yad --form \
    --title="$TITLE" \
    --class="$APP_NAME" \
    --window-icon="system-search" \
    --width=450 \
    --height=120 \
    --align=center \
    --button="Suchen:0" \
    --button="Abbrechen:1" \
    --field="Suchmaschine:CB" "^Google!DuckDuckGo!GitHub!YouTube!Reddit!Wikipedia!StackOverflow!ArchWiki" \
    --field="Suchbegriff:TXT" "" \
    2>/dev/null || true)

# If Cancel or window closed, exit
if [[ -z "$result" ]]; then
    exit 0
fi

# Parse output (format: Engine|Query|)
IFS='|' read -r ENGINE QUERY _ <<< "$result"

# Trim whitespace
ENGINE=$(echo "$ENGINE" | xargs)
QUERY=$(echo "$QUERY" | xargs)

if [[ -z "$QUERY" ]]; then
    exit 0
fi

# URL encode query (offline-safe & flag-injection proof)
ENCODED_QUERY=$(python3 -c "import urllib.parse, sys; print(urllib.parse.quote_plus(sys.argv[1]))" "$QUERY")

# Map engines to URLs
case "$ENGINE" in
    "Google")
        URL="https://www.google.com/search?q=${ENCODED_QUERY}"
        ;;
    "DuckDuckGo")
        URL="https://duckduckgo.com/?q=${ENCODED_QUERY}"
        ;;
    "GitHub")
        URL="https://github.com/search?q=${ENCODED_QUERY}"
        ;;
    "YouTube")
        URL="https://www.youtube.com/results?search_query=${ENCODED_QUERY}"
        ;;
    "Reddit")
        URL="https://www.reddit.com/search/?q=${ENCODED_QUERY}"
        ;;
    "Wikipedia")
        URL="https://de.wikipedia.org/wiki/Spezial:Suche?search=${ENCODED_QUERY}"
        ;;
    "StackOverflow")
        URL="https://stackoverflow.com/search?q=${ENCODED_QUERY}"
        ;;
    "ArchWiki")
        URL="https://wiki.archlinux.org/index.php?search=${ENCODED_QUERY}"
        ;;
    *)
        URL="https://duckduckgo.com/?q=${ENCODED_QUERY}"
        ;;
esac

# Open URL in default browser
xdg-open "$URL"
exit 0
