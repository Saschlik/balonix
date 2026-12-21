"""Balo Intent — Stufe `reflex` (deterministisch, kein Modell).

Ziel
    Aus einem deutschen (oder gemischtsprachigen) Satz die gemeinte Aktion
    bestimmen — ohne LLM, ohne Embedding, ohne Netzwerk. Budget nach ADR-0006:
    ≤ 0,1 ms. Das ist mit einem Vollscan über alle Einträge nicht erreichbar
    (gemessen 1,4 ms). Diese Implementierung arbeitet deshalb mit einem
    **invertierten Index**:

        Inhaltswort → Phrasen-IDs, die dieses Wort brauchen

    Eine Anfrage berührt damit nur die Phrasen, die mindestens ein Token
    enthalten — nicht den ganzen Katalog. Der Fuzzy-Fallback (Tippfehler)
    läuft nur, wenn exakt nichts gefunden wurde, und kostet dann ~1 ms.

Verfahren
    1. Normalisieren: Kleinschreibung, Umlaute falten, Füllwörter streichen,
       Zahlwörter → Ziffern.
    2. Index-Lookup `O(Tokens)` statt `O(Katalog)`.
    3. Eine Phrase trifft, wenn ALLE ihre Inhaltswörter vorkommen
       (UND-Semantik, AGENTS.md-Regel). Generische Verben („ändern", „suchen")
       sind keine Inhaltswörter.
    4. Score je Eintrag = Summe der Phrasen-Gewichte (lange Phrasen wiegen mehr)
       + schwaches Titel-Signal.
    5. Konfidenz = Abstand zum Zweitplatzierten; bei knappem Abstand zwei
       Kandidaten (A/B statt falscher Sicherheit).

Was diese Stufe NICHT tut
    Sie erfindet nichts, interpretiert keine neuen Sätze, schreibt nichts.
    Ergebnis: `{tier, id, confidence, candidates, args}`.
"""

from __future__ import annotations

import json
import os
import re
import sys
import time
import unicodedata

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.dirname(os.path.dirname(os.path.dirname(HERE)))
CATALOG = os.path.join(REPO, "state", "generated", "catalog.json")

CACHE_SIZE = 256          # begrenzt, damit der Speicher nicht wächst
FUZZY_MIN_SCORE = 0.70    # Trigramm-Jaccard, darunter gilt ein Wort als unbekannt


def _fold_word(word):
    """Die eine kanonische Form eines Wortes — identisch zu `normalize()`.

    Achtung, hier lag ein echter Fehler: NFKD zerlegt „ü" in "u", NICHT in
    "ue". Die Tabellen waren aber mit "ue"/"oe"/"ae" *und* mit Umlaut
    geschrieben — beide Schreibweisen trafen daher nie zu. Deshalb sind
    `FILLER`, `GENERIC`, `NUMBER_WORDS` und `DIRECTIONS` unten über diese
    Funktion gefaltet: die Tabelle darf schreiben, was sie will, verglichen
    wird immer die gefaltete Form.
    """
    word = unicodedata.normalize("NFKD", str(word or "").lower())
    word = "".join(ch for ch in word if not unicodedata.combining(ch))
    return word.replace("ß", "ss").strip(".:-")


_FILLER_WORDS = (
    "bitte", "mal", "doch", "eben", "halt", "kannst", "koenntest", "du", "ich", "mir",
    "mich", "das", "der", "die", "den", "dem", "ein", "eine", "einen", "einer",
    "the", "a", "please", "could", "you", "me", "my", "to", "of", "for", "in",
    "auf", "im", "an", "am", "zu", "zum", "zur", "von", "mit", "und", "or", "oder",
    "nach", "vor", "beim", "bei", "ueber", "über", "durch", "gegen",
    "ausser", "ausserhalb", "innerhalb", "zwischen", "seit", "bis", "fuer", "für",
    "möchte", "moechte", "will", "würde", "wuerde", "gerne", "gern", "jetzt", "kurz",
    "schnell", "einmal", "noch", "ist", "es", "so", "dann", "bitte.",
    # Geschlossene Klasse: Konjunktionen und Partikeln tragen keine Bedeutung.
    "dass", "also", "eigentlich", "einfach", "gleich", "nochmal", "denn", "ja",
    "wieder", "schon", "sofort", "bisschen", "grade", "gerade",
)

FILLER = {_fold_word(w) for w in _FILLER_WORDS}

# Generische Verben tragen keine Bedeutung für die Zuordnung. Ohne diese Liste
# gewinnt „ändern" gegen das eigentliche Thema.
_GENERIC_WORDS = (
    "andern", "aendern", "suchen", "wechseln", "einstellen", "setzen", "machen",
    "umstellen", "offnen", "oeffnen", "aktivieren", "deaktivieren", "einschalten",
    "ausschalten", "anmachen", "ausmachen", "change", "set", "search", "open",
    "enable", "disable", "toggle", "update", "adjust",
)
GENERIC = {_fold_word(w) for w in _GENERIC_WORDS}

NUMBER_WORDS = {_fold_word(k): v for k, v in {
    "null": "0", "eins": "1", "zwei": "2", "drei": "3", "vier": "4", "fünf": "5",
    "fuenf": "5", "sechs": "6", "sieben": "7", "acht": "8", "neun": "9", "zehn": "10",
    "zwanzig": "20", "dreissig": "30", "dreißig": "30", "vierzig": "40",
    "fünfzig": "50", "fuenfzig": "50", "sechzig": "60", "siebzig": "70",
    "achtzig": "80", "neunzig": "90", "hundert": "100",
}.items()}

DIRECTIONS = {_fold_word(k): v for k, v in {
    "lauter": ("audio_set_volume", +5), "leiser": ("audio_set_volume", -5),
    "louder": ("audio_set_volume", +5), "quieter": ("audio_set_volume", -5),
    "heller": ("display_set_brightness", +10), "dunkler": ("display_set_brightness", -10),
}.items()}

# Wörter, die keine Bedeutung tragen: Füllwörter, generische Verben, Zahlwörter,
# Richtungen. Sie dürfen einen Satz nie "unerklärt" machen.
# Bewusst NICHT hier: Negationspartikeln ("nicht", "kein", "ohne"). Genau sie
# sollen einen Satz unerklärt machen — siehe _rank/resolve.
NEUTRAL = set(FILLER) | set(GENERIC) | set(NUMBER_WORDS) | set(DIRECTIONS) | {"mach", "macht"}

# Fragewörter sind keine Füllwörter: sie markieren, dass der Satz eine FRAGE
# ist. Wer sie als Füllwort streicht, macht aus „wie laut ist der ton" einen
# Befehl — genau das war der Fehler bei „ist das wlan an oder aus".
# Geschlossene grammatische Klasse, keine Formulierungsliste.
# Polaritätsträger. Geschlossene grammatische Klasse — genau wie die
# Fragewörter: endlich, sprachlich begründet, wächst nicht mit Tippfehlern.
# Sie dürfen NIE durch Katalog-Vokabular „erklärt" werden, sonst hebt die
# Phrase „nicht mehr durchsuchen" die Sperre für das Wort „nicht" auf.
POLARITY = {
    _fold_word(w)
    for w in ("nicht", "kein", "keine", "keinen", "keiner", "keinem", "keines", "ohne", "nix")
}

QUESTION_MARKERS = {
    _fold_word(w)
    for w in (
        "was", "wie", "warum", "wieso", "weshalb", "welche", "welcher", "welches",
        "welchen", "wer", "wo", "wann", "wohin", "woher", "ob", "womit", "worum",
    )
}


def looks_like_question(text):
    """Frage ≠ Befehl — erkannt am Satzzeichen oder am Fragewort."""
    raw = str(text or "")
    if raw.strip().endswith("?"):
        return True
    words = {_fold_word(w) for w in re.findall(r"\w+", raw.lower())}
    return bool(words & QUESTION_MARKERS)


# ── Text ────────────────────────────────────────────────────────────────────
def normalize(text):
    """Kleinschreibung, Umlaute falten, Füllwörter streichen, Zahlwörter → Ziffern.

    Die Faltung passiert über `_fold_word` — dieselbe Funktion, mit der die
    Worttabellen oben gebaut werden. Vorher faltete diese Stelle NFKD (ü→u),
    während die Tabellen „ue" schrieben: beide Schreibweisen trafen nie zu.
    """
    text = unicodedata.normalize("NFKD", str(text or "").lower())
    text = "".join(ch for ch in text if not unicodedata.combining(ch))
    text = text.replace("ß", "ss")
    text = re.sub(r"[^\w\s%.:-]", " ", text)
    words = []
    for word in text.split():
        word = _fold_word(word)
        if not word:
            continue
        word = NUMBER_WORDS.get(word, word)
        if word in FILLER and not word.isdigit():
            continue
        words.append(word)
    return " ".join(words)


def tokenize(text):
    return [tok for tok in normalize(text).split() if tok]


def _trigrams(token):
    padded = f" {token} "
    return frozenset(padded[i:i + 3] for i in range(len(padded) - 2))


def similar(a, b):
    """Trigramm-Jaccard — tolerant gegen Tippfehler, ohne Modell."""
    if a == b:
        return 1.0
    if len(a) < 4 or len(b) < 4:
        return 0.0
    ta, tb = _trigrams(a), _trigrams(b)
    if not ta or not tb:
        return 0.0
    return len(ta & tb) / len(ta | tb)


def _within_edits(a, b, limit):
    """Begrenzte Levenshtein-Distanz — exakt für Tippfehler, billig durch Abbruch.

    Trigramm-Ähnlichkeit war hier das falsche Maß: „lautstarcke" vs. „lautstarke"
    liegt unter der Jaccard-Schwelle, obwohl es genau ein Buchstabendreher ist.
    """
    if a == b:
        return 0
    if abs(len(a) - len(b)) > limit:
        return None
    prev = list(range(len(b) + 1))
    for i, ca in enumerate(a, 1):
        cur = [i]
        for j, cb in enumerate(b, 1):
            cur.append(min(prev[j] + 1, cur[j - 1] + 1, prev[j - 1] + (ca != cb)))
        if min(cur) > limit:      # ganze Zeile zu teuer → abbrechen
            return None
        prev = cur
    return prev[-1] if prev[-1] <= limit else None


# ── Kern ────────────────────────────────────────────────────────────────────
class Reflex:
    """Stufe `reflex`: invertierter Index + UND-Semantik + Fuzzy-Fallback."""

    def __init__(self, path=CATALOG):
        self.path = path
        self.mtime = 0.0
        self.entries = []
        self.load()

    # ── Katalog laden, Indizes bauen (einmalig; bei mtime-Änderung neu) ────
    def load(self):
        if not os.path.exists(self.path):
            raise FileNotFoundError(
                f"Katalog fehlt: {self.path} — erst `python3 experience/settings/catalog.py` laufen lassen"
            )
        self.mtime = os.path.getmtime(self.path)
        self.entries = json.load(open(self.path, encoding="utf-8")).get("entries", [])
        self.by_id = {entry["id"]: entry for entry in self.entries}
        self._cache = {}
        self._phrases = []      # [(frozenset(inhaltswoerter), entry_idx, original)]
        self._index = {}        # token -> set(phrase_id)
        self._vocab = set()     # alle Inhaltswörter (nur für Fuzzy)
        self._title_index = {}  # token -> set(entry_idx)
        # Alle Wörter, die der Katalog für eine Aktion schon kennt (Phrasen +
        # Titel). Damit gilt „deutsch" bei „tastaturlayout deutsch" als erklärt,
        # ohne dass irgendwo eine neue Liste entsteht: die Quelle ist der Katalog.
        self._words_by_id = {}

        for entry_idx, entry in enumerate(self.entries):
            seen = set()
            for phrase in entry.get("phrases", []):
                content = tuple(w for w in normalize(phrase).split() if w not in GENERIC)
                if not content or content in seen:
                    continue      # „wlan an" und „wlan" sind normalisiert identisch
                seen.add(content)
                phrase_id = len(self._phrases)
                self._phrases.append((frozenset(content), entry_idx, phrase))
                for word in content:
                    self._index.setdefault(word, set()).add(phrase_id)
                    self._vocab.add(word)
                self._words_by_id.setdefault(entry["id"], set()).update(
                    w for w in content if w not in POLARITY
                )
            for lang in ("de", "en"):
                for word in normalize((entry.get("title") or {}).get(lang, "")).split():
                    if len(word) >= 4 and word not in GENERIC:
                        self._title_index.setdefault(word, set()).add(entry_idx)
                        self._vocab.add(word)
                        if word not in POLARITY:
                            self._words_by_id.setdefault(entry["id"], set()).add(word)

        # IDF: wie viele Einträge teilen sich dieses Inhaltswort?
        # Ohne diese Gewichtung gewinnt „deutsch" gegen „tastaturlayout" —
        # das häufige Wort hat mehr Treffer, sagt aber weniger aus.
        df = {}
        for words, entry_idx, _original in self._phrases:
            for word in words:
                df.setdefault(word, set()).add(entry_idx)
        total = max(1, len(self.entries))
        self._idf = {word: 1.0 + (total / len(owners)) ** 0.5 for word, owners in df.items()}
        return self

    def _fresh(self):
        try:
            return os.path.getmtime(self.path) != self.mtime
        except OSError:
            return False

    # ── Fuzzy-Fallback (nur auf der kalten Bahn) ───────────────────────────
    def _fuzzy_tokens(self, tokens):
        """Unbekannte Tokens auf Vokabularwörter abbilden (Tippfehler)."""
        mapped = []
        for token in tokens:
            if token in self._vocab or len(token) < 5:
                continue
            limit = 2 if len(token) >= 7 else 1
            best, best_distance = None, None
            for word in self._vocab:
                distance = _within_edits(token, word, limit)
                if distance is None:
                    continue
                if best_distance is None or distance < best_distance:
                    best, best_distance = word, distance
                    if distance == 1:
                        break
            if best:
                mapped.append(best)
        return mapped

    # ── Auflösung ──────────────────────────────────────────────────────────
    def resolve(self, text, limit=3):
        """→ {tier, id, confidence, candidates, args}."""
        if self._fresh():
            self.load()
        cleaned = normalize(text)
        cached = self._cache.get(cleaned)
        if cached is not None:
            return cached

        tokens = frozenset(cleaned.split())
        fuzzy = False
        result = self._rank(tokens, limit)
        if result["id"] is None:
            extra = self._fuzzy_tokens(tokens)
            if extra:
                fuzzy = True
                result = self._rank(tokens | frozenset(extra), limit)

        result["fuzzy"] = fuzzy
        result["input"] = cleaned
        entry = self.by_id.get(result["id"]) if result["id"] else None
        result["args"] = extract_args(cleaned, entry) if entry else {}

        # ── Vollständigkeitsregel ────────────────────────────────────────────
        # Eine Aktion wird nur ausgeführt, wenn JEDES Wort des Satzes erklärt
        # ist: im Treffer, neutral, oder erkennbar verschrieben. Ein „nicht"
        # ist keins davon — es bleibt stehen, der Satz gilt als unverstanden,
        # und die Entscheidung geht an die Interpretation.
        #
        # Das ist keine Wortliste für Tippfehler, sondern eine Invariante über
        # Sätze: „handle nie auf einem Satz, den du nicht ganz verstehst."
        # Sie fängt Verneinung, Bedingungen und fremde Nebensätze ohne sie
        # aufzuzählen — und sie kann nicht mit dem Fehlerraum wachsen.
        result["requires"] = None

        # Frage ≠ Befehl. Muss VOR der Vollständigkeitsprüfung stehen: „ist das
        # wlan an oder aus" besteht sie, weil „wlan aus" eine gültige Phrase ist.
        # Das Signal ist die Frageform, nicht der Inhalt.
        if looks_like_question(text):
            result["requires"] = "interpretation"
            result["reason"] = "Frage"
            if result["id"]:
                result["hint"] = result["id"]
            result["id"] = None
            result["confidence"] = 0.0
            result["ambiguous"] = False

        if result["id"]:
            explained = set(result.get("explained") or ())
            # Alles, was der Katalog für diese Aktion kennt, ist erklärt —
            # kein zweiter Wortschatz, die Quelle bleibt der Katalog.
            explained |= self._words_by_id.get(result["id"], set())
            unexplained = []
            for token in tokens:
                # Polarität ist nie erklärt und nie neutral: sie kehrt die
                # Bedeutung um, egal was der Katalog sonst kennt.
                if token in POLARITY:
                    unexplained.append(token)
                    continue
                if token in explained or token in NEUTRAL or token.isdigit():
                    continue
                if self._fuzzy_tokens({token}):   # Tippfehler, den der Katalog kennt
                    continue
                unexplained.append(token)
            if unexplained:
                result["hint"] = result["id"]
                result["reason"] = "unerklärt: " + ", ".join(sorted(unexplained)[:3])
                result["requires"] = "interpretation"
                result["id"] = None
                result["confidence"] = 0.0
                result["ambiguous"] = False

        if len(self._cache) >= CACHE_SIZE:
            self._cache.clear()
        self._cache[cleaned] = result
        return result

    def _rank(self, tokens, limit):
        counts = {}
        for token in tokens:
            for phrase_id in self._index.get(token, ()):
                counts[phrase_id] = counts.get(phrase_id, 0) + 1

        scores = {}
        hits = {}
        explained_of = {}
        for phrase_id, count in counts.items():
            words, entry_idx, original = self._phrases[phrase_id]
            if count >= len(words):        # UND-Semantik
                specificity = sum(self._idf.get(w, 1.0) for w in words) / len(words)
                scores[entry_idx] = scores.get(entry_idx, 0.0) + (
                    2.0 + 0.5 * len(words)) * specificity
                hits.setdefault(entry_idx, []).append(original)
                explained_of.setdefault(entry_idx, set()).update(words)

        for token in tokens:               # schwaches Titel-Signal
            for entry_idx in self._title_index.get(token, ()):
                scores[entry_idx] = scores.get(entry_idx, 0.0) + 0.3

        if not scores:
            return {"tier": "reflex", "id": None, "confidence": 0.0,
                    "candidates": [], "matched": [], "explained": []}

        ranked = sorted(scores.items(), key=lambda item: item[1], reverse=True)
        top_idx, top_score = ranked[0]
        second = ranked[1][1] if len(ranked) > 1 else 0.0
        # Gleichstand ist ein echter Befund, kein Rechenfehler: 0.5 heißt
        # „zwei Kandidaten, Nutzer entscheidet" (A/B, ADR-0006).
        tie = second > 0 and abs(top_score - second) < 1e-9
        confidence = 0.5 if tie else (1.0 if second <= 0 else top_score / (top_score + second))
        entry = self.entries[top_idx]

        candidates = []
        for entry_idx, score in ranked[:limit]:
            item = self.entries[entry_idx]
            candidates.append({
                "id": item["id"],
                "score": round(score, 2),
                "domain": item.get("domain"),
                "action_tier": item.get("tier"),
                "zone": item.get("zone"),
                "title": (item.get("title") or {}).get("de") or item["id"],
            })

        return {
            "tier": "reflex",
            "id": entry["id"],
            "confidence": round(confidence, 3),
            "ambiguous": tie,
            "action_tier": entry.get("tier"),
            "zone": entry.get("zone"),
            "executor": entry.get("executor", "backend"),
            "matched": hits.get(top_idx, [])[:4],
            "explained": sorted(explained_of.get(top_idx, ())),
            "candidates": candidates,
        }


def extract_args(cleaned, entry):
    """Slots ohne Modell: Prozent, Pixel, Richtung, Enum."""
    args = {}

    for word, (action, step) in DIRECTIONS.items():
        if word in cleaned.split() and action == entry["id"]:
            args["relative"] = step
            break

    percent = re.search(r"(\d{1,3})\s*(%|prozent|percent)?", cleaned)
    if percent:
        value = int(percent.group(1))
        for spec in entry.get("args", []):
            if spec.get("type") == "int" and "px" not in str(spec.get("unit", "")):
                args[spec["name"]] = max(spec.get("min", 0), min(spec.get("max", 100), value))
                break

    pixels = re.search(r"(\d{1,3})\s*(px|pixel)", cleaned)
    if pixels:
        for spec in entry.get("args", []):
            if spec.get("type") == "int" and "px" in str(spec.get("unit", "")):
                args[spec["name"]] = max(spec.get("min", 0),
                                         min(spec.get("max", 999), int(pixels.group(1))))
                break

    for spec in entry.get("args", []):
        if spec.get("type") == "enum":
            for value in spec.get("values", []):
                if str(value).lower() in cleaned.split():
                    args[spec["name"]] = value
                    break
    return args


# ── Fixtures (Regressionsschutz; enthält absichtlich Tippfehler) ────────────
FIXTURES = [
    ("mach bitte die lautstärke auf 60", "audio_set_volume"),
    ("ton lauter", "audio_set_volume"),
    ("leiser machen", "audio_set_volume"),
    ("lautstarcke auf 30", "audio_set_volume"),
    ("stumm schalten", "audio_toggle_mute"),
    ("bildschirm heller", "display_set_brightness"),
    ("hellichkeit auf 30 prozent", "display_set_brightness"),
    ("nachtlicht an", "display_toggle_nightlight"),
    ("wlan aus", "network_toggle_wifi"),
    ("wifi einschalten", "network_toggle_wifi"),
    ("bluetooth an", "network_toggle_bluetooth"),
    ("vpn starten", "vpn_toggle"),
    ("mit dem wlan verbinden", "network_connect_wifi"),
    ("netzwerke neu suchen", "network_rescan_wifi"),
    ("testseite drucken", "printer_print_test"),
    ("dunkles design", "theme_set_scheme"),
    ("hell umschalten", "theme_set_scheme"),
    ("schrift auf inter", "theme_set_font"),
    ("mauszeiger größer", "theme_set_cursor_size"),
    ("abstand zwischen fenstern auf 20", "niri_set_gaps"),
    ("gaps auf 12", "niri_set_gaps"),
    ("natürliches scrollen an", "input_toggle_natural_scroll"),
    ("linkshänder modus", "input_toggle_handedness"),
    ("tastaturlayout deutsch", "input_set_xkb_layout"),
    ("tap to click einschalten", "input_toggle_touchpad_tap"),
    ("nicht stören aktivieren", "dnd_toggle_calendar_auto"),
    ("sprache auf englisch", "locale_set_field"),
    ("zeitzone berlin", "locale_set_field"),
    ("generation zurückrollen", "rollback_generation"),
    ("alte generationen löschen", "delete_old_generations"),
    ("speicher freigeben", "nix_gc"),
    ("zwischenablage leeren", "privacy_clear_clipboard"),
    ("nach passwörtern suchen", "security_secret_scan"),
    ("benachrichtigung testen", "notify_test"),
    ("ssh schlüssel erzeugen", "ssh_generate_key"),
    ("blender verbinden", "mcp_toggle_server"),
    ("persona ändern", "ai_set_persona_field"),
    ("dokumente neu einleesen", "ai_reindex_now"),
    ("projektordner überwachen", "ai_add_index_folder"),
    ("sitzung wiederherstellen", "session_restore_toggle"),
    ("standardbrowser ändern", "apps_set_default_browser"),
    ("paket suchen", "apps_nix_search"),
    ("system neu bauen", "apps_nix_rebuild"),
]


# ── Messung ─────────────────────────────────────────────────────────────────
def _pct(values, q):
    ordered = sorted(values)
    return ordered[min(len(ordered) - 1, int(len(ordered) * q))]


def bench(verbose=False):
    reflex = Reflex()
    hits1 = hits3 = 0
    ambiguous = 0
    cold, warm = [], []
    misses = []
    for text, expected in FIXTURES:
        reflex._cache.clear()                       # kalte Bahn
        start = time.perf_counter()
        result = reflex.resolve(text)
        cold.append((time.perf_counter() - start) * 1000.0)
        start = time.perf_counter()
        reflex.resolve(text)                        # warme Bahn (Cache)
        warm.append((time.perf_counter() - start) * 1000.0)
        ids = [c["id"] for c in result["candidates"]]
        if result.get("ambiguous"):
            ambiguous += 1
        if result["id"] == expected:
            hits1 += 1
        elif expected in ids[:3]:
            hits3 += 1
        else:
            misses.append((text, expected, ids[:3]))
        if verbose:
            print(f"{text:38s} → {str(result['id']):34s} conf={result['confidence']:.2f} "
                  f"fuzzy={result.get('fuzzy')} args={result['args'] or ''}")

    total = len(FIXTURES)
    print(f"Treffer@1: {hits1}/{total} ({hits1 / total:.0%})")
    print(f"Treffer@3: {hits1 + hits3}/{total} ({(hits1 + hits3) / total:.0%})")
    print(f"Gleichstand (A/B statt Raten): {ambiguous}/{total}")
    print(f"Latenz kalt: p50 {_pct(cold, .5):.3f} ms · p95 {_pct(cold, .95):.3f} ms · max {max(cold):.3f} ms")
    print(f"Latenz warm: p50 {_pct(warm, .5):.3f} ms · p95 {_pct(warm, .95):.3f} ms")
    if misses:
        print("\nFehltreffer:")
        for text, expected, got in misses:
            print(f"  „{text}“ → erwartet {expected}, bekam {got}")
    return hits1, total


def main(argv=None):
    argv = argv if argv is not None else sys.argv[1:]
    if argv and argv[0] == "--bench":
        bench(verbose="--verbose" in argv)
        return 0
    reflex = Reflex()
    text = " ".join(a for a in argv if not a.startswith("--")) or "ton lauter"
    print(json.dumps(reflex.resolve(text), indent=2, ensure_ascii=False))
    return 0


if __name__ == "__main__":
    sys.exit(main())
