//! Unprivileged Linux Landlock LSM sandboxing (ABI >= v3, ADR-0017).
//!
//! Restricts risky parsers and build tools (`ffmpeg`, `zathura`, `npm`, `pip`, `cargo`)
//! to their working directory and `/nix/store` + safe runtime paths, while enforcing
//! default-deny on A0 vaults (`~/.ssh`, `~/.gnupg`, `/run/agenix`, etc.) and `.git/hooks`.
//!
//! Note (INV-SB03): Landlock ABI 1–3 covers filesystem access only; network isolation
//! requires Landlock ABI 4+ TCP rules or systemd `IPAddressDeny`.

use super::{SafetyCage, SafetyZone};
use std::ffi::CString;
use std::fs;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

#[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
const SYS_LANDLOCK_CREATE_RULESET: libc::c_long = 444;
#[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
const SYS_LANDLOCK_ADD_RULE: libc::c_long = 445;
#[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
const SYS_LANDLOCK_RESTRICT_SELF: libc::c_long = 446;

const LANDLOCK_CREATE_RULESET_VERSION: libc::c_uint = 1;
const LANDLOCK_RULE_PATH_BENEATH: libc::c_uint = 1;

const LANDLOCK_ACCESS_FS_EXECUTE: u64 = 1 << 0;
const LANDLOCK_ACCESS_FS_WRITE_FILE: u64 = 1 << 1;
const LANDLOCK_ACCESS_FS_READ_FILE: u64 = 1 << 2;
const LANDLOCK_ACCESS_FS_READ_DIR: u64 = 1 << 3;
const LANDLOCK_ACCESS_FS_REMOVE_DIR: u64 = 1 << 4;
const LANDLOCK_ACCESS_FS_REMOVE_FILE: u64 = 1 << 5;
const LANDLOCK_ACCESS_FS_MAKE_CHAR: u64 = 1 << 6;
const LANDLOCK_ACCESS_FS_MAKE_DIR: u64 = 1 << 7;
const LANDLOCK_ACCESS_FS_MAKE_REG: u64 = 1 << 8;
const LANDLOCK_ACCESS_FS_MAKE_SOCK: u64 = 1 << 9;
const LANDLOCK_ACCESS_FS_MAKE_FIFO: u64 = 1 << 10;
const LANDLOCK_ACCESS_FS_MAKE_BLOCK: u64 = 1 << 11;
const LANDLOCK_ACCESS_FS_MAKE_SYM: u64 = 1 << 12;
const LANDLOCK_ACCESS_FS_REFER: u64 = 1 << 13;
const LANDLOCK_ACCESS_FS_TRUNCATE: u64 = 1 << 14;

#[repr(C)]
struct LandlockRulesetAttr {
    handled_access_fs: u64,
}

#[repr(C, packed)]
struct LandlockPathBeneathAttr {
    allowed_access: u64,
    parent_fd: i32,
}

#[derive(Debug, Clone)]
pub struct LandlockProfile {
    pub workdir: PathBuf,
    pub extra_ro: Vec<PathBuf>,
    pub extra_rw: Vec<PathBuf>,
    pub deny_git_hooks: bool,
}

impl Default for LandlockProfile {
    fn default() -> Self {
        let workdir = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/tmp"));
        Self {
            workdir,
            extra_ro: Vec::new(),
            extra_rw: Vec::new(),
            deny_git_hooks: true,
        }
    }
}

/// Probes the running Linux kernel's Landlock ABI version (returns `None` if unsupported).
pub fn probe_abi_version() -> Option<i32> {
    let rc = unsafe {
        libc::syscall(
            SYS_LANDLOCK_CREATE_RULESET,
            std::ptr::null::<libc::c_void>(),
            0usize,
            LANDLOCK_CREATE_RULESET_VERSION,
        )
    };
    if rc >= 1 {
        Some(rc as i32)
    } else {
        None
    }
}

fn access_masks_for_abi(abi: i32) -> (u64, u64, u64) {
    let file_ro = LANDLOCK_ACCESS_FS_EXECUTE | LANDLOCK_ACCESS_FS_READ_FILE;
    let dir_ro = file_ro | LANDLOCK_ACCESS_FS_READ_DIR;

    let mut file_rw = file_ro | LANDLOCK_ACCESS_FS_WRITE_FILE;
    let mut dir_rw = dir_ro
        | LANDLOCK_ACCESS_FS_WRITE_FILE
        | LANDLOCK_ACCESS_FS_REMOVE_DIR
        | LANDLOCK_ACCESS_FS_REMOVE_FILE
        | LANDLOCK_ACCESS_FS_MAKE_CHAR
        | LANDLOCK_ACCESS_FS_MAKE_DIR
        | LANDLOCK_ACCESS_FS_MAKE_REG
        | LANDLOCK_ACCESS_FS_MAKE_SOCK
        | LANDLOCK_ACCESS_FS_MAKE_FIFO
        | LANDLOCK_ACCESS_FS_MAKE_BLOCK
        | LANDLOCK_ACCESS_FS_MAKE_SYM;

    if abi >= 2 {
        dir_rw |= LANDLOCK_ACCESS_FS_REFER;
    }
    if abi >= 3 {
        file_rw |= LANDLOCK_ACCESS_FS_TRUNCATE;
        dir_rw |= LANDLOCK_ACCESS_FS_TRUNCATE;
    }
    (dir_ro, dir_rw, file_rw)
}

fn add_path_rule(
    ruleset_fd: i32,
    path: &Path,
    dir_access: u64,
    file_access: u64,
) -> Result<(), String> {
    let Ok(meta) = fs::metadata(path) else {
        return Ok(());
    };
    let access = if meta.is_dir() {
        dir_access
    } else {
        file_access
    };
    let c_path = CString::new(path.as_os_str().as_bytes())
        .map_err(|_| format!("Ungültiger Pfad für Landlock: {}", path.display()))?;
    // SAFETY: `open` liefert bei Erfolg einen exklusiv eigenen fd; `attr` lebt bis zum
    // syscall-Aufruf im selben Block (R-01: ein Sicherheitsblock statt zwei).
    let rc = unsafe {
        let raw = libc::open(c_path.as_ptr(), libc::O_PATH | libc::O_CLOEXEC);
        if raw < 0 {
            return Ok(());
        }
        let path_fd = OwnedFd::from_raw_fd(raw);
        let attr = LandlockPathBeneathAttr {
            allowed_access: access,
            parent_fd: path_fd.as_raw_fd(),
        };
        libc::syscall(
            SYS_LANDLOCK_ADD_RULE,
            ruleset_fd,
            LANDLOCK_RULE_PATH_BENEATH,
            (&attr as *const LandlockPathBeneathAttr) as *const libc::c_void,
            0usize,
        )
    };
    if rc < 0 {
        let err = std::io::Error::last_os_error();
        return Err(format!(
            "landlock_add_rule({}) fehlgeschlagen: {}",
            path.display(),
            err
        ));
    }
    Ok(())
}

fn is_sensitive_or_forbidden(path: &Path) -> bool {
    let s = path.to_string_lossy();
    SafetyCage::classify_path_zone(&s) == SafetyZone::BlackForbidden
        || SafetyCage::is_sensitive_user_path(&s)
}

fn dir_contains_vault_or_home(root: &Path) -> bool {
    let home = std::env::var("HOME").ok().map(PathBuf::from);
    if let Some(ref h) = home {
        if let (Ok(cr), Ok(ch)) = (fs::canonicalize(root), fs::canonicalize(h)) {
            if cr == ch || ch.starts_with(&cr) {
                return true;
            }
        } else if root == h || h.starts_with(root) {
            return true;
        }
    }
    [
        ".ssh",
        ".gnupg",
        ".pki",
        ".password-store",
        ".config",
        ".local",
        ".aws",
        ".kube",
        ".mozilla",
        ".netrc",
        ".git-credentials",
    ]
    .iter()
    .any(|name| root.join(name).exists())
}

fn add_rw_excluding_sensitive(
    ruleset_fd: i32,
    root: &Path,
    dir_rw: u64,
    file_rw: u64,
    deny_git_hooks: bool,
    depth: usize,
) -> Result<(), String> {
    if !root.exists() {
        return Ok(());
    }
    if is_sensitive_or_forbidden(root) {
        return Err(format!(
            "Landlock-Freigabe für geschützten Tresor-/Systempfad verweigert: {}",
            root.display()
        ));
    }
    let git_dir = root.join(".git");
    let must_descend = depth < 4
        && root.is_dir()
        && ((deny_git_hooks && git_dir.is_dir()) || dir_contains_vault_or_home(root));
    if !must_descend {
        return add_path_rule(ruleset_fd, root, dir_rw, file_rw);
    }

    // Permit listing (`READ_DIR`) without granting access to vaults or `.git/hooks|config`.
    add_path_rule(ruleset_fd, root, LANDLOCK_ACCESS_FS_READ_DIR, file_rw)?;

    if let Ok(entries) = fs::read_dir(root) {
        for entry in entries.flatten() {
            let name = entry.file_name();
            let path = entry.path();
            if is_sensitive_or_forbidden(&path) {
                continue;
            }
            if deny_git_hooks && name == ".git" {
                add_path_rule(ruleset_fd, &path, LANDLOCK_ACCESS_FS_READ_DIR, file_rw)?;
                if let Ok(git_entries) = fs::read_dir(&path) {
                    for ge in git_entries.flatten() {
                        let gname = ge.file_name();
                        if gname == "hooks" || gname == "config" {
                            continue;
                        }
                        add_path_rule(ruleset_fd, &ge.path(), dir_rw, file_rw)?;
                    }
                }
            } else if path.is_dir()
                && (name == ".config"
                    || name == ".local"
                    || name == "share"
                    || name == "balonix"
                    || dir_contains_vault_or_home(&path))
            {
                add_rw_excluding_sensitive(
                    ruleset_fd,
                    &path,
                    dir_rw,
                    file_rw,
                    deny_git_hooks,
                    depth + 1,
                )?;
            } else {
                add_path_rule(ruleset_fd, &path, dir_rw, file_rw)?;
            }
        }
    }
    Ok(())
}

fn add_safe_etc_rules(ruleset_fd: i32, dir_ro: u64, file_ro: u64) -> Result<(), String> {
    let etc = Path::new("/etc");
    if !etc.is_dir() {
        return Ok(());
    }
    let blocked = [
        "ssh",
        "shadow",
        "shadow-",
        "gshadow",
        "gshadow-",
        "sudoers",
        "sudoers.d",
        "polkit-1",
        "agenix",
    ];
    if let Ok(entries) = fs::read_dir(etc) {
        for entry in entries.flatten() {
            let name = entry.file_name();
            let name_str = name.to_string_lossy();
            if blocked.iter().any(|b| *b == name_str) {
                continue;
            }
            add_path_rule(ruleset_fd, &entry.path(), dir_ro, file_ro)?;
        }
    }
    Ok(())
}

impl LandlockProfile {
    /// Builds the Landlock ruleset FD in the parent process (INV-SB02: safe before `fork()`).
    pub fn build_ruleset_fd(&self) -> Result<(i32, OwnedFd), String> {
        let abi = probe_abi_version().ok_or_else(|| {
            "Landlock LSM wird vom laufenden Kernel nicht unterstützt.".to_string()
        })?;
        let (dir_ro, dir_rw, file_rw) = access_masks_for_abi(abi);
        let file_ro = LANDLOCK_ACCESS_FS_EXECUTE | LANDLOCK_ACCESS_FS_READ_FILE;

        let ruleset_attr = LandlockRulesetAttr {
            handled_access_fs: dir_rw,
        };
        let ruleset_fd = unsafe {
            let raw = libc::syscall(
                SYS_LANDLOCK_CREATE_RULESET,
                (&ruleset_attr as *const LandlockRulesetAttr) as *const libc::c_void,
                std::mem::size_of::<LandlockRulesetAttr>(),
                0usize,
            ) as i32;
            if raw < 0 {
                let err = std::io::Error::last_os_error();
                return Err(format!("landlock_create_ruleset fehlgeschlagen: {}", err));
            }
            OwnedFd::from_raw_fd(raw)
        };
        let raw_ruleset_fd = ruleset_fd.as_raw_fd();

        let ro_roots = [
            "/nix/store",
            "/run/current-system",
            "/usr",
            "/lib",
            "/lib64",
            "/bin",
            "/sbin",
            "/proc/self",
            "/dev/null",
            "/dev/zero",
            "/dev/urandom",
        ];
        for ro in &ro_roots {
            let p = Path::new(ro);
            if p.exists() {
                add_path_rule(raw_ruleset_fd, p, dir_ro, file_ro)?;
            }
        }
        add_safe_etc_rules(raw_ruleset_fd, dir_ro, file_ro)?;

        for extra in &self.extra_ro {
            if extra.exists() && !is_sensitive_or_forbidden(extra) {
                add_path_rule(raw_ruleset_fd, extra, dir_ro, file_ro)?;
            }
        }

        add_rw_excluding_sensitive(
            raw_ruleset_fd,
            &self.workdir,
            dir_rw,
            file_rw,
            self.deny_git_hooks,
            0,
        )?;

        for rw in &self.extra_rw {
            add_rw_excluding_sensitive(
                raw_ruleset_fd,
                rw,
                dir_rw,
                file_rw,
                self.deny_git_hooks,
                0,
            )?;
        }
        Ok((abi, ruleset_fd))
    }

    /// Applies this Landlock LSM ruleset irreversibly to the current process/thread.
    /// Default-denies `$HOME` vaults (`~/.ssh`, `~/.gnupg`, `/run/agenix`) and `.git/hooks`.
    pub fn apply(&self) -> Result<i32, String> {
        let (abi, ruleset_fd) = self.build_ruleset_fd()?;
        let raw_ruleset_fd = ruleset_fd.as_raw_fd();
        // SAFETY: beide Syscalls in einem Block gebündelt; `last_os_error` wird direkt nach
        // dem fehlgeschlagenen Aufruf gelesen (R-01).
        let (prctl_err, restrict_err) = unsafe {
            if libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) != 0 {
                (Some(std::io::Error::last_os_error()), None)
            } else if libc::syscall(SYS_LANDLOCK_RESTRICT_SELF, raw_ruleset_fd, 0usize) != 0 {
                (None, Some(std::io::Error::last_os_error()))
            } else {
                (None, None)
            }
        };
        if let Some(err) = prctl_err {
            return Err(format!(
                "prctl(PR_SET_NO_NEW_PRIVS) fehlgeschlagen: {}",
                err
            ));
        }
        if let Some(err) = restrict_err {
            return Err(format!("landlock_restrict_self fehlgeschlagen: {}", err));
        }
        Ok(abi)
    }
}

/// Attaches an async-signal-safe `pre_exec` Landlock LSM sandbox hook to `cmd` (INV-SB02):
/// builds the ruleset FD BEFORE `fork()`, so post-fork only `prctl` + `landlock_restrict_self`
/// execute. Fails closed (`EPERM`) if ruleset creation fails on a Landlock-capable kernel.
pub fn confine_command(cmd: &mut Command, profile: &LandlockProfile) {
    if probe_abi_version().is_none() {
        return;
    }
    let prebuilt = match profile.build_ruleset_fd() {
        Ok((_abi, fd)) => Some(fd),
        Err(e) => {
            eprintln!("[Landlock] Fail-closed: {}", e);
            None
        }
    };
    unsafe {
        cmd.pre_exec(move || {
            let Some(ref ruleset_fd) = prebuilt else {
                return Err(std::io::Error::from_raw_os_error(libc::EPERM));
            };
            if libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            if libc::syscall(SYS_LANDLOCK_RESTRICT_SELF, ruleset_fd.as_raw_fd(), 0usize) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
}

/// Applies `profile` in-process and `exec`s into `program` (no escape back to unconfined state).
#[allow(dead_code)]
pub fn exec_confined(
    profile: &LandlockProfile,
    program: &str,
    args: &[String],
) -> Result<(), String> {
    profile.apply()?;
    let err = Command::new(program).args(args).exec();
    Err(format!("exec({}) fehlgeschlagen: {}", program, err))
}
