//! Unpacking a release zip, finding the plug-in bundles inside and copying them
//! to the system folders with administrator rights (one password / UAC prompt).

use crate::paths;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;
#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct InstalledInfo {
    pub version: String,
    #[serde(default)]
    pub installed_at: u64,
    #[serde(default)]
    pub paths: Vec<String>,
    /// false = found on disk but not installed by the manager
    #[serde(default)]
    pub managed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct InstalledState {
    #[serde(default)]
    pub plugins: BTreeMap<String, InstalledInfo>,
}

fn state_file() -> PathBuf {
    paths::data_dir().join("installed.json")
}

pub fn load_state() -> InstalledState {
    fs::read_to_string(state_file())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_state(st: &InstalledState) -> Result<(), String> {
    fs::create_dir_all(paths::data_dir()).map_err(|e| e.to_string())?;
    let json = serde_json::to_string_pretty(st).map_err(|e| e.to_string())?;
    fs::write(state_file(), json).map_err(|e| crate::i18n::tf("save_state", &[&e]))
}

pub fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

// ---------------------------------------------------------------------------
// Detection of copies installed by hand (old install scripts / .pkg / Setup.exe)

fn read_bundle_version(bundle: &Path) -> Option<String> {
    let plist = bundle.join("Contents").join("Info.plist");
    if let Ok(s) = fs::read_to_string(&plist) {
        let re = regex::Regex::new(r"<key>CFBundleShortVersionString</key>\s*<string>([^<]+)</string>").ok()?;
        if let Some(c) = re.captures(&s) {
            return Some(c[1].trim().to_string());
        }
    }
    let mi = bundle.join("Contents").join("Resources").join("moduleinfo.json");
    if let Ok(s) = fs::read_to_string(&mi) {
        let re = regex::Regex::new(r#""Version"\s*:\s*"([^"]+)""#).ok()?;
        if let Some(c) = re.captures(&s) {
            return Some(c[1].trim().to_string());
        }
    }
    None
}

/// "~/x" -> home/x
pub fn expand_home(p: &str) -> PathBuf {
    match p.strip_prefix("~/") {
        Some(rest) => dirs::home_dir().unwrap_or_default().join(rest),
        None => PathBuf::from(p),
    }
}

/// Plug-in bundles in the plug-in folders, plus the app paths listed in `detect`.
pub fn detect_existing(bundles: &[String], detect: &[String]) -> Option<InstalledInfo> {
    let mut found = Vec::new();
    let mut version: Option<String> = None;
    for d in detect {
        let p = expand_home(d);
        if p.exists() {
            if version.is_none() {
                version = read_bundle_version(&p);
            }
            found.push(p.to_string_lossy().to_string());
        }
    }
    if let Some(mut info) = detect_bundles(bundles) {
        if version.is_none() {
            version = Some(info.version.clone()).filter(|v| !v.is_empty());
        }
        found.append(&mut info.paths);
    }
    if found.is_empty() {
        return None;
    }
    Some(InstalledInfo { version: version.unwrap_or_default(), installed_at: 0, paths: found, managed: false })
}

fn detect_bundles(bundles: &[String]) -> Option<InstalledInfo> {
    let mut dirs = vec![paths::vst3_dir(), paths::clap_dir()];
    if !paths::au_dir().as_os_str().is_empty() {
        dirs.push(paths::au_dir());
    }
    dirs.extend(paths::user_plugin_dirs());

    let mut found = Vec::new();
    let mut version: Option<String> = None;
    for b in bundles {
        for d in &dirs {
            for ext in ["vst3", "component", "clap"] {
                let p = d.join(format!("{b}.{ext}"));
                if p.exists() {
                    if version.is_none() {
                        version = read_bundle_version(&p);
                    }
                    found.push(p.to_string_lossy().to_string());
                }
            }
        }
    }
    if found.is_empty() {
        return None;
    }
    Some(InstalledInfo {
        version: version.unwrap_or_default(),
        installed_at: 0,
        paths: found,
        managed: false,
    })
}

// ---------------------------------------------------------------------------
// Apps that bring their own installer script (e.g. Alpha DJ Bud)

pub fn find_file(dir: &Path, name: &str) -> Option<PathBuf> {
    for e in fs::read_dir(dir).ok()?.flatten() {
        let p = e.path();
        let n = p.file_name()?.to_string_lossy().to_string();
        if n.starts_with("__MACOSX") {
            continue;
        }
        if n == name && p.is_file() {
            return Some(p);
        }
        if p.is_dir() {
            if let Some(f) = find_file(&p, name) {
                return Some(f);
            }
        }
    }
    None
}

/// Runs the package's own installer as the current user (no administrator rights).
pub fn run_script(script: &Path) -> Result<(), String> {
    let dir = script.parent().unwrap_or(Path::new("."));
    #[cfg(target_os = "windows")]
    let out = Command::new("cmd.exe")
        .arg("/C")
        .arg(script)
        .current_dir(dir)
        .creation_flags(CREATE_NO_WINDOW)
        .output();
    #[cfg(not(target_os = "windows"))]
    let out = Command::new("/bin/bash").arg(script).current_dir(dir).output();

    let out = out.map_err(|e| crate::i18n::tf("upd_launch", &[&e]))?;
    if out.status.success() {
        return Ok(());
    }
    let mut text = String::from_utf8_lossy(&out.stderr).to_string();
    if text.trim().is_empty() {
        text = String::from_utf8_lossy(&out.stdout).to_string();
    }
    let tail: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    let tail = tail[tail.len().saturating_sub(3)..].join(" / ");
    Err(crate::i18n::tf("script_failed", &[&tail]))
}

// ---------------------------------------------------------------------------
// Unpacking

pub fn extract_zip(zip_path: &Path, dest: &Path) -> Result<(), String> {
    if dest.exists() {
        let _ = fs::remove_dir_all(dest);
    }
    fs::create_dir_all(dest).map_err(|e| e.to_string())?;

    // On the Mac `ditto` keeps symlinks, permissions and code signatures of the bundles intact.
    #[cfg(target_os = "macos")]
    {
        let out = Command::new("/usr/bin/ditto")
            .arg("-x")
            .arg("-k")
            .arg(zip_path)
            .arg(dest)
            .output()
            .map_err(|e| crate::i18n::tf("archive_damaged", &[&e]))?;
        if !out.status.success() {
            return Err(crate::i18n::tf("archive_damaged", &[&String::from_utf8_lossy(&out.stderr).trim()]));
        }
        return Ok(());
    }

    #[cfg(not(target_os = "macos"))]
    {
        let file = fs::File::open(zip_path).map_err(|e| e.to_string())?;
        let mut archive =
            zip::ZipArchive::new(file).map_err(|e| crate::i18n::tf("archive_damaged", &[&e]))?;
        for i in 0..archive.len() {
            let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
            let raw = entry.name().replace('\\', "/");
            let rel = match safe_relative_path(&raw) {
                Some(p) => p,
                None => continue,
            };
            let out = dest.join(&rel);
            if raw.ends_with('/') {
                fs::create_dir_all(&out).map_err(|e| e.to_string())?;
                continue;
            }
            if let Some(parent) = out.parent() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            let mut f = fs::File::create(&out).map_err(|e| e.to_string())?;
            std::io::copy(&mut entry, &mut f).map_err(|e| e.to_string())?;
        }
        Ok(())
    }
}

/// Rejects absolute paths and `..` so an archive can never write outside its folder.
#[cfg_attr(target_os = "macos", allow(dead_code))]
pub fn safe_relative_path(name: &str) -> Option<PathBuf> {
    let mut out = PathBuf::new();
    for part in name.split('/') {
        match part {
            "" | "." => continue,
            ".." => return None,
            p if p.contains(':') => return None,
            p => out.push(p),
        }
    }
    if out.as_os_str().is_empty() {
        None
    } else {
        Some(out)
    }
}

// ---------------------------------------------------------------------------
// Finding what to install

#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    Vst3,
    Clap,
    Au,
    MacApp,
    WinExe,
}

#[derive(Debug, Clone)]
pub struct Found {
    pub kind: Kind,
    pub path: PathBuf,
}

fn lower_name(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

pub fn scan(dir: &Path, out: &mut Vec<Found>) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    let mut entries: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
    entries.sort();
    for p in entries {
        let name = lower_name(&p);
        if name.starts_with("__macosx") || name.starts_with("._") || name == ".ds_store" {
            continue;
        }
        if name.ends_with(".vst3") {
            out.push(Found { kind: Kind::Vst3, path: p });
        } else if name.ends_with(".clap") {
            out.push(Found { kind: Kind::Clap, path: p });
        } else if name.ends_with(".component") {
            out.push(Found { kind: Kind::Au, path: p });
        } else if name.ends_with(".app") && p.is_dir() {
            out.push(Found { kind: Kind::MacApp, path: p });
        } else if p.is_dir() {
            scan(&p, out);
        } else if name.ends_with(".exe") && !name.contains("setup") && !name.contains("unins") {
            out.push(Found { kind: Kind::WinExe, path: p });
        }
    }
}

/// (source, destination) pairs for everything in the package.
pub fn plan_copies(found: &[Found], plugin_name: &str, install_apps: bool) -> Vec<(PathBuf, PathBuf)> {
    let mut plan: Vec<(PathBuf, PathBuf)> = Vec::new();
    let mut win_app_dirs: Vec<PathBuf> = Vec::new();

    for f in found {
        let fname = match f.path.file_name() {
            Some(n) => n.to_owned(),
            None => continue,
        };
        match f.kind {
            Kind::Vst3 => plan.push((f.path.clone(), paths::vst3_dir().join(&fname))),
            Kind::Clap => plan.push((f.path.clone(), paths::clap_dir().join(&fname))),
            Kind::Au => {
                if cfg!(target_os = "macos") {
                    plan.push((f.path.clone(), paths::au_dir().join(&fname)))
                }
            }
            Kind::MacApp => {
                if install_apps && cfg!(target_os = "macos") {
                    plan.push((f.path.clone(), paths::apps_root().join(&fname)))
                }
            }
            Kind::WinExe => {
                if install_apps && cfg!(target_os = "windows") {
                    if let Some(parent) = f.path.parent() {
                        if !win_app_dirs.iter().any(|d| d == parent) {
                            win_app_dirs.push(parent.to_path_buf());
                        }
                    }
                }
            }
        }
    }

    // Windows stand-alone apps: the .exe files, their DLLs and data folders (e.g. "Models")
    // go to C:\Program Files\Alpha Audio\<Plug-in name>\
    for dir in win_app_dirs {
        let dest_root = paths::apps_root().join(plugin_name);
        if let Ok(rd) = fs::read_dir(&dir) {
            let mut entries: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
            entries.sort();
            for p in entries {
                let name = lower_name(&p);
                let keep = if p.is_dir() {
                    !name.ends_with(".vst3")
                        && !name.ends_with(".clap")
                        && !name.ends_with(".component")
                        && !name.starts_with("__macosx")
                } else {
                    (name.ends_with(".exe") && !name.contains("setup") && !name.contains("unins"))
                        || name.ends_with(".dll")
                };
                if keep {
                    if let Some(n) = p.file_name() {
                        plan.push((p.clone(), dest_root.join(n)));
                    }
                }
            }
        }
    }
    plan
}

// ---------------------------------------------------------------------------
// Privileged copy / delete

#[allow(dead_code)]
pub(crate) fn sh_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

#[allow(dead_code)]
fn ps_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

#[allow(dead_code)]
pub(crate) fn applescript_string(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

/// Runs the copy (`plan`) and delete (`remove`) operations with administrator rights.
pub fn run_privileged(
    plan: &[(PathBuf, PathBuf)],
    remove: &[PathBuf],
    reason: &str,
    work: &Path,
) -> Result<(), String> {
    for r in remove {
        if !paths::is_under_managed_root(r) {
            return Err(crate::i18n::tf("path_not_allowed", &[&r.display()]));
        }
    }
    for (_, d) in plan {
        if !paths::is_under_managed_root(d) {
            return Err(crate::i18n::tf("path_not_allowed", &[&d.display()]));
        }
    }
    fs::create_dir_all(work).map_err(|e| e.to_string())?;

    #[cfg(target_os = "macos")]
    {
        let mut s = String::from("#!/bin/sh\nset -e\n");
        for r in remove {
            s += &format!("rm -rf {}\n", sh_quote(&r.to_string_lossy()));
        }
        for (src, dest) in plan {
            let d = dest.to_string_lossy();
            if let Some(parent) = dest.parent() {
                s += &format!("mkdir -p {}\n", sh_quote(&parent.to_string_lossy()));
            }
            s += &format!("rm -rf {}\n", sh_quote(&d));
            s += &format!("/usr/bin/ditto {} {}\n", sh_quote(&src.to_string_lossy()), sh_quote(&d));
            s += &format!("/usr/bin/xattr -cr {} 2>/dev/null || true\n", sh_quote(&d));
        }
        // refresh the Audio Unit cache so Logic / GarageBand see the new version
        s += "/usr/bin/killall -9 AudioComponentRegistrar 2>/dev/null || true\n";
        s += "exit 0\n";

        let script = work.join("alpha-install.sh");
        fs::write(&script, s).map_err(|e| e.to_string())?;
        let apple = format!(
            "do shell script \"/bin/sh \" & quoted form of {} with prompt {} with administrator privileges",
            applescript_string(&script.to_string_lossy()),
            applescript_string(reason)
        );
        let out = Command::new("/usr/bin/osascript")
            .arg("-e")
            .arg(apple)
            .output()
            .map_err(|e| crate::i18n::tf("cannot_prompt", &[&e]))?;
        let _ = fs::remove_file(&script);
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr).to_string();
            if err.contains("-128") {
                return Err(crate::i18n::t("cancelled_mac"));
            }
            return Err(crate::i18n::tf("copy_failed", &[&err.trim()]));
        }
        return Ok(());
    }

    #[cfg(target_os = "windows")]
    {
        let marker = work.join("alpha-install.result");
        let _ = fs::remove_file(&marker);
        let mut s = String::from("\u{feff}$ErrorActionPreference = 'Stop'\r\n");
        s += &format!("$marker = {}\r\ntry {{\r\n", ps_quote(&marker.to_string_lossy()));
        for r in remove {
            let q = ps_quote(&r.to_string_lossy());
            s += &format!("  if (Test-Path -LiteralPath {q}) {{ Remove-Item -LiteralPath {q} -Recurse -Force }}\r\n");
        }
        for (src, dest) in plan {
            let qd = ps_quote(&dest.to_string_lossy());
            if let Some(parent) = dest.parent() {
                s += &format!(
                    "  New-Item -ItemType Directory -Force -Path {} | Out-Null\r\n",
                    ps_quote(&parent.to_string_lossy())
                );
            }
            s += &format!("  if (Test-Path -LiteralPath {qd}) {{ Remove-Item -LiteralPath {qd} -Recurse -Force }}\r\n");
            s += &format!(
                "  Copy-Item -LiteralPath {} -Destination {qd} -Recurse -Force\r\n",
                ps_quote(&src.to_string_lossy())
            );
        }
        s += "  Set-Content -LiteralPath $marker -Value 'OK'\r\n";
        s += "} catch {\r\n  Set-Content -LiteralPath $marker -Value ('ERR ' + $_.Exception.Message)\r\n  exit 1\r\n}\r\n";

        let script = work.join("alpha-install.ps1");
        fs::write(&script, s).map_err(|e| e.to_string())?;
        let inner = format!(
            "-NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File \"{}\"",
            script.to_string_lossy()
        );
        let launcher = format!(
            "Start-Process -FilePath 'powershell.exe' -Verb RunAs -Wait -WindowStyle Hidden -ArgumentList {}",
            ps_quote(&inner)
        );
        let _ = Command::new("powershell.exe")
            .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &launcher])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| crate::i18n::tf("no_powershell", &[&e]))?;
        let _ = fs::remove_file(&script);
        let result = fs::read_to_string(&marker).unwrap_or_default();
        let _ = fs::remove_file(&marker);
        let result = result.trim_start_matches('\u{feff}').trim();
        if result == "OK" {
            return Ok(());
        }
        if result.is_empty() {
            return Err(crate::i18n::t("cancelled_win"));
        }
        return Err(crate::i18n::tf("copy_failed", &[&result.trim_start_matches("ERR ").trim()]));
    }

    #[allow(unreachable_code)]
    {
        let _ = reason;
        for r in remove {
            let _ = fs::remove_dir_all(r).or_else(|_| fs::remove_file(r));
        }
        for (src, dest) in plan {
            if let Some(parent) = dest.parent() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            copy_recursive(src, dest).map_err(|e| e.to_string())?;
        }
        Ok(())
    }
}

#[allow(dead_code)]
fn copy_recursive(src: &Path, dest: &Path) -> std::io::Result<()> {
    if src.is_dir() {
        fs::create_dir_all(dest)?;
        for e in fs::read_dir(src)? {
            let e = e?;
            copy_recursive(&e.path(), &dest.join(e.file_name()))?;
        }
        Ok(())
    } else {
        fs::copy(src, dest).map(|_| ())
    }
}

/// Copies of the same bundles in the per-user folders (left by older installers).
pub fn user_duplicates(plan: &[(PathBuf, PathBuf)]) -> Vec<PathBuf> {
    let names: HashMap<String, ()> = plan
        .iter()
        .filter_map(|(_, d)| d.file_name().map(|n| (n.to_string_lossy().to_string(), ())))
        .collect();
    let mut v = Vec::new();
    for dir in paths::user_plugin_dirs() {
        for n in names.keys() {
            let p = dir.join(n);
            if p.exists() {
                v.push(p);
            }
        }
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_unsafe_paths() {
        assert!(safe_relative_path("../evil").is_none());
        assert!(safe_relative_path("a/../../evil").is_none());
        assert!(safe_relative_path("C:/Windows/x").is_none());
        assert_eq!(
            safe_relative_path("/Alpha D-NOX/Alpha D-NOX.vst3/Contents/x").unwrap(),
            PathBuf::from("Alpha D-NOX/Alpha D-NOX.vst3/Contents/x")
        );
    }

    #[test]
    fn scans_monster_like_layout() {
        let root = std::env::temp_dir().join(format!("apm-test-{}", now_secs()));
        let _ = fs::remove_dir_all(&root);
        for d in [
            "pkg/VST3/Alpha Monster Master.vst3/Contents/x86_64-win",
            "pkg/Apps/Models",
            "pkg/Mac/Alpha Monster Master.component/Contents",
            "pkg/Mac/Alpha Monster Mix.app/Contents/MacOS",
            "pkg/Mac/Alpha Monster Master.clap/Contents/MacOS",
        ] {
            fs::create_dir_all(root.join(d)).unwrap();
        }
        fs::write(root.join("pkg/Apps/Alpha Monster Mix.exe"), b"x").unwrap();
        fs::write(root.join("pkg/Apps/Alpha Monster Master.exe"), b"x").unwrap();
        fs::write(root.join("pkg/Apps/Models/model.bin"), b"x").unwrap();
        fs::write(root.join("pkg/Apps/AlphaMonster-Setup.exe"), b"x").unwrap();
        fs::write(root.join("pkg/README.md"), b"x").unwrap();

        let mut found = Vec::new();
        scan(&root, &mut found);
        assert_eq!(found.iter().filter(|f| f.kind == Kind::Vst3).count(), 1);
        assert_eq!(found.iter().filter(|f| f.kind == Kind::Au).count(), 1);
        assert_eq!(found.iter().filter(|f| f.kind == Kind::Clap).count(), 1);
        assert_eq!(found.iter().filter(|f| f.kind == Kind::MacApp).count(), 1);
        assert_eq!(found.iter().filter(|f| f.kind == Kind::WinExe).count(), 2);

        let plan = plan_copies(&found, "Alpha Monster", true);
        assert!(plan.iter().any(|(_, d)| d.ends_with("Alpha Monster Master.vst3")));
        assert!(plan.iter().any(|(_, d)| d.starts_with(paths::clap_dir()) && d.ends_with("Alpha Monster Master.clap")));
        if cfg!(target_os = "windows") {
            assert!(plan.iter().any(|(_, d)| d.ends_with("Models")));
            assert!(!plan.iter().any(|(_, d)| d.to_string_lossy().contains("Setup")));
        }
        for (_, d) in &plan {
            assert!(paths::is_under_managed_root(d), "{}", d.display());
        }
        let _ = fs::remove_dir_all(&root);
    }
}
