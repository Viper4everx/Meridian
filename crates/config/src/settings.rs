//! Settings: defaults, then IT policy, then the person's own choices.
//!
//! Three layers of TOML files (see `docs/it-policy.md`):
//!
//! | Layer    | Folder                        | Layout                          |
//! | :--      | :--                           | :--                             |
//! | Defaults | `/etc/meridian/defaults/`     | one file per section, e.g. `security.toml` |
//! | Policy   | `/etc/meridian/policy/`       | any file name; `[section]` headings |
//! | Personal | `~/.config/meridian/`         | one file per section, like defaults |
//!
//! A setting is named by its section and its key. Keys inside sub-tables are
//! written with dots: section `security`, key `protected_apps.terminal`.
//!
//! The rules (also in `docs/architecture/milestone-3.md`):
//!
//! 1. IT policy wins, then the person's choice, then the default.
//! 2. Policy only counts on organization computers.
//! 3. Every key in a policy file is locked, except *limit* keys, where IT sets
//!    the most that is allowed and people may choose less.
//! 4. System-only sections cannot be set by people.
//! 5. Only keys that exist in the defaults can be set, with the same type.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::Purpose;

/// Sections people cannot set: they configure the system itself (only the
/// system defaults and IT policy may).
pub const SYSTEM_ONLY_SECTIONS: &[&str] = &["audit", "it_shortcuts", "drivers"];

/// Keys where IT sets a maximum rather than a fixed value. For these, 0
/// means "never" (for example never lock), which counts as above any limit.
pub const LIMIT_KEYS: &[(&str, &str)] = &[("security", "lock_screen_timeout_minutes")];

/// Folders the three layers are read from.
#[derive(Debug, Clone)]
pub struct SettingsDirs {
    pub defaults: PathBuf,
    pub policy: PathBuf,
    /// The person's folder; `None` for system services, which have no person.
    pub user: Option<PathBuf>,
}

impl SettingsDirs {
    /// The installed locations. The person's folder follows the XDG rule:
    /// `$XDG_CONFIG_HOME/meridian`, else `~/.config/meridian`.
    pub fn installed(with_user: bool) -> Self {
        let user = with_user.then(user_dir).flatten();
        Self {
            defaults: PathBuf::from("/etc/meridian/defaults"),
            policy: PathBuf::from("/etc/meridian/policy"),
            user,
        }
    }
}

/// The person's settings folder, if a home folder is known.
pub fn user_dir() -> Option<PathBuf> {
    if let Some(config) = std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(config).join("meridian"));
    }
    std::env::var_os("HOME")
        .filter(|v| !v.is_empty())
        .map(|home| PathBuf::from(home).join(".config/meridian"))
}

/// Where a setting's value came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Default,
    Policy,
    User,
}

impl Source {
    pub fn as_str(self) -> &'static str {
        match self {
            Source::Default => "default",
            Source::Policy => "policy",
            Source::User => "user",
        }
    }
}

/// A setting's value as everyone should use it.
#[derive(Debug, Clone, PartialEq)]
pub struct Effective {
    pub value: toml::Value,
    pub source: Source,
    /// IT fixed it: show "Managed", refuse changes.
    pub locked: bool,
    /// IT set a maximum (limit keys only).
    pub limit: Option<i64>,
}

/// Why a change was refused. The messages are shown to people as they are.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum SettingsError {
    #[error("this setting is managed by your organization and cannot be changed")]
    Locked { section: String, key: String },
    #[error("your organization allows at most {max} here")]
    AboveLimit {
        section: String,
        key: String,
        max: i64,
    },
    #[error("\"{section}\" settings belong to the system and cannot be changed here")]
    SystemOnly { section: String },
    #[error("there is no setting \"{key}\" in \"{section}\"")]
    UnknownKey { section: String, key: String },
    #[error("\"{key}\" needs {expected}")]
    WrongType {
        section: String,
        key: String,
        expected: &'static str,
    },
    #[error("could not save the setting: {0}")]
    Save(String),
}

/// A problem found while reading the files. Reading never stops for one
/// bad file; the problems are collected so the daemon can log them.
#[derive(Debug, Clone, PartialEq)]
pub struct LoadProblem {
    pub path: PathBuf,
    pub problem: String,
}

/// (section, dotted key) → value
type Flat = BTreeMap<(String, String), toml::Value>;

/// All three layers, read once.
#[derive(Debug, Clone, Default)]
pub struct Layers {
    defaults: Flat,
    policy: Flat,
    user: Flat,
    pub problems: Vec<LoadProblem>,
}

/// Turns `{ protected_apps = { terminal = true } }` into
/// `("protected_apps.terminal", true)`. Arrays stay whole values.
fn flatten(section: &str, table: &toml::Table, prefix: &str, out: &mut Flat) {
    for (name, value) in table {
        let key = if prefix.is_empty() {
            name.clone()
        } else {
            format!("{prefix}.{name}")
        };
        match value {
            toml::Value::Table(inner) => flatten(section, inner, &key, out),
            other => {
                out.insert((section.to_string(), key), other.clone());
            }
        }
    }
}

/// The `.toml` files in a folder, sorted by name. A missing folder is fine.
fn toml_files(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "toml") && p.is_file())
        .collect();
    files.sort();
    files
}

fn read_table(path: &Path, problems: &mut Vec<LoadProblem>) -> Option<toml::Table> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(err) => {
            problems.push(LoadProblem {
                path: path.to_path_buf(),
                problem: err.to_string(),
            });
            return None;
        }
    };
    match text.parse::<toml::Table>() {
        Ok(table) => Some(table),
        Err(err) => {
            problems.push(LoadProblem {
                path: path.to_path_buf(),
                problem: err.to_string(),
            });
            None
        }
    }
}

/// Reads a folder where each file is one section, named after the file.
fn read_section_files(dir: &Path, problems: &mut Vec<LoadProblem>) -> Flat {
    let mut flat = Flat::new();
    for path in toml_files(dir) {
        let Some(section) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        if let Some(table) = read_table(&path, problems) {
            flatten(section, &table, "", &mut flat);
        }
    }
    flat
}

fn is_limit_key(section: &str, key: &str) -> bool {
    LIMIT_KEYS.iter().any(|(s, k)| *s == section && *k == key)
}

/// For limit keys: is `value` more than `max` allows? 0 means "never",
/// which is more than any limit (unless the limit itself is 0).
fn exceeds(value: i64, max: i64) -> bool {
    if max == 0 {
        return false;
    }
    value == 0 || value > max
}

fn type_name(value: &toml::Value) -> &'static str {
    match value {
        toml::Value::String(_) => "text",
        toml::Value::Integer(_) => "a whole number",
        toml::Value::Float(_) => "a number",
        toml::Value::Boolean(_) => "true or false",
        toml::Value::Datetime(_) => "a date",
        toml::Value::Array(_) => "a list",
        toml::Value::Table(_) => "a group of settings",
    }
}

impl Layers {
    /// Reads all layers. On a personal computer policy files are skipped.
    pub fn load(dirs: &SettingsDirs, purpose: Purpose) -> Self {
        let mut problems = Vec::new();
        let defaults = read_section_files(&dirs.defaults, &mut problems);

        let mut policy = Flat::new();
        if purpose.is_organization() {
            for path in toml_files(&dirs.policy) {
                let Some(table) = read_table(&path, &mut problems) else {
                    continue;
                };
                for (section, value) in &table {
                    match value {
                        // Later files overwrite earlier ones key by key.
                        toml::Value::Table(inner) => flatten(section, inner, "", &mut policy),
                        _ => problems.push(LoadProblem {
                            path: path.clone(),
                            problem: format!(
                                "\"{section}\" is outside a [section] heading and was ignored"
                            ),
                        }),
                    }
                }
            }
        }

        let mut user = Flat::new();
        if let Some(dir) = &dirs.user {
            for ((section, key), value) in read_section_files(dir, &mut problems) {
                // People's files cannot set system sections or invent keys.
                if SYSTEM_ONLY_SECTIONS.contains(&section.as_str()) {
                    continue;
                }
                if !defaults.contains_key(&(section.clone(), key.clone())) {
                    continue;
                }
                user.insert((section, key), value);
            }
        }

        Self {
            defaults,
            policy,
            user,
            problems,
        }
    }

    /// Builds layers from tables directly (for tests and tools).
    pub fn from_tables(
        defaults: &[(&str, toml::Table)],
        policy: Option<&toml::Table>,
        user: &[(&str, toml::Table)],
    ) -> Self {
        let mut layers = Self::default();
        for (section, table) in defaults {
            flatten(section, table, "", &mut layers.defaults);
        }
        if let Some(policy) = policy {
            for (section, value) in policy {
                if let toml::Value::Table(inner) = value {
                    flatten(section, inner, "", &mut layers.policy);
                }
            }
        }
        for (section, table) in user {
            flatten(section, table, "", &mut layers.user);
        }
        layers
    }

    /// The value to use for a setting, or `None` if it does not exist.
    pub fn get(&self, section: &str, key: &str) -> Option<Effective> {
        let id = (section.to_string(), key.to_string());
        let default = self.defaults.get(&id);
        let policy = self.policy.get(&id);
        let user = self.user.get(&id);

        if is_limit_key(section, key) {
            if let Some(max) = policy.and_then(toml::Value::as_integer) {
                let chosen = user.or(default).and_then(toml::Value::as_integer);
                let (value, source) = match chosen {
                    Some(v) if !exceeds(v, max) => (
                        v,
                        if user.is_some() {
                            Source::User
                        } else {
                            Source::Default
                        },
                    ),
                    _ => (max, Source::Policy),
                };
                return Some(Effective {
                    value: toml::Value::Integer(value),
                    source,
                    locked: false,
                    limit: Some(max),
                });
            }
        }

        if let Some(value) = policy {
            return Some(Effective {
                value: value.clone(),
                source: Source::Policy,
                locked: true,
                limit: None,
            });
        }
        if let Some(value) = user {
            return Some(Effective {
                value: value.clone(),
                source: Source::User,
                locked: false,
                limit: None,
            });
        }
        default.map(|value| Effective {
            value: value.clone(),
            source: Source::Default,
            locked: false,
            limit: None,
        })
    }

    /// Every setting that exists (from the defaults), in order.
    pub fn keys(&self) -> impl Iterator<Item = (&str, &str)> {
        self.defaults
            .keys()
            .map(|(section, key)| (section.as_str(), key.as_str()))
    }

    /// Would changing this setting to `value` be allowed?
    pub fn check_change(
        &self,
        section: &str,
        key: &str,
        value: &toml::Value,
    ) -> Result<(), SettingsError> {
        if SYSTEM_ONLY_SECTIONS.contains(&section) {
            return Err(SettingsError::SystemOnly {
                section: section.to_string(),
            });
        }
        let id = (section.to_string(), key.to_string());
        let Some(default) = self.defaults.get(&id) else {
            return Err(SettingsError::UnknownKey {
                section: section.to_string(),
                key: key.to_string(),
            });
        };
        if std::mem::discriminant(default) != std::mem::discriminant(value) {
            return Err(SettingsError::WrongType {
                section: section.to_string(),
                key: key.to_string(),
                expected: type_name(default),
            });
        }
        if let Some(policy) = self.policy.get(&id) {
            if is_limit_key(section, key) {
                if let (Some(max), Some(wanted)) = (policy.as_integer(), value.as_integer()) {
                    if exceeds(wanted, max) {
                        return Err(SettingsError::AboveLimit {
                            section: section.to_string(),
                            key: key.to_string(),
                            max,
                        });
                    }
                    return Ok(());
                }
            }
            return Err(SettingsError::Locked {
                section: section.to_string(),
                key: key.to_string(),
            });
        }
        Ok(())
    }
}

/// Reads a person's section file as a table (empty if there is none).
fn read_user_section(dir: &Path, section: &str) -> Result<toml::Table, SettingsError> {
    let path = dir.join(format!("{section}.toml"));
    match std::fs::read_to_string(&path) {
        Ok(text) => text
            .parse::<toml::Table>()
            .map_err(|e| SettingsError::Save(format!("{}: {e}", path.display()))),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(toml::Table::new()),
        Err(err) => Err(SettingsError::Save(err.to_string())),
    }
}

fn write_user_section(dir: &Path, section: &str, table: &toml::Table) -> Result<(), SettingsError> {
    let save = |e: std::io::Error| SettingsError::Save(e.to_string());
    std::fs::create_dir_all(dir).map_err(save)?;
    let path = dir.join(format!("{section}.toml"));
    let temp = dir.join(format!(".{section}.toml.new"));
    let text = toml::to_string(table).map_err(|e| SettingsError::Save(e.to_string()))?;
    std::fs::write(&temp, text).map_err(save)?;
    std::fs::rename(&temp, &path).map_err(save)
}

/// Sets a dotted key inside a table, creating sub-tables as needed.
fn set_dotted(table: &mut toml::Table, key: &str, value: toml::Value) {
    match key.split_once('.') {
        None => {
            table.insert(key.to_string(), value);
        }
        Some((head, rest)) => {
            let entry = table
                .entry(head.to_string())
                .or_insert_with(|| toml::Value::Table(toml::Table::new()));
            if !entry.is_table() {
                *entry = toml::Value::Table(toml::Table::new());
            }
            if let toml::Value::Table(inner) = entry {
                set_dotted(inner, rest, value);
            }
        }
    }
}

/// Removes a dotted key; empty sub-tables left behind are removed too.
fn remove_dotted(table: &mut toml::Table, key: &str) {
    match key.split_once('.') {
        None => {
            table.remove(key);
        }
        Some((head, rest)) => {
            let mut now_empty = false;
            if let Some(toml::Value::Table(inner)) = table.get_mut(head) {
                remove_dotted(inner, rest);
                now_empty = inner.is_empty();
            }
            if now_empty {
                table.remove(head);
            }
        }
    }
}

/// Saves a person's choice in their folder. Call `check_change` first.
/// Saves take turns: each one reads the whole file, changes one value and
/// writes it back, so two at once could lose one of the changes (found when
/// Appearance Studio saved the theme, its wallpaper and the mode together).
static WRITING: std::sync::Mutex<()> = std::sync::Mutex::new(());

pub fn save_user_value(
    dir: &Path,
    section: &str,
    key: &str,
    value: toml::Value,
) -> Result<(), SettingsError> {
    let _turn = WRITING.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut table = read_user_section(dir, section)?;
    set_dotted(&mut table, key, value);
    write_user_section(dir, section, &table)
}

/// Forgets a person's choice, so the default (or policy) applies again.
pub fn remove_user_value(dir: &Path, section: &str, key: &str) -> Result<(), SettingsError> {
    let _turn = WRITING.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut table = read_user_section(dir, section)?;
    remove_dotted(&mut table, key);
    write_user_section(dir, section, &table)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(text: &str) -> toml::Table {
        text.parse().unwrap_or_default()
    }

    fn security_defaults() -> toml::Table {
        table(
            "firewall = true\nlock_screen_timeout_minutes = 5\nusb_storage = \"allow\"\n\
             [protected_apps]\nterminal = false\n",
        )
    }

    fn int(effective: Option<Effective>) -> Option<i64> {
        effective.and_then(|e| e.value.as_integer())
    }

    #[test]
    fn policy_beats_user_beats_default() {
        let policy = table("[security]\nusb_storage = \"block\"\n");
        let user = table("usb_storage = \"read-only\"\nfirewall = false\n");
        let layers = Layers::from_tables(
            &[("security", security_defaults())],
            Some(&policy),
            &[("security", user)],
        );
        let usb = layers.get("security", "usb_storage");
        assert_eq!(usb.as_ref().and_then(|e| e.value.as_str()), Some("block"));
        assert_eq!(
            usb.map(|e| (e.source, e.locked)),
            Some((Source::Policy, true))
        );

        let firewall = layers.get("security", "firewall");
        assert_eq!(
            firewall.map(|e| (e.value, e.source)),
            Some((false.into(), Source::User))
        );

        let terminal = layers.get("security", "protected_apps.terminal");
        assert_eq!(terminal.map(|e| e.source), Some(Source::Default));
    }

    #[test]
    fn locked_keys_refuse_changes_and_free_keys_accept() {
        let policy = table("[security.protected_apps]\nterminal = true\n");
        let layers = Layers::from_tables(&[("security", security_defaults())], Some(&policy), &[]);
        assert!(matches!(
            layers.check_change("security", "protected_apps.terminal", &false.into()),
            Err(SettingsError::Locked { .. })
        ));
        assert_eq!(
            layers.check_change("security", "firewall", &false.into()),
            Ok(())
        );
    }

    #[test]
    fn limit_keys_accept_less_and_refuse_more() {
        let policy = table("[security]\nlock_screen_timeout_minutes = 10\n");
        let user = table("lock_screen_timeout_minutes = 3\n");
        let layers = Layers::from_tables(
            &[("security", security_defaults())],
            Some(&policy),
            &[("security", user)],
        );
        let key = "lock_screen_timeout_minutes";
        let effective = layers.get("security", key);
        assert_eq!(
            effective.as_ref().map(|e| (e.locked, e.limit)),
            Some((false, Some(10)))
        );
        assert_eq!(int(effective), Some(3));
        assert_eq!(layers.check_change("security", key, &8.into()), Ok(()));
        assert!(matches!(
            layers.check_change("security", key, &15.into()),
            Err(SettingsError::AboveLimit { max: 10, .. })
        ));
        // 0 means "never lock", which is above any limit.
        assert!(matches!(
            layers.check_change("security", key, &0.into()),
            Err(SettingsError::AboveLimit { .. })
        ));
    }

    #[test]
    fn a_default_above_the_limit_is_lowered_to_it() {
        let policy = table("[security]\nlock_screen_timeout_minutes = 2\n");
        let layers = Layers::from_tables(&[("security", security_defaults())], Some(&policy), &[]);
        let effective = layers.get("security", "lock_screen_timeout_minutes");
        assert_eq!(effective.as_ref().map(|e| e.source), Some(Source::Policy));
        assert_eq!(int(effective), Some(2));
    }

    #[test]
    fn system_unknown_and_wrong_type_are_refused() {
        let audit = table("server = \"127.0.0.1:5140\"\n");
        let layers = Layers::from_tables(
            &[("security", security_defaults()), ("audit", audit)],
            None,
            &[],
        );
        assert!(matches!(
            layers.check_change("audit", "server", &"evil:1".into()),
            Err(SettingsError::SystemOnly { .. })
        ));
        assert!(matches!(
            layers.check_change("security", "colour", &true.into()),
            Err(SettingsError::UnknownKey { .. })
        ));
        assert!(matches!(
            layers.check_change("security", "firewall", &"off".into()),
            Err(SettingsError::WrongType {
                expected: "true or false",
                ..
            })
        ));
    }

    /// A fresh folder tree for tests that read real files.
    fn tree(name: &str) -> SettingsDirs {
        let root =
            std::env::temp_dir().join(format!("meridian-settings-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let dirs = SettingsDirs {
            defaults: root.join("defaults"),
            policy: root.join("policy"),
            user: Some(root.join("user")),
        };
        for dir in [&dirs.defaults, &dirs.policy] {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(
            dirs.defaults.join("security.toml"),
            "firewall = true\nusb_storage = \"allow\"\n",
        );
        let _ = std::fs::write(dirs.defaults.join("audit.toml"), "retention_days = 1825\n");
        dirs
    }

    #[test]
    fn policy_is_ignored_on_personal_computers() {
        let dirs = tree("personal");
        let _ = std::fs::write(
            dirs.policy.join("10.toml"),
            "[security]\nfirewall = false\n",
        );
        let personal = Layers::load(&dirs, Purpose::Personal);
        let organization = Layers::load(&dirs, Purpose::Organization);
        let firewall = |l: &Layers| l.get("security", "firewall").map(|e| (e.value, e.locked));
        assert_eq!(firewall(&personal), Some((true.into(), false)));
        assert_eq!(firewall(&organization), Some((false.into(), true)));
    }

    #[test]
    fn later_policy_files_win() {
        let dirs = tree("order");
        let _ = std::fs::write(
            dirs.policy.join("10-a.toml"),
            "[security]\nusb_storage = \"block\"\n",
        );
        let _ = std::fs::write(
            dirs.policy.join("20-b.toml"),
            "[security]\nusb_storage = \"read-only\"\n",
        );
        let layers = Layers::load(&dirs, Purpose::Organization);
        let usb = layers.get("security", "usb_storage");
        assert_eq!(
            usb.and_then(|e| e.value.as_str().map(String::from)),
            Some("read-only".into())
        );
    }

    #[test]
    fn a_broken_file_is_reported_and_the_rest_still_loads() {
        let dirs = tree("broken");
        let _ = std::fs::write(dirs.policy.join("10.toml"), "[security\nfirewall = ");
        let layers = Layers::load(&dirs, Purpose::Organization);
        assert_eq!(layers.problems.len(), 1);
        assert!(layers.get("security", "firewall").is_some());
    }

    #[test]
    fn people_cannot_set_system_sections_or_new_keys_through_files() {
        let dirs = tree("userfiles");
        let user = dirs.user.clone().unwrap_or_default();
        let _ = std::fs::create_dir_all(&user);
        let _ = std::fs::write(user.join("audit.toml"), "retention_days = 1\n");
        let _ = std::fs::write(
            user.join("security.toml"),
            "made_up = 1\nfirewall = false\n",
        );
        let layers = Layers::load(&dirs, Purpose::Personal);
        assert_eq!(
            layers.get("audit", "retention_days").map(|e| e.source),
            Some(Source::Default)
        );
        assert!(layers.get("security", "made_up").is_none());
        assert_eq!(
            layers.get("security", "firewall").map(|e| e.source),
            Some(Source::User)
        );
    }

    #[test]
    fn saves_at_the_same_time_are_all_kept() {
        let dir = std::env::temp_dir().join(format!("settings-race-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let threads: Vec<_> = (0..16)
            .map(|i| {
                let dir = dir.clone();
                std::thread::spawn(move || {
                    save_user_value(&dir, "appearance", &format!("k{i}"), i.into())
                })
            })
            .collect();
        for t in threads {
            assert!(t.join().is_ok_and(|r| r.is_ok()));
        }
        let table = read_user_section(&dir, "appearance").unwrap_or_default();
        assert_eq!(table.len(), 16);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn saved_choices_read_back_and_can_be_removed() {
        let dirs = tree("save");
        let user = dirs.user.clone().unwrap_or_default();
        assert_eq!(
            save_user_value(&user, "security", "firewall", false.into()),
            Ok(())
        );
        assert_eq!(
            save_user_value(&user, "security", "protected_apps.terminal", true.into()),
            Ok(())
        );
        let text = std::fs::read_to_string(user.join("security.toml")).unwrap_or_default();
        assert!(text.contains("[protected_apps]"), "{text}");
        let layers = Layers::load(&dirs, Purpose::Personal);
        assert_eq!(
            layers.get("security", "firewall").map(|e| e.value),
            Some(false.into())
        );

        assert_eq!(
            remove_user_value(&user, "security", "protected_apps.terminal"),
            Ok(())
        );
        let text = std::fs::read_to_string(user.join("security.toml")).unwrap_or_default();
        assert!(!text.contains("protected_apps"), "{text}");
    }
}
