//! Where things live on disk, per platform.

use std::path::PathBuf;

/// Per-user data of the manager (installed state, settings, profile).
pub fn data_dir() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("Alpha Audio")
        .join("Plugin Manager")
}

/// Licenses are kept in a shared, well known folder so that the plug-ins can read them.
///  macOS:   ~/Library/Application Support/Alpha Audio/Licenses
///  Windows: %APPDATA%\Alpha Audio\Licenses
pub fn licenses_dir() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("Alpha Audio")
        .join("Licenses")
}

pub fn work_dir() -> PathBuf {
    std::env::temp_dir().join("alpha-plugin-manager")
}

// ---------------------------------------------------------------------------
// System-wide install locations (seen by every DAW, including DaVinci Resolve
// and FL Studio). Writing there needs administrator rights.

#[cfg(target_os = "macos")]
pub fn vst3_dir() -> PathBuf {
    PathBuf::from("/Library/Audio/Plug-Ins/VST3")
}
#[cfg(target_os = "macos")]
pub fn au_dir() -> PathBuf {
    PathBuf::from("/Library/Audio/Plug-Ins/Components")
}
#[cfg(target_os = "macos")]
pub fn clap_dir() -> PathBuf {
    PathBuf::from("/Library/Audio/Plug-Ins/CLAP")
}
#[cfg(target_os = "macos")]
pub fn apps_root() -> PathBuf {
    PathBuf::from("/Applications/Alpha Audio")
}

#[cfg(target_os = "windows")]
pub fn vst3_dir() -> PathBuf {
    let common = std::env::var("CommonProgramFiles")
        .unwrap_or_else(|_| "C:\\Program Files\\Common Files".to_string());
    PathBuf::from(common).join("VST3")
}
#[cfg(target_os = "windows")]
pub fn clap_dir() -> PathBuf {
    let common = std::env::var("CommonProgramFiles")
        .unwrap_or_else(|_| "C:\\Program Files\\Common Files".to_string());
    PathBuf::from(common).join("CLAP")
}
#[cfg(target_os = "windows")]
pub fn au_dir() -> PathBuf {
    PathBuf::new()
}
#[cfg(target_os = "windows")]
pub fn apps_root() -> PathBuf {
    let pf = std::env::var("ProgramFiles").unwrap_or_else(|_| "C:\\Program Files".to_string());
    PathBuf::from(pf).join("Alpha Audio")
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub fn vst3_dir() -> PathBuf {
    dirs::home_dir().unwrap_or_default().join(".vst3")
}
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub fn clap_dir() -> PathBuf {
    dirs::home_dir().unwrap_or_default().join(".clap")
}
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub fn au_dir() -> PathBuf {
    PathBuf::new()
}
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub fn apps_root() -> PathBuf {
    dirs::home_dir().unwrap_or_default().join("Alpha Audio")
}

/// Per-user plug-in folders: older installers (e.g. D-VERX) copied there.
/// Copies left there would show up twice in a DAW, so they are removed on install.
pub fn user_plugin_dirs() -> Vec<PathBuf> {
    let mut v = Vec::new();
    #[cfg(target_os = "macos")]
    if let Some(home) = dirs::home_dir() {
        v.push(home.join("Library/Audio/Plug-Ins/VST3"));
        v.push(home.join("Library/Audio/Plug-Ins/Components"));
        v.push(home.join("Library/Audio/Plug-Ins/CLAP"));
    }
    #[cfg(target_os = "windows")]
    if let Some(local) = dirs::data_local_dir() {
        v.push(local.join("Programs").join("Common").join("VST3"));
        v.push(local.join("Programs").join("Common").join("CLAP"));
    }
    v
}

/// Every root the manager is allowed to delete things from.
pub fn managed_roots() -> Vec<PathBuf> {
    let mut v = vec![vst3_dir(), clap_dir(), apps_root()];
    if !au_dir().as_os_str().is_empty() {
        v.push(au_dir());
    }
    v.extend(user_plugin_dirs());
    v
}

pub fn is_under_managed_root(p: &std::path::Path) -> bool {
    managed_roots()
        .iter()
        .any(|root| !root.as_os_str().is_empty() && p.starts_with(root) && p != root.as_path())
}

pub fn platform() -> &'static str {
    if cfg!(target_os = "macos") {
        "macos"
    } else if cfg!(target_os = "windows") {
        "windows"
    } else {
        "other"
    }
}
