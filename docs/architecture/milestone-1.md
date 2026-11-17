# Milestone 1 architecture: Foundation

This is the "Architect phase" record for Milestone 1: the types, traits and
errors, and why they look the way they do.

> You approved building before reviewing this page, so I wrote it and went
> straight on to implementation. From Milestone 2 I will stop after this page
> for your review, as the blueprint asks, unless you tell me otherwise.

## What Rust code Milestone 1 needs

Most of Milestone 1 is configuration for Debian's tools. Three small pieces
are Rust:

| Crate | Folder | Job |
| :-- | :-- | :-- |
| `meridian-config` | `crates/config/` | Reads and checks the branding file and the design tokens |
| `xtask` | `xtask/` | Build helper: fills in templates, draws the wallpaper, runs live-build, names the ISO, writes the checksum |
| `live-tools` | `crates/live-tools/` | The "Set up saved changes" helper that runs in live mode |

The blueprint's crates (`comp`, `shell`, `daemon`, …) are added in the
milestones that need them, so there are no empty placeholder crates.

## `meridian-config`

```rust
pub struct Branding { pub name: String, pub slug: String }
impl Branding {
    pub fn load(path: &Path) -> Result<Self, ConfigError>;
    pub fn parse(text: &str) -> Result<Self, ConfigError>;
}

pub struct Color { pub r: u8, pub g: u8, pub b: u8 }
impl Color {
    pub fn hex(self) -> String;
    pub fn luminance(self) -> f64;
    pub fn contrast(self, other: Color) -> f64;   // WCAG ratio, 1.0 to 21.0
    pub fn mix(self, other: Color, amount: f64) -> [f64; 3];
}
impl FromStr for Color { /* "#8F86FF".parse() */ }

pub struct Tokens {
    pub dark: Palette, pub wallpaper: Wallpaper, pub top_bar: TopBar,
    pub window: WindowStyle, pub menu: MenuStyle,
    pub tiles: BTreeMap<String, Color>,
    pub folder: FolderIcon, pub file: FileIcon,
}
impl Tokens {
    pub fn load(path: &Path) -> Result<Self, ConfigError>;
    pub fn validate(&self) -> Result<(), ConfigError>;
}

pub enum ConfigError {
    Read { .. }, Parse { .. }, BadColor(String), BadName(..), BadSlug(String),
    NameIsDesktopName, DuplicateTileColor(..), LowContrast { .. }, BadOpacity(..),
}
```

Design choices:

- **`Branding` is the only type that carries the distro name.** Any code that
  shows the name must be handed a `Branding`, so the name cannot be typed in
  by accident somewhere else.
- **The rules are enforced by the type's loader, not by convention.** Loading
  fails if the name is "Meridian", if two app tiles share a color, or if text
  is too faint. A broken design file stops the build instead of shipping.
- **Owned types (`String`) in public structs**, as the engineering standards
  ask. No lifetimes appear in the public API.
- **One error enum made with `thiserror`**, because this is a library. Each
  variant's message is written for a person to read.
- **No traits yet.** Nothing here has two implementations, and a trait with
  one implementation would only add reading effort. `FromStr`, `Display` and
  `Deserialize` are implemented for `Color` because the standard library and
  `serde` define those.

## `xtask`

```rust
// art.rs
pub struct Image { /* width, height, RGBA pixels */ }
impl Image {
    pub fn radial(width, height, center: Color, edge: Color) -> Self;
    pub fn solid(width, height, color: Color, opacity: u8) -> Self;
    pub fn rounded_square(size, radius: f64, color: Color) -> Self;
    pub fn save(&self, path: &Path) -> Result<()>;
}

// render.rs
pub struct Vars(/* marker -> value */);
impl Vars { pub fn new(&Branding, &Tokens, &ImageSettings) -> Self; pub fn fill(&self, &str) -> String; }
pub fn copy_tree(from: &Path, to: &Path, vars: Option<&Vars>) -> Result<()>;
pub fn render(...) -> Result<()>;
pub fn check_templates(...) -> Result<()>;

// iso.rs
pub fn lb_config_args(&Branding, &ImageSettings, &Mirrors) -> Vec<String>;
pub fn build(...) -> Result<PathBuf>;
pub fn iso_file_name(&Branding, date: &str, milestone: u32) -> String;
pub fn publish(iso: &Path, out_dir: &Path, file_name: &str) -> Result<(PathBuf, String)>;
pub fn sha256_of(path: &Path) -> Result<String>;
```

Design choices:

- **`anyhow` for errors**, because this is an application: errors are shown to
  a person, not matched on by other code.
- **Pictures are generated from the tokens.** The wallpaper cannot drift from
  `theme/tokens.toml` because there is no wallpaper file to forget to update.
- **Pure functions are separated from the ones that run programs**
  (`lb_config_args` versus `build`), so the options can be unit-tested without
  building an ISO.
- **Why Rust and not a shell script:** the blueprint allows shell only for
  live-build hooks. Two short hooks exist (`image/live-build/hooks/`), each a
  few lines.

## `live-tools`

```rust
// plan.rs: calculation only, no side effects
pub struct Disk { pub device: String, pub total_sectors: u64, pub kind: TableKind, pub partitions: Vec<Partition> }
pub enum TableKind { Dos, Gpt }
pub struct Partition { pub number: u32, pub start: u64, pub size: u64 }
pub struct Plan { pub disk: String, pub partition: String, pub number: u32, pub start: u64, pub size: u64 }
pub enum PlanError { NotAUsbStick(String), AlreadySetUp(String), NotEnoughSpace { .. }, TableFull, Unreadable(String) }

pub fn parse_sfdisk(device: &str, total_sectors: u64, json: &str) -> Result<Disk, PlanError>;
pub fn make_plan(disk: &Disk) -> Result<Plan, PlanError>;
pub fn partition_device(disk: &str, number: u32) -> String;
pub fn is_yes(answer: &str) -> bool;
```

Design choices:

- **Decide first, act second.** `make_plan` works out the whole change from
  numbers alone and can be tested with made-up disks, including absurd ones.
  Only `main.rs` touches the real stick, and only after showing the plan and
  receiving a typed `yes`.
- **Arithmetic cannot overflow.** Disk sizes use `saturating_*` operations, so
  nonsense input gives an error instead of a crash or a wrong position.
- **Only empty space is used.** The plan always starts after the end of the
  last existing partition.

## Not Rust, and why

| Thing | Format | Why |
| :-- | :-- | :-- |
| Boot menu | GRUB configuration | Read by the boot loader |
| Boot splash | Plymouth script | Read by the splash program; it is a theme file |
| Installer | Calamares YAML, QML, QSS | Read by Calamares |
| Services | systemd units | Configuration |
| Two build hooks | shell | Required by live-build; allowed by the blueprint |
