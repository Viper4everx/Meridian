//! `live-persistence-setup`: adds a "saved changes" storage area to the USB
//! stick the live system was started from.
//!
//! Debian's live system keeps files, settings and installed programs across
//! restarts if the stick has a partition labelled `persistence` holding a
//! small file named `persistence.conf`. This program creates both, using only
//! the empty space after the system image. Nothing existing is erased.
//!
//! Run it from the live session:  sudo live-persistence-setup

mod plan;

use std::fs;
use std::io::{self, Write};
use std::process::{Command, Stdio};

use anyhow::{bail, Context, Result};

use crate::plan::{is_yes, make_plan, parse_sfdisk, stick_device, Plan, PlanError, TableKind};

/// Where Debian's live system mounts the stick it started from.
const LIVE_MEDIUM: &str = "/run/live/medium";
/// The label Debian's live system looks for.
const LABEL: &str = "persistence";
const MOUNT_POINT: &str = "/run/live-persistence-setup";

fn main() {
    let result = run_setup();
    if let Err(error) = &result {
        // `{:#}` prints the error together with its causes on one line.
        eprintln!("\nCould not set up saved changes: {error:#}");
    }
    // This usually runs in a window that closes when the program ends, so
    // wait until the person has read the result.
    print!("\nPress Enter to close. ");
    let _ = io::stdout().flush();
    let _ = io::stdin().read_line(&mut String::new());
    if result.is_err() {
        std::process::exit(1);
    }
}

fn run_setup() -> Result<()> {
    if run_for_output("id", &["-u"])?.trim() != "0" {
        bail!("this needs administrator rights. Run: sudo live-persistence-setup");
    }

    let disk_device = find_usb_stick()?;
    if let Some(existing) = find_existing(&disk_device)? {
        return Err(PlanError::AlreadySetUp(existing).into());
    }

    let sectors: u64 = fs::read_to_string(format!(
        "/sys/class/block/{}/size",
        disk_device.trim_start_matches("/dev/")
    ))
    .context("reading the stick's size")?
    .trim()
    .parse()
    .context("the stick's size is not a number")?;
    let json = run_for_output("sfdisk", &["--json", &disk_device])?;
    let plan = make_plan(&parse_sfdisk(&disk_device, sectors, &json)?)?;

    let model =
        run_for_output("lsblk", &["-dno", "VENDOR,MODEL", &disk_device]).unwrap_or_default();
    println!(
        "USB stick:    {} ({})",
        disk_device,
        model.split_whitespace().collect::<Vec<_>>().join(" ")
    );
    println!("Total size:   {:.1} GB", sectors as f64 * 512.0 / 1e9);
    println!(
        "New storage:  {:.1} GB, as {}",
        plan.size_mb() as f64 / 1024.0,
        plan.partition
    );
    println!();
    println!("This adds a storage area in the EMPTY space at the end of the USB stick.");
    println!("The system on the stick and the computer's own disk are not touched.");
    println!("Anything you stored in that empty space with another tool would be lost.");
    print!("\nType yes and press Enter to continue, or just press Enter to cancel: ");
    io::stdout().flush()?;
    let mut answer = String::new();
    io::stdin().read_line(&mut answer)?;
    if !is_yes(&answer) {
        println!("Cancelled. Nothing was changed.");
        return Ok(());
    }

    apply(&plan)?;
    println!("\nDone. Restart and choose \"Try with saved changes\" in the boot menu.");
    Ok(())
}

/// Finds the disk the live system started from, for example `/dev/sdb`.
fn find_usb_stick() -> Result<String> {
    let source = run_for_output("findmnt", &["-no", "SOURCE", LIVE_MEDIUM])
        .context("this is not a live session (no live medium is mounted)")?;
    let source = source.trim();
    // `-d` asks about this device only, not the partitions under it.
    let kind = run_for_output("lsblk", &["-dno", "TYPE", source])?;
    let parent = run_for_output("lsblk", &["-dno", "PKNAME", source])?;
    Ok(stick_device(source, &kind, &parent)?)
}

/// Returns the partition already labelled `persistence`, if there is one.
fn find_existing(disk: &str) -> Result<Option<String>> {
    let listing = run_for_output("lsblk", &["-lno", "PATH,LABEL", disk])?;
    Ok(listing.lines().find_map(|line| {
        let mut words = line.split_whitespace();
        match (words.next(), words.next()) {
            (Some(path), Some(label)) if label == LABEL => Some(path.to_owned()),
            _ => None,
        }
    }))
}

/// Carries out the plan: add the partition, format it, write the settings file.
fn apply(plan: &Plan) -> Result<()> {
    println!("Adding the storage area...");
    if plan.kind == TableKind::Gpt {
        // A stick written from an ISO has its partition table's backup copy
        // where the ISO ended, not at the end of the stick. Moving it to the
        // end is what makes the empty space usable.
        run_quiet(
            "sfdisk",
            &[
                "--relocate",
                "gpt-bak-std",
                "--no-reread",
                "--force",
                &plan.disk,
            ],
        )?;
    }
    // sfdisk reads the new partition's description from its input.
    // --no-reread: the stick is in use, so the kernel cannot re-read the whole
    // table; we tell it about just the new partition with partx below.
    let description = format!("start={}, size={}, type=83\n", plan.start, plan.size);
    let mut child = Command::new("sfdisk")
        .args([
            "--append",
            "--no-reread",
            "--no-tell-kernel",
            "--force",
            &plan.disk,
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .context("starting sfdisk")?;
    child
        .stdin
        .take()
        .context("sfdisk has no input")?
        .write_all(description.as_bytes())?;
    if !child.wait()?.success() {
        bail!("sfdisk could not add the partition; the stick was not changed");
    }

    // Tell the running system about the new partition. If sfdisk already
    // managed to, partx reports "already exists", which is fine; what matters
    // is that the partition is there afterwards.
    let _ = run_quiet(
        "partx",
        &["--add", "--nr", &plan.number.to_string(), &plan.disk],
    );
    run("udevadm", &["settle"])?;
    if !std::path::Path::new(&plan.partition).exists() {
        bail!(
            "the storage area was added but {} did not appear; restart and run this again",
            plan.partition
        );
    }

    println!("Preparing it (this can take a minute on slow sticks)...");
    run("mkfs.ext4", &["-q", "-F", "-L", LABEL, &plan.partition])?;

    fs::create_dir_all(MOUNT_POINT)?;
    run("mount", &[&plan.partition, MOUNT_POINT])?;
    // "/ union" tells the live system to keep every change, everywhere.
    let written = fs::write(format!("{MOUNT_POINT}/persistence.conf"), "/ union\n");
    // Always unmount, even if writing failed, then report the first problem.
    let unmounted = run("umount", &[MOUNT_POINT]);
    let _ = fs::remove_dir(MOUNT_POINT);
    written.context("writing persistence.conf")?;
    unmounted
}

/// Runs a program and fails if it reports an error.
fn run(program: &str, args: &[&str]) -> Result<()> {
    let status = Command::new(program)
        .args(args)
        .status()
        .with_context(|| format!("starting {program}"))?;
    if !status.success() {
        bail!("{program} {} failed", args.join(" "));
    }
    Ok(())
}

/// Like [`run`], but hides the program's own messages. sfdisk prints alarming
/// but harmless notes when a stick is in use; we report only real failure.
fn run_quiet(program: &str, args: &[&str]) -> Result<()> {
    let status = Command::new(program)
        .args(args)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .with_context(|| format!("starting {program}"))?;
    if !status.success() {
        bail!("{program} {} failed", args.join(" "));
    }
    Ok(())
}

/// Runs a program and returns what it printed.
fn run_for_output(program: &str, args: &[&str]) -> Result<String> {
    let output = Command::new(program)
        .args(args)
        .stderr(Stdio::inherit())
        .output()
        .with_context(|| format!("starting {program}"))?;
    if !output.status.success() {
        bail!("{program} {} failed", args.join(" "));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}
