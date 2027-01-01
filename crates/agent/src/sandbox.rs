//! Confines the commands the agent runs: they can change the project, temporary
//! files and a package cache of their own, cannot read the rest of the home
//! folder, and have no network unless the person allows it.
//!
//! It is not a virtual machine: on Linux only TCP is cut, not UDP; a secret
//! file inside the project can be read; and a program a command leaves running
//! stays, confined, after it.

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

/// Where package managers keep what they download, and the variables that send
/// them there. The person's real caches hold programs that later run without
/// any sandbox, so confined commands get their own, one for each project.
#[cfg(any(target_os = "linux", target_os = "macos"))]
fn private_cache(root: &Path) -> (PathBuf, Vec<(&'static str, PathBuf)>) {
    let name = blake3::hash(root.to_string_lossy().as_bytes()).to_hex();
    let base = home()
        .unwrap_or_else(|| "/nonexistent".into())
        .join(".cache/tl-studio/sandbox")
        .join(&name.as_str()[..16]);
    let places = [
        ("XDG_CACHE_HOME", "cache"),
        ("CARGO_HOME", "cargo"),
        ("GOPATH", "go"),
        ("GOCACHE", "go-build"),
        ("npm_config_cache", "npm"),
        ("npm_config_store_dir", "pnpm"),
        ("YARN_CACHE_FOLDER", "yarn"),
        ("BUN_INSTALL_CACHE_DIR", "bun"),
        ("PIP_CACHE_DIR", "pip"),
        ("UV_CACHE_DIR", "uv"),
    ]
    .map(|(variable, folder)| (variable, base.join(folder)));
    (base, places.into())
}

/// Ports of this program's own pages, which commands must not reach.
static CLOSED_PORTS: std::sync::Mutex<Vec<u16>> = std::sync::Mutex::new(Vec::new());

/// Linux cuts all TCP without network; this matters where localhost stays open.
pub fn keep_closed(port: u16) {
    CLOSED_PORTS.lock().expect("not poisoned").push(port);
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
    use seccompiler::{
        BpfProgram, SeccompAction, SeccompCmpArgLen, SeccompCmpOp, SeccompCondition, SeccompFilter,
        SeccompRule,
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
        // Not all of /dev: through the terminal a command could type for the person.
        let mut write: Vec<PathBuf> = [
            "/tmp",
            "/dev/null",
            "/dev/zero",
            "/dev/full",
            "/dev/random",
            "/dev/urandom",
            "/dev/shm",
        ]
        .iter()
        .map(PathBuf::from)
        .collect();
        write.push(root.into());
        write.extend(std::env::var_os("TMPDIR").map(PathBuf::from));
        write.push(private_cache(root).0);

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
        if !network {
            cut_local_sockets()?;
        }
        match apply() {
            Ok(RulesetStatus::FullyEnforced) => Ok(()),
            Ok(_) => Err(Error::other("the sandbox was not fully applied")),
            Err(e) => Err(Error::other(format!("sandbox: {e}"))),
        }
    }

    /// The session bus, the keychain and container daemons listen on local
    /// sockets, and would do for a command what it may not do itself. Pairs of
    /// connected sockets, which tools use among themselves, still work.
    fn cut_local_sockets() -> Result<()> {
        let fail = |e: seccompiler::BackendError| Error::other(format!("seccomp: {e}"));
        let local = SeccompCondition::new(
            0,
            SeccompCmpArgLen::Dword,
            SeccompCmpOp::Eq,
            libc::AF_UNIX as u64,
        )
        .map_err(fail)?;
        let rules = [
            (
                libc::SYS_socket,
                vec![SeccompRule::new(vec![local]).map_err(fail)?],
            ),
            // It can make sockets without the call above.
            (libc::SYS_io_uring_setup, Vec::new()),
        ];
        let filter = SeccompFilter::new(
            rules.into_iter().collect(),
            SeccompAction::Allow,
            SeccompAction::Errno(libc::EPERM as u32),
            std::env::consts::ARCH.try_into().map_err(fail)?,
        )
        .map_err(fail)?;
        let program: BpfProgram = filter.try_into().map_err(fail)?;
        seccompiler::apply_filter(&program).map_err(|e| Error::other(format!("seccomp: {e}")))
    }

    pub fn spawn(
        program: &str,
        args: &[&str],
        root: &Path,
        network: bool,
        prepare: impl Fn(&mut Command) + Send + Sync,
    ) -> Result<Child> {
        let (cache, variables) = private_cache(root);
        std::fs::create_dir_all(cache)?;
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
                    command.envs(variables);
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
        let write = vec![
            root.to_path_buf(),
            "/private/tmp".into(),
            "/private/var/folders".into(),
            private_cache(root).0,
        ];
        let subpaths = |paths: &[PathBuf]| -> String {
            paths
                .iter()
                .map(|p| format!(" (subpath {})", quote(p)))
                .collect()
        };
        let mut readable = write.clone();
        readable.extend(TOOLS.iter().map(|p| home.join(p)));
        // Later rules win: the home folder is closed, then reopened in part.
        // Apple events and `open` would have other programs act for a command.
        let mut profile = format!(
            "(version 1)(allow default)\
             (deny appleevent-send)(deny lsopen)\
             (deny file-write*)(allow file-write*{} (literal \"/dev/null\") (literal \"/dev/zero\"))\
             (deny file-read-data (subpath {}))(allow file-read-data{})",
            subpaths(&write),
            quote(&home),
            subpaths(&readable),
        );
        if !network {
            profile.push_str(
                "(deny network-outbound (remote ip))\
                 (allow network-outbound (remote ip \"localhost:*\"))\
                 (deny network-outbound (remote unix-socket))",
            );
        }
        for port in CLOSED_PORTS.lock().expect("not poisoned").iter() {
            profile.push_str(&format!(
                "(deny network-outbound (remote ip \"localhost:{port}\"))"
            ));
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
        let (cache, variables) = private_cache(root);
        std::fs::create_dir_all(cache)?;
        let mut command = Command::new(LAUNCHER);
        command
            .args(["-p", &profile(root, network), program])
            .args(args);
        prepare(&mut command);
        command.envs(variables);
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
