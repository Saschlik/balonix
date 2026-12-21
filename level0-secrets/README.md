# 🔒 `level0-secrets/` — Cryptographic Secrets & Identity (Level 0)

> **Zweck:** Verwaltet **verschlüsselte Geheimnisse** (Passwörter, API-Tokens, VPN-Zertifikate) mittels Agenix / Age.
> **Level:** Level 0 (Streng isoliert — höchste Sicherheitsstufe).

---

> **Zwei-Repo-Split (Platzhalter):** Im öffentlichen Basis-Repo (`~/balonixOS`) ist dieser Ordner bewusst nur ein **leerer Platzhalter** (`.gitignore` schließt `agenix/*.age` und `secrets.nix` aus).  
> Alle echten verschlüsselten `.age`-Secrets und `secrets.nix` einer Maschine leben strikt isoliert im privaten Host-Repo `~/balonix-personal/level0-secrets/agenix/`.

## ⛔ STRIKTE SICHERHEITSREGELN (Grundregel #0 & #3)

> [!CAUTION]
> 1. **Niemals Klartext-Secrets schreiben!** Weder in Dateien, noch in Git, noch in Logs.
> 2. **Nur verschlüsselte `.age`-Dateien (in `~/balonix-personal`):** Secrets werden ausschließlich verschlüsselt in `~/balonix-personal/level0-secrets/agenix/*.age` abgelegt.
> 3. **Schlüsselzuordnung:** Erfolgt deklarativ in `~/balonix-personal/level0-secrets/agenix/secrets.nix`.
> 4. **AI-Agenten dürfen Level 0 NIEMALS ohne ausdrücklichen Benutzerbefehl anfassen!**
> 5. Entschlüsselte Secrets existieren zur Laufzeit ausschließlich im flüchtigen RAM unter `/run/agenix/`.
