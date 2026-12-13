//! What Settings reads from the computer (Milestone 14): your name, the
//! hardware for About, Wi-Fi, VPN and Bluetooth lists, time zones, languages
//! and keyboard layouts. The reading rules are small functions with tests;
//! the programs they read from are Debian's own (nmcli, bluetoothctl,
//! timedatectl, localectl).

use meridian_config::words::{t, tf, word};
use meridian_shell::dates;

/// Runs a program and returns what it printed, or its complaint.
/// How long a system tool may take before Settings stops waiting.
const RUN_LIMIT: std::time::Duration = std::time::Duration::from_secs(5);

pub async fn run(program: &str, args: &[&str]) -> Result<String, String> {
    // A time limit: without a Bluetooth adapter, `bluetoothctl` waits
    // forever for a service that never starts, and the whole page would
    // wait with it (found in Milestone 17's tests).
    let child = tokio::process::Command::new(program)
        .args(args)
        .kill_on_drop(true)
        .output();
    let out = tokio::time::timeout(RUN_LIMIT, child)
        .await
        .map_err(|_| format!("{program}: no answer"))?
        .map_err(|e| format!("{program}: {e}"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

// ------------------------------------------------------------ account

/// The account name of the person running Settings.
pub fn user_name() -> String {
    std::env::var("USER").unwrap_or_default()
}

/// The display name from /etc/passwd's comment field ("Ana Lopez,,,"
/// keeps only "Ana Lopez"). Empty when not set.
pub fn real_name_in(passwd: &str, user: &str) -> String {
    passwd
        .lines()
        .find_map(|line| {
            let mut f = line.split(':');
            (f.next()? == user).then(|| f.nth(3).unwrap_or_default())
        })
        .unwrap_or_default()
        .split(',')
        .next()
        .unwrap_or_default()
        .to_string()
}

pub fn real_name(user: &str) -> String {
    real_name_in(
        &std::fs::read_to_string("/etc/passwd").unwrap_or_default(),
        user,
    )
}

// ------------------------------------------------------------ About

#[derive(Debug, Clone, Default, PartialEq)]
pub struct About {
    pub system: String,
    pub version: String,
    pub computer: String,
    pub processor: String,
    pub memory: String,
    pub disk: String,
    /// The graphics cards and their drivers, in words (D68).
    pub graphics: String,
    /// NVIDIA's driver: "" (no NVIDIA card), "offer", "installed",
    /// "managed" (the organization decides) or "live" (Try Amana).
    pub nvidia: String,
}

const DAEMON: &str = "org.meridian.Daemon";
const DRIVERS_PATH: &str = "/org/meridian/Drivers";
const DRIVERS_IFACE: &str = "org.meridian.Drivers1";

/// The graphics cards and what may be done about NVIDIA's driver.
async fn graphics() -> (String, String) {
    let asked = async {
        let conn = zbus::Connection::system().await?;
        let reply = conn
            .call_method(
                Some(DAEMON),
                DRIVERS_PATH,
                Some(DRIVERS_IFACE),
                t("Graphics"),
                &(),
            )
            .await?;
        reply.body().deserialize::<(String, String)>()
    };
    tokio::time::timeout(std::time::Duration::from_secs(3), asked)
        .await
        .ok()
        .and_then(Result::ok)
        .unwrap_or_else(|| (t("Unknown").into(), String::new()))
}

/// Installs NVIDIA's driver (D68). Answers the one-time code for the key
/// approval at the next restart ("" when none is needed), or why not.
pub async fn install_nvidia() -> Result<String, String> {
    let conn = zbus::Connection::system()
        .await
        .map_err(|e| e.to_string())?;
    let reply = conn
        .call_method(
            Some(DAEMON),
            DRIVERS_PATH,
            Some(DRIVERS_IFACE),
            "InstallNvidia",
            &(),
        )
        .await
        .map_err(|e| match e {
            zbus::Error::MethodError(name, Some(detail), _) => {
                if name.as_str().contains("NotAuthorized") || detail.contains("Not authorized") {
                    t("Nothing was changed: the administrator password was not given.").into()
                } else {
                    detail
                }
            }
            other => other.to_string(),
        })?;
    reply
        .body()
        .deserialize::<String>()
        .map_err(|e| e.to_string())
}

/// A value from /etc/os-release's text (`NAME="Meridian"`).
pub fn os_release_value(text: &str, key: &str) -> Option<String> {
    text.lines().find_map(|l| {
        let (k, v) = l.split_once('=')?;
        (k.trim() == key).then(|| v.trim().trim_matches('"').to_string())
    })
}

/// The processor's name from /proc/cpuinfo, and how many threads.
pub fn processor_in(cpuinfo: &str) -> String {
    let name = cpuinfo
        .lines()
        .find_map(|l| {
            let (k, v) = l.split_once(':')?;
            (k.trim() == "model name").then(|| v.trim().to_string())
        })
        .unwrap_or_else(|| t("Unknown").into());
    let threads = cpuinfo
        .lines()
        .filter(|l| l.starts_with("processor"))
        .count();
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    if threads > 1 {
        tf(
            "{name} ({threads} threads)",
            &[("name", &name), ("threads", &threads)],
        )
    } else {
        name
    }
}

/// Bytes as people read them: "7.8 GB", "512 MB".
pub fn size_text(bytes: u64) -> String {
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.1} GB", b / GB)
    } else {
        format!("{} MB", bytes / (1024 * 1024))
    }
}

/// MemTotal from /proc/meminfo, in bytes.
pub fn memory_in(meminfo: &str) -> Option<u64> {
    meminfo.lines().find_map(|l| {
        let rest = l.strip_prefix("MemTotal:")?;
        let kb: u64 = rest.split_whitespace().next()?.parse().ok()?;
        Some(kb * 1024)
    })
}

/// `df -B1 --output=size,avail /` output: total and free bytes.
pub fn disk_in(df: &str) -> Option<(u64, u64)> {
    let line = df.lines().nth(1)?;
    let mut n = line.split_whitespace().map(|w| w.parse::<u64>().ok());
    Some((n.next()??, n.next()??))
}

pub async fn about() -> About {
    let os = std::fs::read_to_string("/etc/os-release").unwrap_or_default();
    let read = |p: &str| std::fs::read_to_string(p).unwrap_or_default();
    let (graphics, nvidia) = graphics().await;
    let disk = run("df", &["-B1", "--output=size,avail", "/"])
        .await
        .ok()
        .and_then(|t| disk_in(&t))
        .map(|(size, free)| {
            tf(
                "{v1} ({v2} free)",
                &[("v1", &(size_text(size))), ("v2", &(size_text(free)))],
            )
        })
        .unwrap_or_else(|| t("Unknown").into());
    About {
        system: meridian_shell::style::os_name(),
        version: os_release_value(&os, "VERSION")
            .or_else(|| os_release_value(&os, "VERSION_ID"))
            .unwrap_or_else(|| match os_release_value(&os, "VERSION_CODENAME") {
                Some(base) => tf("Prototype, based on Debian {base}", &[("base", &base)]),
                None => t("Prototype").into(),
            }),
        computer: read("/etc/hostname").trim().to_string(),
        processor: processor_in(&read("/proc/cpuinfo")),
        memory: memory_in(&read("/proc/meminfo"))
            .map(size_text)
            .unwrap_or_else(|| t("Unknown").into()),
        disk,
        graphics,
        nvidia,
    }
}

/// What identifies this computer if it is lost or stolen (Security →
/// Lost device): its name, model and network card addresses.
pub fn lost_device_details(about: &About) -> String {
    let read = |p: &str| {
        std::fs::read_to_string(p)
            .unwrap_or_default()
            .trim()
            .to_string()
    };
    let model = [
        read("/sys/class/dmi/id/sys_vendor"),
        read("/sys/class/dmi/id/product_name"),
    ]
    .join(" ")
    .trim()
    .to_string();
    let mut lines = vec![
        tf("Computer name: {v1}", &[("v1", &about.computer)]),
        tf(
            "Model: {v1}",
            &[(
                "v1",
                &(if model.is_empty() {
                    t("Unknown")
                } else {
                    &model
                }),
            )],
        ),
    ];
    let mut cards: Vec<(String, String)> = std::fs::read_dir("/sys/class/net")
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let address = read(&format!("/sys/class/net/{name}/address"));
            (name != "lo" && !address.is_empty() && address != "00:00:00:00:00:00")
                .then_some((name, address))
        })
        .collect();
    cards.sort();
    for (name, address) in cards {
        lines.push(tf(
            "Network card {name}: {address}",
            &[("name", &name), ("address", &address)],
        ));
    }
    lines.join("\n")
}

// ------------------------------------------------------------ network

/// nmcli's terse `NAME,TYPE` connection list: saved Wi-Fi networks and
/// VPNs (WireGuard included).
pub fn saved_connections(text: &str) -> (Vec<String>, Vec<String>) {
    let mut wifi = Vec::new();
    let mut vpn = Vec::new();
    for line in text.lines() {
        let fields = meridian_shell::status::radios::split_terse(line);
        let (Some(name), Some(kind)) = (fields.first(), fields.get(1)) else {
            continue;
        };
        match kind.as_str() {
            "802-11-wireless" | "wifi" => wifi.push(name.clone()),
            "vpn" | "wireguard" => vpn.push(name.clone()),
            _ => {}
        }
    }
    wifi.sort_by_key(|n| n.to_lowercase());
    vpn.sort_by_key(|n| n.to_lowercase());
    (wifi, vpn)
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Network {
    pub wifi: Vec<String>,
    pub vpn: Vec<String>,
    /// Paired Bluetooth devices: address and name.
    pub bluetooth: Vec<(String, String)>,
}

pub async fn network() -> Network {
    let (wifi, vpn) = run("nmcli", &["-t", "-f", t("NAME,TYPE"), "connection", "show"])
        .await
        .map(|t| saved_connections(&t))
        .unwrap_or_default();
    let bluetooth = run("bluetoothctl", &["devices", t("Paired")])
        .await
        .map(|t| meridian_shell::status::radios::parse_bt_devices(&t))
        .unwrap_or_default();
    Network {
        wifi,
        vpn,
        bluetooth,
    }
}

// ------------------------------------------------------------ time

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Clock {
    pub timezone: String,
    pub automatic: bool,
    pub zones: Vec<String>,
}

/// `timedatectl show` output: `Timezone=Europe/Paris`, `NTP=yes`.
pub fn timedate_in(text: &str) -> (String, bool) {
    let value = |key: &str| {
        text.lines()
            .find_map(|l| l.strip_prefix(key)?.strip_prefix('='))
            .unwrap_or_default()
            .to_string()
    };
    (value("Timezone"), value("NTP") == "yes")
}

pub async fn clock() -> Clock {
    let (timezone, automatic) = run("timedatectl", &["show"])
        .await
        .map(|t| timedate_in(&t))
        .unwrap_or_default();
    let zones = run("timedatectl", &["list-timezones"])
        .await
        .map(|t| t.lines().map(str::to_string).collect())
        .unwrap_or_default();
    Clock {
        timezone,
        automatic,
        zones,
    }
}

/// A moment as people read it: "24 Nov 2026, 14:05" (local time).
pub fn when(secs: u64) -> String {
    const MONTHS: [&str; 12] = [
        word("Jan"),
        word("Feb"),
        word("Mar"),
        word("Apr"),
        word("May"),
        word("Jun"),
        word("Jul"),
        word("Aug"),
        word("Sep"),
        word("Oct"),
        word("Nov"),
        word("Dec"),
    ];
    let (day, minutes) = dates::local(secs, dates::local_offset());
    format!(
        "{} {} {}, {}",
        day.day,
        t(MONTHS[usize::from(day.month.clamp(1, 12) - 1)]),
        day.year,
        meridian_config::clock::time(minutes / 60, minutes % 60)
    )
}

// ------------------------------------------------------------ language

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Language {
    /// LANG and LC_TIME (formats); empty when not set.
    pub language: String,
    pub formats: String,
    /// The installed languages (`localectl list-locales`).
    pub locales: Vec<String>,
    /// Keyboard layouts in use ("us", "fr,de"), and every layout.
    pub layouts: String,
    pub all_layouts: Vec<String>,
}

/// `localectl status` output: the system locale's LANG and LC_TIME, and
/// the X11 layout.
pub fn localectl_in(text: &str) -> (String, String, String) {
    let mut lang = String::new();
    let mut time = String::new();
    let mut layout = String::new();
    for line in text.lines() {
        let line = line.trim();
        let line = line.strip_prefix("System Locale:").unwrap_or(line).trim();
        if let Some(v) = line.strip_prefix("LANG=") {
            lang = v.to_string();
        } else if let Some(v) = line.strip_prefix("LC_TIME=") {
            time = v.to_string();
        } else if let Some(v) = line.strip_prefix("X11 Layout:") {
            layout = v.trim().to_string();
        }
    }
    (lang, time, layout)
}

pub async fn language() -> Language {
    let (language, formats, layouts) = run("localectl", &["status"])
        .await
        .map(|t| localectl_in(&t))
        .unwrap_or_default();
    let list = |t: String| t.lines().map(str::to_string).collect::<Vec<_>>();
    Language {
        language,
        formats,
        locales: run("localectl", &["list-locales"])
            .await
            .map(|t| real_languages(&t))
            .unwrap_or_default(),
        layouts,
        all_layouts: run("localectl", &["list-x11-keymap-layouts"])
            .await
            .map(list)
            .unwrap_or_default(),
    }
}

/// The installed languages, without the technical "C" and "POSIX" ones.
pub fn real_languages(list: &str) -> Vec<String> {
    list.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with("C.") && *l != "C" && *l != "POSIX")
        .map(str::to_string)
        .collect()
}

/// "fr_FR.UTF-8" → "fr_FR" (shown without the encoding).
pub fn locale_label(locale: &str) -> &str {
    locale.split('.').next().unwrap_or(locale)
}

/// Adds or removes a layout in a comma list ("us,fr"). The last one stays.
pub fn toggle_layout(list: &str, layout: &str) -> String {
    let mut items: Vec<&str> = list.split(',').filter(|s| !s.is_empty()).collect();
    if let Some(i) = items.iter().position(|l| *l == layout) {
        if items.len() > 1 {
            items.remove(i);
        }
    } else {
        items.push(layout);
    }
    items.join(",")
}

// ------------------------------------------------------------ forms

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_from_the_account_database() {
        let passwd = "root:x:0:0:root:/root:/bin/bash\nana:x:1000:1000:Ana Lopez,,,:/home/ana:/bin/bash\nlee:x:1001:1001::/home/lee:/bin/bash\n";
        assert_eq!(real_name_in(passwd, "ana"), "Ana Lopez");
        assert_eq!(real_name_in(passwd, "lee"), "");
        assert_eq!(real_name_in(passwd, "nobody"), "");
    }

    #[test]
    fn hardware_for_about() {
        let cpu = "processor\t: 0\nmodel name\t: Intel(R) Core(TM)   i5\nprocessor\t: 1\nmodel name\t: Intel(R) Core(TM)   i5\n";
        assert_eq!(processor_in(cpu), "Intel(R) Core(TM) i5 (2 threads)");
        assert_eq!(
            memory_in("MemTotal:        8048576 kB\n"),
            Some(8_048_576 * 1024)
        );
        assert_eq!(size_text(8_048_576 * 1024), "7.7 GB");
        assert_eq!(size_text(512 * 1024 * 1024), "512 MB");
        assert_eq!(
            disk_in("     1B-blocks        Avail\n 100000000000 40000000000\n"),
            Some((100_000_000_000, 40_000_000_000))
        );
        assert_eq!(
            os_release_value("NAME=\"Meridian\"\nVERSION=\"0.14\"\n", "VERSION"),
            Some("0.14".into())
        );
    }

    #[test]
    fn saved_networks_and_vpns() {
        let (wifi, vpn) = saved_connections(
            "Home:802-11-wireless\nWired connection 1:802-3-ethernet\nWork VPN:vpn\nCafe\\:5G:802-11-wireless\nwg0:wireguard\n",
        );
        assert_eq!(wifi, vec!["Cafe:5G".to_string(), "Home".to_string()]);
        assert_eq!(vpn, vec!["wg0".to_string(), "Work VPN".to_string()]);
    }

    #[test]
    fn time_and_language_readings() {
        assert_eq!(
            timedate_in("Timezone=Europe/Paris\nLocalRTC=no\nNTP=yes\n"),
            ("Europe/Paris".into(), true)
        );
        let status = "System Locale: LANG=en_US.UTF-8\n               LC_TIME=fr_FR.UTF-8\n    VC Keymap: (unset)\n   X11 Layout: us,fr\n";
        assert_eq!(
            localectl_in(status),
            ("en_US.UTF-8".into(), "fr_FR.UTF-8".into(), "us,fr".into())
        );
        assert_eq!(locale_label("fr_FR.UTF-8"), "fr_FR");
        assert_eq!(
            real_languages("C.UTF-8\nen_US.UTF-8\nPOSIX\nfr_FR.UTF-8\n"),
            vec!["en_US.UTF-8".to_string(), "fr_FR.UTF-8".to_string()]
        );
    }

    #[test]
    fn layouts_are_added_and_removed_but_one_stays() {
        assert_eq!(toggle_layout("us", "fr"), "us,fr");
        assert_eq!(toggle_layout("us,fr", "us"), "fr");
        assert_eq!(toggle_layout("fr", "fr"), "fr");
    }
}
