//! `cargo xtask`: the project's build helper, written in Rust instead of
//! shell scripts.
//!
//! * `cargo xtask check`   checks the branding, token and template files.
//! * `cargo xtask render`  writes the live-build configuration to `build/`.
//! * `cargo xtask iso`     builds the ISO (on Debian, as administrator).

mod art;
mod date;
mod iso;
mod render;
mod settings;
mod wallpapers;
mod words;

use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{bail, Context, Result};
use clap::{Parser, Subcommand};
use meridian_config::{Branding, Tokens};

use crate::render::Repo;
use crate::settings::ImageSettings;

#[derive(Parser)]
#[command(about = "Build helper for the operating system image")]
struct Cli {
    #[command(subcommand)]
    command: Task,
}

#[derive(Subcommand)]
enum Task {
    /// Check the branding, design-token and template files for mistakes.
    Check,
    /// Show which of Amana's words each language file still lacks (D101).
    Words {
        /// Also add each missing word to every language file, with an empty
        /// translation for a translator to fill in.
        #[arg(long)]
        add_missing: bool,
    },
    /// Draw the wallpapers into a folder (to look at them).
    Wallpapers {
        /// Folder to write into.
        dir: PathBuf,
    },
    /// Write the live-build configuration without building anything.
    Render {
        /// Folder to build in.
        #[arg(long, default_value = "build")]
        build_dir: PathBuf,
    },
    /// Build the bootable ISO. Needs Debian and administrator rights.
    Iso {
        /// Milestone number, used in the ISO's file name.
        #[arg(long)]
        milestone: u32,
        /// Date for the file name as YYYYMMDD. Defaults to today.
        #[arg(long)]
        date: Option<String>,
        /// Folder to build in (needs about 12 GB free).
        #[arg(long, default_value = "build")]
        build_dir: PathBuf,
        /// Folder the finished ISO is placed in.
        #[arg(long, default_value = "out")]
        out_dir: PathBuf,
        /// Debian package server to download from while building.
        #[arg(long, default_value = "http://deb.debian.org/debian")]
        mirror: String,
        /// Debian security server to download from while building.
        #[arg(long, default_value = "http://security.debian.org/debian-security")]
        security_mirror: String,
        /// Brave's package server to download from while building.
        #[arg(
            long,
            default_value = "https://brave-browser-apt-release.s3.brave.com/"
        )]
        brave_mirror: String,
        /// Use already-built programs from this folder instead of compiling
        /// them (they must have been built on Debian 13).
        #[arg(long)]
        prebuilt: Option<PathBuf>,
        /// Test ISOs only: put a 20-second test song and film clip (from
        /// system/test-media) in every new person's Music and Videos.
        #[arg(long)]
        test_media: bool,
    },
}

/// Everything read from the repository's settings files.
struct Project {
    root: PathBuf,
    branding: Branding,
    tokens: Tokens,
    image: ImageSettings,
}

impl Project {
    fn load() -> Result<Self> {
        // CARGO_MANIFEST_DIR is this crate's folder; the repository root is
        // one level up. XTASK_ROOT overrides it when the program is copied
        // somewhere else (for example into a build container).
        let root = match std::env::var_os("XTASK_ROOT") {
            Some(root) => PathBuf::from(root),
            None => Path::new(env!("CARGO_MANIFEST_DIR"))
                .parent()
                .context("xtask has no parent folder")?
                .to_owned(),
        };
        Ok(Self {
            branding: Branding::load(&root.join("image/branding.toml"))?,
            tokens: Tokens::load(&root.join("theme/tokens.toml"))?,
            image: ImageSettings::load(&root.join("image/image.toml"))?,
            root,
        })
    }

    fn repo(&self) -> Repo<'_> {
        Repo { root: &self.root }
    }
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let project = Project::load()?;

    match cli.command {
        Task::Wallpapers { dir } => wallpapers::write_all(&dir)?,
        Task::Words { add_missing } => {
            if add_missing {
                words::add_missing(&project.root)?;
            }
            words::report(&project.root)?;
        }
        Task::Check => {
            render::check_templates(&project.repo(), &project.branding)?;
            println!(
                "OK: distro name \"{}\" ({}), {} app tile colors, all unique",
                project.branding.name,
                project.branding.slug,
                project.tokens.tiles.len()
            );
        }
        Task::Render { build_dir } => {
            let config = project.root.join(build_dir).join("config");
            render::check_templates(&project.repo(), &project.branding)?;
            render::render(
                &project.repo(),
                &config,
                &project.branding,
                &project.tokens,
                &project.image,
                None,
            )?;
            println!("Wrote {}", config.display());
        }
        Task::Iso {
            milestone,
            date,
            build_dir,
            out_dir,
            mirror,
            security_mirror,
            brave_mirror,
            prebuilt,
            test_media,
        } => {
            let date = match date {
                Some(date) => date::validate(&date)?,
                None => date::today()?,
            };
            iso::check_build_machine(&project.image)?;
            render::check_templates(&project.repo(), &project.branding)?;

            let programs = match prebuilt {
                Some(path) => path,
                None => build_programs(&project.root)?,
            };
            let build_dir = project.root.join(build_dir);
            render::render(
                &project.repo(),
                &build_dir.join("config"),
                &project.branding,
                &project.tokens,
                &project.image,
                Some(&programs),
            )?;
            if test_media {
                render::add_test_media(&project.root, &build_dir.join("config"))?;
            }

            // Brave's repository while building (the finished system uses
            // the official address, from archives/brave.list.binary).
            std::fs::write(
                build_dir.join("config/archives/brave.list.chroot"),
                format!(
                    "deb {} stable main\n",
                    brave_mirror.trim_end_matches('/').to_string() + "/"
                ),
            )?;
            let mirrors = iso::Mirrors {
                debian: mirror,
                security: security_mirror,
            };
            let built = iso::build(&build_dir, &project.branding, &project.image, &mirrors)?;
            let name = iso::iso_file_name(&project.branding, &date, milestone);
            let (path, checksum) = iso::publish(&built, &project.root.join(out_dir), &name)?;
            let size = std::fs::metadata(&path)?.len();
            println!("\nISO ready: {}", path.display());
            println!("Size:      {:.2} GB", size as f64 / 1e9);
            println!("SHA-256:   {checksum}");
        }
    }
    Ok(())
}

/// Compiles Meridian's programs in release mode and returns their folder.
fn build_programs(root: &Path) -> Result<PathBuf> {
    let mut command = Command::new("cargo");
    command.args(["build", "--release"]);
    for package in render::PACKAGES {
        command.args(["--package", package]);
    }
    let status = command
        .current_dir(root)
        .status()
        .context("starting cargo")?;
    if !status.success() {
        bail!("could not compile Meridian's programs");
    }
    Ok(root.join("target/release"))
}
