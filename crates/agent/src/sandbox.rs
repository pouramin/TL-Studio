//! Confines the commands the agent runs: they can change the project, temporary
//! files and package caches, cannot read the rest of the home folder, and have
//! no network unless the person allows it.
//!
//! This protects against mistakes. It is not a wall against hostile code: local
//! sockets stay reachable, and on Linux only TCP is cut, not UDP.

use std::path::{Path, PathBuf};
use tokio::process::{Child, Command};

/// Folders in the home directory that building needs.
#[cfg(any(target_os = "linux", target_os = "macos"))]
const TOOLS: &[&str] = &[
    ".rustup",
    ".cargo/bin",
    ".cargo/env",
    ".cargo/config.toml",
    ".nvm",
    ".pyenv",
    ".local/bin",
    ".local/lib",
    ".local/share/uv",
    ".local/share/pipx",
    ".bun",
    ".deno",
    ".gitconfig",
    ".config/git",
];
/// Package and build caches, which builds write to.
#[cfg(any(target_os = "linux", target_os = "macos"))]
const CACHES: &[&str] = &[
    ".cargo/registry",
    ".cargo/git",
    ".cache",
    ".npm",
    ".local/share/pnpm",
    ".yarn",
    ".bun/install/cache",
    "go",
    "Library/Caches",
];

fn home() -> Option<PathBuf> {
    let home = PathBuf::from(std::env::var_os("HOME")?);
    home.canonicalize().ok()
}

/// A project that contains the home folder would open all of it.
fn covers_home(root: &Path) -> bool {
    home().is_none_or(|home| home.starts_with(root))
}

/// Whether commands can be confined here, network included.
pub fn available(root: &Path) -> bool {
    !covers_home(root) && platform::available()
}

/// Starts `program`, confined to `root`.
pub fn spawn(
    program: &str,
    args: &[&str],
    root: &Path,
    network: bool,
    prepare: impl Fn(&mut Command) + Send + Sync,
) -> std::io::Result<Child> {
    platform::spawn(program, args, root, network, prepare)
}

#[cfg(target_os = "linux")]
mod platform {
    use super::*;
    use landlock::{
        ABI, Access, AccessFs, AccessNet, CompatLevel, Compatible, Ruleset, RulesetAttr,
        RulesetCreatedAttr, RulesetStatus, path_beneath_rules,
    };
    use std::io::{Error, Result};

    /// The first version that can also cut TCP connections (Linux 6.7).
    const NEEDED: ABI = ABI::V4;

    pub fn available() -> bool {
        // Landlock confines one thread, so a throwaway one can try it.
        std::thread::spawn(|| restrict(Path::new("/nonexistent"), false).is_ok())
            .join()
            .unwrap_or(false)
    }

    fn restrict(root: &Path, network: bool) -> Result<()> {
        let home = home().unwrap_or_else(|| "/nonexistent".into());
        let mut read: Vec<PathBuf> = [
            "/usr",
            "/bin",
            "/sbin",
            "/lib",
            "/lib32",
            "/lib64",
            "/etc",
            "/opt",
            "/proc",
            "/sys",
            "/nix",
            "/run/systemd/resolve",
            "/var/lib",
        ]
        .iter()
        .map(PathBuf::from)
        .collect();
        read.extend(TOOLS.iter().map(|p| home.join(p)));
        // Programs the person put on PATH, wherever they are.
        if let Some(path) = std::env::var_os("PATH") {
            read.extend(std::env::split_paths(&path).filter(|p| p.is_absolute() && *p != home));
        }
        let mut write: Vec<PathBuf> = vec![root.into(), "/tmp".into(), "/dev".into()];
        write.extend(std::env::var_os("TMPDIR").map(PathBuf::from));
        write.extend(CACHES.iter().map(|p| home.join(p)));

        let apply = || -> std::result::Result<RulesetStatus, landlock::RulesetError> {
            let mut ruleset = Ruleset::default()
                .set_compatibility(CompatLevel::HardRequirement)
                .handle_access(AccessFs::from_all(NEEDED))?;
            if !network {
                ruleset = ruleset.handle_access(AccessNet::ConnectTcp)?;
            }
            let status = ruleset
                .create()?
                .add_rules(path_beneath_rules(&read, AccessFs::from_read(NEEDED)))?
                .add_rules(path_beneath_rules(&write, AccessFs::from_all(NEEDED)))?
                .restrict_self()?;
            Ok(status.ruleset)
        };
        match apply() {
            Ok(RulesetStatus::FullyEnforced) => Ok(()),
            Ok(_) => Err(Error::other("the sandbox was not fully applied")),
            Err(e) => Err(Error::other(format!("sandbox: {e}"))),
        }
    }

    pub fn spawn(
        program: &str,
        args: &[&str],
        root: &Path,
        network: bool,
        prepare: impl Fn(&mut Command) + Send + Sync,
    ) -> Result<Child> {
        let runtime = tokio::runtime::Handle::current();
        // The restriction stays on this thread and passes to the child; the
        // rest of the program is untouched.
        std::thread::scope(|scope| {
            scope
                .spawn(|| {
                    let _inside = runtime.enter();
                    restrict(root, network)?;
                    let mut command = Command::new(program);
                    command.args(args);
                    prepare(&mut command);
                    command.spawn()
                })
                .join()
                .map_err(|_| Error::other("the sandbox thread failed"))?
        })
    }
}

#[cfg(target_os = "macos")]
mod platform {
    use super::*;
    use std::io::Result;

    const LAUNCHER: &str = "/usr/bin/sandbox-exec";

    pub fn available() -> bool {
        Path::new(LAUNCHER).exists()
    }

    fn quote(path: &Path) -> String {
        let text = path
            .to_string_lossy()
            .replace('\\', "\\\\")
            .replace('"', "\\\"");
        format!("\"{text}\"")
    }

    fn profile(root: &Path, network: bool) -> String {
        let home = home().unwrap_or_else(|| "/nonexistent".into());
        let mut write = vec![
            root.to_path_buf(),
            "/private/tmp".into(),
            "/private/var/folders".into(),
            "/dev".into(),
        ];
        write.extend(CACHES.iter().map(|p| home.join(p)));
        let subpaths = |paths: &[PathBuf]| -> String {
            paths
                .iter()
                .map(|p| format!(" (subpath {})", quote(p)))
                .collect()
        };
        let mut readable = write.clone();
        readable.extend(TOOLS.iter().map(|p| home.join(p)));
        // Later rules win: the home folder is closed, then reopened in part.
        let mut profile = format!(
            "(version 1)(allow default)\
             (deny file-write*)(allow file-write*{})\
             (deny file-read-data (subpath {}))(allow file-read-data{})",
            subpaths(&write),
            quote(&home),
            subpaths(&readable),
        );
        if !network {
            profile.push_str(
                "(deny network-outbound (remote ip))\
                 (allow network-outbound (remote ip \"localhost:*\"))",
            );
        }
        profile
    }

    pub fn spawn(
        program: &str,
        args: &[&str],
        root: &Path,
        network: bool,
        prepare: impl Fn(&mut Command) + Send + Sync,
    ) -> Result<Child> {
        let mut command = Command::new(LAUNCHER);
        command
            .args(["-p", &profile(root, network), program])
            .args(args);
        prepare(&mut command);
        command.spawn()
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
mod platform {
    use super::*;

    pub fn available() -> bool {
        false
    }

    pub fn spawn(
        _: &str,
        _: &[&str],
        _: &Path,
        _: bool,
        _: impl Fn(&mut Command) + Send + Sync,
    ) -> std::io::Result<Child> {
        Err(std::io::Error::other("no sandbox on this system"))
    }
}
