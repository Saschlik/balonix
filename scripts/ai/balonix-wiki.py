#!/usr/bin/env python3
"""
BalonixOS Wikipedia Knowledge Talent
Provides fast, privacy-friendly encyclopedia summaries with strict CC BY-SA 4.0 attribution.

Warum mehrere Kandidaten statt eines Titels:
Eine Suche nach "boomer" liefert als ersten Treffer die Begriffsklärungsseite
"Boomer" ("Boomer bezeichnet Orte in den Vereinigten Staaten: ..."). Der Artikel,
den der Fragende meint, steht auf Platz zwei: "Baby-Boomer". Eine Suche, die nur
den ersten Treffer nimmt, antwortet deshalb formal korrekt, aber inhaltlich
leer. Begriffsklärungsseiten tragen in der REST-API den Typ "disambiguation" —
daran sind sie erkennbar, ohne den Text zu raten.
"""

import sys
import json
import re
import urllib.request
import urllib.parse

USER_AGENT = "BalonixOS/1.0 (https://github.com/balonixos; contact@balonixos.org)"

# Unterhalb dieser Länge ist ein "Artikel" kein Wissen, sondern ein Stub oder
# eine Weiterleitung. Solche Treffer werden übersprungen, damit die Antwort
# nicht auf einem Satzfragment steht.
MIN_EXTRACT_CHARS = 120
MAX_CANDIDATES = 5


def sanitize_text(text: str) -> str:
    """Strip action/injection markers to prevent indirect prompt injection from public wiki edits."""
    if not text:
        return ""
    # Strip potential prompt injection markers like [ACTION:...] or [SYSTEM...]
    sanitized = re.sub(r'\[ACTION:[^\]]+\]', '', text, flags=re.IGNORECASE)
    sanitized = re.sub(r'\[SYSTEM[^\]]*\]', '', sanitized, flags=re.IGNORECASE)
    return sanitized.strip()


def search_titles(lang: str, query: str, headers: dict):
    """Relevanteste Artikel-Titel zum Suchbegriff, bester zuerst."""
    quoted = urllib.parse.quote(query, safe='')
    url = (
        f"https://{lang}.wikipedia.org/w/api.php?action=query&list=search"
        f"&srsearch={quoted}&srlimit={MAX_CANDIDATES}&srnamespace=0&format=json"
    )
    req = urllib.request.Request(url, headers=headers)
    with urllib.request.urlopen(req, timeout=2.5) as resp:
        raw = resp.read(65536)
    data = json.loads(raw.decode('utf-8', errors='replace'))
    hits = data.get("query", {}).get("search", []) or []
    return [h.get("title", "") for h in hits if h.get("title")]


def fetch_summary(lang: str, title: str, headers: dict):
    """Zusammenfassung eines Titels, oder None wenn er kein Artikel ist."""
    quoted_title = urllib.parse.quote(title.replace(' ', '_'), safe='')
    url = f"https://{lang}.wikipedia.org/api/rest_v1/page/summary/{quoted_title}"
    req = urllib.request.Request(url, headers=headers)
    with urllib.request.urlopen(req, timeout=2.5) as resp:
        raw = resp.read(65536)
    return json.loads(raw.decode('utf-8', errors='replace'))


def fetch_extract(lang: str, title: str, headers: dict) -> str:
    """Voller Intro-Absatz über die Action-API.

    Die REST-Summary kürzt bei manchen Artikeln auf einen Teaser (bei
    "Nikola Tesla" bleiben 51 Zeichen). Der Intro-Absatz der Action-API ist
    vollständig und wird deshalb als Fallback geholt, wenn die Summary zu
    kurz ist.
    """
    quoted = urllib.parse.quote(title.replace(' ', '_'), safe='')
    url = (
        f"https://{lang}.wikipedia.org/w/api.php?action=query&prop=extracts"
        f"&exintro=1&explaintext=1&titles={quoted}&format=json&redirects=1"
    )
    req = urllib.request.Request(url, headers=headers)
    with urllib.request.urlopen(req, timeout=2.5) as resp:
        raw = resp.read(131072)
    data = json.loads(raw.decode('utf-8', errors='replace'))
    pages = data.get("query", {}).get("pages", {}) or {}
    for page in pages.values():
        return page.get("extract", "") or ""
    return ""


def lookup_wikipedia(query: str):
    if not query or not query.strip():
        return None

    clean_query = query.strip()
    headers = {"User-Agent": USER_AGENT}

    for lang in ["de", "en"]:
        try:
            titles = search_titles(lang, clean_query, headers)
            # Wer einen Namen sucht, will den Namensartikel. Die Volltextsuche
            # rankt dagegen thematisch nahe Artikel davor ("nikola tesla" →
            # "Wardenclyffe Tower"), weil dort das Wort häufiger vorkommt.
            # Ein exakter Titel-Treffer wird deshalb zuerst geprüft.
            query_low = clean_query.lower()
            titles.sort(key=lambda t: 0 if t.strip().lower() == query_low else 1)

            for title in titles:
                try:
                    sdata = fetch_summary(lang, title, headers)
                except Exception:
                    continue

                # Begriffsklärungsseiten enthalten keine Erklärung, sondern eine
                # Liste gleichnamiger Artikel. Sie sind als Treffer wertlos.
                if sdata.get("type") == "disambiguation":
                    continue

                extract = sanitize_text(sdata.get("extract", ""))
                if len(extract) < MIN_EXTRACT_CHARS:
                    # Die REST-Summary kürzt bei manchen Artikeln auf einen
                    # Teaser. Der Intro-Absatz der Action-API ist vollständig.
                    try:
                        fuller = sanitize_text(fetch_extract(lang, title, headers))
                        if len(fuller) > len(extract):
                            extract = fuller
                    except Exception:
                        pass
                if len(extract) < 40:
                    continue

                quoted_title = urllib.parse.quote(title.replace(' ', '_'), safe='')
                url = (
                    sdata.get("content_urls", {}).get("desktop", {}).get("page")
                    or f"https://{lang}.wikipedia.org/wiki/{quoted_title}"
                )
                return {
                    "title": sanitize_text(sdata.get("title", title)),
                    "description": sanitize_text(sdata.get("description", "")),
                    "extract": extract,
                    "url": url,
                    "lang": lang,
                }
        except Exception:
            continue

    return None


def main():
    if len(sys.argv) < 2 or sys.argv[1] in ("-h", "--help"):
        print("Usage: balonix-wiki.py <query> [--json]")
        sys.exit(0 if len(sys.argv) >= 2 else 1)

    as_json = "--json" in sys.argv
    query_parts = [a for a in sys.argv[1:] if a != "--json" and not a.startswith("-")]
    query = " ".join(query_parts).strip()
    if not query:
        print("Usage: balonix-wiki.py <query> [--json]")
        sys.exit(1)

    res = lookup_wikipedia(query)
    if not res:
        if as_json:
            print(json.dumps({"error": "not_found", "query": query}))
        else:
            print(f"Kein passender Wikipedia-Artikel für »{query}« gefunden.")
        sys.exit(0)

    if as_json:
        print(json.dumps(res, ensure_ascii=False, indent=2))
    else:
        desc = f" ({res['description']})" if res.get("description") else ""
        print(f"**{res['title']}**{desc}\n\n{res['extract']}\n\n📖 *Quelle: Wikipedia ({res['url']})*")


if __name__ == "__main__":
    main()
