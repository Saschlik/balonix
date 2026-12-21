#!/usr/bin/env bash
# ---------------------------------------------------------------------------
# SubQ API — Smoke-Test (Utility, enthält KEINE Secrets)
#
# Doku: https://docs.subq.ai  ·  Key: https://console.subq.ai/api-keys
#
# Ablauf:
#   1. GET  /models            -> Auth prüfen + zeigt, welche Modelle der Key darf
#   2. POST /systemone         -> SubQ Snap: typisierte Entscheidung (noul/choice/score)
#   3. POST /chat/completions  -> SubQ Savant: Text (nur wenn der Key es darf;
#                                 Early Access -> sonst 403 model_not_allowed)
#
# Der Key wird NIE im Repo abgelegt. Erwartete Herkunft (in dieser Reihenfolge):
#   - bereits in der Umgebung exportiert (z. B. via `set -a; . <datei>; set +a`)
#   - ~/.config/balonix/secrets/subq.env   (chmod 600, außerhalb des Repos)
#   - $SUBQ_ENV_FILE, falls gesetzt (für Tests / andere Hosts)
#
# Nutzung:
#   scripts/ai/subq-smoke-test.sh            # Models + Snap (+ Savant falls verfügbar)
#   scripts/ai/subq-smoke-test.sh --snap     # nur Models + Snap (schnell, günstig)
#   scripts/ai/subq-smoke-test.sh --savant   # Savant erzwingen
# ---------------------------------------------------------------------------
set -euo pipefail

BASE_URL="${SUBQ_BASE_URL:-https://api.subq.ai/v1}"
SUBQ_ENV="${SUBQ_ENV_FILE:-${XDG_CONFIG_HOME:-$HOME/.config}/balonix/secrets/subq.env}"

run_savant="auto"   # auto | force | off
for arg in "$@"; do
  case "$arg" in
    --snap)    run_savant=off ;;
    --savant)  run_savant=force ;;
    -h|--help) sed -n '2,22p' "$0"; exit 0 ;;
    *) echo "Unbekanntes Argument: $arg" >&2; exit 2 ;;
  esac
done

command -v jq >/dev/null || { echo "FEHLER: jq wird benötigt." >&2; exit 1; }

# --- Key laden (ohne ihn je auszugeben) ------------------------------------
if [[ -z "${SUBQ_API_KEY:-}" && -f "$SUBQ_ENV" ]]; then
  # shellcheck disable=SC1090
  set -a; . "$SUBQ_ENV"; set +a
fi
if [[ -z "${SUBQ_API_KEY:-}" ]]; then
  echo "FEHLER: SUBQ_API_KEY ist nicht gesetzt." >&2
  echo "  Erwartet in: $SUBQ_ENV" >&2
  echo "  Key erzeugen: https://console.subq.ai/api-keys" >&2
  exit 1
fi

printf 'Key geladen: %s…%s (%d Zeichen)\n' \
  "${SUBQ_API_KEY:0:4}" "${SUBQ_API_KEY: -2}" "${#SUBQ_API_KEY}"

# --- 1. Models: Authentifizierung + Fähigkeiten des Keys -------------------
echo
echo "── GET /models  (öffentliche Modellliste — Auth prüft erst der Snap-Aufruf)"
models_out=$(curl -sS --max-time 30 -w '\n%{http_code}' \
  --header "Authorization: Bearer $SUBQ_API_KEY" "$BASE_URL/models")
code="${models_out##*$'\n'}"; body="${models_out%$'\n'*}"
if [[ "$code" != "200" ]]; then
  echo "  FEHLGESCHLAGEN (HTTP $code)" >&2
  echo "$body" | head -c 600 >&2; echo >&2
  case "$code" in
    401) echo "  -> Key ungültig oder nicht übernommen (invalid_credentials)." >&2 ;;
    402) echo "  -> Keine Credits auf dieser Organisation." >&2 ;;
  esac
  exit 1
fi
mapfile -t supported < <(echo "$body" | jq -r '(.data // .models // [])[]?.id')
echo "  OK — Modelle für diesen Key:"
if (( ${#supported[@]} == 0 )); then
  echo "     (Liste leer — Antwortformat unbekannt, fahre mit -latest-Aliasen fort)"
else
  printf '     • %s\n' "${supported[@]}"
fi

# Bevorzugt den -latest-Alias, sonst die höchste Versionsnummer (sort -V)
pick_model() {
  local prefix="$1" fallback="$2" x
  for x in "${supported[@]:-}"; do
    [[ "$x" == "${prefix}-latest" ]] && { echo "$x"; return; }
  done
  x=$(for x in "${supported[@]:-}"; do
        if [[ "$x" == "${prefix}-"* && "$x" != *-preview && "$x" != *-latest ]]; then
          echo "$x"
        fi
      done | sort -V | tail -1)
  echo "${x:-$fallback}"
}

snap_model="$(pick_model subq-snap subq-snap-latest)"

# --- 2. SubQ Snap: Entscheidung --------------------------------------------
echo
echo "── POST /systemone  (SubQ Snap, Modell: $snap_model)"
snap_body=$(cat <<JSON
{
  "model": "$snap_model",
  "state": "Ein Nutzer fragt, ob er jetzt 'nixos-rebuild switch' auf einem Rechner mit fast vollem Root-Dateisystem ausführen soll.",
  "questions": {
    "escalate": {
      "type": "noul",
      "instructions": "Sollte ein Mensch das prüfen, bevor irgendein Rebuild läuft?",
      "criteria": {
        "true": "Datenverlust oder ein nicht bootbares System ist möglich",
        "false": "Das Risiko ist gering, der Rebuild kann direkt laufen"
      }
    },
    "risk": {
      "type": "choice",
      "instructions": "Welches Risiko dominiert?",
      "criteria": {
        "disk_space": "Zu wenig freier Speicher für den Build",
        "boot_config": "Fehlerhafte Bootloader- oder Kernel-Konfiguration",
        "secrets_handling": "Umgang mit Secrets ist unsicher"
      }
    },
    "urgency": {
      "type": "score",
      "instructions": "Wie dringend ist die Prüfung?",
      "criteria": ["Innerhalb einer Woche", "Innerhalb eines Tages", "Sofort"]
    }
  }
}
JSON
)
snap_out=$(curl -sS --max-time 90 -w '\n%{http_code}' \
  --request POST "$BASE_URL/systemone" \
  --header "Authorization: Bearer $SUBQ_API_KEY" \
  --header 'Content-Type: application/json' \
  --data "$snap_body")
code="${snap_out##*$'\n'}"; body="${snap_out%$'\n'*}"

if [[ "$code" != "200" ]]; then
  echo "  FEHLGESCHLAGEN (HTTP $code)" >&2
  echo "$body" | jq -r '.detail | "  \(.error_type): \(.message)"' 2>/dev/null \
    || echo "$body" | head -c 800 >&2
  echo >&2
  case "$code" in
    401) echo "  -> Key ungültig (authentication_error). Prüfe $SUBQ_ENV" >&2 ;;
    402) echo "  -> Keine Credits auf dieser Organisation." >&2 ;;
    403) echo "  -> Key darf dieses Modell nicht nutzen (model_not_allowed)." >&2 ;;
  esac
  exit 1
fi
echo "$body" | jq -r '
  "  escalate (noul / P(yes)) = \(.answers.escalate.noul)",
  "  risk     (choice)        = \(.answers.risk.choice)  confidence=\(.answers.risk.confidence)",
  "  urgency  (score)         = \(.answers.urgency.score) -> \(.answers.urgency.legend[(.answers.urgency.score|round|tostring)])",
  "  input_tokens             = \(.usage.input_tokens)"'
echo "  OK — Snap antwortet."

# --- 3. SubQ Savant: Text ---------------------------------------------------
if [[ "$run_savant" == "off" ]]; then exit 0; fi

savant_model="$(pick_model subq-savant subq-savant-latest)"

echo
echo "── POST /chat/completions  (SubQ Savant, Modell: $savant_model)"
savant_body=$(cat <<JSON
{
  "model": "$savant_model",
  "max_tokens": 400,
  "messages": [
    { "role": "user", "content": "Explain a force majeure clause in one sentence." }
  ]
}
JSON
)
savant_out=$(curl -sS --max-time 180 -w '\n%{http_code}' \
  --request POST "$BASE_URL/chat/completions" \
  --header "Authorization: Bearer $SUBQ_API_KEY" \
  --header 'Content-Type: application/json' \
  --data "$savant_body")
code="${savant_out##*$'\n'}"; body="${savant_out%$'\n'*}"

if [[ "$code" != "200" ]]; then
  if [[ "$code" == "403" ]]; then
    echo "  ÜBERSPRUNGEN (HTTP 403) — Savant ist für diese Organisation nicht freigeschaltet."
    echo "  Zugang anfragen: https://subq.ai/small#waitlist"
    echo "  Snap ist davon unabhängig und hat funktioniert."
    exit 0
  fi
  echo "  FEHLGESCHLAGEN (HTTP $code)" >&2
  echo "$body" | head -c 600 >&2; echo >&2
  exit 1
fi
echo "$body" | jq -r '
  "  Antwort: \(.choices[0].message.content // "<leer>")",
  "  Tokens:  in=\(.usage.prompt_tokens // "?") out=\(.usage.completion_tokens // "?")"'
echo "  OK — Savant antwortet."
