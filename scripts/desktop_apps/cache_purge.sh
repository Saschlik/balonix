#!/usr/bin/env bash
# ==============================================================================
#  NIXOS STORE CLEANER & OPTIMIZER
# ==============================================================================
#  Description: Performs Nix garbage collection and optimizes the Nix store by
#               hardlinking duplicate files to reclaim disk space.
# -----------------------------------------------------------------------------

set -euo pipefail

# --- Visuals ---
readonly C_RESET=$'\e[0m'
readonly C_RED=$'\e[31m'
readonly C_GREEN=$'\e[32m'
readonly C_BLUE=$'\e[34m'
readonly C_YELLOW=$'\e[33m'
readonly C_BOLD=$'\e[1m'

log_info()    { printf "%s[INFO]%s %s\n" "${C_BLUE}" "${C_RESET}" "$1"; }
log_success() { printf "%s[SUCCESS]%s %s\n" "${C_GREEN}" "${C_RESET}" "$1"; }
log_warn()    { printf "%s[WARN]%s %s\n" "${C_YELLOW}" "${C_RESET}" "$1"; }

get_store_size() {
    df -h /nix/store | tail -n 1 | awk '{print $3}'
}

main() {
    clear
    printf "%sNixOS Store & Cache Optimizer%s\n" "${C_BOLD}" "${C_RESET}"
    printf -- "----------------------------------------\n\n"

    local size_before
    size_before=$(get_store_size)
    log_info "Current /nix/store disk space usage: ${size_before}"
    
    printf "\n%sSelect optimization level:%s\n" "${C_BOLD}" "${C_RESET}"
    printf "  1) Safe Clean (reclaims unreferenced store paths) [Default]\n"
    printf "  2) Aggressive Clean (DELETES old boot generations / history!)\n"
    printf "  q) Quit\n\n"

    read -r -p "Select option [1]: " choice
    choice="${choice:-1}"

    case "$choice" in
        1)
            log_info "Running standard Nix garbage collection..."
            nix-collect-garbage
            ;;
        2)
            log_warn "WARNING: This deletes old system generations! You won't be able to boot into previous configurations."
            read -r -p "Are you sure you want to proceed? [y/N]: " confirm
            if [[ "$confirm" =~ ^[Yy]$ ]]; then
                log_info "Running aggressive Nix garbage collection..."
                nix-collect-garbage -d
            else
                log_info "Aborted aggressive clean."
                exit 0
            fi
            ;;
        q|Q)
            log_info "Exiting."
            exit 0
            ;;
        *)
            log_warn "Invalid selection. Running standard clean..."
            nix-collect-garbage
            ;;
    esac

    log_info "Optimizing Nix store (hardlinking duplicates, this may take a few minutes)..."
    nix-store --optimise

    local size_after
    size_after=$(get_store_size)
    
    printf "\n"
    echo -e "${C_BOLD}========================================${C_RESET}"
    echo -e "${C_BOLD}       STORE OPTIMIZATION REPORT        ${C_RESET}"
    echo -e "${C_BOLD}========================================${C_RESET}"
    printf "${C_BOLD}Disk space usage before:${C_RESET} %s\n" "$size_before"
    printf "${C_BOLD}Disk space usage after:${C_RESET}  %s\n" "$size_after"
    echo -e "${C_BOLD}----------------------------------------${C_RESET}"
    log_success "Nix store successfully optimized."
    echo -e "${C_BOLD}========================================${C_RESET}"
}

main
