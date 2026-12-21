"""Web-Aufrufe aus natürlicher Sprache: "[Plattform] [Suchbegriff]".

Warum das eine eigene Klasse ist
--------------------------------
Der Katalog kennt bisher *feste* Aktionen: eine ID, feste Argumente. "YouTube PHP
Kurs" passt da nicht hinein — hier sind zwei Dinge variabel: **wo** gesucht wird
und **wonach**. Das ist ein Muster mit Platzhaltern, kein Katalogeintrag.

Gemessener Umweg (und warum er verworfen wurde)
-----------------------------------------------
Der erste Versuch wollte die Plattform semantisch über Embeddings finden. Zwei
Messungen haben das erledigt:

* Satz gegen Plattformname: "wie spät ist es" → OpenStreetMap, 0,803.
* Wort gegen Plattformwort: "wie" → 0,895 übertrifft "amazon" → 0,835.

Das Modell ist auf Sätzen trainiert; einzelne Wörter sind für Ähnlichkeit
unbrauchbar, und kurze Sätze ähneln einander fast immer (Anisotropie). Eine
Schwelle kann das nicht retten, weil das Rauschen **höher** liegt als das Signal.

Was daraus folgt — und was ausdrücklich **kein** Rückfall in Wortlisten ist:
Plattformen sind **Eigennamen**. Für Eigennamen ist die belastbare Frage nicht
"ähnelt es semantisch?", sondern "**steht dieser Name im Satz — auch mit einem
Tippfehler?**". Das leistet das Register (Daten) plus begrenzte Editierdistanz
(Distanzmaß, kein Musterabgleich). Die *Absicht* ("ist das überhaupt eine Suche?")
bleibt Aufgabe der semantischen Stufen — dort, wo ganze Sätze verglichen werden
und das Modell trägt.

Drei Regeln halten das sauber:

1. **Eine neue Plattform ist ein Registereintrag, keine Codeänderung.** Fehlt
   Amazon, ist das eine Zeile JSON — kein Sonderfall im Code.
2. **Die URL kommt aus dem Register, nie aus dem Modell.** Das Modell darf nur
   sagen, *welche bekannte Plattform* gemeint ist. Damit kann eine Halluzination
   keine fremde Seite öffnen — dieselbe Idee wie die Schreib-Zaun (ADR-0008),
   nur fürs Navigieren: ein **Öffnungs-Zaun**.
3. **Ohne Plattform wird nichts geöffnet.** Dieses Modul entscheidet nicht, ob
   eine Äußerung eine Suche ist; es liefert `unknown` und der Router entscheidet.
"""

import json
import os
import string
import subprocess
import sys
import urllib.parse

HERE = os.path.dirname(os.path.abspath(__file__))
REGISTRY = os.path.join(HERE, "web_sites.json")

# Ein Tippfehler ist erlaubt, zwei nicht: "youtub" trifft "youtube",
# "yutube" auch, aber "amazon" trifft nichts Fremdes.
MAX_EDITS = 1
MAX_QUERY = 512

_PUNCT = str.maketrans({char: " " for char in string.punctuation + "…„“‚‘»«"})


def _tokens(text):
    """Wörter als (Original, kleingeschrieben) — Originalschreibweise bleibt
    erhalten, damit "PHP" nicht zu "php" wird."""
    cleaned = text.translate(_PUNCT)
    return [(raw, raw.casefold()) for raw in cleaned.split()]


def _within_one_edit(left, right):
    """Begrenzte Editierdistanz: höchstens ein Einsatz, Löschen, Ersetzen oder
    zwei vertauschte Nachbarn. Kein Musterabgleich, nur Abstand."""
    if left == right:
        return True
    if abs(len(left) - len(right)) > MAX_EDITS:
        return False
    if len(left) == len(right):
        diff = [i for i in range(len(left)) if left[i] != right[i]]
        if len(diff) == 1:
            return True
        if len(diff) == 2 and diff[1] == diff[0] + 1:
            return (left[diff[0]] == right[diff[1]]
                    and left[diff[1]] == right[diff[0]])
        return False
    shorter, longer = (left, right) if len(left) < len(right) else (right, left)
    for index in range(len(longer)):
        if longer[:index] + longer[index + 1:] == shorter:
            return True
    return False


class WebResolver:
    """Erkennt Plattform + Suchbegriff und baut die Adresse."""

    def __init__(self, registry_path=REGISTRY):
        with open(registry_path, encoding="utf-8") as handle:
            self.registry = json.load(handle)
        self.sites = self.registry["sites"]
        self.particles = {word.casefold() for word in self.registry.get("particles", [])}
        self.fallback = self.registry["fallback"]
        self._names = [(site, [word for _, word in _tokens(alias)])
                       for site in self.sites
                       for alias in [site["name"]] + list(site.get("aliases") or [])]

    # ── Plattform im Satz finden ────────────────────────────────────────────
    def matches(self, tokens):
        """Alle Plattformvorkommen als (Start, Länge, Site, Trefferart)."""
        folded = [word for _, word in tokens]
        found = []
        for site, name_words in self._names:
            size = len(name_words)
            if not size:
                continue
            for start in range(0, len(folded) - size + 1):
                window = folded[start:start + size]
                exact = window == name_words
                fuzzy = not exact and all(
                    _within_one_edit(word, name) if len(name) >= 4 else word == name
                    for word, name in zip(window, name_words))
                if exact or fuzzy:
                    found.append({"start": start, "size": size, "site": site,
                                  "word": " ".join(raw for raw, _ in tokens[start:start + size]),
                                  "fuzzy": fuzzy})
        return found

    def _build_query(self, tokens, match):
        start, size = match["start"], match["size"]
        remaining = [raw for index, (raw, _) in enumerate(tokens)
                     if not start <= index < start + size]
        # Partikeln sitzen grammatisch am Rand ("auf youtube NACH php kurs").
        while remaining and remaining[0].casefold() in self.particles:
            remaining.pop(0)
        while remaining and remaining[-1].casefold() in self.particles:
            remaining.pop()
        return " ".join(remaining)

    def resolve(self, text):
        """Ergebnis als Dict — oder ein Grund, warum nicht geöffnet wird."""
        text = (text or "").strip()
        if not text:
            return {"kind": "empty"}

        tokens = _tokens(text)
        found = self.matches(tokens)
        if not found:
            return {"kind": "unknown", "text": text, "site": None,
                    "note": "keine bekannte Plattform im Satz"}

        # Wortstellung ist Teil des Musters: [Plattform] [Suche]. Der früheste
        # Treffer gewinnt, damit "github nixos flake" bei GitHub landet und nicht
        # bei NixOS-Paketen. Längere Namen schlagen kürzere an gleicher Stelle
        # ("arch wiki" vor "wiki").
        found.sort(key=lambda item: (item["start"], -item["size"]))
        winner = found[0]
        rivals = [item for item in found
                  if item["start"] == winner["start"]
                  and item["site"]["id"] != winner["site"]["id"]]
        if rivals:
            return {"kind": "ambiguous", "text": text, "site": None,
                    "choices": sorted({winner["site"]["name"],
                                       rivals[0]["site"]["name"]})}

        site = winner["site"]
        query = self._build_query(tokens, winner)
        if not query:
            return {"kind": "no_query", "text": text, "site": site["name"],
                    "matched": winner["word"]}

        return {
            "kind": "ok",
            "text": text,
            "site": site["id"],
            "site_name": site["name"],
            "matched": winner["word"],
            "fuzzy": winner["fuzzy"],
            "query": query,
            "url": self.build_url(site, query),
        }

    # ── Adressbau (Öffnungs-Zaun) ───────────────────────────────────────────
    def allowed_hosts(self):
        hosts = set()
        for template in [self.fallback["url"]] + [site["url"] for site in self.sites]:
            hosts.add(urllib.parse.urlparse(template).hostname)
        return hosts

    def build_url(self, site, query):
        query = query.strip()[:MAX_QUERY]
        return site["url"].replace("{q}", urllib.parse.quote(query, safe=""))

    def fallback_url(self, text):
        return self.build_url(self.fallback, text)

    def open_url(self, url, dry_run=True):
        """Öffnet im Standardbrowser — nur geprüfte Adressen.

        Geprüft wird gegen das Register: Schema muss https sein, und der Host
        muss aus einer Vorlage stammen. Ein Modell kann hier nichts einschmuggeln,
        weil es die Adresse gar nicht liefert.
        """
        parsed = urllib.parse.urlparse(url)
        if parsed.scheme != "https":
            return {"opened": False, "reason": f"Schema {parsed.scheme!r} nicht erlaubt"}
        if parsed.hostname not in self.allowed_hosts():
            return {"opened": False, "reason": f"Host {parsed.hostname!r} nicht im Register"}
        if dry_run:
            return {"opened": False, "reason": "dry-run", "url": url}
        # argv-Liste, keine Shell: kein Platz für Metazeichen.
        subprocess.run(["xdg-open", url], check=False,
                       stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        return {"opened": True, "url": url}


DEMO = [
    "Youtube PHP Kurs",
    "auf youtube nach blender tutorial",
    "yt niri compositor",
    "youtub php kurs",
    "yutube rust kurs",
    "wikipedia terraria",
    "auf wikipedia über terraria",
    "github nixos flake",
    "search github for rust",
    "karte berlin mitte",
    "nixos pakete obs studio",
    "nix pakete firefox",
    "stackoverflow rust borrow checker",
    "amazon kopfhörer",
    "wie spät ist es",
    "youtube",
]


def main(argv=None):
    argv = list(sys.argv[1:] if argv is None else argv)
    resolver = WebResolver()

    if "--demo" in argv:
        print(f"{'Eingabe':38s} {'Plattform':16s} {'Treffer':16s} Suche")
        print("─" * 104)
        for phrase in DEMO:
            result = resolver.resolve(phrase)
            if result["kind"] == "ok":
                mark = "~" if result["fuzzy"] else " "
                print(f"{phrase:38s} {result['site_name']:16s} "
                      f"{mark}{result['matched']:15s} {result['query']!r}")
            elif result["kind"] == "no_query":
                print(f"{phrase:38s} {result['site']:16s} {'':16s} (kein Suchbegriff)")
            elif result["kind"] == "ambiguous":
                print(f"{phrase:38s} {'?':16s} {'':16s} "
                      f"unklar: {', '.join(result['choices'])}")
            else:
                print(f"{phrase:38s} {'—':16s} {'':16s} unbekannt")
        print("\n(~ = mit einem Tippfehler erkannt)")
        return 0

    if not argv:
        print('Nutzung: web.py "Youtube PHP Kurs" [--open] | --demo')
        return 2

    dry_run = "--open" not in argv
    text = " ".join(word for word in argv if not word.startswith("--"))
    result = resolver.resolve(text)
    print(json.dumps(result, ensure_ascii=False, indent=2))
    if result["kind"] == "ok":
        print("→", resolver.open_url(result["url"], dry_run=dry_run))
    elif result["kind"] == "unknown":
        # Bewusst nur vorschlagen: ob die Äußerung überhaupt eine Suche ist,
        # entscheidet der Router, nicht dieses Modul.
        print("→ Websuche wäre möglich:", resolver.fallback_url(text))
    return 0


if __name__ == "__main__":
    sys.exit(main())
