//! Self-update of Alpha Plugin Manager.
//!  macOS:   the new .app (from Alpha-Plugin-Manager-macOS.zip) replaces the running bundle,
//!           then the app relaunches itself.
//!  Windows: the downloaded Setup.exe is started and the app quits, so the installer can
//!           replace it (its last page offers to start the new version).

use crate::i18n;
use std::path::{Path, PathBuf};

pub fn asset_pattern() -> Option<&'static str> {
    if cfg!(target_os = "macos") {
        Some(r"(?i)macos\.zip$")
    } else if cfg!(target_os = "windows") {
        Some(r"(?i)setup\.exe$")
    } else {
        None
    }
}

/// The running .app bundle (…/Alpha Plugin Manager.app).
#[allow(dead_code)]
pub fn current_bundle() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let bundle = exe.parent()?.parent()?.parent()?.to_path_buf();
    (bundle.extension()?.to_string_lossy() == "app").then_some(bundle)
}

#[cfg(target_os = "macos")]
fn find_app(dir: &Path) -> Option<PathBuf> {
    for e in std::fs::read_dir(dir).ok()?.flatten() {
        let p = e.path();
        let name = p.file_name()?.to_string_lossy().to_lowercase();
        if name.starts_with("__macosx") {
            continue;
        }
        if name.ends_with(".app") {
            return Some(p);
        }
        if p.is_dir() {
            if let Some(f) = find_app(&p) {
                return Some(f);
            }
        }
    }
    None
}

/// Installs the downloaded update. On success the caller restarts / quits the app.
pub fn apply(package: &Path, version: &str, work: &Path) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        use crate::install::{applescript_string, sh_quote};
        use std::process::Command;

        let bundle = current_bundle().ok_or_else(|| i18n::t("upd_no_bundle"))?;
        let b = bundle.to_string_lossy().to_string();
        if b.starts_with("/Volumes/") || b.contains("/AppTranslocation/") {
            return Err(i18n::t("upd_dmg"));
        }
        let extracted = work.join("update");
        crate::install::extract_zip(package, &extracted)?;
        let new_app = find_app(&extracted).ok_or_else(|| i18n::t("upd_no_bundle"))?;

        let staged = format!("{b}.new");
        let script = format!(
            "#!/bin/sh\nset -e\nrm -rf {s}\n/usr/bin/ditto {n} {s}\nrm -rf {b}\nmv {s} {b}\n/usr/bin/xattr -cr {b} 2>/dev/null || true\n",
            s = sh_quote(&staged),
            n = sh_quote(&new_app.to_string_lossy()),
            b = sh_quote(&b),
        );
        let script_path = work.join("alpha-update.sh");
        std::fs::write(&script_path, script).map_err(|e| e.to_string())?;

        // Most Macs let the user replace apps in /Applications without a password; ask only if needed.
        let plain = Command::new("/bin/sh").arg(&script_path).output();
        let ok = matches!(plain, Ok(ref o) if o.status.success());
        if !ok {
            let apple = format!(
                "do shell script \"/bin/sh \" & quoted form of {} with prompt {} with administrator privileges",
                applescript_string(&script_path.to_string_lossy()),
                applescript_string(&i18n::tf("prompt_update_app", &[&version]))
            );
            let out = Command::new("/usr/bin/osascript")
                .arg("-e")
                .arg(apple)
                .output()
                .map_err(|e| i18n::tf("cannot_prompt", &[&e]))?;
            if !out.status.success() {
                let err = String::from_utf8_lossy(&out.stderr).to_string();
                if err.contains("-128") {
                    return Err(i18n::t("cancelled_mac"));
                }
                return Err(i18n::tf("copy_failed", &[&err.trim()]));
            }
        }
        let _ = std::fs::remove_file(&script_path);
        return Ok(());
    }

    #[cfg(target_os = "windows")]
    {
        let _ = (version, work);
        std::process::Command::new(package)
            .spawn()
            .map_err(|e| i18n::tf("upd_launch", &[&e]))?;
        return Ok(());
    }

    #[allow(unreachable_code)]
    {
        let _ = (package, version, work);
        Err(i18n::t("not_for_system"))
    }
}

/// macOS: start the freshly installed bundle a moment after this process exits.
pub fn relaunch() {
    #[cfg(target_os = "macos")]
    if let Some(b) = current_bundle() {
        let cmd = format!("sleep 1; /usr/bin/open {}", crate::install::sh_quote(&b.to_string_lossy()));
        let _ = std::process::Command::new("/bin/sh").arg("-c").arg(cmd).spawn();
    }
}
