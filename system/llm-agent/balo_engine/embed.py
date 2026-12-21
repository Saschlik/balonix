"""Embedding-Client für den lokalen llama.cpp-Server (OpenAI-kompatibel).

Warum ein eigener Client statt einer Bibliothek: der Harness soll keine
Abhängigkeiten ziehen, die BalonixOS später pflegen muss. `urllib` aus der
Standardbibliothek reicht für einen POST mit JSON.

Der Server läuft als eigene systemd-Unit (Port 8090) neben dem Chat-Modell
(Port 8089) — dasselbe Startskript, anderer Modus
(`BALONIX_LLAMA_EMBEDDINGS=1`).
"""

import json
import os
import urllib.error
import urllib.request

DEFAULT_URL = os.environ.get("BALONIX_EMBED_URL", "http://127.0.0.1:8090")
KEY_FILE = os.path.join(os.path.expanduser("~"), ".local", "state", "balonix",
                        "llama-api-key")
BATCH_SIZE = 32


class EmbedError(RuntimeError):
    """Server nicht erreichbar oder Antwort unbrauchbar."""


class Embedder:
    """Schmaler Client: `encode(texts) -> [[float, ...], ...]`."""

    def __init__(self, url=None, timeout=30):
        self.url = (url or DEFAULT_URL).rstrip("/")
        self.timeout = timeout

    def _headers(self):
        headers = {"Content-Type": "application/json"}
        try:
            with open(KEY_FILE, encoding="utf-8") as handle:
                key = handle.read().strip()
        except OSError:
            key = ""
        if key:
            headers["Authorization"] = "Bearer " + key
        return headers

    def available(self):
        """Ist der Endpunkt wach? Ein `curl /health` in Python."""
        try:
            with urllib.request.urlopen(self.url + "/health", timeout=3) as response:
                return response.status == 200
        except (urllib.error.URLError, OSError):
            return False

    def encode(self, texts):
        if isinstance(texts, str):
            texts = [texts]
        vectors = []
        for start in range(0, len(texts), BATCH_SIZE):
            chunk = list(texts[start:start + BATCH_SIZE])
            payload = json.dumps({"input": chunk}).encode("utf-8")
            request = urllib.request.Request(
                self.url + "/v1/embeddings", data=payload,
                headers=self._headers(), method="POST")
            try:
                with urllib.request.urlopen(request, timeout=self.timeout) as response:
                    data = json.loads(response.read().decode("utf-8"))
            except (urllib.error.URLError, OSError, ValueError) as exc:
                raise EmbedError(str(exc)) from exc
            items = sorted(data.get("data") or [], key=lambda item: item.get("index", 0))
            if len(items) != len(chunk):
                raise EmbedError(f"{len(items)} Vektoren für {len(chunk)} Texte")
            vectors.extend(item["embedding"] for item in items)
        return vectors
