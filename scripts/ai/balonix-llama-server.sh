#!/usr/bin/env bash
# ==============================================================================
# 🌌 BALONIX LLAMA-SERVER — Bare-Metal Local LLM Runtime (llama.cpp)
# ==============================================================================
# Sovereign, high-performance local AI runtime for BalonixOS.
# Enforces GBNF grammar-constrained decoding via OpenAI-compatible API.
# ==============================================================================

set -euo pipefail

PORT="${BALONIX_LLAMA_PORT:-8089}"
HOST="127.0.0.1"
STATE_DIR="${XDG_STATE_HOME:-$HOME/.local/state}/balonix"
# Instanzen auf einem anderen Port (z. B. Embeddings neben dem Chat-Modell)
# brauchen eigene PID-/Log-Dateien — sonst überschreibt der zweite Start die
# Prozesskennung des ersten.
INSTANCE_SUFFIX=""
if [[ "$PORT" != "8089" ]]; then INSTANCE_SUFFIX="-${PORT}"; fi
PID_FILE="${STATE_DIR}/llama-server${INSTANCE_SUFFIX}.pid"
LOG_FILE="${STATE_DIR}/llama-server${INSTANCE_SUFFIX}.log"
KEY_FILE="${STATE_DIR}/llama-api-key"
ACTIVITY_FILE="${STATE_DIR}/llama-last-activity${INSTANCE_SUFFIX}"
WATCHDOG_PID_FILE="${STATE_DIR}/llama-watchdog${INSTANCE_SUFFIX}.pid"
IDLE_TIMEOUT="${BALONIX_IDLE_TIMEOUT:-300}"
if [[ -n "${BALONIX_CONTEXT_SIZE:-}" ]]; then
    CONTEXT_SIZE="${BALONIX_CONTEXT_SIZE}"
elif [[ "${BALONIX_LLAMA_EMBEDDINGS:-0}" == "1" ]]; then
    # Embedding-Worker (`embeddinggemma-2`): kompaktes Fenster hält Tier 1 schlank.
    CONTEXT_SIZE="8192"
else
    # Chat-/Reasoning-Worker (`gemma-4-E2B`): natives 128K-Kontextfenster nutzen;
    # `llama-server --fit on` skaliert Layer/VRAM universell für jede GPU.
    CONTEXT_SIZE="131072"
fi

(umask 077 && mkdir -p "${STATE_DIR}")
chmod 700 "${STATE_DIR}"

# 1. Locate best hardware-accelerated llama-server binary (Vulkan-Only, CPU fallback)
#    The probe (`--list-devices` per candidate) costs ~1 s, so the result is cached
#    and only re-probed when the cached binary disappears (e.g. after a GC).
BIN_CACHE_FILE="${STATE_DIR}/llama-bin.cache"
find_llama_bin() {
    if [[ -f "$BIN_CACHE_FILE" ]]; then
        local cached
        cached=$(cat "$BIN_CACHE_FILE" 2>/dev/null || true)
        if [[ -n "$cached" && -x "$cached" ]]; then
            echo "$cached"
            return 0
        fi
    fi
    local found
    found=$(probe_llama_bin)
    if [[ -n "$found" ]]; then
        echo "$found" > "$BIN_CACHE_FILE"
    fi
    echo "$found"
}

probe_llama_bin() {
    local candidates=()
    if command -v llama-server &>/dev/null; then
        candidates+=("$(command -v llama-server)")
    fi
    for bin_path in /nix/store/*llama-cpp*/bin/llama-server; do
        if [[ -x "$bin_path" ]]; then
            candidates+=("$bin_path")
        fi
    done

    # 1. Prefer Vulkan (universal cross-vendor GPU compute: x86_64 NVIDIA/AMD/Intel & ARM64)
    for b in "${candidates[@]}"; do
        if "$b" --list-devices 2>&1 | grep -q "Vulkan"; then
            echo "$b"
            return 0
        fi
    done
    # 2. Fallback to CPU/BLAS
    if [[ ${#candidates[@]} -gt 0 ]]; then
        echo "${candidates[0]}"
        return 0
    fi
    echo ""
}

# 2. Locate default GGUF model
find_gguf_model() {
    if [[ -n "${BALONIX_GGUF_MODEL:-}" && -f "${BALONIX_GGUF_MODEL}" ]]; then
        echo "${BALONIX_GGUF_MODEL}"
        return 0
    fi
    # Check Balonix native GGUF models
    for dir in "$HOME/.local/share/balonix/models" "$HOME/models"; do
        if [[ -d "$dir" ]]; then
            # Im Embedding-Betrieb zuerst ein Embedding-Modell — sonst würde
            # das Chat-Modell geladen und jeder Vektor wäre Unsinn.
            if [[ "${BALONIX_LLAMA_EMBEDDINGS:-0}" == "1" ]]; then
                local embedding_model
                embedding_model=$(find "$dir" -maxdepth 2 -name "*embedding*.gguf" \
                    ! -name "mmproj*" 2>/dev/null | head -n 1 || true)
                if [[ -n "$embedding_model" ]]; then
                    echo "$embedding_model"
                    return 0
                fi
            fi
            # Prioritize Gemma 4
            local gemma4
            gemma4=$(find "$dir" -maxdepth 2 -name "*gemma-4*.gguf" ! -name "mmproj*" 2>/dev/null | head -n 1 || true)
            if [[ -n "$gemma4" ]]; then
                echo "$gemma4"
                return 0
            fi
            local found
            found=$(find "$dir" -maxdepth 2 -name "*.gguf" ! -name "mmproj*" 2>/dev/null | head -n 1 || true)
            if [[ -n "$found" ]]; then
                echo "$found"
                return 0
            fi
        fi
    done
    echo ""
}

# 3. Locate multimodal projector (mmproj) for vision/audio
find_mmproj_model() {
    if [[ -n "${BALONIX_MMPROJ_MODEL:-}" && -f "${BALONIX_MMPROJ_MODEL}" ]]; then
        echo "${BALONIX_MMPROJ_MODEL}"
        return 0
    fi
    for dir in "$HOME/.local/share/balonix/models" "$HOME/models"; do
        if [[ -d "$dir" ]]; then
            local found
            found=$(find "$dir" -maxdepth 2 -name "mmproj*.gguf" 2>/dev/null | head -n 1 || true)
            if [[ -n "$found" ]]; then
                echo "$found"
                return 0
            fi
        fi
    done
    echo ""
}

touch_activity() {
    date +%s > "${ACTIVITY_FILE}"
}

# Health probe that works without curl (systemd units on NixOS ship a minimal PATH).
health_ok() {
    if command -v curl &>/dev/null; then
        curl -s --max-time 1 "http://${HOST}:${PORT}/health" 2>/dev/null | grep -q '"ok"'
        return
    fi
    local resp
    resp=$(timeout 1 bash -c "exec 3<>/dev/tcp/${HOST}/${PORT} && printf 'GET /health HTTP/1.0\r\nHost: ${HOST}\r\n\r\n' >&3 && cat <&3" 2>/dev/null || true)
    [[ "$resp" == *'"ok"'* ]]
}

_run_idle_watchdog_loop() {
    while sleep 10; do
        [[ -f "$PID_FILE" ]] || break
        local now last_act
        now=$(date +%s)
        last_act=$(cat "$ACTIVITY_FILE" 2>/dev/null || echo "$now")
        [[ "$last_act" =~ ^[0-9]+$ ]] || last_act="$now"
        if (( now - last_act >= IDLE_TIMEOUT )); then
            echo "⏰ [$(date '+%F %T')] idle for $((now - last_act))s (limit ${IDLE_TIMEOUT}s) — releasing VRAM (standby)." >> "$LOG_FILE"
            local unit_name="balonix-llama-server"
            if [[ "$PORT" == "8090" ]]; then
                unit_name="balonix-embed-server"
            fi
            if [[ "$PORT" == "8089" || "$PORT" == "8090" ]] && command -v systemctl &>/dev/null && systemctl --user is-active "$unit_name" &>/dev/null; then
                systemctl --user stop "$unit_name" >> "$LOG_FILE" 2>&1 || true
            else
                WATCHDOG_SELF="$BASHPID" stop_server >> "$LOG_FILE" 2>&1 || true
            fi
            break
        fi
    done
    rm -f "$WATCHDOG_PID_FILE"
}

start_idle_watchdog() {
    # IDLE_TIMEOUT=0 disables auto-standby (used for the resident CPU-only embedding worker, 0 MB VRAM).
    if [[ "$IDLE_TIMEOUT" == "0" ]]; then
        return 0
    fi
    # Keep a single watchdog instance.
    if [[ -f "$WATCHDOG_PID_FILE" ]]; then
        local wpid
        wpid=$(cat "$WATCHDOG_PID_FILE" 2>/dev/null || true)
        if [[ -n "$wpid" ]] && kill -0 "$wpid" 2>/dev/null; then
            return 0
        fi
        rm -f "$WATCHDOG_PID_FILE"
    fi

    local self_bin
    self_bin="${BASH_SOURCE[0]}"
    local runner=()
    if command -v setsid &>/dev/null; then
        runner=(setsid)
    fi
    "${runner[@]}" nohup bash "$self_bin" watchdog-loop </dev/null >> "$LOG_FILE" 2>&1 &
    local wpid=$!
    disown "$wpid" 2>/dev/null || true
    echo "$wpid" > "$WATCHDOG_PID_FILE"
}

is_running() {
    if [[ -f "$PID_FILE" ]]; then
        local pid
        pid=$(cat "$PID_FILE")
        if kill -0 "$pid" 2>/dev/null; then
            return 0
        fi
    fi
    if health_ok; then
        return 0
    fi
    return 1
}

start_server() {
    if is_running; then
        echo "✓ llama-server läuft bereits auf http://${HOST}:${PORT}"
        return 0
    fi

    local bin
    bin=$(find_llama_bin)
    if [[ -z "$bin" ]]; then
        echo "⚠️ llama-server Binary nicht gefunden. Verwende 'nix run nixpkgs#llama-cpp -- ...'"
        bin="llama-server"
    fi

    local model
    model=$(find_gguf_model)
    if [[ -z "$model" ]]; then
        echo "❌ Kein GGUF-Modell gefunden. Bitte setze BALONIX_GGUF_MODEL oder platziere ein GGUF in ~/models/."
        return 1
    fi

    # Ensure secure API key exists for local IPC (chmod 600, umask 077)
    if [[ ! -f "$KEY_FILE" ]]; then
        (umask 077 && head -c 32 /dev/urandom | base64 | tr -dc 'a-zA-Z0-9' | head -c 32 > "$KEY_FILE")
        chmod 600 "$KEY_FILE"
    fi

    local mmproj
    mmproj=$(find_mmproj_model)
    local mmproj_args=()
    if [[ -n "$mmproj" && "${BALONIX_LLAMA_EMBEDDINGS:-0}" != "1" ]]; then
        # Ein Projektor gehört zu genau einem Sprachmodell. Im Embedding-Betrieb
        # wäre der Projektor des Chat-Modells geladen — Vision-Zeichenbrett ohne
        # Nutzen, und die Bild-Token-Grenze verbiegt das Textfenster.
        mmproj_args=(--mmproj "$mmproj")
        echo "   👁️ Multimodal Projector aktiviert: $(basename "$mmproj")"
    fi

    local gpu_layers="${BALONIX_GPU_LAYERS:-auto}"
    local reasoning_mode="${BALONIX_LLAMA_REASONING:-off}"
    # Hardware-agnostische Thread-Erkennung für jedes System:
    local total_threads
    total_threads=$(nproc 2>/dev/null || echo 8)
    local gen_threads="${BALONIX_THREADS:-$(( total_threads > 4 ? total_threads / 2 : total_threads ))}"
    if (( gen_threads < 4 && total_threads >= 4 )); then gen_threads=4; fi
    local batch_threads="${BALONIX_BATCH_THREADS:-$total_threads}"
    # Embedding-Betrieb: dasselbe Skript, andere Aufgabe. Ein Embedding-Modell
    # braucht keine Reasoning-Steuerung, dafür Pooling — sonst sind die Vektoren
    # nicht vergleichbar.
    local mode_args=()
    local gpu_layer_args=()
    if [[ "${BALONIX_LLAMA_EMBEDDINGS:-0}" == "1" ]]; then
        mode_args+=(--embeddings --pooling "${BALONIX_LLAMA_POOLING:-mean}")
        gpu_layers="${BALONIX_GPU_LAYERS:-0}"
        if [[ "$gpu_layers" == "0" ]]; then
            # Avoid opening an unused Vulkan context (~73 MiB VRAM / dGPU wakeup) on CPU-only embeddings.
            gpu_layer_args=(--device none --n-gpu-layers 0)
        else
            gpu_layer_args=(--n-gpu-layers "$gpu_layers")
        fi
    else
        # Chip Huyen AI Engineering Ch. 9: Speculative Decoding via Prompt-Lookup (ngram-simple)
        # Bietet 1.5x–2x schnellere Token-Generierung bei Code/JSON ohne Extra-Modell und 0 MB Extra-VRAM!
        mode_args+=(
            --reasoning "$reasoning_mode"
            --cache-reuse 256
            --spec-type "${BALONIX_SPEC_TYPE:-ngram-simple}"
        )
        if [[ "$gpu_layers" != "auto" ]]; then
            gpu_layer_args=(--n-gpu-layers "$gpu_layers")
        fi
    fi
    local runner=()
    if command -v setsid &>/dev/null; then
        runner=(setsid)
    fi

    # ── Vulkan-Only GPU-Defaults (Cross-Vendor x86_64 & ARM64, kein CUDA/ROCm) ──
    local gpu_extra_args=()
    if [[ "${BALONIX_LLAMA_EMBEDDINGS:-0}" != "1" ]]; then
        local flash_attn="${BALONIX_FLASH_ATTN:-off}"
        gpu_extra_args+=(
            --flash-attn "$flash_attn"
            --cache-type-k q8_0
        )
        echo "   🌋 Vulkan-Only Runtime aktiv: K-Q8_0 KV-Cache (flash-attn=${flash_attn})"
    fi

    echo "🚀 Starte llama-server (Port: ${PORT}, Modell: $(basename "$model"), Kontext: ${CONTEXT_SIZE}, Reasoning: ${reasoning_mode}, GPU-Layers: ${gpu_layers}, Threads: ${gen_threads}/${batch_threads})..."
    local server_cmd=()
    if [[ "$bin" == "llama-server" && ! -x "$(command -v llama-server 2>/dev/null || true)" ]]; then
        server_cmd=(nix run nixpkgs#llama-cpp --)
    else
        server_cmd=("$bin")
    fi
    "${runner[@]}" "${server_cmd[@]}" \
        -m "$model" \
        "${mmproj_args[@]}" \
        --host "$HOST" \
        --port "$PORT" \
        --cors-origins "localhost" \
        --no-cors-credentials \
        --api-key-file "$KEY_FILE" \
        "${mode_args[@]}" \
        "${gpu_extra_args[@]}" \
        -c "$CONTEXT_SIZE" \
        -np 1 \
        -t "$gen_threads" \
        -tb "$batch_threads" \
        "${gpu_layer_args[@]}" \
        < /dev/null > "$LOG_FILE" 2>&1 &
    echo $! > "$PID_FILE"

    # Wait for health check
    for _ in {1..40}; do
        if health_ok; then
            echo "✅ llama-server erfolgreich gestartet auf http://${HOST}:${PORT}"
            touch_activity
            start_idle_watchdog
            return 0
        fi
        sleep 1
    done

    echo "⚠️ llama-server startet noch oder braucht länger. Log: ${LOG_FILE}"
}

stop_server() {
    # Stop idle watchdog if running (unless called from watchdog itself)
    if [[ -f "$WATCHDOG_PID_FILE" ]]; then
        local wpid
        wpid=$(cat "$WATCHDOG_PID_FILE" 2>/dev/null || true)
        if [[ -n "$wpid" && "$wpid" != "${WATCHDOG_SELF:-}" ]] && kill -0 "$wpid" 2>/dev/null; then
            kill "$wpid" 2>/dev/null || true
        fi
        if [[ "$wpid" != "${WATCHDOG_SELF:-}" ]]; then
            rm -f "$WATCHDOG_PID_FILE"
        fi
    fi
    rm -f "$ACTIVITY_FILE"

    if [[ -f "$PID_FILE" ]]; then
        local pid
        pid=$(cat "$PID_FILE" 2>/dev/null || true)
        if [[ -n "$pid" ]] && kill -0 "$pid" 2>/dev/null; then
            kill "$pid" 2>/dev/null || true
            # Wait up to 4s for graceful shutdown (free CUDA kernels & VRAM)
            local waited=0
            while kill -0 "$pid" 2>/dev/null && (( waited < 40 )); do
                sleep 0.1
                (( ++waited ))
            done
            # Fallback: Force kill if hung
            if kill -0 "$pid" 2>/dev/null; then
                kill -9 "$pid" 2>/dev/null || true
                sleep 0.2
            fi
            rm -f "$PID_FILE"
            echo "✓ llama-server (PID $pid, Port $PORT) beendet. VRAM vollständig freigegeben."
            return 0
        fi
        rm -f "$PID_FILE"
    fi

    # Keine PID bekannt (Altbestand): nur die eigene Port-Instanz suchen.
    # Ein `pkill -f llama-server` an dieser Stelle würde jede weitere Instanz
    # mitreißen — etwa den Embedding-Server neben dem Chat-Modell.
    local stray
    stray=$(pgrep -f -- "--port $PORT" 2>/dev/null | head -1 || true)
    if [[ -n "$stray" ]]; then
        kill "$stray" 2>/dev/null || true
        local swaited=0
        while kill -0 "$stray" 2>/dev/null && (( swaited < 30 )); do
            sleep 0.1
            (( ++swaited ))
        done
        if kill -0 "$stray" 2>/dev/null; then
            kill -9 "$stray" 2>/dev/null || true
        fi
        echo "✓ llama-server (PID $stray, Port $PORT) beendet."
        return 0
    fi
    echo "✓ Kein llama-server auf Port $PORT aktiv."
}

status_server() {
    if is_running; then
        local health
        health=$(curl -s "http://${HOST}:${PORT}/health" 2>/dev/null || echo "offline")
        echo "🟢 llama-server: AKTIV (http://${HOST}:${PORT}) — Health: ${health}"
        if [[ -f "$PID_FILE" ]]; then
            echo "   PID: $(cat "$PID_FILE")"
        fi
        if [[ -f "$WATCHDOG_PID_FILE" ]]; then
            local wpid
            wpid=$(cat "$WATCHDOG_PID_FILE" 2>/dev/null || true)
            if [[ -n "$wpid" ]] && kill -0 "$wpid" 2>/dev/null; then
                echo "   Idle-Watchdog: AKTIV (Timeout: ${IDLE_TIMEOUT}s, Watchdog-PID: ${wpid})"
            else
                rm -f "$WATCHDOG_PID_FILE"
            fi
        fi
        echo "   Security: CORS=localhost only (no-credentials), API-Key=aktiv (${KEY_FILE})"
    else
        echo "⚪ llama-server: INAKTIV (Standby / 0 MB VRAM) (Starte mit: $0 start)"
    fi
}

case "${1:-status}" in
    start)
        start_server
        ;;
    stop|standby|release)
        stop_server
        ;;
    restart)
        stop_server
        sleep 1
        start_server
        ;;
    status)
        status_server
        ;;
    touch)
        touch_activity
        ;;
    watchdog)
        start_idle_watchdog
        ;;
    watchdog-loop)
        _run_idle_watchdog_loop
        ;;
    *)
        echo "Verwendung: $0 {start|stop|standby|release|restart|status|touch|watchdog}"
        exit 1
        ;;
esac
