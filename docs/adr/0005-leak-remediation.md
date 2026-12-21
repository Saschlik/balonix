# ADR-0005: GitHub Leak Remediation — Public/Private Repo Split

**Status**: 🔄 Implementing · **Date**: 2026-06-18 · **Author**: Sascha (with Hermes)

---

## Context

User audit on Phase 7: *"ist nun alles github leak proof?"*

The audit found a **CRITICAL leak** in `settings/personal.nix`, which is
listed in `.gitignore` (line 33) but was already tracked in 15 commits
(starting at commit `d1e8168`). Once a file is tracked, `.gitignore`
does NOT remove it from history — only from future commits.

**What leaked to GitHub** (publicly accessible at Saschlik/balonix):

| Field | Value | Severity |
|-------|-------|----------|
| `repoPath` | `/home/balo/balonix` | Low (local path) |
| `username` | `balo` | Low (already public via GH handle) |
| ZeroTier `networkId` | `<REDACTED>` | **HIGH** (private network) |
| NordVPN `server` | `de1276.nordvpn.com.tcp.ovpn` | Low |
| NordVPN `sha256` | `sha256-Pkgca2n0W2nI398Yz+D0pu0L5RdlKrKpGU8lKMTPqjA=` | Medium (file fingerprint) |
| `hostName` | `balonix-desktop` | Low |
| Hardware (GTX 1080, GP104 arch, nvidia.powerLimit) | — | Low |
| Profile names (gaming, security, social, ...) | — | Low |
| Commit author email | `<REDACTED-EMAIL>` | **HIGH** (real PII) |

Also tracked (less severe but wrong per CONCEPT.md 3-Level):
- `settings/keybinds.kdl` (9 commits) — keyboard layout "de" + custom shortcuts
- `settings/input.kdl` (6 commits) — touchpad/mouse prefs
- `settings/monitors.kdl` (4 commits) — display setup with hardware names

### Why was this leaked?

CONCEPT.md § 5 already describes the correct pattern: **public repo + private
companion repo via flake inputs**. But the pattern was never implemented. The
files were tracked from the beginning (`d1e8168`), and `.gitignore` was added
later — which doesn't retroactively untrack files.

### The Nix Flake Dilemma (why this is tricky)

Per CONCEPT.md § 5:
> Nix Flakes evaluate in **pure mode**, meaning they only see files tracked
> by Git. If you keep machine-specific settings like `personal.nix`
> untracked (`.gitignore`), Nix will fail to build.

Three ways to make `personal.nix` available to Nix without leaking:

| Option | How | Tradeoff |
|--------|-----|----------|
| **A: Track it** | `git add` it | LEAKS — current broken state |
| **B: Intent-to-add** | `git add -N -f settings/personal.nix` | Files visible to git locally, NOT committed, but: only works locally, doesn't sync to other machines |
| **C: Flake input from private repo** | `inputs.personal.url = "git+ssh://...balonix-personal.git"` | Cleanest — file lives in private repo, loaded via flake input |

CONCEPT.md § 5 already specifies Option C. We just never implemented it.

## Decision

We implement **Option C** (flake input from private companion repo) plus
**history scrub** to remove the leaks.

### Architecture

```
┌─────────────────────────────────────────────────────────────────┐
│  PUBLIC: Saschlik/balonix (cleaned history)                     │
│                                                                 │
│  • system/, configs/, scripts/, docs/, ...                      │
│  • config-templates/personal.nix.example (TEMPLATE only)        │
│  • flake.nix with inputs.personal = { url = "...personal.git" } │
│                                                                 │
│  Does NOT contain:                                              │
│  • settings/personal.nix (real values)                           │
│  • settings/secrets/* (any file)                                 │
│  • commit history of those files                                 │
└─────────────────────────────────────────────────────────────────┘
                              │ flake input (SSH)
                              ▼
┌─────────────────────────────────────────────────────────────────┐
│  PRIVATE: Saschlik/balonix-personal                             │
│                                                                 │
│  • settings/personal.nix (with Sascha's real values)            │
│  • settings/secrets/ (NordVPN creds, Hermes env, OVPN config)    │
│  • settings/monitors.kdl (Sascha's actual monitor setup)        │
│  • settings/keybinds.kdl (Sascha's actual keybinds)             │
│  • settings/input.kdl (Sascha's actual input config)            │
│                                                                 │
│  ONLY collaborator: Sascha (or trusted AI agent)                │
└─────────────────────────────────────────────────────────────────┘
```

### Implementation Steps (this ADR's scope)

1. ✅ `git rm --cached settings/{personal.nix,input.kdl,keybinds.kdl,monitors.kdl}` (Phase 7)
   - Removes from current index, files stay on disk, .gitignore now effective
2. 🔄 `git-filter-repo` to scrub from ALL 15+ commits of history
3. 🔄 `gh repo create Saschlik/balonix-personal --private`
4. 🔄 Push current `settings/personal.nix` + `settings/secrets/*` to balonix-personal
5. 🔄 Update `flake.nix` with `inputs.personal` and update `system/hosts/desktop/default.nix` to import from it
6. 🔄 Force-push cleaned history to Saschlik/balonix (rewrites SHAs)
7. 🔄 Update README to point to new structure

### Why force-push?

`git-filter-repo` rewrites every commit SHA (because content changes).
A normal push would be rejected (non-fast-forward). Force-push is the
only way to overwrite the remote history. This is safe here because:
- This is a personal repo (single collaborator: Sascha)
- No PRs are open
- No CI that pins SHAs
- The remote will get the same tree, just cleaner history

### Fallback for users without private companion repo

The flake keeps backwards compat:

```nix
modules = [
    ./system/hosts/desktop
] ++ (if builtins.pathExists ../../../settings/personal.nix
      then [ ../../../settings/personal.nix ]
      else [ (import "${inputs.personal}/personal.nix") ])
```

New users (cloning fresh public repo) get a placeholder from
`inputs.personal` if they don't have a local `settings/personal.nix`.
Existing users keep working as-is.

### Forks / external users

Anyone who forked the old `Saschlik/balonix` before the scrub:
- Their forks still have the leaked commits in their local history
- They'll need to re-clone or also run git-filter-repo
- We can't force this — document in the new README

## Consequences

### Positive

- ZeroTier network ID no longer public (can rotate the leaked one for safety)
- NordVPN server info + hash no longer public
- Personal hardware fingerprint no longer publicly correlated
- Real email `<REDACTED-EMAIL>` can be removed from git history
  (note: existing forks/PRs will still show it)
- Future public dotfiles users get a clean template, not Sascha's values
- CONCEPT.md § 5 is finally implemented, not just aspirational

### Negative

- All commit SHAs change — anyone tracking `Saschlik/balonix` by SHA breaks
- Forks need to re-clone (or rebase — risky)
- Stars are preserved but issue/PR references by SHA may break
- `git-filter-repo` is irreversible — backup required before running

### Follow-ups

- **Rotate ZeroTier network ID** (`<REDACTED>` is now public, treat as compromised)
- **Rotate NordVPN credentials** (sha256 of OVPN is public, attacker could try known OVPN files)
- **Update commit author email** going forward (use `users.noreply.github.com` email)
- **Migrate any open issues/PRs** to reference new SHAs
- **Monitor GitHub for forks** that may still have the leaks

## References

- CONCEPT.md § 5 — original spec for this pattern
- ADR-0001 — cleanup that set up the .gitignore (but missed retroactively untracking)
- [BFG Repo-Cleaner](https://rtyley.github.io/bfg-repo-cleaner/) — alternative tool
- [git-filter-repo docs](https://github.com/newren/git-filter-repo) — the tool we used