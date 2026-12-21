#!/usr/bin/env bash
# ==============================================================================
# 👁️ BalonixOS — Live UI & Systems Developer Watcher
# ==============================================================================
# Überwacht Änderungen in:
#   - configs/astal/ (*.ts, *.tsx, *.css) → Startet AGS/Astal live neu
#   - configs/niri/ (*.kdl) → Validiert KDL und reloaded Niri Konfiguration
# ==============================================================================

set -euo pipefail

REPO_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$REPO_DIR"

BOLD='\033[1m'
GREEN='\033[0;32m'
RED='\033[0;31m'
YELLOW='\033[1;33m'
CYAN='\033[0;36m'
NC='\033[0m'

echo -e "${BOLD}🌌 BalonixOS Live Developer Watcher${NC}"
echo -e "${CYAN}Repo:${NC} $REPO_DIR"
echo -e "Überwache: ${BOLD}configs/astal/${NC} und ${BOLD}configs/niri/${NC}..."
echo -e "${YELLOW}Beenden mit Strg+C${NC}"
echo "──────────────────────────────────────────────────────────────"

reload_astal() {
    echo -e "🔄 [$(date +'%H:%M:%S')] ${CYAN}AGS4 / Astal Änderung erkannt:${NC} $1"
    systemctl --user restart balonix-shell.service 2>/dev/null || (pkill ags 2>/dev/null || true; "$REPO_DIR/configs/astal/astal-env.sh" run >/dev/null 2>&1 &)
    echo -e "   ${GREEN}✓ AGS4 / Astal neu geladen.${NC}"
}

reload_niri() {
    echo -e "🪟 [$(date +'%H:%M:%S')] ${CYAN}Niri Konfiguration geändert:${NC} $1"
    if bash "$REPO_DIR/.agents/plugins/balonixos/scripts/niri_validate.sh" >/dev/null 2>&1; then
        if command -v niri >/dev/null 2>&1; then
            niri msg action load-config-file >/dev/null 2>&1 || true
            echo -e "   ${GREEN}✓ Niri Konfiguration live aktualisiert.${NC}"
        else
            echo -e "   ${YELLOW}⚠ Niri IPC nicht verfügbar (nicht in Niri-Sitzung).${NC}"
        fi
    else
        echo -e "   ${RED}✗ KDL-Syntaxfehler in $1! Reload abgebrochen.${NC}"
    fi
}

# Falls inotifywait verfügbar ist: nutze Ereignisse
if command -v inotifywait >/dev/null 2>&1; then
    inotifywait -m -r -e close_write,moved_to \
        "$REPO_DIR/configs/astal" \
        "$REPO_DIR/configs/niri" 2>/dev/null | while read -r directory events filename; do
            full_path="$directory$filename"
            case "$filename" in
                *.ts|*.tsx|*.css)
                    reload_astal "$filename"
                    ;;
                *.kdl)
                    reload_niri "$filename"
                    ;;
            esac
    done
else
    # Fallback: Polling über modifizierte Datei-Zeitstempel
    echo -e "${YELLOW}Hinweis: inotifywait nicht gefunden. Verwende Polling-Modus (1s Intervall)...${NC}"
    last_check=$(date +%s)
    while true; do
        sleep 1
        changed_astal=$(find "$REPO_DIR/configs/astal" -type f \( -name "*.ts" -o -name "*.tsx" -o -name "*.css" \) -newermt "@$last_check" 2>/dev/null || true)
        changed_kdl=$(find "$REPO_DIR/configs/niri" -type f -name "*.kdl" -newermt "@$last_check" 2>/dev/null || true)
        last_check=$(date +%s)

        if [ -n "$changed_astal" ]; then
            first_astal=$(echo "$changed_astal" | head -n1)
            reload_astal "$(basename "$first_astal")"
        fi

        if [ -n "$changed_kdl" ]; then
            first_kdl=$(echo "$changed_kdl" | head -n1)
            reload_niri "$(basename "$first_kdl")"
        fi
    done
fi
