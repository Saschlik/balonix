"""
BalonixOS Settings 2.0 — i18n (en kanonisch, de vollständig)

Warum JSON und nicht gettext?
    Zwei Sprachen, ein Designer, keine Übersetzer-Pipeline. JSON ist direkt
    editierbar, diffbar und wird von `scripts/check_i18n.py` in BEIDE
    Richtungen geprüft (fehlend und überzählig) — damit gibt es keinen stillen
    englischen Fallback wie in der alten `tr("Open", "Öffnen")`-Lösung.

Persistenz: ~/.config/balonix/locale.json — dieselbe Datei, die Shell und
Balo lesen. Eine Wahrheit, drei Konsumenten.
"""

import json
import os

SUPPORTED = ("en", "de")
DEFAULT_LANG = "de"
_HERE = os.path.dirname(os.path.abspath(__file__))
_LOCALE_FILE = os.path.join(os.path.expanduser("~"), ".config", "balonix", "locale.json")

_catalogs: dict[str, dict[str, str]] = {}
_current = None
_listeners: list = []


def _load(code: str) -> dict:
    if code in _catalogs:
        return _catalogs[code]
    path = os.path.join(_HERE, f"{code}.json")
    try:
        with open(path, "r", encoding="utf-8") as fh:
            data = json.load(fh)
    except Exception as exc:  # pragma: no cover — sichtbarer Fehler statt Stille
        print(f"[settings.i18n] cannot load {path}: {exc}")
        data = {}
    _catalogs[code] = data
    return data


def _read_persisted() -> str:
    try:
        with open(_LOCALE_FILE, "r", encoding="utf-8") as fh:
            lang = json.load(fh).get("language")
        if lang in SUPPORTED:
            return lang
    except Exception:
        pass
    env = os.environ.get("BALONIX_LANG") or os.environ.get("LANG", "")
    return "en" if env.lower().startswith("en") else DEFAULT_LANG


def get_lang() -> str:
    global _current
    if _current is None:
        _current = _read_persisted()
    return _current


def set_lang(code: str, persist: bool = True):
    """Sprache setzen. Persistiert in locale.json und benachrichtigt Listener."""
    global _current
    if code not in SUPPORTED:
        code = DEFAULT_LANG
    if code == _current:
        return
    _current = code
    _load(code)
    if persist:
        _persist(code)
    for cb in list(_listeners):
        try:
            cb(code)
        except Exception as exc:
            print(f"[settings.i18n] listener failed: {exc}")


def _persist(code: str):
    try:
        os.makedirs(os.path.dirname(_LOCALE_FILE), exist_ok=True)
        data = {}
        if os.path.exists(_LOCALE_FILE):
            with open(_LOCALE_FILE, "r", encoding="utf-8") as fh:
                data = json.load(fh) or {}
        data["language"] = code
        with open(_LOCALE_FILE, "w", encoding="utf-8") as fh:
            json.dump(data, fh, indent=2, ensure_ascii=False)
            fh.write("\n")
    except Exception as exc:
        print(f"[settings.i18n] cannot persist language: {exc}")


def on_change(cb):
    _listeners.append(cb)


def _looks_like_key(text):
    """Ist das ein Übersetzungsschlüssel oder ein Wert?

    Die frühere Heuristik („enthält einen Punkt") hielt jeden Dateinamen für
    einen Schlüssel: `gemma2-2b-q4.gguf`, `nordvpn-creds.age` — und schrieb für
    jede Anzeige eine `MISSING KEY`-Zeile ins Log. Damit war eine echte Lücke
    nicht mehr von Rauschen zu unterscheiden.

    Schlüssel in unseren Katalogen sind punktgetrennte Bezeichner aus Buchstaben,
    Ziffern und Unterstrichen (`p.audio.output.title`, `appearance.cursorSize.label`).
    **Kein** Schlüssel enthält einen Bindestrich — Dateinamen fast immer.
    Deshalb ist der Bindestrich das Merkmal, das trennt.
    """
    if not text or " " in text:
        return False
    segments = text.split(".")
    if len(segments) < 2:
        return False
    for segment in segments:
        if not segment or not all(char.isalnum() or char == "_" for char in segment):
            return False
    return True


def tr_maybe(text):
    """Nur echte Keys übersetzen, keine Klartext-Labels (Dateinamen, Schemes)."""
    if not text:
        return text
    text = str(text)
    if _looks_like_key(text):
        return tr(text)
    return text


def tr(key: str, **kwargs) -> str:
    """Übersetzen. Fehlender Key ist ein sichtbarer Fehler, kein stiller Fallback."""
    catalog = _load(get_lang())
    text = catalog.get(key)
    if text is None:
        text = _load("en").get(key)
    if text is None:
        print(f"[settings.i18n] MISSING KEY: {key}")
        return key
    if kwargs:
        try:
            return text.format(**kwargs)
        except Exception:
            return text
    return text
