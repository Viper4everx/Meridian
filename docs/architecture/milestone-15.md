# Milestone 15 architecture: App Center (decision D46)

App Center is our own app store, written in Rust, for **Flathub apps only**.

## Pieces

| Piece | Where | What it does |
| :-- | :-- | :-- |
| Catalogue library | `crates/appcenter` (`meridian-appcenter`) | Reads Flathub's public API (popular, trending, new, categories, search, app details, screenshots); turns an app's permissions into plain words; reads what is installed and what has updates from the `flatpak` program. Tested with saved samples. |
| Install service | system part of `meridian-daemon`, `org.meridian.Apps1` | Installs, removes and updates apps **for the whole computer**, as root, with the `flatpak` program; reports progress; decides who may (below); records each change in the audit log. |
| App Center | `meridian-app-center` (apps crate) | The window: Discover, Categories, Search, an app page, Installed, Updates. |
| Update notice | user part of `meridian-daemon` | A few minutes after sign-in and then every 6 hours, asks for updates; if any, a quiet notification card "Updates are available for N apps" that opens App Center on Updates. |
| Image | `image/live-build` | The `flatpak` package; the Flathub remote added at first start (from a `.flatpakrepo` file shipped on the image, so no network is needed for that). Installed apps' menu entries and icons are found through `/var/lib/flatpak/exports`. |

## Who may install, remove and update

- **Personal computer:** the person signed in at the computer (active
  local session), without a password.
- **Organization computer:** the administrator password (polkit action
  `org.meridian.apps.manage`, `auth_admin_keep`); every install, removal
  and update is an audit record (`AppInstalled`, `AppRemoved`,
  `AppsUpdated`).
- App Center only ever asks the service for Flathub app IDs; the service
  checks the ID's form and always names the `flathub` remote, so nothing
  else can be installed through it.

## The window

- **Discover:** featured (Flathub's trending), popular, new and updated.
- **Categories:** Flathub's main categories (Office, Graphics, Internet,
  Audio & Video, Games, Development, Education, Science, System, Utilities).
- **Search** across Flathub.
- **App page:** icon, name, developer, Verified badge, summary, screenshots,
  description, download and installed size, licence, **permissions in plain
  words** (for example "Can read and change all your files", "Can use the
  microphone", "Can use the internet"), and **Install** / **Open** /
  **Remove** with progress.
- **Installed:** the Flathub apps on this computer, with Remove.
- **Updates:** apps with updates, **Update all** and per-app Update.
- Narrow windows: the tabs become a row of buttons; grids reflow.

## Tests

Reading Flathub's answers (saved samples), permissions to plain words, the
`flatpak` program's lists, app ID checks, who may install on each kind of
computer, the audit records; in the VM: install, open, remove and update a
real Flathub app.
