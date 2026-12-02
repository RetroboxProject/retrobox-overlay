//! Where Retrobox keeps things, resolved the same way as `retrobox.paths`.
//!
//! The overlay and its daemon are started by Retrobox, so the
//! `RETROBOX_*` variables the launcher exports are normally there; the XDG
//! fallbacks only matter when it is started by hand.

use std::env;
use std::path::PathBuf;

use nix::unistd::getuid;

fn env_path(name: &str) -> Option<PathBuf> {
    env::var_os(name)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

/// Retrobox's private runtime directory (session.json, the menu theme...).
pub fn runtime_dir() -> PathBuf {
    if let Some(dir) = env_path("RETROBOX_RUNTIME_DIR") {
        return dir;
    }
    if let Some(xdg) = env_path("XDG_RUNTIME_DIR").filter(|dir| dir.is_absolute()) {
        return xdg.join("retrobox");
    }
    env::temp_dir().join(format!("retrobox-{}", getuid()))
}

/// The configuration directories, lowest priority first: `/etc/retrobox`,
/// then `$XDG_CONFIG_HOME/retrobox` (`~/.config/retrobox`). Retrobox's
/// configuration is always there: only `XDG_CONFIG_HOME` moves the user's
/// (`RETROBOX_SYSCONFDIR` the system's, for the tests).
pub fn config_dirs() -> Vec<PathBuf> {
    let system = env_path("RETROBOX_SYSCONFDIR").unwrap_or_else(|| PathBuf::from("/etc/retrobox"));
    let user = env_path("XDG_CONFIG_HOME")
        .filter(|dir| dir.is_absolute())
        .or_else(|| env_path("HOME").map(|home| home.join(".config")))
        .unwrap_or_else(|| PathBuf::from("."))
        .join("retrobox");
    vec![system, user]
}

/// Retrobox's state directory: `$RETROBOX_STATEDIR`, else
/// `~/.local/state/retrobox`.
pub fn state_dir() -> PathBuf {
    env_path("RETROBOX_STATEDIR").unwrap_or_else(|| {
        env_path("XDG_STATE_HOME")
            .or_else(|| env_path("HOME").map(|home| home.join(".local").join("state")))
            .unwrap_or_else(env::temp_dir)
            .join("retrobox")
    })
}

/// Retrobox's cache: `$XDG_CACHE_HOME/retrobox`, else `~/.cache/retrobox`
/// (what can be fetched again: the achievements' badges).
pub fn cache_dir() -> PathBuf {
    env_path("XDG_CACHE_HOME")
        .or_else(|| env_path("HOME").map(|home| home.join(".cache")))
        .unwrap_or_else(env::temp_dir)
        .join("retrobox")
}

/// One of Retrobox's own programs (`retrobox-overlay`, `retrobox-inputd`):
/// the one installed next to this one, else whichever the `PATH` finds.
pub fn sibling_command(name: &str) -> PathBuf {
    env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join(name)))
        .filter(|path| path.is_file())
        .unwrap_or_else(|| PathBuf::from(name))
}

/// A log of a process when it is not run from a terminal (no one reads
/// its output): `<state dir>/logs/<name>` (`overlay.log`, `inputd.log`).
pub fn log_file(name: &str) -> PathBuf {
    state_dir().join("logs").join(name)
}

/// The last menu theme EmulationStation exported, kept across sessions:
/// the runtime directory is emptied on each boot, and an EmulationStation
/// without patch 0008 exports it only when a game starts.
pub fn kept_menu_theme() -> PathBuf {
    state_dir().join("overlay-menu-theme.json")
}

/// Where the packages install Retrobox (outside a Retrobox session, such as
/// from a terminal, `RETROBOX_ROOTDIR` is not set).
const PACKAGED_ROOT: &str = "/opt/retrobox";

/// The install's root, when it is known: `RETROBOX_ROOTDIR`, else the
/// packages' one if it exists.
pub fn root_dir() -> Option<PathBuf> {
    env_path("RETROBOX_ROOTDIR").or_else(|| {
        let packaged = PathBuf::from(PACKAGED_ROOT);
        packaged.exists().then_some(packaged)
    })
}

/// A file of Retrobox's shared tree, as layered as the rest of its
/// configuration: `~/.config/retrobox/<path>`, else `/etc/retrobox/<path>`,
/// else the install's `share/<path>`.
pub fn layered_file(path: &str) -> Option<PathBuf> {
    config_dirs()
        .into_iter()
        .rev()
        .chain(root_dir().map(|root| root.join("share")))
        .map(|dir| dir.join(path))
        .find(|candidate| candidate.is_file())
}

/// The component directories Retrobox exported (`RETROBOX_COMPONENTS_DIR`,
/// `:`-separated): where the components installed from their tarball are.
fn components_dirs() -> Vec<PathBuf> {
    env::var_os("RETROBOX_COMPONENTS_DIR")
        .map(|dirs| {
            env::split_paths(&dirs)
                .filter(|dir| dir.is_absolute())
                .collect()
        })
        .unwrap_or_default()
}

/// A component's root: the one installed from its tarball (in one of the
/// component directories), else the one its package installed
/// (`$XDG_DATA_DIRS/retrobox/components/<name>`).
pub fn component_root(name: &str) -> Option<PathBuf> {
    let data_dirs = env::var_os("XDG_DATA_DIRS")
        .filter(|dirs| !dirs.is_empty())
        .unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    components_dirs()
        .into_iter()
        .chain(env::split_paths(&data_dirs).map(|dir| dir.join("retrobox").join("components")))
        .map(|dir| dir.join(name))
        .find(|root| root.join("component.ini").is_file())
}

/// EmulationStation's directory (its `resources/` are the overlay's
/// fallback icons, font and keyboard): `RETROBOX_FRONTEND_DIR`, else the
/// `emulationstation` component's, else the install's `frontend/`.
pub fn frontend_dir() -> PathBuf {
    env_path("RETROBOX_FRONTEND_DIR")
        .or_else(|| component_root("emulationstation"))
        .or_else(|| root_dir().map(|root| root.join("frontend")))
        .unwrap_or_else(|| PathBuf::from(PACKAGED_ROOT).join("frontend"))
}

/// A file of EmulationStation's `resources/`.
pub fn frontend_resource(path: &str) -> PathBuf {
    frontend_dir().join("resources").join(path)
}

/// A Retrobox command: from the install's `bin/` (`RETROBOX_ROOTDIR`, else
/// the packages' `/opt/retrobox`), else from a component installed from its
/// tarball, else from `$PATH`.
pub fn retrobox_command(name: &str) -> PathBuf {
    env_path("RETROBOX_ROOTDIR")
        .into_iter()
        .chain(std::iter::once(PathBuf::from(PACKAGED_ROOT)))
        .map(|root| root.join("bin").join(name))
        .chain(
            components_dirs()
                .into_iter()
                .filter_map(|dir| std::fs::read_dir(dir).ok())
                .flatten()
                .flatten()
                .map(|entry| entry.path().join("bin").join(name)),
        )
        .find(|path| path.is_file())
        .unwrap_or_else(|| PathBuf::from(name))
}
