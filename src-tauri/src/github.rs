//! Catalog + GitHub Releases.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::time::Duration;

pub const CATALOG_URL: &str =
    "https://raw.githubusercontent.com/djfabiobachata/alpha-plugin-manager/main/catalog.json";
pub const MANAGER_REPO: &str = "djfabiobachata/alpha-plugin-manager";
const EMBEDDED_CATALOG: &str = include_str!("../../catalog.json");

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Catalog {
    #[serde(default)]
    pub schema: u32,
    #[serde(default)]
    pub publisher: String,
    pub plugins: Vec<CatalogPlugin>,
    /// Stand-alone apps (installed by their own script). Kept apart from `plugins`
    /// so that manager versions older than 1.2.0 simply ignore them.
    #[serde(default)]
    pub apps: Vec<CatalogPlugin>,
}

impl Catalog {
    /// Plug-ins and apps in one list.
    pub fn merged(mut self) -> Catalog {
        let apps = std::mem::take(&mut self.apps);
        self.plugins.extend(apps);
        self
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogPlugin {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub tagline: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub description: String,
    pub repo: String,
    #[serde(default)]
    pub image: String,
    #[serde(default)]
    pub accent: Option<String>,
    #[serde(default)]
    pub formats: Vec<String>,
    /// Bundle names without extension, used to detect copies installed by hand.
    #[serde(default)]
    pub bundles: Vec<String>,
    /// platform ("macos" / "windows") -> regex matching the release asset name
    #[serde(default)]
    pub assets: HashMap<String, String>,
    /// translations: language -> field -> text (tagline, category, description)
    #[serde(default)]
    pub i18n: HashMap<String, HashMap<String, String>>,
    /// "script": the package carries its own installer (platform -> script file name in `script`)
    #[serde(default)]
    pub install: Option<String>,
    #[serde(default)]
    pub script: HashMap<String, String>,
    /// Where the installed app lives ("~/" = home folder), used to detect it and its version.
    #[serde(default)]
    pub detect: Vec<String>,
}

impl CatalogPlugin {
    pub fn is_script(&self) -> bool {
        self.install.as_deref() == Some("script")
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseInfo {
    pub version: String,
    pub tag: String,
    pub title: String,
    pub notes: String,
    pub published_at: String,
    pub page_url: String,
    pub asset_name: Option<String>,
    pub asset_url: Option<String>,
    pub size: u64,
}

#[derive(Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
}

#[derive(Deserialize)]
struct GhRelease {
    tag_name: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    published_at: Option<String>,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

pub fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .user_agent(concat!("AlphaPluginManager/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(15))
        .build()
        .expect("http client")
}

pub fn embedded_catalog() -> Catalog {
    serde_json::from_str::<Catalog>(EMBEDDED_CATALOG)
        .expect("embedded catalog.json is valid")
        .merged()
}

/// Online catalog (so new plug-ins appear without updating the app), embedded copy as fallback.
pub async fn load_catalog(client: &reqwest::Client) -> (Catalog, bool) {
    let online = async {
        let r = client
            .get(CATALOG_URL)
            .timeout(Duration::from_secs(10))
            .send()
            .await
            .ok()?;
        if !r.status().is_success() {
            return None;
        }
        r.json::<Catalog>().await.ok()
    }
    .await;
    match online {
        Some(c) if !c.plugins.is_empty() => (c.merged(), true),
        _ => (embedded_catalog(), false),
    }
}

pub fn strip_v(tag: &str) -> String {
    // also accepts tags written like "v.2.0.1"
    tag.trim().trim_start_matches(|c| c == 'v' || c == 'V' || c == '.').to_string()
}

/// Latest published release of `repo`, with the asset for this platform chosen by `asset_pattern`.
pub async fn latest_release(
    client: &reqwest::Client,
    repo: &str,
    asset_pattern: Option<&str>,
) -> Result<ReleaseInfo, String> {
    let url = format!("https://api.github.com/repos/{repo}/releases/latest");
    let resp = client
        .get(&url)
        .header("Accept", "application/vnd.github+json")
        .timeout(Duration::from_secs(20))
        .send()
        .await
        .map_err(|e| crate::i18n::tf("gh_connect", &[&e]))?;

    let status = resp.status().as_u16();
    if status == 404 {
        return Err(crate::i18n::t("gh_no_release"));
    }
    if status == 403 || status == 429 {
        return Err(crate::i18n::t("gh_rate"));
    }
    if !(200..300).contains(&status) {
        return Err(crate::i18n::tf("gh_status", &[&status]));
    }
    let rel: GhRelease = resp
        .json()
        .await
        .map_err(|e| crate::i18n::tf("gh_bad_response", &[&e]))?;

    let mut info = ReleaseInfo {
        version: strip_v(&rel.tag_name),
        tag: rel.tag_name.clone(),
        title: rel.name.clone().unwrap_or_else(|| rel.tag_name.clone()),
        notes: rel.body.unwrap_or_default(),
        published_at: rel.published_at.unwrap_or_default(),
        page_url: rel.html_url,
        asset_name: None,
        asset_url: None,
        size: 0,
    };
    if let Some(pat) = asset_pattern {
        let re = regex::Regex::new(pat).map_err(|e| crate::i18n::tf("bad_pattern", &[&e]))?;
        if let Some(a) = rel.assets.iter().find(|a| re.is_match(&a.name)) {
            info.asset_name = Some(a.name.clone());
            info.asset_url = Some(a.browser_download_url.clone());
            info.size = a.size;
        }
    }
    Ok(info)
}

/// Compares dotted versions numerically ("1.10.0" > "1.9.2"). Missing parts count as 0.
pub fn cmp_versions(a: &str, b: &str) -> std::cmp::Ordering {
    let parse = |s: &str| -> Vec<u64> {
        strip_v(s)
            .split(|c: char| c == '.' || c == '-' || c == '+')
            .map(|p| p.chars().take_while(|c| c.is_ascii_digit()).collect::<String>())
            .map(|p| p.parse::<u64>().unwrap_or(0))
            .collect()
    };
    let (va, vb) = (parse(a), parse(b));
    let n = va.len().max(vb.len());
    for i in 0..n {
        let x = va.get(i).copied().unwrap_or(0);
        let y = vb.get(i).copied().unwrap_or(0);
        match x.cmp(&y) {
            std::cmp::Ordering::Equal => continue,
            o => return o,
        }
    }
    std::cmp::Ordering::Equal
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cmp::Ordering::*;

    #[test]
    fn versions() {
        assert_eq!(cmp_versions("v1.2.0", "1.1.9"), Greater);
        assert_eq!(cmp_versions("1.10.0", "1.9.0"), Greater);
        assert_eq!(cmp_versions("1.1", "1.1.0"), Equal);
        assert_eq!(cmp_versions("1.0.0", "v1.0.1"), Less);
        assert_eq!(strip_v("v.2.0.1"), "2.0.1");
        assert_eq!(cmp_versions("v.2.0.1", "2.0.0"), Greater);
    }

    #[test]
    fn embedded_catalog_parses_and_patterns_match() {
        let c = embedded_catalog();
        assert!(c.plugins.len() >= 12);
        let bud = c.plugins.iter().find(|p| p.id == "alpha-dj-bud").unwrap();
        assert!(bud.is_script() && bud.script.contains_key("macos") && !bud.assets.contains_key("windows"));
        let names = [
            ("alpha-d-nox", "macos", "Alpha-D-NOX-macOS.zip", "Alpha-D-NOX-CLI-macOS.zip"),
            ("alpha-d-nox", "windows", "Alpha-D-NOX-Windows.zip", "Alpha-D-NOX-CLI-Windows.zip"),
            ("alpha-monster", "macos", "AlphaMonster-1.1.0-macOS.zip", "AlphaMonster-1.1.0-macOS.pkg"),
            ("alpha-monster", "windows", "AlphaMonster-1.1.0-Windows.zip", "AlphaMonster-1.1.0-Windows-Setup.exe"),
            ("alpha-d-verx", "macos", "Alpha-D-VERX-macOS.zip", "x"),
            ("alpha-cox", "macos", "Alpha-COX-1.0.1-macOS.zip", "Alpha-COX-1.0.1-macOS.pkg"),
            ("alpha-cox", "windows", "Alpha-COX-1.0.1-Windows.zip", "Alpha-COX-1.0.1-Windows-Setup.exe"),
            ("alpha-eqxtreme", "macos", "Alpha-EQxtreme-1.0.0-macOS.zip", "Alpha-EQxtreme-1.0.0-macOS.pkg"),
            ("alpha-xlim", "macos", "AlphaXLim-1.0.1-macOS.zip", "AlphaXLim-1.0.1-macOS.pkg"),
            ("alpha-xlim", "windows", "AlphaXLim-1.0.1-Windows.zip", "AlphaXLim-1.0.1-Windows-Setup.exe"),
            ("alpha-xclip", "macos", "Alpha-XClip-v1.0.0-macOS.zip", "Alpha-XClip-v1.0.0-macOS.pkg"),
            ("alpha-xclip", "windows", "Alpha-XClip-v1.0.0-Windows.zip", "Alpha-XClip-v1.0.0-Windows-Setup.exe"),
            ("alpha-caribe", "macos", "Alpha-Caribe-v1.0.0-macOS.zip", "Alpha-Caribe-v1.0.0-macOS.pkg"),
            ("alpha-caribe", "windows", "Alpha-Caribe-v1.0.0-Windows.zip", "Alpha-Caribe-v1.0.0-Windows-Setup.exe"),
            ("alpha-synthox", "macos", "Alpha-Synthox-1.0.0-macOS.zip", "Alpha-Synthox-1.0.0-macOS.pkg"),
            ("alpha-synthox", "windows", "Alpha-Synthox-1.0.0-Windows.zip", "Alpha-Synthox-1.0.0-Windows-Setup.exe"),
            ("alpha-bass8", "macos", "Alpha-Bass8-v1.0.0-macOS.zip", "Alpha-Bass8-v1.0.0-macOS.pkg"),
            ("alpha-bass8", "windows", "Alpha-Bass8-v1.0.0-Windows.zip", "Alpha-Bass8-v1.0.0-Windows-Setup.exe"),
            ("alpha-perx", "macos", "Alpha-PerX-v1.0.0-macOS.zip", "Alpha-PerX-v1.0.0-macOS.pkg"),
            ("alpha-perx", "windows", "Alpha-PerX-v1.0.0-Windows.zip", "Alpha-PerX-v1.0.0-Windows-Setup.exe"),
            ("alpha-dj-bud", "macos", "Alpha-DJ-Bud-v2.0.1.zip", "Alpha-DJ-Bud-v2.0.1.tar.gz"),
            ("alpha-eqxtreme", "windows", "Alpha-EQxtreme-1.0.0-Windows.zip", "Alpha-EQxtreme-1.0.0-Windows-Setup.exe"),
        ];
        for (id, plat, good, bad) in names {
            let p = c.plugins.iter().find(|p| p.id == id).unwrap();
            let re = regex::Regex::new(&p.assets[plat]).unwrap();
            assert!(re.is_match(good), "{id} {plat} should match {good}");
            assert!(!re.is_match(bad), "{id} {plat} must not match {bad}");
        }
    }
}
