//! `disk` module: mounted filesystems from /proc/mounts with statvfs
//! usage, names from /dev/disk/by-label, types (regular/subvolume/hidden/
//! external/read-only) and statx birth times, ported from
//! detection/disk/disk_linux.c. Text skips types outside the default
//! showTypes (regular/external/read-only); JSON reports every entry.

use std::os::unix::fs::{FileTypeExt, MetadataExt};

use crate::{
    instance::Instance,
    json::{Json, JsonOutcome},
    modules::Row,
    util,
};

// FF_DISK_VOLUME_TYPE bits, in the JSON append order.
const VOLUME_REGULAR: u8 = 1 << 0;
const VOLUME_EXTERNAL: u8 = 1 << 1;
const VOLUME_SUBVOLUME: u8 = 1 << 2;
const VOLUME_HIDDEN: u8 = 1 << 3;
const VOLUME_READONLY: u8 = 1 << 4;
const VOLUME_UNKNOWN: u8 = 1 << 5;

pub struct DiskResult {
    pub mount_from: String,
    pub mountpoint: String,
    pub filesystem: String,
    pub name: String,
    pub bytes_total: u64,
    pub bytes_free: u64,
    pub files_total: u64,
    pub files_used: u64,
    /// Birth time in ms, 0 when unavailable.
    pub create_time: u64,
    pub volume_type: u8,
}

/// One /proc/mounts entry, with the octal escapes getmntent decodes.
struct MountEntry {
    fsname: String,
    dir: String,
    fstype: String,
    opts: String,
}

fn parse_mounts(content: &str) -> Vec<MountEntry> {
    content
        .lines()
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            Some(MountEntry {
                fsname: util::decode_octal_escapes(fields.next()?),
                dir: util::decode_octal_escapes(fields.next()?),
                fstype: fields.next()?.to_string(),
                opts: fields.next()?.to_string(),
            })
        })
        .collect()
}

/// hasmntopt: the option appears as a full comma-separated token, which
/// may carry a value ("ro=").
fn has_opt(opts: &str, option: &str) -> bool {
    opts.split(',')
        .any(|opt| opt == option || opt.strip_prefix(option).is_some_and(|rest| rest.starts_with('=')))
}

/// isPhysicalDevice: real block devices, "/" always, plus the zfs/sshfs/
/// bcachefs/drvfs specials and the loop/ram/fd exclusions.
fn is_physical_device(entry: &MountEntry) -> bool {
    if entry.dir == "/" {
        return true;
    }
    if entry.fsname == "none" {
        return false;
    }
    if entry.fstype == "9p" {
        return entry.opts.contains("aname=drvfs");
    }
    // WSL 3.1 mounts fixed Windows drives via virtiofs when .wslconfig
    // sets virtiofs=true.
    if entry.fstype == "virtiofs" {
        return entry.fsname == "drvfs";
    }
    if entry.fstype == "zfs" || entry.fstype == "fuse.sshfs" || entry.fstype == "bcachefs" {
        return true;
    }
    if !entry.fsname.starts_with("/dev/") {
        return false;
    }
    let tail = &entry.fsname["/dev/".len()..];
    if tail.starts_with("loop") || tail.starts_with("ram") || tail.starts_with("fd") {
        return false;
    }
    if entry.dir.starts_with("/bedrock/") {
        return false;
    }
    // Only block devices count.
    std::fs::metadata(&entry.fsname).is_ok_and(|md| md.file_type().is_block_device())
}

/// detectNameFromPath: the directory entry whose inode equals the device's.
fn detect_name_from_path(device_ino: impl Into<u64>, base: &std::path::Path) -> Option<String> {
    let device_ino = device_ino.into();
    for entry in std::fs::read_dir(base).ok()?.flatten() {
        if entry.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        // fs::metadata follows the by-label symlink to the device node;
        // DirEntry::metadata would stat the symlink itself (wrong inode).
        let Ok(entry_stat) = std::fs::metadata(entry.path()) else {
            continue;
        };
        if entry_stat.ino() == device_ino {
            return Some(entry.file_name().to_string_lossy().into_owned());
        }
    }
    None
}

/// detectName: the device's label symlink name, then its partition label.
fn detect_name(mount_from: &str) -> String {
    let Ok(device_stat) = std::fs::metadata(mount_from) else {
        return String::new();
    };
    let ino = device_stat.ino();

    let mut name = detect_name_from_path(ino, std::path::Path::new("/dev/disk/by-label/"))
        .or_else(|| detect_name_from_path(ino, std::path::Path::new("/dev/disk/by-partlabel/")))
        .unwrap_or_default();
    if !name.is_empty() {
        name = util::decode_octal_escapes(&name);
    }
    name
}

/// isSubvolume: btrfs subvolumes mount the same device twice; zfs datasets
/// share their pool prefix.
fn is_subvolume(disks: &[DiskResult], current: &DiskResult) -> bool {
    if current.mount_from == "drvfs" {
        return false;
    }
    if current.filesystem == "zfs" {
        let Some(index) = current.mount_from.find('/') else {
            return false;
        };
        let zpool = &current.mount_from[..index];
        return disks.iter().any(|other| {
            other.filesystem == "zfs"
                && other.mount_from.starts_with(zpool)
                && (other.mount_from.len() == index || other.mount_from.as_bytes().get(index) == Some(&b'/'))
        });
    }
    disks
        .iter()
        .any(|other| other.mount_from == current.mount_from)
}

/// isRemovable: the sysfs block device's "removable" file.
fn is_removable(mount_from: &str) -> bool {
    if !mount_from.starts_with("/dev/") {
        return false;
    }
    let partition = format!("/sys/class/block/{}", &mount_from["/dev/".len()..]);
    let Ok(volume) = std::fs::canonicalize(&partition) else {
        return false;
    };
    // The file system may be on the whole disk (DVDs, USB drives without a
    // partition table); partitions only have the attribute on their parent.
    if let Some(removable) = util::read_trimmed_in(&volume, "removable") {
        return removable == "1";
    }
    let Some(parent) = volume.parent() else {
        return false;
    };
    util::read_trimmed_in(parent, "removable").as_deref() == Some("1")
}

/// detectType.
fn detect_type(disks: &[DiskResult], current: &mut DiskResult, entry: &MountEntry) {
    current.volume_type = if has_opt(&entry.opts, "x-gvfs-hide") || has_opt(&entry.opts, "hidden")
    {
        VOLUME_HIDDEN
    } else if is_subvolume(disks, current) {
        VOLUME_SUBVOLUME
    } else if is_removable(&current.mount_from) {
        VOLUME_EXTERNAL
    } else {
        VOLUME_REGULAR
    };
    if has_opt(&entry.opts, "ro") {
        current.volume_type |= VOLUME_READONLY;
    }
}

/// How long a mount may take to answer statvfs/statx before it is treated as
/// unreachable. On a dead network mount (sshfs, NFS, ...) these syscalls never
/// The fields detectStats keeps out of statvfs/statx.
struct RawStats {
    bytes_total: u64,
    bytes_free: u64,
    files_total: u64,
    files_used: u64,
    create_time: u64,
}

fn read_stats(path: &str) -> RawStats {
    let mut stats = RawStats {
        bytes_total: 0,
        bytes_free: 0,
        files_total: 0,
        files_used: 0,
        create_time: 0,
    };

    let Ok(fs) = rustix::fs::statvfs(path) else {
        return stats; // zeroed values
    };

    let frsize = fs.f_frsize;
    stats.bytes_total = fs.f_blocks * frsize;
    // calcType defaults to FREE.
    stats.bytes_free = fs.f_bfree * frsize;

    if fs.f_files >= fs.f_ffree {
        stats.files_total = fs.f_files;
        stats.files_used = fs.f_files - fs.f_ffree;
    }

    // Birth time via statx directly: std's created() does not query statx
    // on every libc target (notably musl). Birth times before Linux existed
    // are noise, like upstream's threshold.
    if let Ok(stx) = rustix::fs::statx(
        rustix::fs::CWD,
        path,
        rustix::fs::AtFlags::empty(),
        rustix::fs::StatxFlags::BTIME,
    ) && stx.stx_mask & rustix::fs::StatxFlags::BTIME.bits() != 0
        && stx.stx_btime.tv_sec > 685_065_600
    {
        stats.create_time =
            stx.stx_btime.tv_sec as u64 * 1000 + u64::from(stx.stx_btime.tv_nsec) / 1_000_000;
    }

    stats
}

/// detectStats: statvfs usage and the statx birth time, matching upstream's
/// synchronous probe.
fn detect_stats(disk: &mut DiskResult) {
    let stats = read_stats(&disk.mountpoint);
    disk.bytes_total = stats.bytes_total;
    disk.bytes_free = stats.bytes_free;
    disk.files_total = stats.files_total;
    disk.files_used = stats.files_used;
    disk.create_time = stats.create_time;
}

/// ffDetectDisks.
pub fn detect() -> Result<Vec<DiskResult>, &'static str> {
    let Some(content) = util::read_file("/proc/mounts") else {
        return Err("setmntent(\"/proc/mounts\", \"r\") == nullptr");
    };

    let mut disks: Vec<DiskResult> = Vec::new();
    for entry in parse_mounts(&content) {
        // The default folders list is empty: only physical devices.
        if !is_physical_device(&entry) {
            continue;
        }

        // Default hideFolders: /efi:/boot:/boot/*
        if ["/efi", "/boot", "/boot/*"]
            .iter()
            .any(|pattern| util::glob_match(pattern, &entry.dir))
        {
            continue;
        }

        let mut disk = DiskResult {
            mount_from: entry.fsname.clone(),
            mountpoint: entry.dir.clone(),
            filesystem: entry.fstype.clone(),
            name: String::new(),
            bytes_total: 0,
            bytes_free: 0,
            files_total: 0,
            files_used: 0,
            create_time: 0,
            volume_type: 0,
        };
        disk.name = detect_name(&disk.mount_from);
        detect_type(&disks, &mut disk, &entry);
        detect_stats(&mut disk);
        disks.push(disk);
    }

    // ffDetectDisks: sort by mountpoint, then flag zero-total volumes as
    // unknown (which also hides them from the default text output).
    disks.sort_by(|a, b| a.mountpoint.cmp(&b.mountpoint));
    for disk in &mut disks {
        if disk.bytes_total == 0 {
            disk.volume_type |= VOLUME_UNKNOWN;
        }
    }
    Ok(disks)
}

/// The type names inside the text bracket, in the printer's order.
fn type_names(volume_type: u8) -> Vec<&'static str> {
    let mut names = Vec::new();
    if volume_type & VOLUME_EXTERNAL != 0 {
        names.push("External");
    }
    if volume_type & VOLUME_SUBVOLUME != 0 {
        names.push("Subvolume");
    }
    if volume_type & VOLUME_HIDDEN != 0 {
        names.push("Hidden");
    }
    if volume_type & VOLUME_READONLY != 0 {
        names.push("Read-only");
    }
    names
}

/// The default showTypes: regular, external and read-only volumes pass.
fn show_types_match(volume_type: u8) -> bool {
    volume_type & !(VOLUME_REGULAR | VOLUME_EXTERNAL | VOLUME_READONLY) == 0
}

/// printDisk's default format for one disk.
fn item_value(disk: &DiskResult, percent: crate::format::PercentModuleConfig, ctx: &crate::format::PrintCtx, df: &crate::format::DisplayFormat) -> String {
    let bytes_used = disk.bytes_total.saturating_sub(disk.bytes_free);
    let percentage = if disk.bytes_total > 0 {
        bytes_used as f64 / disk.bytes_total as f64 * 100.0
    } else {
        0.0
    };
    let percent_type_flags = if percent.type_flags == 0 { df.percent_type } else { percent.type_flags };

    let mut value = String::new();
    if disk.bytes_total > 0 {
        if percent_type_flags & crate::format::percent_type::BAR_BIT != 0 {
            crate::format::percent_append_bar(&mut value, percentage, percent, ctx, df);
            value.push(' ');
        }
        if percent_type_flags & crate::format::percent_type::HIDE_OTHERS_BIT == 0 {
            let mut used_pretty = String::new();
            crate::format::size_append_num(&mut used_pretty, bytes_used, df);
            let mut total_pretty = String::new();
            crate::format::size_append_num(&mut total_pretty, disk.bytes_total, df);
            value.push_str(&used_pretty);
            value.push_str(" / ");
            value.push_str(&total_pretty);
            value.push(' ');
        }
        if percent_type_flags & crate::format::percent_type::NUM_BIT != 0 {
            let parentheses = !value.is_empty();
            crate::format::percent_append_num(&mut value, percentage, percent, parentheses, ctx, df);
            value.push(' ');
        }
    } else {
        value.push_str("Unknown ");
    }

    if percent_type_flags & crate::format::percent_type::HIDE_OTHERS_BIT == 0 {
        if !disk.filesystem.is_empty() {
            value.push_str(&format!("- {} ", disk.filesystem));
        }
        let names = type_names(disk.volume_type);
        if !names.is_empty() {
            value.push_str(&format!("[{}]", names.join(", ")));
        }
    }

    // ffStrbufTrimRight(&str, ' ').
    while value.ends_with(' ') {
        value.pop();
    }
    value
}

pub fn run(instance: &Instance) -> Vec<Row> {
    let percent = super::percent_config(instance.entry, crate::format::PercentModuleConfig { green: 50, yellow: 80, type_flags: 0 });
    let ctx = super::print_ctx(instance);
    let Ok(disks) = detect() else {
        return Vec::new();
    };
    disks
        .iter()
        .filter(|disk| show_types_match(disk.volume_type))
        .enumerate()
        .map(|(i, disk)| {
            // disk.c builds the two OSC-8 hyperlinks only on the custom-key
            // path; reproduce them verbatim (including on --pipe, where
            // they remain literal bytes in the format arg).
            let (mountpoint_link, name_link) = match (std::env::var("WSL_DISTRO_NAME"), std::env::var("WT_SESSION")) {
                (Ok(distro), Ok(_)) => {
                    if disk.filesystem == "9p" && disk.mountpoint.starts_with("/mnt/") {
                        let drive = disk.mountpoint.as_bytes().get(5).copied().unwrap_or(b' ') as char;
                        let prefix = format!("\x1b]8;;file:///{drive}:/\x1b\\");
                        (
                            format!("{prefix}{}\x1b]8;;\x1b\\", disk.mountpoint),
                            format!("{prefix}{}\x1b]8;;\x1b\\", disk.name),
                        )
                    } else {
                        let prefix = format!("\x1b]8;;file:////wsl.localhost/{distro}{}\x1b\\", disk.mountpoint);
                        (
                            format!("{prefix}{}\x1b]8;;\x1b\\", disk.mountpoint),
                            format!("{prefix}{}\x1b]8;;\x1b\\", disk.name),
                        )
                    }
                },
                _ => {
                    let prefix = format!("\x1b]8;;file://{}\x1b\\", disk.mountpoint);
                    (
                        format!("{prefix}{}\x1b]8;;\x1b\\", disk.mountpoint),
                        format!("{prefix}{}\x1b]8;;\x1b\\", disk.name),
                    )
                },
            };
            let value = if let Some(format) = crate::modules::entry_format(instance.entry) {
                let bytes_used = disk.bytes_total.saturating_sub(disk.bytes_free);
                let mut used_pretty = String::new();
                crate::format::size_append_num(&mut used_pretty, bytes_used, &instance.display_format);
                let mut total_pretty = String::new();
                crate::format::size_append_num(&mut total_pretty, disk.bytes_total, &instance.display_format);
                let mut free_pretty = String::new();
                crate::format::size_append_num(&mut free_pretty, disk.bytes_free, &instance.display_format);
                let bytes_percentage = if disk.bytes_total > 0 {
                    bytes_used as f64 / disk.bytes_total as f64 * 100.0
                } else {
                    0.0
                };
                let files_percentage = if disk.files_total > 0 {
                    disk.files_used as f64 / disk.files_total as f64 * 100.0
                } else {
                    0.0
                };
                let percent_type_flags = if percent.type_flags == 0 { instance.display_format.percent_type } else { percent.type_flags };
                let mut bytes_percentage_num = String::new();
                let mut bytes_percentage_bar = String::new();
                let mut files_percentage_num = String::new();
                let mut files_percentage_bar = String::new();
                if percent_type_flags & crate::format::percent_type::NUM_BIT != 0 {
                    crate::format::percent_append_num(&mut bytes_percentage_num, bytes_percentage, percent, false, &ctx, &instance.display_format);
                    crate::format::percent_append_num(&mut files_percentage_num, files_percentage, percent, false, &ctx, &instance.display_format);
                }
                if percent_type_flags & crate::format::percent_type::BAR_BIT != 0 {
                    crate::format::percent_append_bar(&mut bytes_percentage_bar, bytes_percentage, percent, &ctx, &instance.display_format);
                    crate::format::percent_append_bar(&mut files_percentage_bar, files_percentage, percent, &ctx, &instance.display_format);
                }
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_millis() as u64)
                    .unwrap_or(0);
                let duration = now.saturating_sub(disk.create_time);
                let milliseconds = (duration % 1000) as u32;
                let duration = duration / 1000;
                let seconds = (duration % 60) as u32;
                let duration = duration / 60;
                let minutes = (duration % 60) as u32;
                let duration = duration / 60;
                let hours = (duration % 24) as u32;
                let days = (duration / 24) as u32;
                let age = util::time_get_age(disk.create_time, now);
                let create_time = util::time_to_short_str(disk.create_time);
                let is_external = disk.volume_type & VOLUME_EXTERNAL != 0;
                let is_hidden = disk.volume_type & VOLUME_HIDDEN != 0;
                let is_readonly = disk.volume_type & VOLUME_READONLY != 0;
                let args = [
                    crate::format_args::FormatArg { name: "size-used", value: crate::format_args::ArgValue::Str(&used_pretty) },
                    crate::format_args::FormatArg { name: "size-total", value: crate::format_args::ArgValue::Str(&total_pretty) },
                    crate::format_args::FormatArg { name: "size-percentage", value: crate::format_args::ArgValue::Str(&bytes_percentage_num) },
                    crate::format_args::FormatArg { name: "files-used", value: crate::format_args::ArgValue::UInt64(disk.files_used) },
                    crate::format_args::FormatArg { name: "files-total", value: crate::format_args::ArgValue::UInt64(disk.files_total) },
                    crate::format_args::FormatArg { name: "files-percentage", value: crate::format_args::ArgValue::Str(&files_percentage_num) },
                    crate::format_args::FormatArg { name: "is-external", value: crate::format_args::ArgValue::Bool(is_external) },
                    crate::format_args::FormatArg { name: "is-hidden", value: crate::format_args::ArgValue::Bool(is_hidden) },
                    crate::format_args::FormatArg { name: "filesystem", value: crate::format_args::ArgValue::Str(&disk.filesystem) },
                    crate::format_args::FormatArg { name: "name", value: crate::format_args::ArgValue::Str(&disk.name) },
                    crate::format_args::FormatArg { name: "is-readonly", value: crate::format_args::ArgValue::Bool(is_readonly) },
                    crate::format_args::FormatArg { name: "create-time", value: crate::format_args::ArgValue::Str(&create_time) },
                    crate::format_args::FormatArg { name: "size-percentage-bar", value: crate::format_args::ArgValue::Str(&bytes_percentage_bar) },
                    crate::format_args::FormatArg { name: "files-percentage-bar", value: crate::format_args::ArgValue::Str(&files_percentage_bar) },
                    crate::format_args::FormatArg { name: "days", value: crate::format_args::ArgValue::UInt(days) },
                    crate::format_args::FormatArg { name: "hours", value: crate::format_args::ArgValue::UInt(hours) },
                    crate::format_args::FormatArg { name: "minutes", value: crate::format_args::ArgValue::UInt(minutes) },
                    crate::format_args::FormatArg { name: "seconds", value: crate::format_args::ArgValue::UInt(seconds) },
                    crate::format_args::FormatArg { name: "milliseconds", value: crate::format_args::ArgValue::UInt(milliseconds) },
                    crate::format_args::FormatArg { name: "mountpoint", value: crate::format_args::ArgValue::Str(&disk.mountpoint) },
                    crate::format_args::FormatArg { name: "mount-from", value: crate::format_args::ArgValue::Str(&disk.mount_from) },
                    crate::format_args::FormatArg { name: "years", value: crate::format_args::ArgValue::UInt(age.years) },
                    crate::format_args::FormatArg { name: "days-of-year", value: crate::format_args::ArgValue::UInt(age.days_of_year) },
                    crate::format_args::FormatArg { name: "years-fraction", value: crate::format_args::ArgValue::Double(age.years_fraction) },
                    crate::format_args::FormatArg { name: "size-free", value: crate::format_args::ArgValue::Str(&free_pretty) },
                    crate::format_args::FormatArg { name: "bytes-used", value: crate::format_args::ArgValue::UInt64(bytes_used) },
                    crate::format_args::FormatArg { name: "bytes-total", value: crate::format_args::ArgValue::UInt64(disk.bytes_total) },
                ];
                crate::format_args::parse_format_string(
                    format,
                    &args,
                    args.len() as u32,
                    &crate::format_args::EngineEnv::new(instance),
                )
            } else {
                item_value(disk, percent, &ctx, &instance.display_format)
            };
            Row::new(
                &format!("{} ({})", instance.display_name("disk"), disk.mountpoint),
                value,
            )
            .with_key_args(vec![
                crate::modules::RowKeyArg::text("mountpoint", disk.mountpoint.clone()),
                crate::modules::RowKeyArg::text("name", disk.name.clone()),
                crate::modules::RowKeyArg::text("mount-from", disk.mount_from.clone()),
                // disk.c pre-increments its row counter unconditionally.
                crate::modules::RowKeyArg::uint("index", i as u32 + 1),
                crate::modules::RowKeyArg::text("filesystem", disk.filesystem.clone()),
                crate::modules::RowKeyArg::text("mountpoint-link", mountpoint_link),
                crate::modules::RowKeyArg::text("name-link", name_link),
            ])
        })
        .collect()
}

/// ffGenerateDiskJsonResult: every detected disk, no type filtering.
pub fn json(_instance: &Instance) -> JsonOutcome {
    match detect() {
        Err(error) => JsonOutcome::Error(error.to_string()),
        Ok(disks) => {
            let mut arr = Json::Array(Vec::new());
            for disk in &disks {
                let mut obj = Json::obj();
                let mut bytes = Json::obj();
                bytes.push("free", disk.bytes_free);
                bytes.push("total", disk.bytes_total);
                obj.push("bytes", bytes);

                let mut files = Json::obj();
                if disk.files_total == 0 && disk.files_used == 0 {
                    files.push("total", Json::Null);
                    files.push("used", Json::Null);
                } else {
                    files.push("total", disk.files_total);
                    files.push("used", disk.files_used);
                }
                obj.push("files", files);

                obj.push("filesystem", disk.filesystem.clone());
                obj.push("mountpoint", disk.mountpoint.clone());
                obj.push("mountFrom", disk.mount_from.clone());
                obj.push("name", disk.name.clone());

                let mut types = Json::Array(Vec::new());
                if disk.volume_type & VOLUME_REGULAR != 0 {
                    types.push_value(Json::Str("Regular".to_string()));
                }
                if disk.volume_type & VOLUME_EXTERNAL != 0 {
                    types.push_value(Json::Str("External".to_string()));
                }
                if disk.volume_type & VOLUME_SUBVOLUME != 0 {
                    types.push_value(Json::Str("Subvolume".to_string()));
                }
                if disk.volume_type & VOLUME_HIDDEN != 0 {
                    types.push_value(Json::Str("Hidden".to_string()));
                }
                if disk.volume_type & VOLUME_READONLY != 0 {
                    types.push_value(Json::Str("Read-only".to_string()));
                }
                if disk.volume_type & VOLUME_UNKNOWN != 0 {
                    types.push_value(Json::Str("Unknown".to_string()));
                }
                obj.push("volumeType", types);

                if disk.create_time != 0 {
                    obj.push("createTime", util::time_to_full_str(disk.create_time));
                } else {
                    obj.push("createTime", Json::Null);
                }
                arr.push_value(obj);
            }
            JsonOutcome::Result(arr)
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mount_line_parses_with_octal_escapes() {
        let entries = parse_mounts("/dev/nvme0n1p2 / btrfs rw,ssd 0 0\n/dev/sda1 /mnt/with\\040space ext4 rw 0 0\n");
        assert_eq!(entries[0].fsname, "/dev/nvme0n1p2");
        assert_eq!(entries[0].opts, "rw,ssd");
        assert_eq!(entries[1].dir, "/mnt/with space");
    }

    #[test]
    fn options_match_full_tokens() {
        assert!(has_opt("rw,ro,relatime", "ro"));
        assert!(has_opt("rw,ro=subvol", "ro"));
        assert!(!has_opt("rw,rotate", "ro"));
    }

    #[test]
    fn types_render_in_printer_order() {
        assert_eq!(
            type_names(VOLUME_READONLY | VOLUME_SUBVOLUME),
            vec!["Subvolume", "Read-only"]
        );
        assert!(type_names(VOLUME_REGULAR).is_empty());
    }

    #[test]
    fn missing_mountpoint_reports_zero_stats() {
        let stats = read_stats("/nonexistent/fastfetch-disk-probe");
        assert_eq!(stats.bytes_total, 0);
        assert_eq!(stats.files_total, 0);
        assert_eq!(stats.create_time, 0);
    }

    #[test]
    fn glob_matches_default_hide_folders() {
        assert!(util::glob_match("/boot/*", "/boot/efi"));
        assert!(util::glob_match("/efi", "/efi"));
        assert!(!util::glob_match("/boot/*", "/boot"));
    }
}
