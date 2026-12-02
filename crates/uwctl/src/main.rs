//! `uwctl` — command-line front end for `uwec`.
//!
//! Built without features it is read-only: no command can write to the EC.
//! With `--features writes` it gains `boost` and `mode`, and each of them
//! still needs `--yes` before it changes anything.

use std::fmt::Write as _;
use std::io::Write as _;
use std::path::PathBuf;
use std::str::FromStr;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand, ValueEnum};
use uwec::{regs, EcTransport, Identity, OperatingMode, Status};

/// The EC transport of this platform: ACPI-WMI on Windows, the `uwec` kernel
/// module on Linux.
#[cfg(windows)]
use uwec_win::WmiTransport as Transport;
#[cfg(not(windows))]
use uwec_linux::LinuxTransport as Transport;

#[cfg(feature = "writes")]
mod write_cmds;
#[cfg(feature = "writes")]
use write_cmds::{ModeArg, OnOff};
use uwctl::gpu;

#[cfg(all(feature = "writes", windows))]
const BUILD_NOTE: &str = "boost, activate and mode write to the EC, need --yes for every write, and are refused while the OEM console's service runs";
#[cfg(all(feature = "writes", not(windows)))]
const BUILD_NOTE: &str = "boost, activate and mode write to the EC and need --yes for every write";
#[cfg(not(feature = "writes"))]
const BUILD_NOTE: &str = "read-only build: no command writes to the EC";

#[derive(Parser)]
#[command(
    name = "uwctl",
    version,
    about = "Control and monitor the Uniwill/Tongfang EC: a replacement for the OEM control console",
    after_help = BUILD_NOTE
)]
struct Cli {
    /// Also append the output to this file (on Windows the only way to capture an elevated run)
    #[arg(short, long, global = true)]
    out: Option<PathBuf>,

    /// Print how long the EC accesses took
    #[arg(long, global = true)]
    timing: bool,

    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Identify the EC: project, capabilities, mode byte
    Id,
    /// Temperatures, fan speeds and the operating mode
    Status,
    /// GPU temperature, power and load from the NVIDIA driver (no EC access, no elevation needed)
    Gpu,
    /// Raw register access (read-only in this build)
    Raw {
        #[command(subcommand)]
        command: Raw,
    },
    /// List the WMI instances that expose the EC
    #[cfg(windows)]
    Instances {
        /// Read register 0x740 (project id) through every instance
        #[arg(long)]
        probe: bool,
    },
    /// Turn Fan Boost (what the OEM fan key does) on or off
    #[cfg(feature = "writes")]
    Boost {
        #[arg(value_enum)]
        state: OnOff,
        /// Apply; without it the command only prints what it would do
        #[arg(long)]
        yes: bool,
        /// Write even though the OEM console is running
        #[arg(long)]
        coexist: bool,
    },
    /// Set the EC's activation bit (0x741 bit 0) when it is clear; the EC only keeps power limits while it is set
    #[cfg(feature = "writes")]
    Activate {
        /// Apply; without it the command only prints what it would do
        #[arg(long)]
        yes: bool,
        /// Write even though the OEM console is running
        #[arg(long)]
        coexist: bool,
    },
    /// Switch the operating mode: mode byte, power limits, fan control bits
    #[cfg(feature = "writes")]
    Mode {
        #[arg(value_enum)]
        mode: ModeArg,
        /// Apply; without it the command only prints what it would do
        #[arg(long)]
        yes: bool,
        /// Write even though the OEM console is running
        #[arg(long)]
        coexist: bool,
    },
}

#[derive(Subcommand)]
enum Raw {
    /// Read one or more registers
    Read {
        #[arg(required = true, value_name = "ADDRESS")]
        address: Vec<Reg>,
    },
    /// Read a range of registers (inclusive)
    Dump {
        start: Reg,
        end: Reg,
        #[arg(short, long, value_enum, default_value_t = DumpFormat::Hex)]
        format: DumpFormat,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
enum DumpFormat {
    /// 16 bytes per row with ASCII
    Hex,
    /// one `0xADDR=VALUE` per line, for diffing snapshots
    Pairs,
    /// a single JSON object
    Json,
}

/// Register address: hex by default (`740`, `0x740`), decimal with `0d`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Reg(u16);

impl FromStr for Reg {
    type Err = String;

    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        let t = s.trim().replace('_', "");
        let bad = || format!("`{s}` is not a register address (hex by default, e.g. 0x740; decimal as 0d1856)");
        let (digits, radix) = if let Some(h) = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
            (h, 16)
        } else if let Some(d) = t.strip_prefix("0d").or_else(|| t.strip_prefix("0D")) {
            (d, 10)
        } else {
            (t.as_str(), 16)
        };
        if digits.is_empty() {
            return Err(bad());
        }
        u16::from_str_radix(digits, radix).map(Self).map_err(|_| bad())
    }
}

impl std::fmt::Display for Reg {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "0x{:03X}", self.0)
    }
}

/// Everything printed goes through `Report` so that `--out` can also append
/// it to a file.
struct Report {
    buf: String,
    path: Option<PathBuf>,
}

impl Report {
    fn new(path: Option<PathBuf>) -> Self {
        Self { buf: String::new(), path }
    }

    fn line(&mut self, s: impl AsRef<str>) {
        self.buf.push_str(s.as_ref());
        self.buf.push('\n');
    }

    fn finish(self) -> Result<()> {
        print!("{}", self.buf);
        std::io::stdout().flush()?;
        if let Some(p) = &self.path {
            if let Some(dir) = p.parent() {
                std::fs::create_dir_all(dir).with_context(|| format!("cannot create {}", dir.display()))?;
            }
            let mut f = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(p)
                .with_context(|| format!("cannot open {}", p.display()))?;
            let args: Vec<String> = std::env::args().skip(1).collect();
            writeln!(f, "# {} uwctl {}", iso_utc(), args.join(" "))?;
            f.write_all(self.buf.as_bytes())?;
        }
        Ok(())
    }
}

fn main() -> std::process::ExitCode {
    let cli = Cli::parse();
    match run(cli) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("uwctl: {err:#}");
            if let Some(h) = hint(&err) {
                eprintln!("hint: {h}");
            }
            std::process::ExitCode::FAILURE
        }
    }
}

fn hint(err: &anyhow::Error) -> Option<String> {
    let text = format!("{err:#}");
    if text.contains("0x80041003") {
        Some("run uwctl from an elevated (administrator) prompt; the EC WMI method refuses everyone else".into())
    } else if text.contains("no WMI EC interface") {
        Some("this firmware does not expose root\\WMI\\AcpiTest_MULong: stop here and report".into())
    } else if text.contains("the uwec module is not loaded") {
        Some("build and load it first: sudo kernel/install.sh from the source tree (see the Linux section of the README)".into())
    } else {
        None
    }
}

fn run(cli: Cli) -> Result<()> {
    let mut report = Report::new(cli.out.clone());
    match cli.command {
        Command::Id => {
            let mut t = Transport::connect()?;
            let started = Instant::now();
            let id = Identity::read(&mut t)?;
            cmd_id(&mut report, &id, &t, started, cli.timing);
        }
        Command::Status => {
            let mut t = Transport::connect()?;
            let started = Instant::now();
            let s = Status::read(&mut t)?;
            cmd_status(&mut report, &s, started, cli.timing);
        }
        Command::Gpu => cmd_gpu(&mut report)?,
        Command::Raw { command } => match command {
            Raw::Read { address } => {
                let mut t = Transport::connect()?;
                let started = Instant::now();
                for a in &address {
                    match t.read(a.0) {
                        Ok(v) => report.line(format!("{a} = 0x{v:02X}  ({v})")),
                        Err(e) => report.line(format!("{a} = ??  ({e})")),
                    }
                }
                timing_line(&mut report, cli.timing, address.len(), started);
            }
            Raw::Dump { start, end, format } => {
                if end < start {
                    bail!("end {end} is below start {start}");
                }
                let n = usize::from(end.0 - start.0) + 1;
                if n > 4096 {
                    bail!("refusing to read {n} registers at once (limit 4096; over WMI one read takes about 125 ms)");
                }
                let mut t = Transport::connect()?;
                let mut buf: Vec<Option<u8>> = vec![None; n];
                let mut failures = 0usize;
                let started = Instant::now();
                eprintln!("reading {n} registers from {start} to {end}...");
                for (i, slot) in buf.iter_mut().enumerate() {
                    let addr = start.0.wrapping_add(i as u16);
                    match t.read(addr) {
                        Ok(v) => *slot = Some(v),
                        Err(e) => {
                            failures += 1;
                            eprintln!("\r  {addr}: read failed: {e}");
                        }
                    }
                    if (i + 1) % 16 == 0 && i + 1 < n {
                        eprint!("\r  {} / {n}", i + 1);
                        std::io::stderr().flush()?;
                    }
                }
                eprintln!();
                if failures > 0 {
                    eprintln!("{failures} of {n} reads failed; they are shown as ??");
                }
                match format {
                    DumpFormat::Hex => hexdump(&mut report, start.0, &buf),
                    DumpFormat::Pairs => pairs(&mut report, start.0, &buf),
                    DumpFormat::Json => json_dump(&mut report, start.0, &buf)?,
                }
                timing_line(&mut report, cli.timing, n, started);
            }
        },
        #[cfg(windows)]
        Command::Instances { probe } => cmd_instances(&mut report, probe)?,
        #[cfg(feature = "writes")]
        Command::Boost { state, yes, coexist } => write_cmds::boost(&mut report, state == OnOff::On, yes, coexist)?,
        #[cfg(feature = "writes")]
        Command::Activate { yes, coexist } => write_cmds::activate(&mut report, yes, coexist)?,
        #[cfg(feature = "writes")]
        Command::Mode { mode, yes, coexist } => write_cmds::mode(&mut report, mode, yes, coexist)?,
    }
    report.finish()
}

fn timing_line(report: &mut Report, enabled: bool, reads: usize, started: Instant) {
    if !enabled {
        return;
    }
    let ms = started.elapsed().as_secs_f64() * 1000.0;
    let per = if reads > 0 { ms / reads as f64 } else { 0.0 };
    report.line(format!("timing          {reads} reads in {ms:.0} ms ({per:.0} ms per read)"));
}

/// The lines `uwctl id` starts with. On Windows they name the WMI instance
/// that answers.
#[cfg(windows)]
fn transport_rows(r: &mut Report, t: &Transport) {
    r.line(format!("{:<16}{}  ({}\\AcpiTest_MULong.GetSetULong)", "transport", t.name(), uwec_win::NAMESPACE));
    r.line(format!("{:<16}{}", "instance", t.instance().name));
}

#[cfg(not(windows))]
fn transport_rows(r: &mut Report, t: &Transport) {
    r.line(format!("{:<16}{}", "transport", t.describe()));
}

fn cmd_id(r: &mut Report, id: &Identity, t: &Transport, started: Instant, timing: bool) {
    macro_rules! row {
        ($key:literal, $($arg:tt)*) => {{
            r.line(format!("{:<16}{}", $key, format!($($arg)*)));
        }};
    }
    transport_rows(r, t);
    let project = match (id.project_name(), id.project_name_if_doubled()) {
        (Some(n), _) => format!("0x{:02X}  {n}  (documented project)", id.project_id),
        (None, Some(n)) => format!("0x{:02X}  = {n} stored x 2  (documented project)", id.project_id),
        (None, None) => format!("0x{:02X}  (not a documented project)", id.project_id),
    };
    row!("project id", "{}", project);
    row!("gm5tg family", "{}", if id.is_gm5tg_family() { "yes" } else { "no or unknown" });
    row!("ec version", "0x{:02X}.0x{:02X}  ({}.{})", id.ec_version, id.ec_subversion, id.ec_version, id.ec_subversion);
    row!("bios project", "0x{:02X}", id.bios_project_id);
    row!("system id", "0x{:02X}", id.system_id);
    row!("module ids", "0x{:02X} / gpu 0x{:02X} / kb 0x{:02X}", id.module_id, id.gpu_module_id, id.kb_id);
    let mut caps = format!("0x{:02X}", id.ec_caps);
    if id.ramfan_1p5() {
        caps.push_str("  RamFan 1.5 (fan tables in RAM)");
    }
    if id.lightbar() {
        caps.push_str("  RGB light bar");
    }
    if id.ec_caps & regs::EC_CAPS_BIT_LED_VENDOR != 0 {
        caps.push_str("  LED vendor bit");
    }
    row!("ec caps", "{}", caps);
    row!("adapter caps", "0x{:02X}  turbo supported: {}", id.adapter_caps, if id.turbo_supported() { "yes" } else { "no" });
    row!("fan mode", "0x{:02X}  {}  boost {}", id.fan_mode, OperatingMode::from_fan_mode(id.fan_mode).as_str(), if id.fan_mode & regs::FAN_MODE_BIT_BOOST != 0 { "on" } else { "off" });
    row!("ap exist", "0x{:02X}  EC activation (bit 0): {}", id.ap_exist, if id.control_app_present() { "set" } else { "clear" });
    row!("default mode", "0x{:02X}  default is {}", id.default_mode, if id.default_mode & (1 << 4) != 0 { "gaming" } else { "other" });
    timing_line(r, timing, 13, started);
}

pub(crate) fn cmd_status(r: &mut Report, s: &Status, started: Instant, timing: bool) {
    let mode = match s.mode {
        OperatingMode::Unknown(bits) => format!("unknown (mode bits 0x{bits:02X})"),
        m => m.as_str().to_string(),
    };
    let line = |label: &str, temp: &str, rpm: u16, duty: u8| format!("{label:<6} {temp:>6}   fan {rpm:>4} rpm   duty {duty:>3} %");
    r.line(format!("mode            {mode}  (FAN_MODE 0x{:02X})", s.fan_mode));
    r.line(format!("fan boost       {}{}", if s.fan_boost { "requested" } else { "off" }, if s.fan_boost_active { ", running" } else { "" }));
    r.line(line("CPU", &format!("{} °C", s.cpu_temp_c), s.cpu_fan_rpm, s.cpu_fan_duty_pct));
    // The GPU temperature comes from the NVIDIA driver: no EC register on
    // this board holds it (docs/VALIDATION.md, section 3).
    let gpu_reading = gpu::read(0);
    let temp = match &gpu_reading {
        Ok(g) => g.temp_c.map_or_else(|| "-- °C".to_string(), |t| format!("{t} °C")),
        Err(_) => "-- °C".to_string(),
    };
    r.line(line("GPU", &temp, s.gpu_fan_rpm, s.gpu_fan_duty_pct));
    match &gpu_reading {
        Ok(g) => {
            let power = g.power_mw.map_or_else(|| "-- W".to_string(), |p| format!("{:.1} W", f64::from(p) / 1000.0));
            let load = g.utilization.map_or_else(|| "-- %".to_string(), |u| format!("{} %", u.gpu));
            r.line(format!("gpu (driver)    load {load}, {power}; temperature from the NVIDIA driver"));
        }
        Err(e) => r.line(format!("gpu (driver)    temperature unavailable: {e}")),
    }
    r.line(format!("power           {}, battery {} %", if s.ac_present { "on AC" } else { "on battery" }, s.battery_pct));
    timing_line(r, timing, 11, started);
}

/// `uwctl gpu`: needs neither the EC nor elevation.
fn cmd_gpu(r: &mut Report) -> Result<()> {
    let reading = gpu::read(0)?;
    let dash = |what: &str| format!("-- {what}");
    r.line(format!("gpu              {} (GPU 0 of {})", gpu::name(0).unwrap_or_default(), gpu::count().unwrap_or(1)));
    r.line(format!("temperature      {}", reading.temp_c.map_or_else(|| dash("°C (asleep)"), |t| format!("{t} °C"))));
    r.line(format!("power            {}", reading.power_mw.map_or_else(|| dash("W"), |p| format!("{:.1} W", f64::from(p) / 1000.0))));
    r.line(format!(
        "load             {}",
        reading.utilization.map_or_else(|| dash("%"), |u| format!("{} %", u.gpu))
    ));
    Ok(())
}

#[cfg(windows)]
fn cmd_instances(r: &mut Report, probe: bool) -> Result<()> {
    use uwec_win::NAMESPACE;

    let instances = Transport::list_instances(NAMESPACE)?;
    if instances.is_empty() {
        bail!("no {NAMESPACE}\\AcpiTest_MULong instances: this firmware exposes no WMI EC interface");
    }
    for (i, inst) in instances.iter().enumerate() {
        let mut line = format!("{i}: {}   [{}]", inst.name, inst.path);
        if probe {
            let outcome = Transport::with_instance(NAMESPACE, inst.clone()).and_then(|mut t| t.read(regs::PROJECT_ID));
            match outcome {
                Ok(v) => {
                    let _ = write!(line, "   ->  0x740 = 0x{v:02X}");
                }
                Err(e) => {
                    let _ = write!(line, "   ->  {e}");
                }
            }
        }
        r.line(line);
    }
    Ok(())
}

fn hexdump(r: &mut Report, start: u16, buf: &[Option<u8>]) {
    for (row, chunk) in buf.chunks(16).enumerate() {
        let addr = start.wrapping_add((row * 16) as u16);
        let mut line = format!("{addr:03X}  ");
        for b in chunk {
            match b {
                Some(v) => {
                    let _ = write!(line, "{v:02X} ");
                }
                None => line.push_str("?? "),
            }
        }
        for _ in chunk.len()..16 {
            line.push_str("   ");
        }
        line.push_str(" |");
        for b in chunk {
            let c = match *b {
                Some(v) if (0x20..0x7F).contains(&v) => v as char,
                Some(_) => '.',
                None => '?',
            };
            line.push(c);
        }
        line.push('|');
        r.line(line);
    }
}

fn pairs(r: &mut Report, start: u16, buf: &[Option<u8>]) {
    for (i, b) in buf.iter().enumerate() {
        match b {
            Some(v) => r.line(format!("0x{:03X}={v:02X}", start.wrapping_add(i as u16))),
            None => r.line(format!("0x{:03X}=??", start.wrapping_add(i as u16))),
        }
    }
}

fn json_dump(r: &mut Report, start: u16, buf: &[Option<u8>]) -> Result<()> {
    let doc = serde_json::json!({
        "start": start,
        "count": buf.len(),
        "failed": buf.iter().filter(|b| b.is_none()).count(),
        "values": buf,
    });
    r.line(serde_json::to_string(&doc)?);
    Ok(())
}

/// Current time as `YYYY-MM-DDTHH:MM:SSZ` (UTC), without a date crate.
fn iso_utc() -> String {
    let secs = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let (y, m, d) = civil_from_days((secs / 86_400) as i64);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", secs / 3_600 % 24, secs / 60 % 60, secs % 60)
}

/// Days since 1970-01-01 to (year, month, day). Howard Hinnant's algorithm.
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn register_addresses_are_hex_by_default() {
        assert_eq!("740".parse::<Reg>().unwrap(), Reg(0x740));
        assert_eq!("0x740".parse::<Reg>().unwrap(), Reg(0x740));
        assert_eq!("0X4A6".parse::<Reg>().unwrap(), Reg(0x4A6));
        assert_eq!("0d1856".parse::<Reg>().unwrap(), Reg(0x740));
        assert_eq!("0x7_51".parse::<Reg>().unwrap(), Reg(0x751));
        assert!("".parse::<Reg>().is_err());
        assert!("0x".parse::<Reg>().is_err());
        assert!("10000".parse::<Reg>().is_err());
        assert!("abc-".parse::<Reg>().is_err());
    }

    #[test]
    fn register_display_is_three_hex_digits() {
        assert_eq!(Reg(0x740).to_string(), "0x740");
        assert_eq!(Reg(0x0F5F).to_string(), "0xF5F");
        assert_eq!(Reg(0x9).to_string(), "0x009");
    }

    #[test]
    fn hexdump_has_fixed_width_rows() {
        let mut r = Report::new(None);
        let buf: Vec<Option<u8>> = (0u8..40).map(Some).collect();
        hexdump(&mut r, 0x400, &buf);
        let lines: Vec<&str> = r.buf.lines().collect();
        assert_eq!(lines.len(), 3);
        assert!(lines[0].starts_with("400  00 01 02 03 04 05 06 07 08 09 0A 0B 0C 0D 0E 0F  |"), "{}", lines[0]);
        assert!(lines[2].ends_with("|"), "{}", lines[2]);
        // the ASCII column starts at the same offset in every row
        assert_eq!(lines[0].find('|'), lines[2].find('|'));
        assert!(lines[2].contains("20 21 22 23 24 25 26 27 "));
        assert!(lines[2].contains("| !\"#$%&'|"), "{}", lines[2]);
    }

    #[test]
    fn failed_reads_are_marked_not_dropped() {
        let mut r = Report::new(None);
        hexdump(&mut r, 0x740, &[Some(0x10), None, Some(0x00), None]);
        let line = r.buf.trim_end();
        assert!(line.starts_with("740  10 ?? 00 ?? "), "{line}");
        assert!(line.ends_with("|.?.?|"), "{line}");
        let mut r = Report::new(None);
        pairs(&mut r, 0x740, &[Some(0x10), None]);
        assert_eq!(r.buf, "0x740=10\n0x741=??\n");
        let mut r = Report::new(None);
        json_dump(&mut r, 0x740, &[Some(0x10), None]).unwrap();
        let v: serde_json::Value = serde_json::from_str(r.buf.trim()).unwrap();
        assert_eq!(v["values"], serde_json::json!([16, null]));
        assert_eq!(v["failed"], 1);
    }

    #[test]
    fn pairs_and_json_round_trip() {
        let mut r = Report::new(None);
        pairs(&mut r, 0x740, &[Some(0x10), Some(0xA0)]);
        assert_eq!(r.buf, "0x740=10\n0x741=A0\n");
        let mut r = Report::new(None);
        json_dump(&mut r, 0x740, &[Some(0x10), Some(0xA0)]).unwrap();
        let v: serde_json::Value = serde_json::from_str(r.buf.trim()).unwrap();
        assert_eq!(v["start"], 0x740);
        assert_eq!(v["values"], serde_json::json!([16, 160]));
        assert_eq!(v["failed"], 0);
    }

    #[test]
    fn civil_dates() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(19_723), (2024, 1, 1)); // 2024-01-01
        assert_eq!(civil_from_days(20_819), (2027, 1, 1)); // 2027-01-01
        assert_eq!(civil_from_days(11_016), (2000, 2, 29));
    }

    #[test]
    fn output_lines_end_with_newlines() {
        let mut r = Report::new(None);
        r.line("a");
        r.line("b");
        assert_eq!(r.buf, "a\nb\n");
    }
}
