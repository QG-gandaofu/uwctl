//! The commands that write to the EC: `uwctl boost`, `uwctl activate` and
//! `uwctl mode`. Each prints its plan first and changes nothing unless given
//! `--yes`.

use std::process::Command;
use std::thread::sleep;
use std::time::Instant;

use anyhow::{Result, bail};
use clap::ValueEnum;
use uwec::control::{Controller, Mode, PlannedWrite, WriteOutcome, is_fan_table};
use uwec::{Status, FAN_TABLE_BYTES};
use uwec_win::WmiTransport;

use crate::{Report, cmd_status};

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum OnOff {
    On,
    Off,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum ModeArg {
    Gaming,
    Office,
}

impl From<ModeArg> for Mode {
    fn from(m: ModeArg) -> Self {
        match m {
            ModeArg::Gaming => Self::Gaming,
            ModeArg::Office => Self::Office,
        }
    }
}

/// Whether the OEM console's service or worker process is running. Only
/// meaningful on Windows; elsewhere the answer is "no".
fn oem_console_running() -> Result<bool> {
    if !cfg!(windows) {
        return Ok(false);
    }
    let sc = Command::new("sc.exe").args(["query", "GCUBridge"]).output()?;
    if String::from_utf8_lossy(&sc.stdout).contains("RUNNING") {
        return Ok(true);
    }
    let tl = Command::new("tasklist.exe")
        .args(["/NH", "/FI", "IMAGENAME eq GCUService.exe"])
        .output()?;
    Ok(String::from_utf8_lossy(&tl.stdout).contains("GCUService.exe"))
}

fn refuse_if_oem_runs(coexist: bool) -> Result<()> {
    if coexist {
        return Ok(());
    }
    if oem_console_running()? {
        bail!(
            "the OEM console is running (service GCUBridge or GCUService.exe). Stop it first, from an elevated prompt:\n  \
             Stop-Service GCUBridge; Get-Process GCUService,OSDTpDetect -ErrorAction SilentlyContinue | Stop-Process -Force\n  \
             or pass --coexist to write anyway"
        );
    }
    Ok(())
}

fn plan_line(w: &PlannedWrite, now: u8) -> String {
    let after = w.resulting_byte(now);
    format!(
        "0x{:03X}  {:<22} 0x{:02X} -> 0x{:02X}   0x{:02X}{}",
        w.addr,
        w.what,
        now,
        after,
        w.mask,
        if now == after { "  (already set)" } else { "" }
    )
}

fn outcome_line(o: &WriteOutcome) -> String {
    if o.written {
        format!("0x{:03X}  0x{:02X} -> 0x{:02X}, read back OK", o.addr, o.before, o.after)
    } else {
        format!("0x{:03X}  unchanged", o.addr)
    }
}

/// The fan-curve table's 96 single-byte entries share one line each in the
/// plan and the report; everything else gets a line per register.
fn table_line_plan(what: &'static str, bytes: usize) -> String {
    format!(
        "0xF00-0xF5F {:<21} {bytes} bytes; only the ones that differ are written, each read back",
        format!("{what}:")
    )
}

fn table_line_outcome(written: usize, equal: usize) -> String {
    format!(
        "0xF00-0xF5F fan-curve table: {written} bytes written, {equal} already equal, every write read back OK"
    )
}

fn show_plan(r: &mut Report, c: &mut Controller<'_>, plan: &[PlannedWrite]) -> Result<()> {
    r.line(format!("{:<7} {:<22} {:>6} {:>7}   mask", "reg", "change", "now", "after"));
    let mut table: Option<(&'static str, usize)> = None;
    for w in plan {
        if is_fan_table(w.addr) {
            table = Some((w.what, table.map_or(1, |(_, n)| n + 1)));
            continue;
        }
        r.line(plan_line(w, c.read(w.addr)?));
    }
    if let Some((what, bytes)) = table {
        r.line(table_line_plan(what, bytes));
    }
    Ok(())
}

fn show_outcomes(r: &mut Report, outcomes: &[WriteOutcome]) {
    let (mut written, mut equal) = (0usize, 0usize);
    for o in outcomes {
        if is_fan_table(o.addr) {
            if o.written {
                written += 1;
            } else {
                equal += 1;
            }
            continue;
        }
        r.line(outcome_line(o));
    }
    if written + equal > 0 {
        r.line(table_line_outcome(written, equal));
    }
}

/// One line on stderr for every register that was written and a progress
/// line for every 16 table bytes: a mode switch reads more than a hundred
/// registers, about half a minute over WMI.
fn note_progress(table_checked: &mut usize, o: &WriteOutcome) {
    if is_fan_table(o.addr) {
        *table_checked += 1;
        if *table_checked % 16 == 0 {
            eprintln!("  fan-curve table: {table_checked}/{FAN_TABLE_BYTES} bytes checked");
        }
    } else if o.written {
        eprintln!("  wrote 0x{:03X}: 0x{:02X} -> 0x{:02X}, read back OK", o.addr, o.before, o.after);
    }
}

fn dry_run(r: &mut Report, coexist: bool) -> Result<()> {
    if !coexist && oem_console_running()? {
        r.line("note: the OEM console is running; --yes would be refused until it is stopped (or --coexist is given)");
    }
    r.line("dry run: nothing was written (add --yes to apply)");
    Ok(())
}

fn board_line(r: &mut Report, c: &Controller<'_>) {
    let name = c.identity.project_name().map(|n| format!("  {n}")).unwrap_or_default();
    r.line(format!(
        "board            project 0x{:02X}{name}, EC 0x{:02X}.0x{:02X}",
        c.identity.project_id, c.identity.ec_version, c.identity.ec_subversion
    ));
}

fn elapsed(r: &mut Report, started: Instant) {
    r.line(format!("elapsed          {:.1} s", started.elapsed().as_secs_f64()));
}

/// `uwctl boost on|off`: set or clear bit 6 of `0x751`, then check that the
/// EC reports Fan Boost as running or stopped.
pub fn boost(r: &mut Report, on: bool, yes: bool, coexist: bool) -> Result<()> {
    let started = Instant::now();
    let mut t = WmiTransport::connect()?;
    {
        let mut c = Controller::new(&mut t)?;
        board_line(r, &c);
        let plan = c.plan_boost(on)?;
        show_plan(r, &mut c, &plan)?;
        if !yes {
            return dry_run(r, coexist);
        }
        refuse_if_oem_runs(coexist)?;
        let (outcomes, running) = c.set_boost(on, &|d| sleep(d))?;
        show_outcomes(r, &outcomes);
        if running == on {
            r.line(if on { "fan boost        running (0x768 bit 2 set)" } else { "fan boost        stopped (0x768 bit 2 clear)" });
        } else {
            r.line(format!(
                "warning          the EC does not report Fan Boost as {} (0x768 bit 2 = {running})",
                if on { "running" } else { "stopped" }
            ));
        }
    }
    let s = Status::read(&mut t)?;
    cmd_status(r, &s, started, false);
    elapsed(r, started);
    Ok(())
}

/// `uwctl activate`: set bit 0 of `0x741` when it is clear and confirm that
/// the EC keeps it.
pub fn activate(r: &mut Report, yes: bool, coexist: bool) -> Result<()> {
    let started = Instant::now();
    let mut t = WmiTransport::connect()?;
    {
        let mut c = Controller::new(&mut t)?;
        board_line(r, &c);
        let plan = c.plan_activation();
        show_plan(r, &mut c, &plan)?;
        if !yes {
            return dry_run(r, coexist);
        }
        refuse_if_oem_runs(coexist)?;
        show_outcomes(r, &c.activate()?);
        r.line("EC activation    set (0x741 bit 0)");
    }
    let s = Status::read(&mut t)?;
    cmd_status(r, &s, started, false);
    elapsed(r, started);
    Ok(())
}

/// `uwctl mode gaming|office`: set the EC's activation bit if it is clear,
/// write the measured power limits and fan control bits, load the OEM's
/// fan-curve table for the mode, write the mode byte, and confirm the mode's
/// registers.
pub fn mode(r: &mut Report, m: ModeArg, yes: bool, coexist: bool) -> Result<()> {
    let mode = Mode::from(m);
    let started = Instant::now();
    let mut t = WmiTransport::connect()?;
    {
        let mut c = Controller::new(&mut t)?;
        board_line(r, &c);
        r.line(format!(
            "EC activation   0x741 bit 0 {}",
            if c.activated()? { "set" } else { "clear: it is set first, the EC drops power limits without it" }
        ));
        let plan = c.plan_mode(mode)?;
        show_plan(r, &mut c, &plan)?;
        if !yes {
            return dry_run(r, coexist);
        }
        refuse_if_oem_runs(coexist)?;
        let mut table_checked = 0usize;
        let switch = c.switch_mode(mode, &|d| sleep(d), |_, _, o| note_progress(&mut table_checked, o))?;
        if let Some(activation) = switch.activation {
            r.line(outcome_line(&activation));
        }
        show_outcomes(r, &switch.outcomes);
        for (addr, expected, actual) in &switch.mismatches {
            r.line(format!("mismatch         0x{addr:03X}: expected 0x{expected:02X}, read 0x{actual:02X}"));
        }
        if !switch.mismatches.is_empty() {
            bail!("the EC did not keep the {} mode", mode.as_str());
        }
        r.line(format!(
            "mode             {} applied: power limits, fan control bits, the OEM's {} fan-curve table and the mode byte",
            mode.as_str(),
            mode.as_str()
        ));
    }
    let s = Status::read(&mut t)?;
    cmd_status(r, &s, started, false);
    elapsed(r, started);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use uwec::regs;

    #[test]
    fn mode_arguments_map_to_modes() {
        assert_eq!(Mode::from(ModeArg::Gaming), Mode::Gaming);
        assert_eq!(Mode::from(ModeArg::Office), Mode::Office);
    }

    #[test]
    fn plan_line_shows_before_after_and_mask() {
        let w = PlannedWrite { addr: regs::FAN_MODE, mask: 0x40, value: 0x40, what: "Fan Boost on" };
        assert_eq!(plan_line(&w, 0x00), "0x751  Fan Boost on           0x00 -> 0x40   0x40");
        assert_eq!(plan_line(&w, 0xA0), "0x751  Fan Boost on           0xA0 -> 0xE0   0x40");
        assert!(plan_line(&w, 0x40).ends_with("(already set)"));
    }

    #[test]
    fn outcome_lines_distinguish_written_from_unchanged() {
        assert_eq!(outcome_line(&WriteOutcome { addr: 0x783, before: 80, after: 35, written: true }), "0x783  0x50 -> 0x23, read back OK");
        assert_eq!(outcome_line(&WriteOutcome { addr: 0x783, before: 35, after: 35, written: false }), "0x783  unchanged");
    }

    #[test]
    fn table_entries_share_one_line() {
        let mut r = Report::new(None);
        show_outcomes(
            &mut r,
            &[
                WriteOutcome { addr: 0x783, before: 80, after: 35, written: true },
                WriteOutcome { addr: 0xF00, before: 0x35, after: 0x35, written: false },
                WriteOutcome { addr: 0xF02, before: 0x3D, after: 0x3B, written: true },
                WriteOutcome { addr: 0xF5F, before: 0xAA, after: 0x6E, written: true },
            ],
        );
        let lines: Vec<&str> = r.buf.lines().collect();
        assert_eq!(lines.len(), 2, "{lines:?}");
        assert_eq!(lines[1], "0xF00-0xF5F fan-curve table: 2 bytes written, 1 already equal, every write read back OK");
        let mut r = Report::new(None);
        show_outcomes(&mut r, &[WriteOutcome { addr: 0x751, before: 0, after: 0x40, written: true }]);
        assert_eq!(r.buf.lines().count(), 1, "no table line without table entries");
        assert_eq!(
            table_line_plan("fan table: office", 96),
            "0xF00-0xF5F fan table: office:    96 bytes; only the ones that differ are written, each read back"
        );
    }
}
