//! Flathub's public website API (<https://flathub.org/api/v2/>): lists of
//! apps, search, one app's details and sizes, icons and screenshots.

use serde::Deserialize;
use serde_json::Value;

use crate::permissions::{plain_words, Permission};
use crate::text;

const API: &str = "https://flathub.org/api/v2";
/// Pictures are only ever fetched from Flathub's own file server.
const MEDIA: &str = "https://dl.flathub.org/";

#[derive(Debug, thiserror::Error)]
pub enum CatalogueError {
    #[error("Flathub can't be reached: {0}")]
    Network(String),
    #[error("Flathub's answer couldn't be read: {0}")]
    Format(String),
    #[error("not a Flathub address")]
    NotFlathub,
}

/// One app in a list or search result.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct AppSummary {
    pub app_id: String,
    pub name: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub developer_name: Option<String>,
    #[serde(default)]
    pub verification_verified: Option<bool>,
    #[serde(default)]
    pub main_categories: Option<Value>,
}

impl AppSummary {
    pub fn verified(&self) -> bool {
        self.verification_verified.unwrap_or(false)
    }
}

#[derive(Deserialize)]
struct Hits {
    hits: Vec<AppSummary>,
}

/// The lists on App Center's Discover page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Collection {
    Trending,
    Popular,
    New,
    Updated,
}

impl Collection {
    fn path(self) -> &'static str {
        match self {
            Collection::Trending => "collection/trending",
            Collection::Popular => "collection/popular",
            Collection::New => "collection/recently-added",
            Collection::Updated => "collection/recently-updated",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Collection::Trending => "Featured",
            Collection::Popular => "Popular",
            Collection::New => "New",
            Collection::Updated => "Recently updated",
        }
    }
}

/// Flathub's main categories: its name for each, and ours.
pub const CATEGORIES: [(&str, &str); 10] = [
    ("office", "Office"),
    ("graphics", "Graphics & Photos"),
    ("network", "Internet"),
    ("audiovideo", "Audio & Video"),
    ("game", "Games"),
    ("development", "Development"),
    ("education", "Education"),
    ("science", "Science"),
    ("system", "System"),
    ("utility", "Utilities"),
];

/// One app's page.
#[derive(Debug, Clone, PartialEq)]
pub struct AppDetails {
    pub app_id: String,
    pub name: String,
    pub summary: String,
    pub developer: String,
    pub verified: bool,
    pub icon: Option<String>,
    pub description: Vec<String>,
    pub screenshots: Vec<String>,
    pub licence: String,
    pub free_licence: bool,
    pub homepage: Option<String>,
    pub version: Option<String>,
    pub download_size: Option<u64>,
    pub installed_size: Option<u64>,
    /// The shared part (runtime) the app needs, and its installed size:
    /// downloaded once and shared by the apps that use it.
    pub runtime: Option<(String, Option<u64>)>,
    pub permissions: Vec<Permission>,
}

impl AppDetails {
    pub fn download_text(&self) -> Option<String> {
        self.download_size.map(text::size)
    }
    pub fn installed_text(&self) -> Option<String> {
        self.installed_size.map(text::size)
    }
}

/// Reads a list or search answer.
pub fn parse_hits(json: &str) -> Result<Vec<AppSummary>, CatalogueError> {
    serde_json::from_str::<Hits>(json)
        .map(|h| h.hits)
        .map_err(|e| CatalogueError::Format(e.to_string()))
}

/// The screenshot closest to 624 pixels wide (sharp in the app page,
/// without downloading the full-size picture).
fn screenshot(shot: &Value) -> Option<String> {
    let sizes = shot.get("sizes")?.as_array()?;
    sizes
        .iter()
        .filter_map(|s| {
            let src = s.get("src")?.as_str()?;
            let w: i64 = s.get("width")?.as_str()?.parse().ok()?;
            Some(((w - 624).abs(), src.to_string()))
        })
        .min_by_key(|(d, _)| *d)
        .map(|(_, src)| src)
}

/// Reads an app's details (`appstream/ID`) and sizes (`summary/ID`).
pub fn parse_details(appstream: &str, summary: Option<&str>) -> Result<AppDetails, CatalogueError> {
    let a: Value =
        serde_json::from_str(appstream).map_err(|e| CatalogueError::Format(e.to_string()))?;
    let s: Value = summary
        .and_then(|t| serde_json::from_str(t).ok())
        .unwrap_or(Value::Null);
    let st = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).map(str::to_string);
    let app_id = st(&a, "id").ok_or_else(|| CatalogueError::Format("no app id".into()))?;
    Ok(AppDetails {
        name: st(&a, "name").unwrap_or_else(|| app_id.clone()),
        summary: st(&a, "summary").unwrap_or_default(),
        developer: st(&a, "developer_name").unwrap_or_default(),
        verified: a
            .get("metadata")
            .and_then(|m| m.get("flathub::verification::verified"))
            .and_then(Value::as_bool)
            .unwrap_or(false),
        icon: st(&a, "icon"),
        description: text::paragraphs(&st(&a, "description").unwrap_or_default()),
        screenshots: a
            .get("screenshots")
            .and_then(Value::as_array)
            .map(|v| v.iter().filter_map(screenshot).collect())
            .unwrap_or_default(),
        licence: st(&a, "project_license").unwrap_or_default(),
        free_licence: a
            .get("is_free_license")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        homepage: a.get("urls").and_then(|u| st(u, "homepage")),
        version: a
            .get("releases")
            .and_then(Value::as_array)
            .and_then(|r| r.first())
            .and_then(|r| st(r, "version")),
        download_size: s.get("download_size").and_then(Value::as_u64),
        installed_size: s.get("installed_size").and_then(Value::as_u64),
        runtime: s.get("metadata").and_then(|m| {
            let name = st(m, "runtimeName").or_else(|| st(m, "runtime"))?;
            Some((name, m.get("runtimeInstalledSize").and_then(Value::as_u64)))
        }),
        permissions: s
            .get("metadata")
            .and_then(|m| m.get("permissions"))
            .map(plain_words)
            .unwrap_or_default(),
        app_id,
    })
}

/// A list entry made from one app's details (`appstream/ID`), for the
/// apps on our own Featured list.
pub fn parse_summary(appstream: &str) -> Result<AppSummary, CatalogueError> {
    let d = parse_details(appstream, None)?;
    Ok(AppSummary {
        app_id: d.app_id,
        name: d.name,
        summary: d.summary,
        icon: d.icon,
        developer_name: Some(d.developer).filter(|s| !s.is_empty()),
        verification_verified: Some(d.verified),
        main_categories: None,
    })
}

// ------------------------------------------------------------ fetching

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .try_proxy_from_env(true)
        .timeout(std::time::Duration::from_secs(30))
        .user_agent("Meridian-App-Center")
        .build()
}

fn get(url: &str) -> Result<String, CatalogueError> {
    agent()
        .get(url)
        .call()
        .map_err(|e| CatalogueError::Network(e.to_string()))?
        .into_string()
        .map_err(|e| CatalogueError::Network(e.to_string()))
}

/// A Discover list (first `count` apps).
pub fn collection(which: Collection, count: u32) -> Result<Vec<AppSummary>, CatalogueError> {
    parse_hits(&get(&format!(
        "{API}/{}?page=1&per_page={count}",
        which.path()
    ))?)
}

/// One category's apps (by Flathub's category name, see [`CATEGORIES`]).
pub fn category(id: &str, page: u32, count: u32) -> Result<Vec<AppSummary>, CatalogueError> {
    if !CATEGORIES.iter().any(|(c, _)| *c == id) {
        return Err(CatalogueError::Format(format!("unknown category {id}")));
    }
    parse_hits(&get(&format!(
        "{API}/collection/category/{id}?page={page}&per_page={count}"
    ))?)
}

/// Search across Flathub.
pub fn search(query: &str) -> Result<Vec<AppSummary>, CatalogueError> {
    let body = serde_json::json!({ "query": query });
    let text = agent()
        .post(&format!("{API}/search"))
        .send_json(body)
        .map_err(|e| CatalogueError::Network(e.to_string()))?
        .into_string()
        .map_err(|e| CatalogueError::Network(e.to_string()))?;
    parse_hits(&text)
}

/// One app as a list entry (our Featured list).
pub fn summary(app_id: &str) -> Result<AppSummary, CatalogueError> {
    if !crate::flatpak::is_app_id(app_id) {
        return Err(CatalogueError::Format(format!("not an app ID: {app_id}")));
    }
    parse_summary(&get(&format!("{API}/appstream/{app_id}"))?)
}

/// One app's page.
pub fn details(app_id: &str) -> Result<AppDetails, CatalogueError> {
    if !crate::flatpak::is_app_id(app_id) {
        return Err(CatalogueError::Format(format!("not an app ID: {app_id}")));
    }
    let appstream = get(&format!("{API}/appstream/{app_id}"))?;
    let summary = get(&format!("{API}/summary/{app_id}")).ok();
    parse_details(&appstream, summary.as_deref())
}

/// An icon or screenshot (Flathub's file server only).
pub fn picture(url: &str) -> Result<Vec<u8>, CatalogueError> {
    if !url.starts_with(MEDIA) {
        return Err(CatalogueError::NotFlathub);
    }
    use std::io::Read;
    let mut bytes = Vec::new();
    Read::read_to_end(
        &mut agent()
            .get(url)
            .call()
            .map_err(|e| CatalogueError::Network(e.to_string()))?
            .into_reader()
            .take(20 * 1024 * 1024),
        &mut bytes,
    )
    .map_err(|e| CatalogueError::Network(e.to_string()))?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    const POPULAR: &str = include_str!("../tests/data/popular.json");
    const APPSTREAM: &str = include_str!("../tests/data/appstream.json");
    const SUMMARY: &str = include_str!("../tests/data/summary.json");

    #[test]
    fn lists_are_read() -> Result<(), CatalogueError> {
        let apps = parse_hits(POPULAR)?;
        assert_eq!(apps.len(), 3);
        assert_eq!(apps[0].app_id, "org.vinegarhq.Sober");
        assert!(apps[0].verified());
        assert!(apps[0]
            .icon
            .as_deref()
            .is_some_and(|i| i.starts_with(MEDIA)));
        Ok(())
    }

    #[test]
    fn an_app_page_is_read() -> Result<(), CatalogueError> {
        let d = parse_details(APPSTREAM, Some(SUMMARY))?;
        assert_eq!(d.app_id, "org.gnome.Calculator");
        assert_eq!(d.name, "Calculator");
        assert!(d.verified);
        assert!(d.description[0].starts_with("Calculator is an application"));
        assert_eq!(d.screenshots.len(), 2);
        // The largest here is 410 wide: the closest to 624.
        assert!(d.screenshots[0].contains("_orig"), "{}", d.screenshots[0]);
        assert_eq!(d.download_text().as_deref(), Some("2.0 MB"));
        assert_eq!(d.installed_text().as_deref(), Some("5.1 MB"));
        assert_eq!(d.permissions[0].text, "Can use the internet");
        assert_eq!(d.version.as_deref(), Some("51.1"));
        assert_eq!(
            d.runtime,
            Some((
                "GNOME Application Platform version 51".to_string(),
                Some(1_118_895_616)
            ))
        );
        Ok(())
    }

    #[test]
    fn a_featured_entry_is_made_from_details() -> Result<(), CatalogueError> {
        let a = parse_summary(APPSTREAM)?;
        assert_eq!(a.app_id, "org.gnome.Calculator");
        assert_eq!(a.name, "Calculator");
        assert!(a.verified());
        assert!(a.icon.is_some());
        Ok(())
    }

    #[test]
    fn details_without_sizes_still_work() -> Result<(), CatalogueError> {
        let d = parse_details(APPSTREAM, None)?;
        assert_eq!(d.download_size, None);
        assert!(d.permissions.is_empty());
        Ok(())
    }

    #[test]
    fn pictures_only_from_flathub() {
        assert!(matches!(
            picture("https://example.com/x.png"),
            Err(CatalogueError::NotFlathub)
        ));
    }
}

/// Against the real Flathub (needs the network): `cargo test -p
/// meridian-appcenter -- --ignored`.
#[cfg(test)]
mod live {
    use super::*;

    #[test]
    #[ignore]
    fn flathub_answers() -> Result<(), CatalogueError> {
        assert!(!collection(Collection::Popular, 5)?.is_empty());
        assert!(search("calculator")?
            .iter()
            .any(|a| a.app_id == "org.gnome.Calculator"));
        let d = details("org.gnome.Calculator")?;
        assert!(d.download_size.is_some());
        let icon = d.icon.as_deref().unwrap_or_default();
        assert!(picture(icon)?.starts_with(b"\x89PNG"));
        Ok(())
    }
}
