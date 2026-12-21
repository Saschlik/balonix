"""Stufe 2 des Routers: semantische Nähe über Embeddings (ADR-0006).

`reflex` ist schnell und exakt, aber blind für Bedeutung. Es findet „lautstärke"
und „wlan", nicht aber „ton leiser" oder „linkshänder modus". Diese Stufe fragt
das Embedding-Modell nach der Nähe zwischen Eingabe und jeder Fähigkeit des
Katalogs.

Zwei Regeln, bewusst so gewählt:

1. **Der Index ist abgeleitet, nicht gepflegt.** Er entsteht aus
   `state/generated/catalog.json` — derselbe Katalog, aus dem die Oberfläche
   ihre Zeilen und die Takt-UI ihre Zonen zieht. Keine zweite Wahrheit.
2. **`match` ist Schiedsrichter, kein Diktator.** Ein sicherer lexikalischer
   Treffer aus `reflex` wird nicht überschrieben. Semantik greift nur, wenn
   `reflex` unentschieden ist oder mehrere Kandidaten ähnlich gut passen.

Aufruf:
    python3 match.py --build          # Index aus dem Katalog bauen
    python3 match.py --bench          # gegen die Fixtures messen
    python3 match.py "ton leiser"     # eine Anfrage auflösen
"""

import array
import hashlib
import json
import math
import os
import shutil
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.dirname(os.path.dirname(os.path.dirname(HERE)))
CATALOG = os.path.join(REPO, "state", "generated", "catalog.json")
INDEX_BIN = os.path.join(REPO, "state", "generated", "intent-index.f32")
INDEX_META = os.path.join(REPO, "state", "generated", "intent-index.json")
DISTRO_DIR = os.path.join(REPO, "system", "llm-agent", "data")
DISTRO_BIN = os.path.join(DISTRO_DIR, "intent-index.f32")
DISTRO_META = os.path.join(DISTRO_DIR, "intent-index.json")
SYSTEM_CATALOG = "/etc/balonixos/catalog.json"
SYSTEM_BIN = "/etc/balonixos/intent-index.f32"
SYSTEM_META = "/etc/balonixos/intent-index.json"

sys.path.insert(0, HERE)

from embed import Embedder, EmbedError  # noqa: E402


def _sha256_file(path):
    digest = hashlib.sha256()
    with open(path, "rb") as handle:
        for chunk in iter(lambda: handle.read(65536), b""):
            digest.update(chunk)
    return digest.hexdigest()


def _resolve_catalog_path(path=CATALOG):
    if os.path.exists(path):
        return path
    if os.path.exists(SYSTEM_CATALOG):
        return SYSTEM_CATALOG
    return path


def _catalog_entries(path=CATALOG):
    resolved = _resolve_catalog_path(path)
    with open(resolved, encoding="utf-8") as handle:
        data = json.load(handle)
    return data.get("entries") or []


def _entry_texts(entry):
    """Was ein Embedding über diese Fähigkeit wissen soll.

    Titel in beiden Sprachen, die Domäne als Kontext und jede Phrase einzeln —
    einzelne Phrasen sind körniger als ein zusammengeklebter Satz und geben
    dem Maximum mehr Chancen.
    """
    texts = []
    titles = entry.get("title") or {}
    for language in ("de", "en"):
        value = (titles.get(language) or "").strip()
        if value:
            texts.append(value)
    domain = (entry.get("domain") or "").replace(".", " ").strip()
    if domain:
        texts.append(domain)
    for phrase in entry.get("phrases") or []:
        phrase = str(phrase).strip()
        if phrase:
            texts.append(phrase)
    return texts


def _regenerate_catalog(verbose=False):
    """Katalog aus dem Quellbaum neu schreiben (best effort)."""
    script = os.path.join(REPO, "experience", "settings", "catalog.py")
    if not os.path.exists(script):
        return
    result = subprocess.run([sys.executable, script], capture_output=True, text=True)
    if verbose and result.returncode != 0:
        print("Warnung: Katalog konnte nicht neu erzeugt werden —",
              (result.stderr or "").strip()[:160])


def build(embedder=None, verbose=True, sync_distro=False):
    """Index bauen: Texte → Vektoren → Binärdatei + Metadaten (inkl. SHA-256).

    Zuerst wird der Katalog neu erzeugt. Das ist kein Komfort, sondern eine
    Fehlerquelle weniger: `catalog.py --check` schreibt NICHT, und ein Index aus
    einem alten Katalog sieht gültig aus, liefert aber Phrasen von gestern.
    """
    _regenerate_catalog(verbose)
    embedder = embedder or Embedder()
    catalog_path = _resolve_catalog_path()
    entries = _catalog_entries(catalog_path)
    if not entries:
        raise SystemExit("Katalog leer — erst catalog.py laufen lassen")

    catalog_sha256 = _sha256_file(catalog_path)

    items = []
    for entry in entries:
        for text in _entry_texts(entry):
            items.append((entry["id"], text))

    if verbose:
        print(f"Index: {len(items)} Texte aus {len(entries)} Fähigkeiten "
              f"({embedder.url})")

    vectors = embedder.encode([text for _, text in items])
    dim = len(vectors[0])

    flat = array.array("f")
    for vector in vectors:
        flat.extend(vector)
    raw_bytes = flat.tobytes()
    bin_sha256 = hashlib.sha256(raw_bytes).hexdigest()

    os.makedirs(os.path.dirname(INDEX_BIN), exist_ok=True)
    tmp_bin = INDEX_BIN + ".tmp"
    with open(tmp_bin, "wb") as handle:
        handle.write(raw_bytes)
    os.replace(tmp_bin, INDEX_BIN)

    meta_payload = {
        "version": 2,
        "dim": dim,
        "count": len(items),
        "source": os.path.relpath(CATALOG, REPO),
        "catalog_sha256": catalog_sha256,
        "bin_sha256": bin_sha256,
        "items": [{"id": action_id, "text": text} for action_id, text in items],
    }
    tmp_meta = INDEX_META + ".tmp"
    with open(tmp_meta, "w", encoding="utf-8") as handle:
        json.dump(meta_payload, handle, ensure_ascii=False, indent=1)
        handle.write("\n")
    os.replace(tmp_meta, INDEX_META)

    if sync_distro:
        os.makedirs(DISTRO_DIR, exist_ok=True)
        shutil.copy2(INDEX_BIN, DISTRO_BIN + ".tmp")
        os.replace(DISTRO_BIN + ".tmp", DISTRO_BIN)
        shutil.copy2(INDEX_META, DISTRO_META + ".tmp")
        os.replace(DISTRO_META + ".tmp", DISTRO_META)

    if verbose:
        size = os.path.getsize(INDEX_BIN) / 1_048_576
        print(f"Geschrieben: {INDEX_BIN} ({size:.1f} MiB), "
              f"{len(items)} × {dim} float32 (catalog_sha256={catalog_sha256[:12]}…)")
        if sync_distro:
            print(f"Distro-Bundle synchronisiert: {DISTRO_DIR}")
    return {
        "count": len(items),
        "dim": dim,
        "catalog_sha256": catalog_sha256,
        "bin_sha256": bin_sha256,
    }


def _resolve_index_paths(bin_path=None, meta_path=None):
    if bin_path and meta_path:
        return bin_path, meta_path
    for cand_bin, cand_meta in (
        (INDEX_BIN, INDEX_META),
        (DISTRO_BIN, DISTRO_META),
        (SYSTEM_BIN, SYSTEM_META),
    ):
        if os.path.exists(cand_bin) and os.path.exists(cand_meta):
            return cand_bin, cand_meta
    return INDEX_BIN, INDEX_META


class Match:
    """Semantischer Blick auf den Katalog."""

    def __init__(self, embedder=None, bin_path=None, meta_path=None):
        self.embedder = embedder or Embedder()
        self.bin_path, self.meta_path = _resolve_index_paths(bin_path, meta_path)
        self.items = []
        self.dim = 0
        self.matrix = None
        self._by_action = {}
        self.load()

    def load(self):
        if not (os.path.exists(self.bin_path) and os.path.exists(self.meta_path)):
            self.items = []
            return False
        with open(self.meta_path, encoding="utf-8") as handle:
            meta = json.load(handle)
        self.items = meta.get("items") or []
        self.dim = int(meta.get("dim") or 0)
        flat = array.array("f")
        with open(self.bin_path, "rb") as handle:
            flat.fromfile(handle, os.path.getsize(self.bin_path) // 4)

        # Zeilen normalisieren: dann ist Ähnlichkeit nur noch ein Skalarprodukt.
        matrix = []
        for row in range(len(self.items)):
            start = row * self.dim
            vector = flat[start:start + self.dim]
            norm = math.sqrt(sum(value * value for value in vector)) or 1.0
            matrix.append([value / norm for value in vector])
            self._by_action.setdefault(self.items[row]["id"], []).append(row)
        self.matrix = matrix
        return True

    def ready(self):
        return bool(self.matrix)

    def scores(self, text, action_ids=None):
        """Beste Ähnlichkeit je Fähigkeit — optional nur für gegebene IDs."""
        if not self.ready():
            raise EmbedError("Kein Index — `match.py --build` ausführen")
        query = self.embedder.encode(text)[0]
        norm = math.sqrt(sum(value * value for value in query)) or 1.0
        query = [value / norm for value in query]

        rows = []
        if action_ids is None:
            rows = list(range(len(self.items)))
        else:
            for action_id in action_ids:
                rows.extend(self._by_action.get(action_id, []))

        best = {}
        matrix = self.matrix or []
        for row in rows:
            if row >= len(matrix):
                continue
            vector = matrix[row]
            similarity = sum(a * b for a, b in zip(query, vector))
            action_id = self.items[row]["id"]
            if similarity > best.get(action_id, -2.0):
                best[action_id] = similarity
        return best

    def best(self, text, limit=3):
        scored = self.scores(text)
        ranked = sorted(scored.items(), key=lambda pair: pair[1], reverse=True)
        return [{"id": action_id, "score": round(score, 4)}
                for action_id, score in ranked[:limit]]


def enhance(resolved, text, matcher, margin=0.02, tie_epsilon=0.01):
    """`reflex`-Ergebnis mit Semantik schärfen — nur im Zweifel.

    Greift, wenn `reflex` unentschieden war oder die Spitze knapp vor dem
    zweiten Kandidaten liegt. Ein klarer lexikalischer Treffer bleibt.

    Ergebnis mit `tie_epsilon`: Liegen zwei Kandidaten semantisch gleichauf,
    wird **nicht** gewürfelt. „linkshänder modus" kann die Touchpad-Hand sein
    oder der Stift-Modus — ein Unterschied von 0,00004 ist kein Wissen, das ist
    Zufall. Dann bleibt `ambiguous` stehen und der Agent fragt nach.
    """
    candidates = resolved.get("candidates") or []
    if not candidates:
        return resolved

    # Eine eskalierte Anfrage darf die Semantik NICHT entscheiden.
    # Die Kandidaten sind Aktionen, die *gemeint sein könnten* — bei
    # „mach den ton nicht lauter" ist die richtige Antwort aber „keine".
    # Semantik darf hier den Kontext anreichern, nicht handeln.
    if resolved.get("requires") == "interpretation":
        resolved["match"] = "übersprungen (eskaliert: " + str(resolved.get("reason", "")) + ")"
        return resolved
    top = candidates[0].get("score", 0.0)
    second = candidates[1].get("score", 0.0) if len(candidates) > 1 else 0.0
    if resolved.get("id") and not resolved.get("ambiguous") and (top - second) >= margin:
        resolved["match"] = "übersprungen"
        return resolved

    ids = [candidate.get("id") for candidate in candidates if candidate.get("id")]
    if not ids:
        return resolved
    try:
        scored = matcher.scores(text, ids)
    except EmbedError:
        return resolved
    if not scored:
        return resolved

    ordered = sorted(scored.items(), key=lambda pair: pair[1], reverse=True)
    winner, top_score = ordered[0]
    second_score = ordered[1][1] if len(ordered) > 1 else 0.0
    delta = top_score - second_score

    resolved["match"] = {key: round(value, 4) for key, value in scored.items()}
    resolved["reflex_id"] = resolved.get("id")

    if len(ordered) > 1 and delta < tie_epsilon:
        # Gleichstand: beide zeigen, keinen wählen.
        resolved["ambiguous"] = True
        resolved["confidence"] = 0.5
        resolved["choices"] = [{"id": key, "score": round(value, 4)}
                               for key, value in ordered[:2]]
        return resolved

    resolved["id"] = winner
    # Abstand zur Konkurrenz bestimmt das Zutrauen: ein knapper Sieg bleibt
    # ein knapper Sieg, auch wenn er semantisch errungen wurde.
    resolved["confidence"] = 0.5 + max(0.0, min(0.5, delta))
    resolved["ambiguous"] = False
    resolved.pop("choices", None)
    return resolved


def _fixtures():
    import intent
    return getattr(intent, "FIXTURES", [])


def _fixture_pair(item):
    if isinstance(item, (tuple, list)) and len(item) >= 2:
        return item[0], item[1]
    if isinstance(item, dict):
        text = item.get("text") or item.get("input") or ""
        expect = item.get("expect") or item.get("id") or item.get("action")
        return text, expect
    return None, None


def bench(verbose=False):
    import intent

    reflex = intent.Reflex()
    matcher = Match()
    if not matcher.ready():
        print("Kein Index — zuerst `--build`.")
        return 1

    fixtures = [(text, expect) for text, expect in
                (_fixture_pair(item) for item in _fixtures()) if text and expect]

    reflex_hits = hybrid_hits = match_hits = 0
    ties = hybrid_ties = 0
    times = []
    misses = []

    for text, expect in fixtures:
        resolved = reflex.resolve(text)
        if resolved.get("id") == expect:
            reflex_hits += 1
        if resolved.get("ambiguous"):
            ties += 1

        started = time.perf_counter()
        improved = enhance(dict(resolved), text, matcher)
        times.append((time.perf_counter() - started) * 1000)
        if improved.get("id") == expect and not improved.get("ambiguous"):
            hybrid_hits += 1
        if improved.get("ambiguous"):
            hybrid_ties += 1
        if improved.get("id") != expect and not improved.get("ambiguous"):
            misses.append((text, expect, resolved.get("id"), improved.get("id")))

        try:
            if matcher.best(text, limit=1)[0]["id"] == expect:
                match_hits += 1
        except EmbedError:
            pass

    total = len(fixtures)
    times.sort()

    def pct(value):
        return 100.0 * value / total if total else 0.0

    def quantile(q):
        if not times:
            return 0.0
        index = min(len(times) - 1, int(q * (len(times) - 1)))
        return times[index]

    print(f"Fixtures: {total}")
    print(f"  reflex allein     : {reflex_hits}/{total} ({pct(reflex_hits):.0f} %), "
          f"{ties} unentschieden")
    print(f"  reflex + match    : {hybrid_hits}/{total} ({pct(hybrid_hits):.0f} %), "
          f"{hybrid_ties} unentschieden")
    print(f"  match allein      : {match_hits}/{total} ({pct(match_hits):.0f} %)")
    print(f"  match-Latenz      : p50 {quantile(0.5):.1f} ms · "
          f"p95 {quantile(0.95):.1f} ms · max {times[-1]:.1f} ms")
    if misses:
        print("  Änderungen durch match:")
        for text, expect, before, after in misses[:8]:
            print(f"    {text!r}: {before} → {after} (erwartet {expect})")
    if verbose:
        for text, expect in fixtures:
            resolved = enhance(dict(reflex.resolve(text)), text, matcher)
            if resolved.get("id") != expect:
                print(f"  Fehler: {text!r} → {resolved.get('id')} (erwartet {expect})")
    return 0


def _check_pair(meta_path, bin_path, catalog_path, quiet=False, label="Index"):
    if not os.path.exists(meta_path):
        if not quiet:
            print(f"FEHLT: kein {label} ({meta_path}) — `match.py --build --sync-distro` ausführen")
        return 1
    if not os.path.exists(bin_path):
        if not quiet:
            print(f"FEHLT: Binärdatei fehlt ({bin_path}) — `match.py --build --sync-distro` ausführen")
        return 1
    if not os.path.exists(catalog_path):
        if not quiet:
            print(f"FEHLT: Katalog fehlt ({catalog_path}) — `catalog.py` ausführen")
        return 1

    with open(meta_path, encoding="utf-8") as handle:
        meta = json.load(handle)
    entries = _catalog_entries(catalog_path)
    actions = {entry["id"] for entry in entries}
    items = meta.get("items") or []
    indexed = {item["id"] for item in items}

    problems = []
    missing = actions - indexed
    stale = indexed - actions
    if missing:
        problems.append(f"{len(missing)} Fähigkeit(en) ohne Index-Eintrag: "
                        + ", ".join(sorted(missing)[:5]))
    if stale:
        problems.append(f"{len(stale)} Index-Eintrag/Einträge ohne Katalog-Fähigkeit: "
                        + ", ".join(sorted(stale)[:5]))

    dim = int(meta.get("dim") or 0)
    count = int(meta.get("count") or 0)
    expected_bytes = count * dim * 4
    actual_bytes = os.path.getsize(bin_path)
    if dim <= 0 or count != len(items) or actual_bytes != expected_bytes:
        problems.append(
            f"Binärgröße stimmt nicht ({actual_bytes} B statt {expected_bytes} B für {count}×{dim})"
        )

    expected_cat_hash = _sha256_file(catalog_path)
    recorded_cat_hash = meta.get("catalog_sha256")
    if not recorded_cat_hash:
        problems.append("catalog_sha256 fehlt im Index-Header (Legacy-Index — bitte neu bauen)")
    elif recorded_cat_hash != expected_cat_hash:
        problems.append(
            f"catalog_sha256-Drift ({recorded_cat_hash[:12]}… ≠ {expected_cat_hash[:12]}…)"
        )

    recorded_bin_hash = meta.get("bin_sha256")
    if recorded_bin_hash:
        actual_bin_hash = _sha256_file(bin_path)
        if recorded_bin_hash != actual_bin_hash:
            problems.append("bin_sha256 stimmt nicht mit intent-index.f32 überein")

    if problems:
        if not quiet:
            print(f"{label.upper()} VERALTET — `match.py --build --sync-distro` ausführen:")
            for problem in problems:
                print("  ✗", problem)
        return 1
    if not quiet:
        print(f"  ✓ {label} aktuell — {len(indexed)} Fähigkeiten, "
              f"{len(items)} Texte (sha256={expected_cat_hash[:12]}…)")
    return 0


def check(quiet=False, distro=False):
    """Ist der Index noch bit-exakt synchron mit catalog.json?

    Ohne Hash-Prüfung arbeitet `match` stillschweigend mit einer alten
    Phrasenliste weiter, sobald eine Fähigkeit im Katalog dazukommt oder
    angepasst wird.
    """
    catalog_path = _resolve_catalog_path()
    if distro:
        return _check_pair(DISTRO_META, DISTRO_BIN, catalog_path,
                           quiet=quiet, label="Distro-Index")
    bin_path, meta_path = _resolve_index_paths()
    return _check_pair(meta_path, bin_path, catalog_path, quiet=quiet, label="Index")


def main(argv=None):
    argv = list(sys.argv[1:] if argv is None else argv)
    if "--build" in argv:
        build(sync_distro="--sync-distro" in argv)
        return 0
    if "--distro-check" in argv:
        return check(quiet="--quiet" in argv, distro=True)
    if "--check" in argv:
        return check(quiet="--quiet" in argv, distro=False)
    if "--bench" in argv:
        return bench(verbose="--verbose" in argv)
    if not argv:
        print(__doc__)
        return 1

    import intent
    reflex = intent.Reflex()
    resolved = reflex.resolve(" ".join(argv))
    matcher = Match()
    if matcher.ready():
        resolved = enhance(dict(resolved), " ".join(argv), matcher)
    print(json.dumps(resolved, ensure_ascii=False, indent=1))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
