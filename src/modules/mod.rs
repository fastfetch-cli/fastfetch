//! Module registry: every module is a name plus a function returning rows.

pub mod battery;
pub mod bios;
pub mod bluetooth;
pub mod bluetoothradio;
pub mod board;
pub mod bootmgr;
pub mod r#break;
pub mod brightness;
pub mod btrfs;
pub mod camera;
pub mod chassis;
pub mod codec;
pub mod colors;
pub mod command;
pub mod cpu;
pub mod cpucache;
pub mod cpuusage;
pub mod cursor;
pub mod custom;
pub mod datetime;
pub mod de;
pub mod disk;
pub mod diskio;
pub mod displayserver;
pub mod display;
pub mod dns;
pub mod editor;
pub mod font;
pub mod gamepad;
pub mod gpu;
pub mod gtk;
pub mod host;
pub mod icons;
pub mod initsystem;
pub mod kernel;
pub mod keyboard;
pub mod lm;
pub mod loadavg;
pub mod locale;
pub mod localip;
pub mod logo;
pub mod media;
pub mod memory;
pub mod monitor;
pub mod mouse;
pub mod netio;
pub mod npu;
pub mod opencl;
pub mod opengl;
pub mod os;
pub mod packages;
pub mod physicaldisk;
pub mod physicalmemory;
pub mod player;
pub mod poweradapter;
pub mod powerprofile;
pub mod processes;
pub mod publicip;
pub mod qt;
pub mod separator;
pub mod shell;
pub mod sound;
pub mod swap;
pub mod terminal;
pub mod terminalfont;
pub mod terminalsize;
pub mod terminaltheme;
pub mod theme;
pub mod title;
pub mod top;
pub mod tpm;
pub mod uptime;
pub mod users;
pub mod version;
pub mod vulkan;
pub mod wallpaper;
pub mod weather;
pub mod wifi;
pub mod wm;
pub mod wmtheme;
pub mod zpool;

use crate::{
    instance::Instance,
    json::JsonOutcome,
};

/// How a row should be rendered.
#[derive(Clone, Copy)]
pub enum Kind {
    /// Styled by the renderer: `key: value` or accent-colored title.
    Value,
    /// ffPrintError's row: the standard key, the message wrapped in the
    /// bold-red error modifier outside pipe mode.
    Error,
    /// Printed verbatim; the module owns any escape sequences.
    Raw,
    /// A placeholder whose detection (and its /dev/tty queries, like
    /// upstream's print-time ffDetect calls) runs when the renderer
    /// reaches the row's position, expanding into the real rows — or
    /// none, when the error row is hidden. The module name rides along
    /// because the entry's common args stamp onto the expanded rows.
    Late(fn(&Instance) -> Vec<Row>, &'static str),
}

/// An owned value for a module-specific custom-key format argument. The
/// NO_CUSTOM_KEY modules prebuild their key against their own FF_ARG list;
/// these carry the values until stamp_common resolves the layout into the
/// borrowed format-engine args.
#[derive(Clone, Debug)]
pub enum KeyArgValue {
    Str(String),
    UInt(u32),
    UInt64(u64),
}

/// One named argument of a module-specific custom-key layout. The name is
/// one of the static names in TYPE_K_KEY_LAYOUT; `icon`/`module-name` are
/// resolved from the common args instead and never appear here.
#[derive(Clone, Debug)]
pub struct RowKeyArg {
    pub name: &'static str,
    pub value: KeyArgValue,
}

impl RowKeyArg {
    pub fn text(name: &'static str, value: impl Into<String>) -> Self {
        Self { name, value: KeyArgValue::Str(value.into()) }
    }
    pub fn uint(name: &'static str, value: u32) -> Self {
        Self { name, value: KeyArgValue::UInt(value) }
    }
    pub fn uint64(name: &'static str, value: u64) -> Self {
        Self { name, value: KeyArgValue::UInt64(value) }
    }
}

pub struct Row {
    pub key: Option<String>,
    pub value: String,
    pub kind: Kind,
    /// ffOptionInitModuleArg's default keyIcon for the module, stamped by
    /// collect(); empty when the module has none. Printed when
    /// display.keyType carries the ICON bit.
    pub key_icon: &'static str,
    /// ffPrintLogoAndKey's {index} format argument: the module's own row
    /// counter (0 when it doesn't number rows, 1-based where it does).
    pub key_index: u32,
    /// The common module args the entry set (ffJsonConfigParseModuleArgs),
    /// stamped by collect(); None when the entry set none or the module
    /// lacks the generic parse (logo, separator, break).
    pub common: Option<CommonArgs>,
    /// The custom key expanded for this row (the {index}/{icon}/
    /// {module-name} form); set only on rows that take a custom key.
    /// Rows without one keep their built-in key text.
    pub key_override: Option<String>,
    /// Module-specific FF_ARG values for the NO_CUSTOM_KEY modules whose
    /// custom key is prebuilt against their own layout (TYPE_K_KEY_LAYOUT).
    /// Empty on every other row, which then uses the common {index}/{icon}/
    /// {module-name} list like ffPrintLogoAndKey's default sites.
    pub key_args: Vec<RowKeyArg>,
    /// The config entry that produced a Kind::Late row, so its deferred
    /// detection can still read module options at print time.
    pub late_entry: Option<&'static crate::jsonc::Value>,
}

impl Row {
    /// Regular `key: value` line.
    pub fn new(key: &str, value: impl Into<String>) -> Self {
        Self {
            key: Some(key.to_string()),
            value: value.into(),
            kind: Kind::Value,
            key_icon: "",
            key_index: 0,
            common: None,
            key_override: None,
            key_args: Vec::new(),
            late_entry: None,
        }
    }

    /// ffPrintError's row: the standard key writer plus the bold-red
    /// wrapped message.
    pub fn error(key: &str, value: impl Into<String>) -> Self {
        Self {
            key: Some(key.to_string()),
            value: value.into(),
            kind: Kind::Error,
            key_icon: "",
            key_index: 0,
            common: None,
            key_override: None,
            key_args: Vec::new(),
            late_entry: None,
        }
    }

    /// Keyless line styled by the renderer (e.g. the title).
    pub fn bare(value: impl Into<String>) -> Self {
        Self {
            key: None,
            value: value.into(),
            kind: Kind::Value,
            key_icon: "",
            key_index: 0,
            common: None,
            key_override: None,
            key_args: Vec::new(),
            late_entry: None,
        }
    }

    /// Keyless line printed as-is (separator, color blocks).
    pub fn raw(value: impl Into<String>) -> Self {
        Self {
            key: None,
            value: value.into(),
            kind: Kind::Raw,
            key_icon: "",
            key_index: 0,
            common: None,
            key_override: None,
            key_args: Vec::new(),
            late_entry: None,
        }
    }

    /// A detection deferred to print time, like fastfetch's printModule
    /// entry points that detect as they print.
    pub fn late(late: fn(&Instance) -> Vec<Row>, module: &'static str) -> Self {
        Self {
            key: None,
            value: String::new(),
            kind: Kind::Late(late, module),
            key_icon: "",
            key_index: 0,
            common: None,
            key_override: None,
            key_args: Vec::new(),
            late_entry: None,
        }
    }

    /// Same as late(), carrying the module entry so the deferred print can
    /// resolve the module's own options (batch2 late rows).
    pub fn late_with_entry(
        late: fn(&Instance) -> Vec<Row>,
        module: &'static str,
        entry: Option<&'static crate::jsonc::Value>,
    ) -> Self {
        let mut row = Self::late(late, module);
        row.late_entry = entry;
        row
    }

    /// ffOptionInitModuleArg's default keyIcon: every keyed row the module
    /// produced prints its icon when display.keyType carries the ICON bit.
    /// Keyless rows stand in for the magic `" "` key and print none, like
    /// upstream's hidden key block.
    pub fn stamped(mut self, icon: &'static str) -> Self {
        if self.key.is_some() {
            self.key_icon = icon;
        }
        self
    }

    /// The module's row counter for the {index} format argument of a
    /// custom key; 0-based where upstream passes a 0 moduleIndex, 1-based
    /// where it pre-increments.
    pub fn with_index(mut self, index: u32) -> Self {
        self.key_index = index;
        self
    }

    /// The module-specific FF_ARG list a NO_CUSTOM_KEY module prebuilds its
    /// custom key against (TYPE_K_KEY_LAYOUT). Order matters: numeric
    /// placeholders address the layout positionally.
    pub fn with_key_args(mut self, args: Vec<RowKeyArg>) -> Self {
        self.key_args = args;
        self
    }
}

/// Upstream's `results.length == 1 ? 0 : i + 1` key index: a lone result is
/// unnumbered, otherwise the 1-based row position.
pub(crate) fn numbered_index(i: usize, len: usize) -> u32 {
    if len == 1 { 0 } else { (i + 1) as u32 }
}

/// The common module args of one entry (ffJsonConfigParseModuleArgs's
/// FFModuleArgs subset the renderer consumes; the `format` outputFormat is
/// the separate format-engine work). Colors hold ffOptionParseColor's SGR
/// parameters.
#[derive(Clone, Default)]
pub(crate) struct CommonArgs {
    /// The raw `key` string: the magic `" "` hides the whole key block,
    /// the empty string falls back to the module name.
    pub key: Option<String>,
    pub key_color: Option<String>,
    pub key_width: u32,
    pub key_icon: Option<String>,
    pub output_color: Option<String>,
}

/// A module's JSON generator: modules/display/genJsonResult, returning
/// `result` on success or `error` with a message on detection failure.
/// `None` until the module's printJson is ported.
pub type JsonFn = fn(&Instance) -> JsonOutcome;

pub struct ModuleDef {
    pub name: &'static str,
    pub run: fn(&Instance) -> Vec<Row>,
    pub json: Option<JsonFn>,
}

/// All modules in fastfetch's ordering; `break` can't use the old macro
/// because its name is a Rust keyword.
pub const REGISTRY: &[ModuleDef] = &[
    ModuleDef {
        name: "title",
        run: title::run,
        json: Some(title::json),
    },
    ModuleDef {
        name: "separator",
        run: separator::run,
        json: None,
    },
    ModuleDef {
        name: "os",
        run: os::run,
        json: Some(os::json),
    },
    ModuleDef {
        name: "opencl",
        run: opencl::run,
        json: Some(opencl::json),
    },
    ModuleDef {
        name: "opengl",
        run: opengl::run,
        json: Some(opengl::json),
    },
    ModuleDef {
        name: "vulkan",
        run: vulkan::run,
        json: Some(vulkan::json),
    },
    ModuleDef {
        name: "host",
        run: host::run,
        json: Some(host::json),
    },
    ModuleDef {
        name: "bios",
        run: bios::run,
        json: Some(bios::json),
    },
    ModuleDef {
        name: "bootmgr",
        run: bootmgr::run,
        json: Some(bootmgr::json),
    },
    ModuleDef {
        name: "bluetooth",
        run: bluetooth::run,
        json: Some(bluetooth::json),
    },
    ModuleDef {
        name: "bluetoothradio",
        run: bluetoothradio::run,
        json: Some(bluetoothradio::json),
    },
    ModuleDef {
        name: "board",
        run: board::run,
        json: Some(board::json),
    },
    ModuleDef {
        name: "chassis",
        run: chassis::run,
        json: Some(chassis::json),
    },
    ModuleDef {
        name: "codec",
        run: codec::run,
        json: Some(codec::json),
    },
    ModuleDef {
        name: "kernel",
        run: kernel::run,
        json: Some(kernel::json),
    },
    ModuleDef {
        name: "initsystem",
        run: initsystem::run,
        json: Some(initsystem::json),
    },
    ModuleDef {
        name: "uptime",
        run: uptime::run,
        json: Some(uptime::json),
    },
    ModuleDef {
        name: "users",
        run: users::run,
        json: Some(users::json),
    },
    ModuleDef {
        name: "tpm",
        run: tpm::run,
        json: Some(tpm::json),
    },
    ModuleDef {
        name: "version",
        run: version::run,
        json: Some(version::json),
    },
    ModuleDef {
        name: "loadavg",
        run: loadavg::run,
        json: Some(loadavg::json),
    },
    ModuleDef {
        name: "keyboard",
        run: keyboard::run,
        json: Some(keyboard::json),
    },
    ModuleDef {
        name: "lm",
        run: lm::run,
        json: Some(lm::json),
    },
    ModuleDef {
        name: "processes",
        run: processes::run,
        json: Some(processes::json),
    },
    ModuleDef {
        name: "packages",
        run: packages::run,
        json: Some(packages::json),
    },
    ModuleDef {
        name: "shell",
        run: shell::run,
        json: Some(shell::json),
    },
    ModuleDef {
        name: "editor",
        run: editor::run,
        json: Some(editor::json),
    },
    ModuleDef {
        name: "display",
        run: display::run,
        json: Some(display::json),
    },
    ModuleDef {
        name: "brightness",
        run: brightness::run,
        json: Some(brightness::json),
    },
    ModuleDef {
        name: "de",
        run: de::run,
        json: Some(de::json),
    },
    ModuleDef {
        name: "wm",
        run: wm::run,
        json: Some(wm::json),
    },
    ModuleDef {
        name: "wmtheme",
        run: wmtheme::run,
        json: Some(wmtheme::json),
    },
    ModuleDef {
        name: "theme",
        run: theme::run,
        json: Some(theme::json),
    },
    ModuleDef {
        name: "icons",
        run: icons::run,
        json: Some(icons::json),
    },
    ModuleDef {
        name: "font",
        run: font::run,
        json: Some(font::json),
    },
    ModuleDef {
        name: "cursor",
        run: cursor::run,
        json: Some(cursor::json),
    },
    ModuleDef {
        name: "terminal",
        run: terminal::run,
        json: Some(terminal::json),
    },
    ModuleDef {
        name: "terminalfont",
        run: terminalfont::run,
        json: Some(terminalfont::json),
    },
    ModuleDef {
        name: "terminalsize",
        run: terminalsize::run,
        json: Some(terminalsize::json),
    },
    ModuleDef {
        name: "cpu",
        run: cpu::run,
        json: Some(cpu::json),
    },
    ModuleDef {
        name: "cpucache",
        run: cpucache::run,
        json: Some(cpucache::json),
    },
    ModuleDef {
        name: "cpuusage",
        run: cpuusage::run,
        json: Some(cpuusage::json),
    },
    ModuleDef {
        name: "gpu",
        run: gpu::run,
        json: Some(gpu::json),
    },
    ModuleDef {
        name: "gamepad",
        run: gamepad::run,
        json: Some(gamepad::json),
    },
    ModuleDef {
        name: "mouse",
        run: mouse::run,
        json: Some(mouse::json),
    },
    ModuleDef {
        name: "memory",
        run: memory::run,
        json: Some(memory::json),
    },
    ModuleDef {
        name: "monitor",
        run: monitor::run,
        json: Some(monitor::json),
    },
    ModuleDef {
        name: "terminaltheme",
        run: terminaltheme::run,
        json: Some(terminaltheme::json),
    },
    ModuleDef {
        name: "top",
        run: top::run,
        json: Some(top::json),
    },
    ModuleDef {
        name: "swap",
        run: swap::run,
        json: Some(swap::json),
    },
    ModuleDef {
        name: "disk",
        run: disk::run,
        json: Some(disk::json),
    },
    ModuleDef {
        name: "btrfs",
        run: btrfs::run,
        json: Some(btrfs::json),
    },
    ModuleDef {
        name: "physicaldisk",
        run: physicaldisk::run,
        json: Some(physicaldisk::json),
    },
    ModuleDef {
        name: "physicalmemory",
        run: physicalmemory::run,
        json: Some(physicalmemory::json),
    },
    ModuleDef {
        name: "netio",
        run: netio::run,
        json: Some(netio::json),
    },
    ModuleDef {
        name: "npu",
        run: npu::run,
        json: Some(npu::json),
    },
    ModuleDef {
        name: "diskio",
        run: diskio::run,
        json: Some(diskio::json),
    },
    ModuleDef {
        name: "publicip",
        run: publicip::run,
        json: Some(publicip::json),
    },
    ModuleDef {
        name: "localip",
        run: localip::run,
        json: Some(localip::json),
    },
    ModuleDef {
        name: "dns",
        run: dns::run,
        json: Some(dns::json),
    },
    ModuleDef {
        name: "wifi",
        run: wifi::run,
        json: Some(wifi::json),
    },
    ModuleDef {
        name: "sound",
        run: sound::run,
        json: Some(sound::json),
    },
    ModuleDef {
        name: "zpool",
        run: zpool::run,
        json: Some(zpool::json),
    },
    ModuleDef {
        name: "datetime",
        run: datetime::run,
        json: Some(datetime::json),
    },
    ModuleDef {
        name: "locale",
        run: locale::run,
        json: Some(locale::json),
    },
    ModuleDef {
        name: "battery",
        run: battery::run,
        json: Some(battery::json),
    },
    ModuleDef {
        name: "poweradapter",
        run: poweradapter::run,
        json: Some(poweradapter::json),
    },
    ModuleDef {
        name: "powerprofile",
        run: powerprofile::run,
        json: Some(powerprofile::json),
    },
    ModuleDef {
        name: "camera",
        run: camera::run,
        json: Some(camera::json),
    },
    ModuleDef {
        name: "wallpaper",
        run: wallpaper::run,
        json: Some(wallpaper::json),
    },
    ModuleDef {
        name: "media",
        run: media::run,
        json: Some(media::json),
    },
    ModuleDef {
        name: "player",
        run: player::run,
        json: Some(player::json),
    },
    ModuleDef {
        name: "weather",
        run: weather::run,
        json: Some(weather::json),
    },
    ModuleDef {
        name: "break",
        run: r#break::run,
        json: None,
    },
    ModuleDef {
        name: "command",
        run: command::run,
        json: None,
    },
    ModuleDef {
        name: "custom",
        run: custom::run,
        json: None,
    },
    ModuleDef {
        name: "colors",
        run: colors::run,
        json: None,
    },
    ModuleDef {
        name: "logo",
        run: logo::run,
        json: Some(logo::json),
    },
];

/// Modules shown when no explicit selection is given, mirroring fastfetch's
/// default preset (CMakeLists.txt DEFAULT_STRUCTURE). A fastfetch
/// config.jsonc with a modules list overrides this.
pub const DEFAULT_PRESET: &[&str] = &[
    "title",
    "separator",
    "os",
    "host",
    "kernel",
    "uptime",
    "packages",
    "shell",
    "display",
    "de",
    "wm",
    "wmtheme",
    "theme",
    "icons",
    "font",
    "cursor",
    "terminal",
    "terminalfont",
    "cpu",
    "gpu",
    "memory",
    "swap",
    "disk",
    "localip",
    "battery",
    "poweradapter",
    "locale",
    "break",
    "colors",
];

/// fastfetch preset compatibility: a ~/.config/fastfetch/config.jsonc with a
/// "modules" array takes over the default preset. Unknown module names are
/// skipped (this port covers a subset of fastfetch's modules).
/// One dispatch unit from the module list: a registry module or a
/// config-supplied custom text / shell command row.
pub enum PresetJob {
    Module(&'static ModuleDef),
    ModuleOpts {
        def: &'static ModuleDef,
        opts: &'static crate::jsonc::Value,
    },
    /// A structure/config token that selects no module. Text mode prints
    /// ffPrintError's showErrors-gated "<no implementation provided>" row
    /// under the verbatim token; JSON mode emits
    /// {"type": <token as written>, "error": "Unknown module type"}.
    Unknown(String),
    Custom {
        format: String,
        opts: Option<&'static crate::jsonc::Value>,
    },
    Command {
        text: String,
        shell: String,
        param: Option<String>,
        split_lines: bool,
        opts: Option<&'static crate::jsonc::Value>,
    },
}

fn module_job(name: &str) -> Option<PresetJob> {
    REGISTRY
        .iter()
        .find(|module| module.name.eq_ignore_ascii_case(name))
        .map(PresetJob::Module)
}

/// Shared empty options object for object entries that only carry "type".
static EMPTY_OBJECT: crate::jsonc::Value = crate::jsonc::Value::Object(Vec::new());

/// Maps one config modules-array entry onto a job. Object entries with
/// type `custom`/`command` decode their text options here; every other
/// object entry keeps its options for the module to read off the
/// per-job instance.
fn entry_job(entry: &crate::config::Entry) -> PresetJob {
    match entry {
        crate::config::Entry::Simple(name) => {
            module_job(name).unwrap_or(PresetJob::Unknown(name.clone()))
        },
        crate::config::Entry::Object { type_, opts } => {
            let opts_value = (*opts).unwrap_or(&EMPTY_OBJECT);
            match type_.to_ascii_lowercase().as_str() {
                "custom" => {
                    // A custom without a format still prints its empty row.
                    let format = opts_value
                        .get("format")
                        .and_then(crate::jsonc::Value::as_str)
                        .unwrap_or_default();
                    PresetJob::Custom {
                        format: format.to_string(),
                        opts: *opts,
                    }
                },
                "command" => {
                    // fastfetch's defaults: /bin/sh -c, splitLines off.
                    PresetJob::Command {
                        text: opts_value
                            .get("text")
                            .and_then(crate::jsonc::Value::as_str)
                            .unwrap_or_default()
                            .to_string(),
                        shell: opts_value
                            .get("shell")
                            .and_then(crate::jsonc::Value::as_str)
                            .unwrap_or("/bin/sh")
                            .to_string(),
                        param: Some(
                            opts_value
                                .get("param")
                                .and_then(crate::jsonc::Value::as_str)
                                .unwrap_or("-c")
                                .to_string(),
                        ),
                        split_lines: opts_value
                            .get("splitLines")
                            .and_then(crate::jsonc::Value::as_bool)
                            .unwrap_or(false),
                        opts: *opts,
                    }
                },
                _ => match module_job(type_) {
                    Some(PresetJob::Module(def)) => PresetJob::ModuleOpts { def, opts: opts_value },
                    Some(other) => other,
                    None => PresetJob::Unknown(type_.clone()),
                },
            }
        },
    }
}

/// The jobs for a loaded config document: the modules array takes over
/// the structure, an absent array prints nothing, and a walk error
/// truncates the list at the entry that failed.
fn preset_jobs_from_config(config: &crate::config::Config) -> Vec<PresetJob> {
    config.entries.iter().map(entry_job).collect()
}

/// The `--list-modules` table: module names and descriptions are the
/// upstream ffModuleInfos data (MIT), in upstream registration order.
const MODULE_LIST: &[(&str, &str)] = &[
    ("Battery", "Print battery information"),
    ("BIOS", "Print first-stage bootloader information (name, version, release date, etc.)"),
    ("Bluetooth", "List connected Bluetooth devices"),
    ("BluetoothRadio", "List Bluetooth radios (supported versions, vendors, etc.)"),
    ("Board", "Print motherboard name and other information"),
    ("Bootmgr", "Print second-stage bootloader information (name, firmware, etc.)"),
    ("Break", "Print an empty line"),
    ("Brightness", "Print the current brightness level of your monitors"),
    ("Btrfs", "Print Linux BTRFS volumes"),
    ("Camera", "Print available cameras"),
    ("Chassis", "Print chassis type information (desktop, laptop, etc.)"),
    ("Codec", "Print hardware video acceleration codec types (decode / encode)"),
    ("Command", "Run custom shell scripts"),
    ("Colors", "Display the terminal's 16-color palette"),
    ("CPU", "Print CPU name, frequency, etc."),
    ("CPUCache", "Print CPU cache sizes"),
    ("CPUUsage", "Print CPU usage. Collecting data takes some time"),
    ("Cursor", "Print cursor style name"),
    ("Custom", "Print a custom string, with or without key"),
    ("DateTime", "Print the current date and time"),
    ("DE", "Print desktop environment name"),
    ("Display", "Print resolutions, refresh rates, etc"),
    ("Disk", "Print partitions, space usage, file system, etc"),
    ("DiskIO", "Print physical disk I/O throughput"),
    ("DNS", "Print configured DNS servers"),
    ("Editor", "Print information about the default editor ($VISUAL or $EDITOR)"),
    ("Font", "Print system font names"),
    ("Gamepad", "List connected gamepads"),
    ("GPU", "Print GPU names, memory sizes, types, etc"),
    ("Host", "Print your computer's product name"),
    ("Icons", "Print icon style name"),
    ("InitSystem", "Print init system (pid 1) name and version"),
    ("Kernel", "Print system kernel version"),
    ("Keyboard", "List connected keyboards"),
    ("LM", "Print login manager (desktop manager) name and version"),
    ("Loadavg", "Print system load averages"),
    ("Locale", "Print system locale name"),
    ("LocalIp", "List local IP addresses (IPv4 or IPv6), MAC addresses, etc"),
    ("Logo", "Query built-in logo for JSON output"),
    ("Media", "Print the name of the currently playing song"),
    ("Memory", "Print system memory usage information"),
    ("Monitor", "Same as Display module, but with a different default output format"),
    ("Mouse", "List connected mice"),
    ("NetIO", "Print network I/O throughput"),
    ("NPU", "Print information about Neural Processing Units"),
    ("OpenCL", "Print the highest OpenCL version supported by the GPU"),
    ("OpenGL", "Print the highest OpenGL version supported by the GPU"),
    ("OS", "Print the OS or Linux distribution name and version"),
    ("Packages", "List installed package managers and count of installed packages"),
    ("PhysicalDisk", "Print physical disk information"),
    ("PhysicalMemory", "Print system physical memory devices"),
    ("Player", "Print the music player name that is currently active"),
    ("PowerAdapter", "Print power adapter name and charging watts"),
    ("PowerProfile", "Print the active OS power profile"),
    ("Processes", "Print number of running processes and threads"),
    ("PublicIp", "Print your public IP address and related information"),
    ("Separator", "Print a separator line"),
    ("Shell", "Print the current shell name and version"),
    ("Sound", "Print sound devices, volume levels, etc"),
    ("Swap", "Print swap (paging file) space usage"),
    ("Terminal", "Print the current terminal name and version"),
    ("TerminalFont", "Print the font name and size used by the current terminal"),
    ("TerminalSize", "Print the current terminal size"),
    ("TerminalTheme", "Print the current terminal theme (foreground and background colors)"),
    ("Title", "Print the title, including your username and hostname"),
    ("Top", "Print processes with the highest CPU, memory or disk I/O usage"),
    ("Theme", "Print the current desktop environment theme"),
    ("TPM", "Print information about the Trusted Platform Module (TPM) security device"),
    ("Uptime", "Print how long the system has been running"),
    ("Users", "Print users who are currently logged in"),
    ("Version", "Print the Fastfetch version and build information"),
    ("Vulkan", "Print the highest Vulkan version supported by the GPU"),
    ("Wallpaper", "Print the file path of the current wallpaper"),
    ("Weather", "Print weather information"),
    ("WM", "Print the window manager name and version"),
    ("Wifi", "Print connected Wi-Fi info (SSID, connection and security protocol)"),
    ("WMTheme", "Print the current window manager theme"),
    ("Zpool", "Print ZFS storage pools"),
];

/// FASTFETCH_DATATEXT_STRUCTURE: the default preset as one colon string.
pub const DEFAULT_STRUCTURE_TEXT: &str = "Title:Separator:OS:Host:Kernel:Uptime:Packages:Shell:Display:DE:WM:WMTheme:Theme:Icons:Font:Cursor:Terminal:TerminalFont:CPU:GPU:Memory:Swap:Disk:LocalIp:Battery:PowerAdapter:Locale:Break:Colors";

/// listModules: the pretty numbered listing, or the shell-completion
/// "Name:description" form for `--list-modules autocompletion`.
pub fn list_modules(pretty: bool) {
    if !pretty {
        for (name, description) in MODULE_LIST {
            println!("{name}:{description}");
        }
        return;
    }
    // printf("%d)%s%-14s: %s\n", count, count > 9 ? " " : "  ", name, description)
    for (index, (name, description)) in MODULE_LIST.iter().enumerate() {
        let gap = if index >= 9 { " " } else { "  " };
        println!("{}){gap}{name:<14}: {description}", index + 1);
    }
}

/// FFColorRangeConfig: the green/yellow temperature thresholds. Every
/// temps module defaults to {60, 80}; physicaldisk overrides to {50, 70}.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TempRange {
    pub green: u8,
    pub yellow: u8,
}

impl Default for TempRange {
    fn default() -> Self {
        Self { green: 60, yellow: 80 }
    }
}

/// ffTempsParseJsonObject: the shared `temp` option value — a boolean
/// toggles the temperature read, null disables it, and an object sets the
/// green/yellow thresholds (integers 0-100; any other shape exits 480,
/// like upstream's usage errors).
pub(crate) fn parse_temp(value: &crate::jsonc::Value, range: &mut TempRange) -> bool {
    if let Some(enabled) = value.as_bool() {
        return enabled;
    }
    if matches!(value, crate::jsonc::Value::Null) {
        return false;
    }
    let crate::jsonc::Value::Object(entries) = value else {
        eprintln!("Error: usage: temp must be an object or a boolean");
        std::process::exit(480);
    };

    for (key, field) in [("green", &mut range.green), ("yellow", &mut range.yellow)] {
        let Some(raw) = entries.iter().rev().find(|(name, _)| name == key).map(|(_, v)| v) else {
            continue;
        };
        let Some(num) = crate::config::json_parse_uint32(raw, 100) else {
            eprintln!("Error: usage: temp.{key} must be an integer between 0 and 100");
            std::process::exit(480);
        };
        *field = num as u8;
    }
    true
}

/// The module list both output formats dispatch on: the fastfetch config's
/// modules when present, the -s structure when given, else the default
/// preset. Unknown tokens become Unknown jobs (hidden rows in text mode,
/// "Unknown module type" items in JSON mode); empty -s tokens are unknown
/// tokens too, like fastfetch's getdelim walk.
fn build_jobs(selected: &[String], structure_given: bool, config: Option<&crate::config::Config>) -> Vec<PresetJob> {
    let mut jobs: Vec<PresetJob> = if structure_given {
        // Module names match case-insensitively (ffStrEqualsIgnCase); anything
        // else keeps the token verbatim for the JSON path. A `-s` structure
        // ignores the config's modules entirely, like upstream's
        // `structure.length == 0 && configDoc` gate.
        selected
            .iter()
            .map(|name| module_job(name).unwrap_or(PresetJob::Unknown(name.clone())))
            .collect()
    } else if let Some(config) = config.filter(|config| config.document_loaded) {
        preset_jobs_from_config(config)
    } else {
        DEFAULT_PRESET.iter().filter_map(|name| module_job(name)).collect()
    };
    // The structureDisabled check runs before parsing each token, and
    // ffStrbufSeparatedContainIgnCaseNS answers "an empty list contains
    // only the empty segment" — with no --structure-disabled, that check
    // passes exactly for empty tokens, which are therefore never parsed.
    jobs.retain(|job| !matches!(job, PresetJob::Unknown(token) if token.is_empty()));
    jobs
}

/// The canonical `type` string of a JSON item ("cpu" → "CPU"), from the
/// same ffModuleInfos table --list-modules uses.
fn canonical_type(name: &str) -> &'static str {
    MODULE_LIST
        .iter()
        .find(|(canonical, _)| canonical.eq_ignore_ascii_case(name))
        .map(|(canonical, _)| *canonical)
        .unwrap_or("")
}

/// One `{type, result|error}` entry of --format json output. `stat` is
/// the per-module timing appended as the third key when display.stat is
/// on (yyjson_mut_obj_add_real on the array's last module).
pub struct JsonItem {
    pub type_name: String,
    pub outcome: JsonOutcome,
    pub stat: Option<f64>,
}

fn prepare_rate_modules(jobs: &[PresetJob]) {
    let wants = |name: &str| {
        jobs.iter().any(|job| {
            matches!(
                job,
                PresetJob::Module(module) if module.name == name
            ) || matches!(
                job,
                PresetJob::ModuleOpts { def, .. } if def.name == name
            )
        })
    };

    // The rate modules sample counters twice; start the clock before the
    // parallel detection runs, like fastfetch's ffPrepare* during option
    // parsing.
    if wants("top") {
        top::prepare();
    }
    if wants("cpuusage") {
        cpuusage::prepare();
    }
    if wants("netio") {
        netio::prepare();
    }
    if wants("diskio") {
        diskio::prepare();
    }

    // The network modules send their requests here too, once per module
    // instance in config order (`-s` jobs carry default options): a second
    // publicip or weather instance is an upstream hard error (exit 1).
    for job in jobs {
        let (name, entry) = match job {
            PresetJob::Module(module) => (module.name, None),
            PresetJob::ModuleOpts { def, opts } => (def.name, Some(*opts)),
            _ => continue,
        };
        match name {
            "publicip" => publicip::prepare_from_entry(entry),
            "weather" => weather::prepare_from_entry(entry),
            _ => {},
        }
    }
}

/// Runs the selected modules (or the default preset when no structure was
/// given) in structure order.
///
/// Like upstream, jobs run one after another on the calling thread: the
/// dlopen-heavy backends (NVML, VA-API, NSS) and glibc's loader/exit locks
/// deadlock when initialized concurrently, and upstream's watchdog-thread
/// network timeouts assume a single-threaded walk. Rows are emitted in
/// structure order.
/// Stamps the module's default key icon onto the rows it produced, like
/// ffOptionInitModuleArg filling moduleArgs.keyIcon before ffPrintLogoAndKey.
fn stamp_icons(rows: &mut [Row], name: &str) {
    let icon = crate::module_icons::icon_for(name);
    if icon.is_empty() {
        return;
    }
    for row in rows.iter_mut() {
        if row.key.is_some() {
            row.key_icon = icon;
        }
    }
}

/// The entry's `format` outputFormat under ffStrbufSetJsonVal semantics:
/// a string sets it, anything else clears it. An empty string (and every
/// non-string) leaves the module's default print — upstream branches on
/// outputFormat.length == 0. ffJsonConfigParseModuleArgs consumes the key
/// for every module; the module's print reads it back here.
pub(crate) fn entry_format(entry: Option<&crate::jsonc::Value>) -> Option<&str> {
    entry.and_then(|opts| opts.get("format")).and_then(crate::jsonc::Value::as_str).filter(|format| !format.is_empty())
}

/// ffJsonConfigParseModuleArgs: the common args one module entry carries.
/// `key`/`keyIcon` are ffStrbufSetJsonVal (strings set, anything else
/// clears), `keyColor`/`outputColor` run ffOptionParseColor on the string
/// value (non-strings clear; invalid colors exit 479 at the module's
/// parse, before its rows print), `keyWidth` is the u32 reinterpretation
/// of yyjson_get_uint. Pairs are visited in document order, so a
/// duplicate key wins last, and `type`/`condition` are consumed skips.
/// The `format` outputFormat stays in the entry — the module's print
/// reads it through entry_format.
pub(crate) fn parse_common_args(opts: Option<&crate::jsonc::Value>, instance: &Instance) -> CommonArgs {
    let colors = crate::cli::ColorState::from_instance(instance);
    let crate::jsonc::Value::Object(entries) = opts.unwrap_or(&crate::jsonc::Value::Null) else {
        return CommonArgs::default();
    };
    let mut args = CommonArgs::default();
    for (name, value) in entries {
        match name.as_str() {
            "type" | "condition" => {},
            "key" => {
                args.key = value.as_str().map(str::to_owned);
            },
            "keyIcon" => {
                args.key_icon = value.as_str().map(str::to_owned);
            },
            "keyColor" => {
                args.key_color = Some(
                    value
                        .as_str()
                        .map_or_else(String::new, |code| colors.parse_color_deferred(code, &instance.pending_exit)),
                );
            },
            "outputColor" => {
                args.output_color = Some(
                    value
                        .as_str()
                        .map_or_else(String::new, |code| colors.parse_color_deferred(code, &instance.pending_exit)),
                );
            },
            "keyWidth" => {
                let Some(num) = crate::config::json_parse_uint32(value, u32::from(u16::MAX)) else {
                    eprintln!("Error: usage: keyWidth must be an integer between 0 and 65535");
                    std::process::exit(480);
                };
                args.key_width = num;
            },
            _ => {},
        }
    }
    args
}

/// The PrintCtx the percent/temps formatters read: the pipe gate and
/// appendOutputColor's resolved tail color. The percent/temps modules
/// build their value strings before collect() stamps Row.common, so the
/// entry's outputColor resolves here (the module's when set, else
/// display.colorOutput).
pub(crate) fn print_ctx(instance: &Instance) -> crate::format::PrintCtx {
    let module = parse_common_args(instance.entry, instance)
        .output_color
        .unwrap_or_default();
    let output_color = if module.is_empty() { instance.display.color_output.clone() } else { module };
    crate::format::PrintCtx { pipe: instance.pipe, output_color }
}

/// ffPercentParseJsonObject against the module entry: the "percent" object
/// over the module's own defaults. green/yellow/type must be valid unsigned
/// integers (green/yellow <=100, type <=255); usage errors exit 480.
pub(crate) fn percent_config(entry: Option<&crate::jsonc::Value>, default: crate::format::PercentModuleConfig) -> crate::format::PercentModuleConfig {
    let mut config = default;
    let Some(value) = entry.and_then(|opts| opts.get("percent")) else {
        return config;
    };
    if !value.is_object() {
        eprintln!("Error: usage: percent must be an object");
        std::process::exit(480);
    }
    if let Some(green) = value.get("green") {
        let Some(num) = crate::config::json_parse_uint32(green, 100) else {
            eprintln!("Error: usage: percent.green must be an integer between 0 and 100");
            std::process::exit(480);
        };
        config.green = num as u8;
    }
    if let Some(yellow) = value.get("yellow") {
        let Some(num) = crate::config::json_parse_uint32(yellow, 100) else {
            eprintln!("Error: usage: percent.yellow must be an integer between 0 and 100");
            std::process::exit(480);
        };
        config.yellow = num as u8;
    }
    if let Some(kind) = value.get("type") {
        match crate::config::percent_type_flags(kind) {
            Ok(flags) => config.type_flags = flags,
            Err(error) => {
                eprintln!("{error}");
                std::process::exit(480);
            },
        }
    }
    config
}

/// The key-path arg lists: ffPrintLogoAndKey's DEFAULT sites expand the
/// custom key against {index, icon, module-name}; the self-expanding Type K
/// modules prebuild theirs against a module-specific FF_ARG list — the
/// layout below fixes the exact upstream order and each row supplies the
/// values, while `icon`/`module-name` come from the common args.
enum KeyArgs<'a> {
    Common { index: u32, icon: &'a str, module_name: &'a str },
    Prebuilt {
        layout: &'static [&'static str],
        extra: &'a [RowKeyArg],
        icon: &'a str,
        module_name: &'a str,
    },
}

/// Modules whose print prebuilds their key (their ffPrintLogoAndKey call
/// passes the built text with FF_PRINT_TYPE_NO_CUSTOM_KEY): the common
/// slots (keyColor/keyWidth/keyIcon/outputColor) still apply, but the
/// key template expands against the module's own arg list, so {index}
/// has no meaning and {} does not count into it.
const TYPE_K_KEY_MODULES: &[&str] = &[
    "battery",
    "bios",
    "bluetoothradio",
    "brightness",
    "btrfs",
    "codec",
    "cpucache",
    "disk",
    "diskio",
    "display",
    "loadavg",
    "localip",
    "monitor",
    "netio",
    "os",
    "physicaldisk",
    "swap",
    "zpool",
];

/// The exact upstream FF_ARG order each Type K module prebuilds its custom
/// key against. Every position is addressable both by name and by numeric
/// placeholder (`{}`/`{N}` index into this list). `icon` and `module-name`
/// resolve from the common args; the other names come from the row's
/// `key_args` (a missing one resolves to the empty string).
const TYPE_K_KEY_LAYOUT: &[(&str, &[&str])] = &[
    ("battery", &["index", "model-name", "icon", "module-name"]),
    ("bios", &["type", "icon", "module-name"]),
    ("bluetoothradio", &["index", "name", "icon", "module-name"]),
    ("brightness", &["index", "name", "icon", "module-name"]),
    ("btrfs", &["index", "name", "icon", "module-name"]),
    ("codec", &["index", "gpu", "direction", "icon", "module-name"]),
    ("cpucache", &["index", "level", "icon", "module-name"]),
    ("disk", &["mountpoint", "name", "mount-from", "icon", "index", "filesystem", "mountpoint-link", "name-link", "module-name"]),
    ("diskio", &["index", "name", "dev-path", "icon", "module-name"]),
    ("display", &["index", "name", "type", "icon", "module-name"]),
    ("loadavg", &["index", "duration", "icon", "module-name"]),
    ("localip", &["index", "ifname", "mac", "icon", "module-name"]),
    ("monitor", &["index", "name", "icon", "module-name"]),
    ("netio", &["index", "ifname", "icon", "module-name"]),
    ("os", &["sysname", "name", "icon", "module-name"]),
    ("physicaldisk", &["index", "name", "dev-path", "icon", "module-name"]),
    ("swap", &["index", "name", "icon", "module-name"]),
    ("zpool", &["index", "name", "guid", "icon", "module-name"]),
];

/// ffParseFormatString (format.c) over a custom key, through the shared
/// format-args engine (src/format_args.rs): the spec grammar — `{}`/`{0}`
/// sequential positionals, numeric and named args (case-insensitive),
/// `{#color}`/`{#}` (pipe drops both), `{{` escapes, `{-}` stopping the
/// expansion, the `{?arg}`…`{?}`/`{/arg}`…`{/}` conditionals, `{$env}`/
/// `{$N}` constants, `~` ranges and the truncation specs `:`/`<`/`>`/`|`
/// — all resolve against either ffPrintLogoAndKey's {index, icon,
/// module-name} list or a Type K module's own FF_ARG list (the static
/// layout below plus the row's `key_args`). Invalid placeholders mirror
/// upstream's appendInvalidPlaceholder bytes; an invalid `{#color}`
/// defers its exit(479) into `pending` like the common-arg colors.
fn expand_key(
    template: &str,
    args: &KeyArgs<'_>,
    instance: &Instance,
) -> String {
    let (list, positional_len): (Vec<crate::format_args::FormatArg<'_>>, u32) = match args {
        KeyArgs::Common { index, icon, module_name } => (
            vec![
                crate::format_args::FormatArg { name: "index", value: crate::format_args::ArgValue::UInt(*index) },
                crate::format_args::FormatArg { name: "icon", value: crate::format_args::ArgValue::Str(icon) },
                crate::format_args::FormatArg { name: "module-name", value: crate::format_args::ArgValue::Str(module_name) },
            ],
            3,
        ),
        KeyArgs::Prebuilt { layout, extra, icon, module_name } => {
            let mut list = Vec::with_capacity(layout.len());
            for name in *layout {
                let value = match *name {
                    "icon" => crate::format_args::ArgValue::Str(icon),
                    "module-name" => crate::format_args::ArgValue::Str(module_name),
                    other => extra.iter().find(|arg| arg.name == other).map_or(
                        crate::format_args::ArgValue::Str(""),
                        |arg| match &arg.value {
                            KeyArgValue::Str(value) => crate::format_args::ArgValue::Str(value),
                            KeyArgValue::UInt(value) => crate::format_args::ArgValue::UInt(*value),
                            KeyArgValue::UInt64(value) => crate::format_args::ArgValue::UInt64(*value),
                        },
                    ),
                };
                list.push(crate::format_args::FormatArg { name, value });
            }
            (list, layout.len() as u32)
        },
    };
    let env = crate::format_args::EngineEnv::new(instance);
    crate::format_args::parse_format_string(template, &list, positional_len, &env)
}

/// Upstream error sites that pass FF_PRINT_TYPE_NO_CUSTOM_KEY: their
/// error rows keep the built-in key text under a custom key, while the
/// colors/width/icon slots still apply (only the text is skipped).
const ERROR_FIXED_KEY: &[&str] = &["break", "codec", "colors", "diskio", "dns", "logo", "separator", "title"];

/// Stamps one job's common args onto the rows it produced: every row
/// carries the colors/width/icon slots, and rows that print a key get the
/// custom key expanded with ffPrintLogoAndKey's {index}/{icon}/
/// {module-name} args. Keyless rows never take a key override; error rows
/// of the NO_CUSTOM_KEY sites keep their text.
pub(crate) fn stamp_common(rows: &mut [Row], args: &CommonArgs, module: &str, instance: &Instance) {
    // Keyed rows carry the slots even when empty — an empty-string
    // keyColor explicitly clears back to the display default, which the
    // renderer resolves through the same Some-iff-set rule upstream uses.
    // Keyless rows (the title) never pass through ffPrintLogoAndKey
    // upstream and so carry no module args at all; the custom module's
    // bare rows get theirs from stamp_custom instead.
    let has_custom = args.key.as_deref().is_some_and(|key| !key.is_empty() && key != " ");
    let error_fixed = ERROR_FIXED_KEY.contains(&module);
    let module_name = instance.display_name(module);
    let default_icon = crate::module_icons::icon_for(module);
    for row in rows.iter_mut() {
        // The late placeholder carries the entry so the renderer can
        // stamp the rows its detection expands into.
        if row.key.is_none() && !matches!(row.kind, Kind::Late(..)) {
            continue;
        }
        row.common = Some(args.clone());
        if has_custom && !(error_fixed && matches!(row.kind, Kind::Error)) {
            let icon = args.key_icon.as_deref().unwrap_or(default_icon);
            // A row with no module-specific args (an error row, or a
            // compact/alternate print path that used FF_PRINT_TYPE_DEFAULT
            // upstream) keeps ffPrintLogoAndKey's common {index, icon,
            // module-name} list even on a Type K module.
            let layout = if TYPE_K_KEY_MODULES.contains(&module) && !row.key_args.is_empty() {
                TYPE_K_KEY_LAYOUT.iter().find(|(name, _)| *name == module).map(|(_, layout)| *layout)
            } else {
                None
            };
            let key_args = match layout {
                Some(layout) => KeyArgs::Prebuilt { layout, extra: &row.key_args, icon, module_name },
                None => KeyArgs::Common { index: row.key_index, icon, module_name },
            };
            row.key_override = Some(expand_key(args.key.as_deref().unwrap_or_default(), &key_args, instance));
        }
    }
}

/// The custom module's rows: its default key is the magic `" "`, so a
/// custom key turns the bare row into a keyed one.
fn stamp_custom(rows: &mut [Row], args: &CommonArgs, instance: &Instance) {
    let module_name = instance.display_name("custom");
    let icon = args
        .key_icon
        .as_deref()
        .unwrap_or_else(|| crate::module_icons::icon_for("custom"));
    for row in rows.iter_mut() {
        row.common = Some(args.clone());
        // The default and the magic key print bare; the empty string
        // falls back to the module name like every other module.
        let key = match args.key.as_deref() {
            None | Some(" ") => continue,
            Some("") => module_name.to_string(),
            Some(custom) => {
                let key_args = KeyArgs::Common { index: row.key_index, icon, module_name };
                expand_key(custom, &key_args, instance)
            },
        };
        row.key = Some(key);
    }
}

/// fastfetch.c run(): the JSON-config prepare pass (ffPrintJsonConfig's
/// prepare=true) parses the options of the modules prepareModuleJsonObject
/// handles — command, diskio, netio, publicip, top, weather; cpuusage only
/// primes its counters — BEFORE ffStart, so their common-arg color errors
/// abort before any output (no reset, no logo, no rows). Every other
/// module parses lazily in the print pass and keeps the deferred exit.
pub fn prepare_pass(
    selected: &[String],
    structure_given: bool,
    config: Option<&crate::config::Config>,
    instance: &Instance,
) {
    // `-s` ignores the config's modules entirely, like upstream's
    // `structure.length == 0 && configDoc` gate.
    if structure_given {
        return;
    }
    let jobs = build_jobs(selected, structure_given, config);
    for job in &jobs {
        let opts = match job {
            PresetJob::ModuleOpts { def, opts }
                if matches!(def.name, "command" | "diskio" | "netio" | "publicip" | "top" | "weather") =>
            {
                Some(*opts)
            },
            PresetJob::Command { opts, .. } => *opts,
            _ => None,
        };
        if let Some(opts) = opts {
            parse_common_args(Some(opts), instance);
            if let Some((code, message)) = instance.pending_exit.borrow_mut().take() {
                eprintln!("{message}");
                std::process::exit(code);
            }
        }
    }
}

pub fn collect(
    selected: &[String],
    structure_given: bool,
    config: Option<&crate::config::Config>,
    instance: &Instance,
    stats: &mut Vec<(usize, f64)>,
) -> Vec<Row> {
    let jobs = build_jobs(selected, structure_given, config);
    prepare_rate_modules(&jobs);

    let mut rows = Vec::new();
    // display.stat: one boundary/ms entry per module, the boundary being
    // the row count when the module finished. The printer emits the
    // timing line when it reaches the boundary.
    let stat_on = instance.stat >= 0;
    // Structure order wins: `-s b:os:a` prints rows in exactly that
    // order, like fastfetch's structure loop. Duplicates allowed.
    // Unknown tokens are the hidden "<no implementation provided>"
    // error rows and never print.
    for job in &jobs {
        let started = if stat_on { crate::spin::time_get_tick() } else { 0.0 };
        match job {
            PresetJob::Module(module) => {
                let mut produced = (module.run)(instance);
                stamp_icons(&mut produced, module.name);
                rows.extend(produced);
            },
            PresetJob::ModuleOpts { def, opts } => {
                // logo/separator/break have no ffJsonConfigParseModuleArgs
                // arm upstream; their entries carry only their own keys.
                let args = if matches!(def.name, "logo" | "separator" | "break") {
                    CommonArgs::default()
                } else {
                    parse_common_args(Some(opts), instance)
                };
                // A deferred color exit stops the structure loop right
                // here, before the failing module prints anything —
                // except for the prepare-pass modules, whose args parsed
                // before ffStart upstream, so their errors abort before
                // any output (no reset, no logo, no rows).
                if instance.pending_exit.borrow().is_some() {
                    if matches!(def.name, "command" | "diskio" | "netio" | "publicip" | "top" | "weather")
                        && let Some((code, message)) = instance.pending_exit.borrow_mut().take()
                    {
                        eprintln!("{message}");
                        std::process::exit(code);
                    }
                    break;
                }
                // Each object entry runs with its own options: the job
                // gets a private instance carrying the entry.
                let mut job_instance = instance.clone();
                job_instance.entry = Some(opts);
                let mut produced = (def.run)(&job_instance);
                stamp_icons(&mut produced, def.name);
                stamp_common(&mut produced, &args, def.name, &job_instance);
                // A {#color} failure inside the key template fires after
                // run(): upstream's print dies in ffPrintLogoAndKey, so
                // this module's rows never print either.
                if job_instance.pending_exit.borrow().is_some() {
                    // The state was set on the per-entry clone; lift it to
                    // the outer instance for the renderer's exit point.
                    *instance.pending_exit.borrow_mut() = job_instance.pending_exit.borrow().clone();
                    break;
                }
                rows.extend(produced);
            },
            // ffPrintError(line, 0, nullptr, FF_PRINT_TYPE_NO_CUSTOM_KEY,
            // "<no implementation provided>"): visible only with
            // display.showErrors. The moduleArgs are null here, so the
            // row carries no key icon and no common args.
            PresetJob::Unknown(token) => {
                if instance.show_errors {
                    rows.push(Row::error(token, "<no implementation provided>"));
                }
            },
            // The custom module's default key is the magic " ", so its
            // rows are keyless unless the entry sets a key.
            PresetJob::Custom { format, opts } => {
                let args = parse_common_args(*opts, instance);
                if instance.pending_exit.borrow().is_some() {
                    break;
                }
                let mut produced = custom::render_rows(format, instance);
                stamp_icons(&mut produced, "custom");
                stamp_custom(&mut produced, &args, instance);
                if instance.pending_exit.borrow().is_some() {
                    break;
                }
                rows.extend(produced);
            },
            // The command module parses its args in the prepare pass, so
            // a color error aborts before any output; a {#color} failure
            // inside the key template fires in the print pass and keeps
            // the deferred exit below.
            PresetJob::Command {
                text,
                shell,
                param,
                split_lines,
                opts,
            } => {
                let args = parse_common_args(*opts, instance);
                if let Some((code, message)) = instance.pending_exit.borrow_mut().take() {
                    eprintln!("{message}");
                    std::process::exit(code);
                }
                let mut produced = command::run_text(
                    text,
                    shell,
                    param.as_deref(),
                    *split_lines,
                    instance,
                );
                stamp_icons(&mut produced, "command");
                stamp_common(&mut produced, &args, "command", instance);
                if instance.pending_exit.borrow().is_some() {
                    break;
                }
                rows.extend(produced);
            },
        }
        if stat_on {
            stats.push((rows.len(), crate::spin::time_get_tick() - started));
        }
    }
    // ffPrintError's gate: module parse/runtime error rows stay hidden
    // unless display.showErrors. JSON mode is unaffected — its errors
    // ride the result objects.
    if !instance.show_errors {
        rows.retain(|row| !matches!(row.kind, Kind::Error));
    }
    rows
}

/// --format json: one {type, result|error} item per structure entry, in
/// structure order. Unknown tokens print their verbatim spelling.
pub fn collect_json(
    selected: &[String],
    structure_given: bool,
    config: Option<&crate::config::Config>,
    instance: &Instance,
) -> Vec<JsonItem> {
    let jobs = build_jobs(selected, structure_given, config);
    prepare_rate_modules(&jobs);

    let mut items = Vec::new();
    let stat_on = instance.stat >= 0;
    for job in &jobs {
        let started = if stat_on { crate::spin::time_get_tick() } else { 0.0 };
        let mut item = match job {
            PresetJob::Module(module) => JsonItem {
                type_name: canonical_type(module.name).to_string(),
                // A module without a ported generator still prints the
                // fixed upstream error for generator-less modules. Bare
                // Custom is the exception: upstream renders its (empty)
                // format string as the JSON result instead of erroring.
                outcome: match module.json {
                    Some(json) => (json)(instance),
                    None if module.name == "custom" => custom::json("", instance),
                    None => JsonOutcome::Unsupported,
                },
                stat: None,
            },
            PresetJob::ModuleOpts { def, opts } => {
                let mut instance = instance.clone();
                instance.entry = Some(opts);
                // The parse pass runs before generateJsonResult in JSON
                // mode too, so common-arg color errors abort before any
                // of the document is written (nothing precedes the dump).
                if !matches!(def.name, "logo" | "separator" | "break") {
                    parse_common_args(Some(opts), &instance);
                    if let Some((code, message)) = instance.pending_exit.borrow_mut().take() {
                        eprintln!("{message}");
                        std::process::exit(code);
                    }
                }
                JsonItem {
                    type_name: canonical_type(def.name).to_string(),
                    outcome: def.json.map_or(JsonOutcome::Unsupported, |json| (json)(&instance)),
                    stat: None,
                }
            },
            PresetJob::Unknown(token) => JsonItem {
                type_name: token.clone(),
                outcome: JsonOutcome::Error("Unknown module type".to_string()),
                stat: None,
            },
            PresetJob::Custom { format, opts } => {
                parse_common_args(*opts, instance);
                if let Some((code, message)) = instance.pending_exit.borrow_mut().take() {
                    eprintln!("{message}");
                    std::process::exit(code);
                }
                JsonItem {
                    type_name: "Custom".to_string(),
                    outcome: custom::json(format, instance),
                    stat: None,
                }
            },
            PresetJob::Command {
                text,
                shell,
                param,
                split_lines,
                opts,
            } => {
                parse_common_args(*opts, instance);
                if let Some((code, message)) = instance.pending_exit.borrow_mut().take() {
                    eprintln!("{message}");
                    std::process::exit(code);
                }
                JsonItem {
                    type_name: "Command".to_string(),
                    outcome: command::json(text, shell, param.as_deref(), *split_lines, instance),
                    stat: None,
                }
            },
        };
        if stat_on {
            item.stat = Some(crate::spin::time_get_tick() - started);
        }
        items.push(item);
    }
    items
}

#[cfg(test)]
mod preset_tests {
    use super::{module_job, PresetJob, REGISTRY, MODULE_LIST};

    fn job_names(jobs: &[PresetJob]) -> Vec<String> {
        jobs.iter()
            .map(|job| match job {
                PresetJob::Module(module) => module.name.to_string(),
                PresetJob::ModuleOpts { def, .. } => format!("opts:{}", def.name),
                PresetJob::Unknown(token) => format!("unknown:{token}"),
                PresetJob::Custom { format, .. } => format!("custom:{format}"),
                PresetJob::Command { text, .. } => format!("command:{text}"),
            })
            .collect()
    }

    #[test]
    fn module_list_covers_the_registry() {
        // --list-modules and the registry must stay in lockstep: every
        // listed name selects a module, and no module goes unlisted.
        assert_eq!(MODULE_LIST.len(), REGISTRY.len());
        let mut listed: Vec<String> =
            MODULE_LIST.iter().map(|(name, _)| name.to_ascii_lowercase()).collect();
        let mut registered: Vec<&str> = REGISTRY.iter().map(|module| module.name).collect();
        listed.sort_unstable();
        registered.sort_unstable();
        assert_eq!(listed, registered);
        for (name, _) in MODULE_LIST {
            assert!(module_job(name).is_some(), "{name} does not select a module");
        }
    }

    #[test]
    fn fastfetch_config_preset_parses() {
        let config = r#"
// this is a JSONC comment
{
    "$schema": "https://github.com/fastfetch-cli/fastfetch/raw/dev/doc/json/schema.json",
    "logo": {"type": "small"},
    /* block comment, ignored */
    "modules": [
        "title",
        "separator",
        // comments inside the array too
        "os", "host",
        "break",
        {"type": "custom", "format": "hello {#red}world"},
        {"type": "os", "key": "ignored"},
        "colors",
    ],
}
"#;
        let config = crate::config::for_test(config);
        assert!(config.document_loaded);
        let jobs = super::preset_jobs_from_config(&config);
        assert_eq!(
            job_names(&jobs),
            [
                "title",
                "separator",
                "os",
                "host",
                "break",
                "custom:hello {#red}world",
                "opts:os",
                "colors",
            ]
        );

        // A loaded document with no modules key prints nothing (upstream:
        // printJsonConfig returns early) instead of the default preset.
        let config = crate::config::for_test(r#"{"logo": null}"#);
        assert!(config.document_loaded);
        assert!(config.logo_none);
        assert!(super::preset_jobs_from_config(&config).is_empty());
    }

    #[test]
    fn custom_without_format_still_prints() {
        let config = crate::config::for_test(r#"{"modules": [{"type": "custom"}]}"#);
        let jobs = super::preset_jobs_from_config(&config);
        // An object carrying only "type" behaves like the bare string; the
        // custom module's default (empty) format prints the same empty row.
        assert_eq!(job_names(&jobs), ["custom"]);
    }

    #[test]
    fn command_job_carries_options() {
        let config =
            crate::config::for_test(r#"{"modules": [{"type": "command", "text": "echo hi", "splitLines": true}]}"#);
        let jobs = super::preset_jobs_from_config(&config);
        match &jobs[0] {
            PresetJob::Command {
                text,
                shell,
                param,
                split_lines,
                ..
            } => {
                assert_eq!(text, "echo hi");
                assert_eq!(shell, "/bin/sh");
                assert_eq!(param.as_deref(), Some("-c"));
                assert!(split_lines);
            },
            _other => panic!("expected command job"),
        }
    }
}
