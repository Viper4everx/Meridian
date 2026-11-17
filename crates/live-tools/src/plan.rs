//! Working out where the "saved changes" storage area goes on the USB stick.
//!
//! Everything in this file is plain calculation with no side effects, so it
//! can be tested without touching a real disk.

use serde::Deserialize;

/// Things that stop us before anything is changed.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum PlanError {
    #[error(
        "the system was not started from a USB stick ({0}), so saved changes cannot be set up"
    )]
    NotAUsbStick(String),
    #[error("saved changes are already set up on this USB stick ({0})")]
    AlreadySetUp(String),
    #[error(
        "the USB stick has only {free_mb} MB of empty space; at least {needed_mb} MB is needed. \
         Use a larger stick (8 GB or more)"
    )]
    NotEnoughSpace { free_mb: u64, needed_mb: u64 },
    #[error("the USB stick's partition table is full")]
    TableFull,
    #[error("could not understand the disk layout: {0}")]
    Unreadable(String),
}

/// The part of `sfdisk --json` output we use.
///
/// Rust concept: `serde` fills these structs from JSON by matching field
/// names. Fields we do not list are ignored.
#[derive(Debug, Deserialize)]
struct SfdiskOutput {
    partitiontable: PartitionTable,
}

#[derive(Debug, Deserialize)]
struct PartitionTable {
    /// "dos" (the classic kind) or "gpt".
    label: String,
    #[serde(default)]
    partitions: Vec<RawPartition>,
}

#[derive(Debug, Deserialize)]
struct RawPartition {
    node: String,
    start: u64,
    size: u64,
}

/// What we know about the USB stick. All sizes are in 512-byte sectors, the
/// unit Linux uses for disks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Disk {
    /// For example `/dev/sdb`.
    pub device: String,
    pub total_sectors: u64,
    pub kind: TableKind,
    pub partitions: Vec<Partition>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TableKind {
    Dos,
    Gpt,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Partition {
    pub number: u32,
    pub start: u64,
    pub size: u64,
}

/// The change we are about to make.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub disk: String,
    pub kind: TableKind,
    /// The new partition, for example `/dev/sdb3`.
    pub partition: String,
    pub number: u32,
    pub start: u64,
    pub size: u64,
}

impl Plan {
    /// Size of the new area in whole megabytes.
    pub fn size_mb(&self) -> u64 {
        self.size / SECTORS_PER_MB
    }

    /// Where the new area starts, counted in bytes from the start of the stick.
    pub fn offset_bytes(&self) -> u64 {
        self.start.saturating_mul(SECTOR_BYTES)
    }

    /// The line that tells `sfdisk` to add the new partition.
    ///
    /// The type is written as the name `linux`, which sfdisk understands for
    /// both kinds of partition table. The number `83` only works for the
    /// classic kind and is refused on sticks written from our ISO, which use
    /// the newer kind (GPT). Found while testing in the virtual machine.
    pub fn sfdisk_line(&self) -> String {
        format!("start={}, size={}, type=linux\n", self.start, self.size)
    }

    /// Size of the new area in bytes.
    pub fn size_bytes(&self) -> u64 {
        self.size.saturating_mul(SECTOR_BYTES)
    }
}

const SECTORS_PER_MB: u64 = 2048;
const SECTOR_BYTES: u64 = 512;
/// Below this the storage area is too small to be useful.
const MIN_SIZE_MB: u64 = 1024;
/// A GPT keeps a backup copy in the last 33 sectors of the disk.
const GPT_BACKUP_SECTORS: u64 = 34;

/// Reads the JSON printed by `sfdisk --json <device>`.
pub fn parse_sfdisk(device: &str, total_sectors: u64, json: &str) -> Result<Disk, PlanError> {
    let output: SfdiskOutput =
        serde_json::from_str(json).map_err(|error| PlanError::Unreadable(error.to_string()))?;
    let kind = match output.partitiontable.label.as_str() {
        "dos" => TableKind::Dos,
        "gpt" => TableKind::Gpt,
        other => return Err(PlanError::Unreadable(format!("unknown table type {other}"))),
    };
    let partitions = output
        .partitiontable
        .partitions
        .into_iter()
        .map(|raw| {
            let number = partition_number(device, &raw.node).ok_or_else(|| {
                PlanError::Unreadable(format!("unexpected partition name {}", raw.node))
            })?;
            Ok(Partition {
                number,
                start: raw.start,
                size: raw.size,
            })
        })
        .collect::<Result<Vec<_>, PlanError>>()?;
    Ok(Disk {
        device: device.to_owned(),
        total_sectors,
        kind,
        partitions,
    })
}

/// The device name of partition `number` on `disk`.
///
/// Disks whose name ends in a digit (`nvme0n1`, `mmcblk0`) put a `p` before
/// the number; others (`sdb`) do not.
pub fn partition_device(disk: &str, number: u32) -> String {
    if disk.ends_with(|c: char| c.is_ascii_digit()) {
        format!("{disk}p{number}")
    } else {
        format!("{disk}{number}")
    }
}

/// The reverse of [`partition_device`]: `/dev/sdb2` on `/dev/sdb` is 2.
fn partition_number(disk: &str, node: &str) -> Option<u32> {
    let rest = node.strip_prefix(disk)?;
    let digits = if disk.ends_with(|c: char| c.is_ascii_digit()) {
        rest.strip_prefix('p')?
    } else {
        rest
    };
    digits.parse().ok()
}

/// Decides where the new storage area goes: all the empty space after the last
/// existing partition. Nothing that exists is moved or shrunk.
pub fn make_plan(disk: &Disk) -> Result<Plan, PlanError> {
    let end_of_data = disk
        .partitions
        .iter()
        .map(|p| p.start.saturating_add(p.size))
        .max()
        .unwrap_or(0);
    // Start on a whole megabyte, as disk tools expect.
    let start = end_of_data
        .div_ceil(SECTORS_PER_MB)
        .saturating_mul(SECTORS_PER_MB)
        .max(SECTORS_PER_MB);
    let usable_end = match disk.kind {
        TableKind::Dos => disk.total_sectors,
        TableKind::Gpt => disk.total_sectors.saturating_sub(GPT_BACKUP_SECTORS),
    };
    // Round the size down to a whole megabyte too.
    let size = usable_end.saturating_sub(start) / SECTORS_PER_MB * SECTORS_PER_MB;
    let free_mb = size / SECTORS_PER_MB;
    if free_mb < MIN_SIZE_MB {
        return Err(PlanError::NotEnoughSpace {
            free_mb,
            needed_mb: MIN_SIZE_MB,
        });
    }

    let limit = match disk.kind {
        TableKind::Dos => 4,
        TableKind::Gpt => 128,
    };
    let number = (1..=limit)
        .find(|n| disk.partitions.iter().all(|p| p.number != *n))
        .ok_or(PlanError::TableFull)?;

    Ok(Plan {
        disk: disk.device.clone(),
        kind: disk.kind,
        partition: partition_device(&disk.device, number),
        number,
        start,
        size,
    })
}

/// Works out which disk the live system started from.
///
/// `source` is what is mounted as the live medium, `kind` is what `lsblk`
/// calls it ("disk", "part", "rom", "loop"), and `parent` is the disk a
/// partition belongs to. A stick written from an ISO is usually mounted as a
/// whole ("disk"); some tools produce sticks mounted by partition ("part").
pub fn stick_device(source: &str, kind: &str, parent: &str) -> Result<String, PlanError> {
    match (kind.trim(), parent.trim()) {
        ("disk", _) => Ok(source.trim().to_owned()),
        ("part", parent) if !parent.is_empty() => Ok(format!("/dev/{parent}")),
        // "rom" is a DVD or a virtual CD drive; nothing can be added to those.
        _ => Err(PlanError::NotAUsbStick(source.trim().to_owned())),
    }
}

/// True only for a clear "yes". Anything else, including just pressing Enter,
/// means no.
pub fn is_yes(answer: &str) -> bool {
    answer.trim().eq_ignore_ascii_case("yes")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a freshly written ISO looks like on a 16 GB stick.
    const HYBRID_ISO: &str = r#"{
        "partitiontable": {
            "label": "dos", "id": "0x12345678", "device": "/dev/sdb", "unit": "sectors",
            "partitions": [
                {"node": "/dev/sdb1", "start": 64, "size": 3999936, "bootable": true, "type": "83"},
                {"node": "/dev/sdb2", "start": 4000000, "size": 10240, "type": "ef"}
            ]
        }
    }"#;

    const SIXTEEN_GB: u64 = 31_250_000;

    #[test]
    fn plans_the_space_after_the_iso() -> Result<(), PlanError> {
        let disk = parse_sfdisk("/dev/sdb", SIXTEEN_GB, HYBRID_ISO)?;
        assert_eq!(disk.kind, TableKind::Dos);
        assert_eq!(disk.partitions.len(), 2);

        let plan = make_plan(&disk)?;
        assert_eq!(plan.partition, "/dev/sdb3");
        assert_eq!(plan.number, 3);
        // Starts on a megabyte boundary, after everything that exists.
        assert_eq!(plan.start % SECTORS_PER_MB, 0);
        assert!(plan.start >= 4_000_000 + 10_240);
        // Ends inside the disk.
        assert!(plan.start + plan.size <= SIXTEEN_GB);
        assert_eq!(plan.size % SECTORS_PER_MB, 0);
        assert!(plan.size_mb() > 13_000);
        Ok(())
    }

    #[test]
    fn refuses_a_stick_that_is_too_small() -> Result<(), PlanError> {
        // A 2 GB stick holding a 1.9 GB image leaves almost nothing.
        let disk = parse_sfdisk("/dev/sdb", 4_100_000, HYBRID_ISO)?;
        assert!(matches!(
            make_plan(&disk),
            Err(PlanError::NotEnoughSpace {
                needed_mb: 1024,
                ..
            })
        ));
        Ok(())
    }

    #[test]
    fn never_overlaps_even_with_odd_numbers() -> Result<(), PlanError> {
        // Partitions listed out of order, the last one ending mid-megabyte.
        let disk = Disk {
            device: "/dev/sdc".into(),
            total_sectors: 20_000_000,
            kind: TableKind::Dos,
            partitions: vec![
                Partition {
                    number: 2,
                    start: 5_000_001,
                    size: 999,
                },
                Partition {
                    number: 1,
                    start: 0,
                    size: 5_000_000,
                },
            ],
        };
        let plan = make_plan(&disk)?;
        assert!(plan.start >= 5_001_000);
        assert_eq!(plan.number, 3);
        Ok(())
    }

    #[test]
    fn leaves_room_for_the_gpt_backup() -> Result<(), PlanError> {
        let disk = Disk {
            device: "/dev/sdb".into(),
            total_sectors: 10_000_000,
            kind: TableKind::Gpt,
            partitions: vec![Partition {
                number: 1,
                start: 2048,
                size: 4_000_000,
            }],
        };
        let plan = make_plan(&disk)?;
        assert!(plan.start + plan.size <= 10_000_000 - GPT_BACKUP_SECTORS);
        Ok(())
    }

    #[test]
    fn a_full_table_is_reported() {
        let disk = Disk {
            device: "/dev/sdb".into(),
            total_sectors: SIXTEEN_GB,
            kind: TableKind::Dos,
            partitions: (1..=4)
                .map(|number| Partition {
                    number,
                    start: u64::from(number) * 4096,
                    size: 2048,
                })
                .collect(),
        };
        assert_eq!(make_plan(&disk), Err(PlanError::TableFull));
    }

    #[test]
    fn huge_numbers_do_not_overflow() {
        let disk = Disk {
            device: "/dev/sdb".into(),
            total_sectors: u64::MAX,
            kind: TableKind::Dos,
            partitions: vec![Partition {
                number: 1,
                start: u64::MAX - 5,
                size: u64::MAX,
            }],
        };
        // Must return an error, not crash.
        assert!(make_plan(&disk).is_err());
    }

    #[test]
    fn partition_names_follow_linux_rules() {
        assert_eq!(partition_device("/dev/sdb", 3), "/dev/sdb3");
        assert_eq!(partition_device("/dev/nvme0n1", 3), "/dev/nvme0n1p3");
        assert_eq!(partition_device("/dev/mmcblk0", 2), "/dev/mmcblk0p2");
        assert_eq!(partition_number("/dev/sdb", "/dev/sdb12"), Some(12));
        assert_eq!(partition_number("/dev/nvme0n1", "/dev/nvme0n1p2"), Some(2));
        assert_eq!(partition_number("/dev/sdb", "/dev/sdc1"), None);
        assert_eq!(partition_number("/dev/nvme0n1", "/dev/nvme0n12"), None);
    }

    #[test]
    fn finds_the_stick_however_it_is_mounted() {
        assert_eq!(
            stick_device("/dev/sda\n", "disk\n", ""),
            Ok("/dev/sda".to_owned())
        );
        assert_eq!(
            stick_device("/dev/sdb1", "part", "sdb"),
            Ok("/dev/sdb".to_owned())
        );
        assert!(matches!(
            stick_device("/dev/sr0", "rom", ""),
            Err(PlanError::NotAUsbStick(_))
        ));
        assert!(matches!(
            stick_device("/dev/loop0", "loop", ""),
            Err(PlanError::NotAUsbStick(_))
        ));
        assert!(matches!(
            stick_device("/dev/sdb1", "part", ""),
            Err(PlanError::NotAUsbStick(_))
        ));
    }

    /// The layout measured on a stick written from our Milestone 1 ISO.
    #[test]
    fn plans_for_our_own_iso_layout() -> Result<(), PlanError> {
        let json = r#"{"partitiontable": {"label": "gpt", "partitions": [
            {"node": "/dev/sda1", "start": 64, "size": 796},
            {"node": "/dev/sda2", "start": 860, "size": 6656},
            {"node": "/dev/sda3", "start": 7516, "size": 1631816}
        ]}}"#;
        let disk = parse_sfdisk("/dev/sda", 12_582_912, json)?;
        let plan = make_plan(&disk)?;
        assert_eq!(plan.kind, TableKind::Gpt);
        assert_eq!(plan.partition, "/dev/sda4");
        assert_eq!(plan.start, 1_640_448);
        assert_eq!(
            plan.sfdisk_line(),
            format!("start=1640448, size={}, type=linux\n", plan.size)
        );
        // The byte position used to format it, as measured by hand in the VM.
        assert_eq!(plan.offset_bytes(), 839_909_376);
        assert_eq!(plan.size_bytes() % (1024 * 1024), 0);
        assert!(plan.size_mb() > 5_000);
        Ok(())
    }

    #[test]
    fn only_a_clear_yes_counts() {
        assert!(is_yes("yes"));
        assert!(is_yes("  YES\n"));
        for no in ["", "y", "no", "yes please", "ok", "\n"] {
            assert!(!is_yes(no), "{no:?} must not count as yes");
        }
    }

    #[test]
    fn rubbish_input_is_an_error() {
        assert!(matches!(
            parse_sfdisk("/dev/sdb", 1, "not json"),
            Err(PlanError::Unreadable(_))
        ));
        let odd = r#"{"partitiontable": {"label": "sun", "partitions": []}}"#;
        assert!(matches!(
            parse_sfdisk("/dev/sdb", 1, odd),
            Err(PlanError::Unreadable(_))
        ));
    }
}
