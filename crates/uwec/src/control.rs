//! The only place in `uwec` that writes to the EC.
//!
//! Every write is a read-modify-write behind a bit mask, is read back, and
//! is limited to a handful of registers and the fan-curve table whose
//! behaviour was measured on the target machine (see `docs/VALIDATION.md`).
//! Nothing else in the crate can reach [`EcTransport::write`].

use crate::error::{EcError, Result};
use crate::model::Identity;
use crate::regs;
use crate::status::Status;
use crate::tables;
use crate::transport::EcTransport;
use std::time::Duration;

/// The operating modes `uwctl` can set. Turbo is not among them: the OEM
/// console does not offer it on the measured board.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Gaming,
    Office,
}

impl Mode {
    pub const ALL: [Mode; 2] = [Mode::Gaming, Mode::Office];

    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Gaming => "gaming",
            Self::Office => "office",
        }
    }

    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "gaming" | "game" => Some(Self::Gaming),
            "office" => Some(Self::Office),
            _ => None,
        }
    }

    #[must_use]
    pub fn profile(self) -> ModeProfile {
        GM5TG_PROFILES
            .iter()
            .copied()
            .find(|p| p.mode == self)
            .expect("every mode has a profile")
    }

    /// The fan-curve table the OEM console loads for this mode.
    #[must_use]
    pub fn fan_table(self) -> &'static [u8; tables::TABLE_BYTES] {
        match self {
            Self::Gaming => &tables::GAMING,
            Self::Office => &tables::OFFICE,
        }
    }
}

/// What the OEM console leaves in the EC for one mode on the GM5TGEO,
/// measured by switching modes in the OEM console (VALIDATION.md, section 4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModeProfile {
    pub mode: Mode,
    /// Value of the mode-select bits (mask [`regs::MODE_SELECT_MASK`]) in `0x751`.
    pub fan_mode: u8,
    /// Watts, `0x783`.
    pub pl1: u8,
    /// Watts, `0x784`.
    pub pl2: u8,
    /// Watts, `0x785`.
    pub pl4: u8,
    /// Bit 7 of `0x7C5`.
    pub ctrl_7c5: u8,
    /// Bits 0..2 of `0x7C6`.
    pub ctrl_7c6: u8,
}

pub const GM5TG_PROFILES: [ModeProfile; 2] = [
    ModeProfile {
        mode: Mode::Gaming,
        fan_mode: regs::MODE_BYTE_GAMING,
        pl1: 80,
        pl2: 80,
        pl4: 165,
        ctrl_7c5: 0x80,
        ctrl_7c6: 0x04,
    },
    ModeProfile {
        mode: Mode::Office,
        fan_mode: regs::MODE_BYTE_OFFICE,
        pl1: 35,
        pl2: 35,
        pl4: 110,
        ctrl_7c5: 0x00,
        ctrl_7c6: 0x07,
    },
];

/// One register write `uwctl` intends: after it, the bits given by `mask`
/// equal the same bits of `value`; all other bits keep whatever they had.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlannedWrite {
    pub addr: u16,
    pub mask: u8,
    pub value: u8,
    pub what: &'static str,
}

impl PlannedWrite {
    /// The byte the register must hold afterwards.
    #[must_use]
    pub fn resulting_byte(self, current: u8) -> u8 {
        (current & !self.mask) | (self.value & self.mask)
    }
}

/// What happened to one planned register.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WriteOutcome {
    pub addr: u16,
    pub before: u8,
    pub after: u8,
    pub written: bool,
}

/// A mode switch as `uwctl` performs it ([`Controller::switch_mode`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModeSwitch {
    /// The activation register, present only when its bit was clear before.
    pub activation: Option<WriteOutcome>,
    /// The mode's own registers and fan table.
    pub outcomes: Vec<WriteOutcome>,
    /// `(address, expected, actual)` for every register of the profile that
    /// does not hold the mode's value afterwards; empty means the mode is in
    /// place.
    pub mismatches: Vec<(u16, u8, u8)>,
}

/// How long the EC gets before a mode switch is checked.
const SETTLE: Duration = Duration::from_millis(600);
/// Pause between the reads of the Fan Boost status bit.
const BOOST_POLL: Duration = Duration::from_millis(400);
/// Reads of the status bit before Fan Boost is taken as not following.
const BOOST_POLLS: u8 = 8;

/// The single registers `uwctl` may write, and with which mask.
pub const WRITABLE: [(u16, u8); 7] = [
    (regs::AP_EXIST, regs::AP_EXIST_BIT_PRESENT),
    (regs::FAN_MODE, 0xF0),
    (regs::PL1, 0xFF),
    (regs::PL2, 0xFF),
    (regs::PL4, 0xFF),
    (regs::FAN_CTRL_7C5, 0x80),
    (regs::FAN_CTRL_7C6, 0x07),
];

/// The fan-curve table in EC RAM, which `uwctl` may write byte for byte.
pub const FAN_TABLE_RANGE: std::ops::RangeInclusive<u16> = regs::FT_CPU_UP..=regs::FT_HS_MODE;

/// The mask `uwctl` may change at `addr`, if any, and the register's name.
#[must_use]
pub fn writable_mask(addr: u16) -> Option<(u8, &'static str)> {
    if FAN_TABLE_RANGE.contains(&addr) {
        return Some((0xFF, "fan-curve table"));
    }
    let name = match addr {
        regs::AP_EXIST => "EC activation (0x741 bit 0)",
        regs::FAN_MODE => "Fan Boost / operating mode",
        regs::PL1 => "PL1",
        regs::PL2 => "PL2",
        regs::PL4 => "PL4",
        regs::FAN_CTRL_7C5 => "fan control 0x7C5",
        regs::FAN_CTRL_7C6 => "fan control 0x7C6",
        _ => return None,
    };
    WRITABLE.iter().find(|(a, _)| *a == addr).map(|(_, m)| (*m, name))
}

/// Whether `addr` is part of the fan-curve table.
#[must_use]
pub fn is_fan_table(addr: u16) -> bool {
    FAN_TABLE_RANGE.contains(&addr)
}

/// Unhook the table in RAM from the fan control, so that it can be rewritten
/// while the EC runs on its built-in curve.
const DETACH_TABLE: PlannedWrite =    PlannedWrite { addr: regs::FAN_CTRL_7C6, mask: regs::FAN_CTRL_7C6_BIT_CUSTOM_TABLE, value: 0x00, what: "fan table: detach" };

/// Offsets in the fan table that a switch looks at before it trusts what it
/// knows about the table: the two modes differ there, and so does a table
/// the EC was reset to (all zero).
const SENTINELS: [usize; 4] = [0x03, 0x08, 0x28, 0x5D];


/// Tell the EC that a control application is present: bit 0 of `0x741`,
/// nothing else. After a boot in which the OEM console never ran the bit is
/// clear, and the EC then drops every power limit written to it (measured
/// 2026-12-01: PL1..PL4 read back, then returned to 0).
const ACTIVATION: PlannedWrite = PlannedWrite {
    addr: regs::AP_EXIST,
    mask: regs::AP_EXIST_BIT_PRESENT,
    value: regs::AP_EXIST_BIT_PRESENT,
    what: "EC activation",
};

/// The power limits from the highest to the lowest, so that no intermediate
/// state has PL2 above PL4 or PL1 above PL2.
fn limit_writes(p: ModeProfile) -> [PlannedWrite; 4] {
    [
        PlannedWrite { addr: regs::PL4, mask: 0xFF, value: p.pl4, what: "PL4 (W)" },
        PlannedWrite { addr: regs::PL2, mask: 0xFF, value: p.pl2, what: "PL2 (W)" },
        PlannedWrite { addr: regs::PL1, mask: 0xFF, value: p.pl1, what: "PL1 (W)" },
        PlannedWrite { addr: regs::FAN_CTRL_7C5, mask: 0x80, value: p.ctrl_7c5, what: "fan control 0x7C5" },
    ]
}

/// Hook the table in RAM back into the fan control (`0x7C6` bit 2).
fn attach_table(p: ModeProfile) -> PlannedWrite {
    PlannedWrite { addr: regs::FAN_CTRL_7C6, mask: 0x07, value: p.ctrl_7c6, what: "fan control 0x7C6" }
}

fn mode_byte(mode: Mode) -> PlannedWrite {
    PlannedWrite {
        addr: regs::FAN_MODE,
        mask: regs::MODE_SELECT_MASK,
        value: mode.profile().fan_mode & regs::MODE_SELECT_MASK,
        what: match mode {
            Mode::Gaming => "mode: gaming",
            Mode::Office => "mode: office",
        },
    }
}

/// A checked gate to the EC for processes that mean to write.
pub struct Controller<'a> {
    t: &'a mut dyn EcTransport,
    pub identity: Identity,
    /// The fan table the EC held when this controller last read or wrote
    /// every byte of it and checked the result. One EC access costs about
    /// 128 ms, so a switch that starts from this knowledge reads no table
    /// byte before writing it.
    known_table: Option<[u8; tables::TABLE_BYTES]>,
}

impl<'a> Controller<'a> {
    /// Reads the identity and refuses every board outside the measured
    /// GM5TG family, so no unknown EC ever sees a write.
    pub fn new(t: &'a mut dyn EcTransport) -> Result<Self> {
        let identity = Identity::read(t)?;
        if !identity.is_gm5tg_family() {
            return Err(EcError::Unsupported(format!(
                "project 0x{:02X} is not one of the measured GM5TG boards; uwctl does not write to it",
                identity.project_id
            )));
        }
        Ok(Self { t, identity, known_table: None })
    }

    /// Whether the controller knows the fan table in the EC (it does after
    /// a switch it checked, or a [`Controller::fan_table_mismatches`] that
    /// found nothing).
    #[must_use]
    pub fn table_is_known(&self) -> bool {
        self.known_table.is_some()
    }

    /// Drop what is believed about the fan table: the next switch reads
    /// every byte before writing.
    pub fn forget_table(&mut self) {
        self.known_table = None;
    }

    pub fn read(&mut self, addr: u16) -> Result<u8> {
        self.t.read(addr)
    }

    /// The sensors, fans and mode ([`Status::read`], 11 register reads).
    pub fn status(&mut self) -> Result<Status> {
        Status::read(self.t)
    }

    /// PL1, PL2 and PL4 in watts.
    pub fn power_limits(&mut self) -> Result<[u8; 3]> {
        Ok([self.t.read(regs::PL1)?, self.t.read(regs::PL2)?, self.t.read(regs::PL4)?])
    }

    /// Plan the Fan Boost toggle: bit 6 of `0x751`, nothing else.
    pub fn plan_boost(&mut self, on: bool) -> Result<Vec<PlannedWrite>> {
        Ok(vec![PlannedWrite {
            addr: regs::FAN_MODE,
            mask: regs::FAN_MODE_BIT_BOOST,
            value: if on { regs::FAN_MODE_BIT_BOOST } else { 0 },
            what: if on { "Fan Boost on" } else { "Fan Boost off" },
        }])
    }

    /// Whether the EC holds the activation bit (`0x741` bit 0).
    pub fn activated(&mut self) -> Result<bool> {
        Ok(self.t.read(regs::AP_EXIST)? & regs::AP_EXIST_BIT_PRESENT != 0)
    }

    /// Plan the activation: bit 0 of `0x741`, nothing else.
    #[must_use]
    pub fn plan_activation(&self) -> Vec<PlannedWrite> {
        vec![ACTIVATION]
    }

    /// Set the activation bit if it is clear and confirm that the EC keeps
    /// it. Nothing is written while the bit is already set.
    pub fn activate(&mut self) -> Result<Vec<WriteOutcome>> {
        self.apply(&self.plan_activation()).map_err(|e| match e {
            EcError::Unsupported(msg) => EcError::Unsupported(format!(
                "{msg}; without this bit the EC does not keep power limits"
            )),
            other => other,
        })
    }

    /// The whole mode switch as `uwctl` performs it: the activation when its
    /// bit is clear, the plan, `wait` for the EC to settle, then the check
    /// against the mode's profile. `progress` sees every processed register.
    pub fn switch_mode(
        &mut self,
        mode: Mode,
        wait: &impl Fn(Duration),
        mut progress: impl FnMut(usize, usize, &WriteOutcome),
    ) -> Result<ModeSwitch> {
        let activation = if self.activated()? {
            None
        } else {
            Some(self.activate()?.pop().expect("the activation plan has one register"))
        };
        // what is known about the fan table is only used when the EC still
        // shows it at the sentinel bytes (it may have been reset, or
        // something else may have changed the table)
        if let Some(table) = self.known_table {
            if !self.sentinel_bytes_match(&table)? {
                self.known_table = None;
            }
        }
        let plan = self.plan_mode(mode)?;
        let known = self.known_table;
        let outcomes = self.apply_believing(&plan, &|addr| believed_byte(addr, known), |done, total, o| progress(done, total, o))?;
        wait(SETTLE);
        let mismatches = self.profile_mismatches(mode)?;
        // every byte written was read back; the rest was either read in this
        // switch or known from one that was checked
        self.known_table = if mismatches.is_empty() { Some(*mode.fan_table()) } else { None };
        Ok(ModeSwitch { activation, outcomes, mismatches })
    }

    /// Whether the EC holds the known table's bytes at the [`SENTINELS`].
    fn sentinel_bytes_match(&mut self, table: &[u8; tables::TABLE_BYTES]) -> Result<bool> {
        for &i in &SENTINELS {
            if self.t.read(table_address(i))? != table[i] {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Fan Boost on or off, then up to [`BOOST_POLLS`] pauses until the EC's
    /// status bit follows. Returns what was written and whether it did.
    pub fn set_boost(&mut self, on: bool, wait: &impl Fn(Duration)) -> Result<(Vec<WriteOutcome>, bool)> {
        let plan = self.plan_boost(on)?;
        let outcomes = self.apply(&plan)?;
        let mut running = self.boost_running()?;
        for _ in 0..BOOST_POLLS {
            if running == on {
                break;
            }
            wait(BOOST_POLL);
            running = self.boost_running()?;
        }
        Ok((outcomes, running))
    }

    /// Plan a mode switch without the fan table: power limits and the
    /// fan-control bits first, the mode byte last. The Fan Boost bit and
    /// the low nibble of `0x751` are left as they are.
    pub fn plan_profile(&mut self, mode: Mode) -> Result<Vec<PlannedWrite>> {
        let p = mode.profile();
        Ok([&limit_writes(p)[..], &[attach_table(p), mode_byte(mode)]].concat())
    }

    /// Plan a mode switch the way the OEM console does it: power limits,
    /// fan-control bits, the fan table unhooked, rewritten and hooked back,
    /// and the mode byte last. When the table is not known every one of its
    /// bytes is in the plan and is read before anything is written; when
    /// it is known only the bytes that differ are, and when it already is
    /// the mode's table none is (the table is only hooked back).
    pub fn plan_mode(&mut self, mode: Mode) -> Result<Vec<PlannedWrite>> {
        let p = mode.profile();
        let target = mode.fan_table();
        let what = match mode {
            Mode::Gaming => "fan table: gaming",
            Mode::Office => "fan table: office",
        };
        let mut plan = limit_writes(p).to_vec();
        let bytes = table_writes(self.known_table.as_ref(), target, what);
        if !bytes.is_empty() {
            plan.push(DETACH_TABLE);
            plan.extend(bytes);
        }
        plan.push(attach_table(p));
        plan.push(mode_byte(mode));
        Ok(plan)
    }

    /// Perform a plan. The whole plan is checked against the allow-list
    /// first, so nothing is written when any part of it is not allowed. Each
    /// register is then read, rewritten only if the masked bits differ, and
    /// read back; the first register that does not hold the written value
    /// stops the rest of the plan.
    pub fn apply(&mut self, plan: &[PlannedWrite]) -> Result<Vec<WriteOutcome>> {
        self.apply_with(plan, |_, _, _| {})
    }

    /// [`Controller::apply`], reporting every processed register to
    /// `progress` as `(done, total, outcome)`.
    pub fn apply_with(
        &mut self,
        plan: &[PlannedWrite],
        progress: impl FnMut(usize, usize, &WriteOutcome),
    ) -> Result<Vec<WriteOutcome>> {
        self.apply_believing(plan, &|_| None, progress)
    }

    /// [`Controller::apply_with`] for a plan built on knowledge: `believed`
    /// gives the value a register is known to hold from a write this
    /// controller checked earlier, and such a register is not read before
    /// it is written (it is read back after, like every write). A belief
    /// that turns out wrong costs nothing: the byte is written regardless.
    pub fn apply_believing(
        &mut self,
        plan: &[PlannedWrite],
        believed: &impl Fn(u16) -> Option<u8>,
        mut progress: impl FnMut(usize, usize, &WriteOutcome),
    ) -> Result<Vec<WriteOutcome>> {
        for w in plan {
            let (allowed_mask, name) = writable_mask(w.addr)
                .ok_or_else(|| EcError::Unsupported(format!("0x{:03X} is not on uwctl's list of writable registers", w.addr)))?;
            if w.mask & !allowed_mask != 0 {
                return Err(EcError::Unsupported(format!(
                    "plan for {name} tries to change bits 0x{:02X}, more than the allowed 0x{allowed_mask:02X}",
                    w.mask & !allowed_mask
                )));
            }
        }
        let mut outcomes = Vec::with_capacity(plan.len());
        for (index, w) in plan.iter().enumerate() {
            let before = match believed(w.addr) {
                Some(known) => known,
                None => self.t.read(w.addr)?,
            };
            let next = w.resulting_byte(before);
            let outcome = if next == before {
                WriteOutcome { addr: w.addr, before, after: before, written: false }
            } else {
                self.t.write(w.addr, next)?;
                let after = self.t.read(w.addr)?;
                if after != next {
                    let name = writable_mask(w.addr).map_or("register", |(_, n)| n);
                    return Err(EcError::Unsupported(format!(
                        "{name}: register 0x{:03X} did not keep the value: had 0x{before:02X}, wrote 0x{next:02X}, read back 0x{after:02X}",
                        w.addr
                    )));
                }
                WriteOutcome { addr: w.addr, before, after, written: true }
            };
            progress(index + 1, plan.len(), &outcome);
            outcomes.push(outcome);
        }
        Ok(outcomes)
    }

    /// Whether the EC reports Fan Boost as running (`0x768` bit 2).
    pub fn boost_running(&mut self) -> Result<bool> {
        Ok(self.t.read(regs::STATUS_768)? & regs::STATUS_BIT_BOOST_ACTIVE != 0)
    }

    /// The mode's registers whose value differs from the profile, as
    /// `(address, expected, actual)`. The fan table is not compared: every
    /// table byte is already read back while it is written.
    pub fn profile_mismatches(&mut self, mode: Mode) -> Result<Vec<(u16, u8, u8)>> {
        let mut mismatches = Vec::new();
        for w in self.plan_profile(mode)? {
            let now = self.t.read(w.addr)?;
            if w.resulting_byte(now) != now {
                mismatches.push((w.addr, w.resulting_byte(now), now));
            }
        }
        Ok(mismatches)
    }

    /// Offsets of the fan table that differ from the table of `mode`. When
    /// there are none, the table is known from here on.
    pub fn fan_table_mismatches(&mut self, mode: Mode) -> Result<Vec<usize>> {
        let table = mode.fan_table();
        let mut mismatches = Vec::new();
        for (i, &want) in table.iter().enumerate() {
            let addr = table_address(i);
            let now = self.t.read(addr)?;
            if now != want {
                mismatches.push(i);
            }
        }
        self.known_table = if mismatches.is_empty() { Some(*table) } else { None };
        Ok(mismatches)
    }
}

fn table_address(index: usize) -> u16 {
    *FAN_TABLE_RANGE.start() + u16::try_from(index).expect("the table has 96 bytes")
}

/// The writes for the fan table bytes at which `target` differs from what
/// the EC is known to hold; with nothing known, every byte.
fn table_writes(
    known: Option<&[u8; tables::TABLE_BYTES]>,
    target: &[u8; tables::TABLE_BYTES],
    what: &'static str,
) -> Vec<PlannedWrite> {
    target
        .iter()
        .enumerate()
        .filter(|(i, &byte)| known.is_none_or(|have| have[*i] != byte))
        .map(|(i, &byte)| PlannedWrite { addr: table_address(i), mask: 0xFF, value: byte, what })
        .collect()
}

/// What a switch may take a register for: a byte of a known fan table.
fn believed_byte(addr: u16, known: Option<[u8; tables::TABLE_BYTES]>) -> Option<u8> {
    let index = usize::from(addr.checked_sub(*FAN_TABLE_RANGE.start())?);
    known?.get(index).copied()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transport::MockTransport;

    /// A GM5TGEO (project 0x10), with extra registers mapped on top.
    fn gm5tg(mem: &[(u16, u8)]) -> MockTransport {
        let mut t = MockTransport::new(&[]);
        for (a, v) in [
            (regs::PROJECT_ID, 0x10),
            (regs::BIOS_PROJECT_ID, 0x36),
            (regs::MODULE_ID, 0x90),
            (regs::GPU_MODULE_ID, 0),
            (regs::EC_VERSION, 0x46),
            (regs::EC_SUBVERSION, 0),
            (regs::SYSTEM_ID, 0xC8),
            (regs::KB_ID, 1),
            (regs::EC_CAPS, 0x6C),
            (regs::ADAPTER_CAPS, 0),
            (regs::AP_EXIST, 0x83),
            (regs::DEFAULT_MODE, 0x9F),
        ] {
            t.mem.insert(a, v);
        }
        for (a, v) in mem {
            t.mem.insert(*a, *v);
        }
        t
    }

    fn load_table(t: &mut MockTransport, table: &[u8; tables::TABLE_BYTES]) {
        for (i, &b) in table.iter().enumerate() {
            t.mem.insert(*FAN_TABLE_RANGE.start() + u16::try_from(i).unwrap(), b);
        }
    }

    /// A GM5TGEO in the state of the measured gaming snapshot.
    fn gaming_state() -> MockTransport {
        let mut t = gm5tg(&[
            (regs::FAN_MODE, 0x00),
            (regs::PL1, 80),
            (regs::PL2, 80),
            (regs::PL4, 165),
            (regs::FAN_CTRL_7C5, 0x80),
            (regs::FAN_CTRL_7C6, 0x04),
            (regs::STATUS_768, 0x00),
        ]);
        load_table(&mut t, &tables::GAMING);
        t
    }

    /// Hand a controller over `t` to `f`, then return `t` for inspection.
    fn driving(mut t: MockTransport, f: impl FnOnce(&mut Controller<'_>)) -> MockTransport {
        {
            let mut c = Controller::new(&mut t).unwrap();
            f(&mut c);
        }
        t
    }

    /// Plan and apply as two separate borrows.
    macro_rules! apply {
        ($c:expr, $plan:expr) => {{
            let plan = $plan;
            $c.apply(&plan).unwrap()
        }};
    }

    /// The table bytes that must change to turn `from` into `to`, with
    /// their addresses.
    fn changed_table_bytes(from: &[u8; tables::TABLE_BYTES], to: &[u8; tables::TABLE_BYTES]) -> Vec<(u16, u8)> {
        from.iter()
            .zip(to)
            .enumerate()
            .filter(|(_, (a, b))| a != b)
            .map(|(i, (_, b))| (*FAN_TABLE_RANGE.start() + u16::try_from(i).unwrap(), *b))
            .collect()
    }

    #[test]
    fn refuses_boards_outside_the_measured_family() {
        let mut t = gm5tg(&[]);
        t.mem.insert(regs::PROJECT_ID, 0x1A); // IDY_7Y, documented but not measured
        assert!(Controller::new(&mut t).is_err());
        assert!(t.writes.is_empty());
    }

    #[test]
    fn the_doubled_project_id_is_also_accepted() {
        let mut t = gaming_state();
        t.mem.insert(regs::PROJECT_ID, 0x20); // 0x10 stored x 2
        let t = driving(t, |c| {
            apply!(c, c.plan_boost(true).unwrap());
        });
        assert_eq!(t.writes, vec![(regs::FAN_MODE, 0x40)]);
    }

    #[test]
    fn planning_and_checking_never_write() {
        let t = driving(gaming_state(), |c| {
            let _ = c.plan_boost(true).unwrap();
            let _ = c.plan_profile(Mode::Office).unwrap();
            let _ = c.plan_mode(Mode::Office).unwrap();
            let _ = c.profile_mismatches(Mode::Gaming).unwrap();
            assert_eq!(c.fan_table_mismatches(Mode::Office).unwrap().len(), 44);
            assert!(c.fan_table_mismatches(Mode::Gaming).unwrap().is_empty());
            let _ = c.boost_running().unwrap();
            let _ = c.activated().unwrap();
            let _ = c.read(regs::PL1).unwrap();
        });
        assert!(t.writes.is_empty());
    }

    #[test]
    fn boost_plan_touches_only_bit_6() {
        driving(gaming_state(), |c| {
            let plan = c.plan_boost(true).unwrap();
            assert_eq!(
                plan,
                vec![PlannedWrite { addr: regs::FAN_MODE, mask: 0x40, value: 0x40, what: "Fan Boost on" }]
            );
            assert_eq!(plan[0].resulting_byte(0x00), 0x40);
            assert_eq!(plan[0].resulting_byte(0xA0), 0xE0);
            let plan = c.plan_boost(false).unwrap();
            assert_eq!(plan[0].resulting_byte(0x40), 0x00);
            assert_eq!(plan[0].resulting_byte(0xF0), 0xB0); // keeps the mode bits
            assert_eq!(plan[0].resulting_byte(0x00), 0x00);
        });
    }

    #[test]
    fn boost_apply_writes_once_reads_back_and_skips_unchanged() {
        let t = driving(gaming_state(), |c| {
            let out = apply!(c, c.plan_boost(true).unwrap());
            assert_eq!(out, vec![WriteOutcome { addr: regs::FAN_MODE, before: 0x00, after: 0x40, written: true }]);
            let out = apply!(c, c.plan_boost(true).unwrap());
            assert_eq!(out, vec![WriteOutcome { addr: regs::FAN_MODE, before: 0x40, after: 0x40, written: false }]);
            let out = apply!(c, c.plan_boost(false).unwrap());
            assert_eq!(out, vec![WriteOutcome { addr: regs::FAN_MODE, before: 0x40, after: 0x00, written: true }]);
        });
        assert_eq!(t.writes, vec![(regs::FAN_MODE, 0x40), (regs::FAN_MODE, 0x00)]);
    }

    #[test]
    fn boost_keeps_the_mode_bits() {
        let t = driving(gaming_state(), |c| {
            apply!(c, c.plan_mode(Mode::Office).unwrap());
            apply!(c, c.plan_boost(true).unwrap());
            apply!(c, c.plan_boost(false).unwrap());
            assert!(c.profile_mismatches(Mode::Office).unwrap().is_empty());
        });
        let fan_mode_writes: Vec<u8> = t.writes.iter().filter(|(a, _)| *a == regs::FAN_MODE).map(|(_, v)| *v).collect();
        assert_eq!(fan_mode_writes, vec![0xA0, 0xE0, 0xA0]);
    }

    #[test]
    fn mode_plan_unhooks_the_table_rewrites_it_and_hooks_it_back() {
        driving(gaming_state(), |c| {
            let plan = c.plan_mode(Mode::Office).unwrap();
            let position = |addr: u16, value: u8| plan.iter().position(|w| w.addr == addr && w.value == value).unwrap();
            let limits = position(regs::PL4, 110);
            let detach = position(regs::FAN_CTRL_7C6, 0x00);
            let first_table = plan.iter().position(|w| is_fan_table(w.addr)).unwrap();
            let last_table = plan.iter().rposition(|w| is_fan_table(w.addr)).unwrap();
            let attach = position(regs::FAN_CTRL_7C6, 0x07);
            let mode = position(regs::FAN_MODE, 0xA0);
            assert!(limits < detach && detach < first_table && last_table < attach && attach < mode);
            assert_eq!(last_table - first_table + 1, tables::TABLE_BYTES);
            let table_writes: Vec<(u16, u8)> = plan[first_table..=last_table].iter().map(|w| (w.addr, w.value)).collect();
            assert_eq!(table_writes, (0..96).map(|i| (*FAN_TABLE_RANGE.start() + i as u16, tables::OFFICE[i])).collect::<Vec<_>>());
        });
    }

    #[test]
    fn mode_office_reproduces_the_oem_snapshot_and_back() {
        let t = driving(gaming_state(), |c| {
            apply!(c, c.plan_mode(Mode::Office).unwrap());
            assert!(c.profile_mismatches(Mode::Office).unwrap().is_empty());
            assert!(c.fan_table_mismatches(Mode::Office).unwrap().is_empty());
            apply!(c, c.plan_mode(Mode::Gaming).unwrap());
            assert!(c.profile_mismatches(Mode::Gaming).unwrap().is_empty());
            assert!(c.fan_table_mismatches(Mode::Gaming).unwrap().is_empty());
        });
        let mut expected = vec![
            (regs::PL4, 110),
            (regs::PL2, 35),
            (regs::PL1, 35),
            (regs::FAN_CTRL_7C5, 0x00),
            (regs::FAN_CTRL_7C6, 0x00),
        ];
        expected.extend(changed_table_bytes(&tables::GAMING, &tables::OFFICE));
        expected.extend([(regs::FAN_CTRL_7C6, 0x07), (regs::FAN_MODE, 0xA0)]);
        expected.extend([
            (regs::PL4, 165),
            (regs::PL2, 80),
            (regs::PL1, 80),
            (regs::FAN_CTRL_7C5, 0x80),
            (regs::FAN_CTRL_7C6, 0x03), // 0x07 without the table bit
        ]);
        expected.extend(changed_table_bytes(&tables::OFFICE, &tables::GAMING));
        expected.extend([(regs::FAN_CTRL_7C6, 0x04), (regs::FAN_MODE, 0x00)]);
        assert_eq!(t.writes, expected);
        assert_eq!(t.mem[&regs::FAN_MODE], 0x00);
    }

    #[test]
    fn a_matching_table_costs_only_the_unhook_and_rehook() {
        let mut t = gaming_state();
        for (a, v) in [(regs::FAN_MODE, 0xA0), (regs::PL1, 35), (regs::PL2, 35), (regs::PL4, 110), (regs::FAN_CTRL_7C5, 0x00), (regs::FAN_CTRL_7C6, 0x07)] {
            t.mem.insert(a, v);
        }
        load_table(&mut t, &tables::OFFICE);
        let t = driving(t, |c| {
            let out = apply!(c, c.plan_mode(Mode::Office).unwrap());
            assert_eq!(out.len(), 4 + 1 + 96 + 2);
            assert!(out.iter().filter(|o| is_fan_table(o.addr)).all(|o| !o.written));
        });
        // the table is still unhooked and rehooked around the (empty) rewrite
        assert_eq!(t.writes, vec![(regs::FAN_CTRL_7C6, 0x03), (regs::FAN_CTRL_7C6, 0x07)]);
        assert_eq!(t.mem[&regs::FAN_CTRL_7C6], 0x07);
    }

    #[test]
    fn a_table_left_unhooked_is_hooked_again_even_when_its_bytes_match() {
        let mut t = gaming_state();
        t.mem.insert(regs::FAN_CTRL_7C6, 0x00); // what the EC does when the OEM service stops
        let t = driving(t, |c| {
            apply!(c, c.plan_mode(Mode::Gaming).unwrap());
        });
        assert_eq!(t.writes, vec![(regs::FAN_CTRL_7C6, 0x04)]);
    }

    #[test]
    fn mode_switch_leaves_foreign_bits_alone() {
        let mut t = gaming_state();
        t.mem.insert(regs::FAN_CTRL_7C5, 0x10); // bit 4, "skip safety protection", set by something else
        t.mem.insert(regs::FAN_MODE, 0x0F); // low nibble set by something else
        t.mem.insert(regs::FAN_CTRL_7C6, 0xF8); // bits above 0x07 set by something else
        let t = driving(t, |c| {
            apply!(c, c.plan_mode(Mode::Office).unwrap());
            assert!(c.profile_mismatches(Mode::Office).unwrap().is_empty());
        });
        assert_eq!(t.mem[&regs::FAN_CTRL_7C5], 0x10, "the skip-protection bit must survive untouched");
        assert_eq!(t.mem[&regs::FAN_MODE], 0xAF, "the low nibble must survive");
        assert_eq!(t.mem[&regs::FAN_CTRL_7C6], 0xFF, "the upper bits must survive");
    }

    #[test]
    fn every_plan_stays_inside_the_allow_list() {
        driving(gaming_state(), |c| {
            for mode in Mode::ALL {
                for plan in [c.plan_mode(mode).unwrap(), c.plan_profile(mode).unwrap()] {
                    for w in plan {
                        let (mask, _) = writable_mask(w.addr).expect("planned register must be writable");
                        assert_eq!(w.mask & !mask, 0, "0x{:03X}", w.addr);
                    }
                }
            }
            for w in c.plan_boost(true).unwrap() {
                let (mask, _) = writable_mask(w.addr).expect("planned register must be writable");
                assert_eq!(w.mask & !mask, 0, "0x{:03X}", w.addr);
            }
            for w in c.plan_activation() {
                let (mask, _) = writable_mask(w.addr).expect("planned register must be writable");
                assert_eq!(w.mask & !mask, 0, "0x{:03X}", w.addr);
            }
        });
        assert_eq!(writable_mask(regs::FAN_CTRL_7C5), Some((0x80, "fan control 0x7C5")));
        assert_eq!(writable_mask(regs::FAN_MODE), Some((0xF0, "Fan Boost / operating mode")));
        assert_eq!(writable_mask(regs::AP_EXIST), Some((0x01, "EC activation (0x741 bit 0)")));
        assert_eq!(writable_mask(0xF00), Some((0xFF, "fan-curve table")));
        assert_eq!(writable_mask(0xF5F), Some((0xFF, "fan-curve table")));
        for forbidden in [
            0xEFF,
            0xF60,
            regs::STATUS_768,
            regs::CPU_FAN_DUTY,
            regs::GPU_FAN_DUTY,
            regs::PL_DEFAULT_GAMING,
            regs::TCC_OFFSET,
            0x759, // fixed duty: the EC drops its temperature protection
            0x75A,
            0x780, // power-limit bypass
            0x781,
        ] {
            assert_eq!(writable_mask(forbidden), None, "0x{forbidden:03X} must not be writable");
        }
    }

    #[test]
    fn a_write_outside_the_list_is_refused_before_anything_is_written() {
        let t = driving(gaming_state(), |c| {
            let plan = vec![
                PlannedWrite { addr: regs::PL1, mask: 0xFF, value: 35, what: "PL1" },
                PlannedWrite { addr: 0x759, mask: 0xFF, value: 0x80, what: "fixed duty" },
            ];
            let err = c.apply(&plan).unwrap_err();
            assert!(err.to_string().contains("0x759"), "{err}");
        });
        assert!(t.writes.is_empty(), "the whole plan is refused first");
    }

    #[test]
    fn a_wider_mask_than_allowed_is_refused() {
        let t = driving(gaming_state(), |c| {
            let plan = vec![PlannedWrite { addr: regs::FAN_CTRL_7C5, mask: 0xFF, value: 0x90, what: "too wide" }];
            assert!(c.apply(&plan).is_err());
        });
        assert!(t.writes.is_empty());
    }

    #[test]
    fn a_value_that_does_not_stick_stops_the_plan() {
        let mut t = gaming_state();
        t.discard_writes = Some(regs::PL2);
        let t = driving(t, |c| {
            let plan = c.plan_mode(Mode::Office).unwrap();
            let err = c.apply(&plan).unwrap_err();
            let msg = err.to_string();
            assert!(msg.contains("0x784"), "{msg}");
            assert!(msg.contains("0x23") && msg.contains("0x50"), "{msg}");
        });
        assert_eq!(t.writes, vec![(regs::PL4, 110), (regs::PL2, 35)], "nothing after the failing register");
    }

    #[test]
    fn limits_are_written_from_the_highest_to_the_lowest() {
        driving(gaming_state(), |c| {
            for mode in Mode::ALL {
                let plan = c.plan_mode(mode).unwrap();
                let position = |addr: u16| plan.iter().position(|w| w.addr == addr).unwrap();
                assert!(position(regs::PL4) < position(regs::PL2) && position(regs::PL2) < position(regs::PL1));
            }
        });
    }

    #[test]
    fn activation_sets_bit_0_only_and_only_when_it_is_clear() {
        // already activated: nothing is written
        let t = driving(gaming_state(), |c| {
            assert!(c.activated().unwrap());
            let out = apply!(c, c.plan_activation());
            assert_eq!(out, vec![WriteOutcome { addr: regs::AP_EXIST, before: 0x83, after: 0x83, written: false }]);
        });
        assert!(t.writes.is_empty());
        // the state of a boot without the OEM console: 0x02
        let mut t = gaming_state();
        t.mem.insert(regs::AP_EXIST, 0x02);
        let t = driving(t, |c| {
            assert!(!c.activated().unwrap());
            let plan = c.plan_activation();
            assert_eq!(plan[0].resulting_byte(0x02), 0x03, "bit 1 belongs to the EC and must survive");
            assert_eq!(plan[0].resulting_byte(0x82), 0x83, "so must bit 7");
            let out = apply!(c, plan);
            assert_eq!(out, vec![WriteOutcome { addr: regs::AP_EXIST, before: 0x02, after: 0x03, written: true }]);
            assert!(c.activated().unwrap());
        });
        assert_eq!(t.writes, vec![(regs::AP_EXIST, 0x03)]);
        assert_eq!(t.mem[&regs::AP_EXIST], 0x03);
    }

    #[test]
    fn an_activation_that_does_not_stick_names_the_consequence() {
        let mut t = gaming_state();
        t.mem.insert(regs::AP_EXIST, 0x02);
        t.discard_writes = Some(regs::AP_EXIST);
        driving(t, |c| {
            let err = c.activate().unwrap_err();
            let msg = err.to_string();
            assert!(msg.contains("0x741") && msg.contains("0x03"), "{msg}");
            assert!(msg.contains("does not keep power limits"), "{msg}");
        });
    }

    /// The state of a boot without the OEM console: no activation, no power
    /// limits, no table.
    fn fresh_boot_state() -> MockTransport {
        let mut t = gm5tg(&[
            (regs::FAN_MODE, 0x00),
            (regs::AP_EXIST, 0x02),
            (regs::PL1, 0),
            (regs::PL2, 0),
            (regs::PL4, 0),
            (regs::FAN_CTRL_7C5, 0x00),
            (regs::FAN_CTRL_7C6, 0x00),
            (regs::STATUS_768, 0x00),
        ]);
        load_table(&mut t, &[0; tables::TABLE_BYTES]);
        t
    }

    #[test]
    fn switch_mode_activates_first_and_ends_with_the_mode_in_place() {
        let t = driving(fresh_boot_state(), |c| {
            let mut seen = Vec::new();
            let waits = std::cell::Cell::new(0usize);
            let s = c
                .switch_mode(Mode::Gaming, &|d| {
                    assert_eq!(d, Duration::from_millis(600));
                    waits.set(waits.get() + 1);
                }, |_, _, o| seen.push(o.addr))
                .unwrap();
            assert_eq!(waits.get(), 1, "one pause between the writes and the check");
            // the progress callback covers the mode's plan; the activation is reported separately
            assert_eq!(seen[0], regs::PL4);
            assert_eq!(seen[1], regs::PL2);
            assert_eq!(s.activation, Some(WriteOutcome { addr: regs::AP_EXIST, before: 0x02, after: 0x03, written: true }));
            assert_eq!(s.outcomes.len(), 4 + 1 + tables::TABLE_BYTES + 2);
            assert!(s.mismatches.is_empty(), "{:?}", s.mismatches);
            assert!(c.fan_table_mismatches(Mode::Gaming).unwrap().is_empty());
        });
        assert_eq!(t.writes[0], (regs::AP_EXIST, 0x03), "activation is the first write");
        assert_eq!(t.writes[1], (regs::PL4, 165));
        assert_eq!(t.mem[&regs::AP_EXIST], 0x03);
        assert_eq!((t.mem[&regs::PL1], t.mem[&regs::PL2], t.mem[&regs::PL4]), (80, 80, 165));
    }

    #[test]
    fn switch_mode_on_an_activated_ec_leaves_the_activation_register_alone() {
        let t = driving(gaming_state(), |c| {
            let s = c.switch_mode(Mode::Office, &|_| {}, |_, _, _| {}).unwrap();
            assert_eq!(s.activation, None);
            assert!(s.mismatches.is_empty());
        });
        assert!(!t.writes.iter().any(|(a, _)| *a == regs::AP_EXIST));
    }

    #[test]
    fn switch_mode_stops_when_the_activation_does_not_stick() {
        let mut t = gaming_state();
        t.mem.insert(regs::AP_EXIST, 0x02);
        t.discard_writes = Some(regs::AP_EXIST);
        let t = driving(t, |c| {
            let err = c.switch_mode(Mode::Office, &|_| {}, |_, _, _| {}).unwrap_err();
            assert!(err.to_string().contains("does not keep power limits"), "{err}");
        });
        assert_eq!(t.writes, vec![(regs::AP_EXIST, 0x03)], "nothing of the mode is written");
    }

    #[test]
    fn switch_mode_reports_limits_the_ec_dropped_after_the_read_back() {
        let mut t = gaming_state();
        t.revert_after_readback = Some((regs::PL4, 165)); // the EC's own value comes back (VALIDATION.md, section 9)
        driving(t, |c| {
            let s = c.switch_mode(Mode::Office, &|_| {}, |_, _, _| {}).unwrap();
            assert_eq!(s.mismatches, vec![(regs::PL4, 110, 165)], "only the dropped register is reported");
        });
    }

    #[test]
    fn set_boost_waits_for_the_status_bit_and_gives_up_after_eight_pauses() {
        let t = driving(gaming_state(), |c| {
            // the mock never sets the status bit, so Fan Boost never "follows"
            let waits = std::cell::Cell::new(0usize);
            let (outcomes, running) = c
                .set_boost(true, &|d| {
                    assert_eq!(d, Duration::from_millis(400));
                    waits.set(waits.get() + 1);
                })
                .unwrap();
            assert_eq!(outcomes.len(), 1);
            assert!(!running);
            assert_eq!(waits.get(), BOOST_POLLS as usize);
        });
        assert_eq!(t.mem[&regs::FAN_MODE], 0x40);

        let mut t = gaming_state();
        t.mem.insert(regs::STATUS_768, 0x04);
        let t = driving(t, |c| {
            let (_, running) = c.set_boost(true, &|_| panic!("the status bit already says boost: no pause")).unwrap();
            assert!(running);
        });
        assert_eq!(t.mem[&regs::FAN_MODE], 0x40);
    }

    #[test]
    fn a_table_byte_that_does_not_stick_leaves_the_table_unhooked() {
        let mut t = gaming_state();
        t.discard_writes = Some(0xF02); // the first byte that differs between the tables
        let t = driving(t, |c| {
            let plan = c.plan_mode(Mode::Office).unwrap();
            let err = c.apply(&plan).unwrap_err();
            assert!(err.to_string().contains("fan-curve table"), "{err}");
            assert!(err.to_string().contains("0xF02"), "{err}");
        });
        assert_eq!(t.mem[&regs::FAN_CTRL_7C6], 0x00, "the table must stay unhooked");
        assert_eq!(t.mem[&regs::FAN_MODE], 0x00, "the mode byte must not have been written");
        assert!(!t.writes.contains(&(regs::FAN_CTRL_7C6, 0x07)));
    }

    #[test]
    fn progress_reports_every_register_in_order() {
        let t = driving(gaming_state(), |c| {
            let plan = c.plan_boost(true).unwrap();
            let mut seen = Vec::new();
            c.apply_with(&plan, |done, total, o| seen.push((done, total, o.addr))).unwrap();
            assert_eq!(seen, vec![(1, 1, regs::FAN_MODE)]);
        });
        assert_eq!(t.writes, vec![(regs::FAN_MODE, 0x40)]);
    }

    #[test]
    fn with_the_table_known_a_switch_plans_only_the_differing_bytes() {
        driving(gaming_state(), |c| {
            assert!(!c.table_is_known());
            assert!(c.fan_table_mismatches(Mode::Gaming).unwrap().is_empty());
            assert!(c.table_is_known());
            let plan = c.plan_mode(Mode::Office).unwrap();
            assert_eq!(plan.iter().filter(|w| is_fan_table(w.addr)).count(), 44, "only the bytes that differ");
        });
    }

    #[test]
    fn a_believed_table_byte_is_written_without_being_read_first_and_read_back_after() {
        let t = driving(gaming_state(), |c| {
            assert!(c.fan_table_mismatches(Mode::Gaming).unwrap().is_empty());
            let plan = c.plan_mode(Mode::Office).unwrap();
            let known = Some(*Mode::Gaming.fan_table());
            let out = c.apply_believing(&plan, &|addr| believed_byte(addr, known), |_, _, _| {}).unwrap();
            assert_eq!(out.iter().filter(|o| is_fan_table(o.addr) && o.written).count(), 44);
        });
        let table_writes = t.writes.iter().filter(|(a, _)| is_fan_table(*a)).count();
        let table_reads = t.reads.iter().filter(|a| is_fan_table(**a)).count();
        assert_eq!(table_writes, 44);
        // the 96 reads are the check that made the table known; after it only the read-backs
        assert_eq!(table_reads, tables::TABLE_BYTES + 44, "the only reads of table bytes are the read-backs");
        assert_eq!(t.mem[&0xF00], tables::OFFICE[0]);
        assert_eq!(t.mem[&0xF5F], tables::OFFICE[95]);
    }

    #[test]
    fn the_second_switch_skips_exactly_the_ninety_six_reads_of_the_table() {
        let with_knowledge = driving(gaming_state(), |c| {
            c.switch_mode(Mode::Office, &|_| {}, |_, _, _| {}).unwrap();
            c.switch_mode(Mode::Gaming, &|_| {}, |_, _, _| {}).unwrap();
            assert!(c.fan_table_mismatches(Mode::Gaming).unwrap().is_empty());
        });
        let without = driving(gaming_state(), |c| {
            c.switch_mode(Mode::Office, &|_| {}, |_, _, _| {}).unwrap();
            c.forget_table();
            c.switch_mode(Mode::Gaming, &|_| {}, |_, _, _| {}).unwrap();
            assert!(c.fan_table_mismatches(Mode::Gaming).unwrap().is_empty());
        });
        // the table bytes are not read before they are written, less the four sentinel bytes that are read first
        assert_eq!(without.reads.len() - with_knowledge.reads.len(), tables::TABLE_BYTES - SENTINELS.len());
        assert_eq!(without.writes, with_knowledge.writes, "the same bytes are written either way");
        assert_eq!(with_knowledge.mem[&0xF00], tables::GAMING[0]);
    }

    #[test]
    fn a_wrong_belief_costs_nothing_the_byte_is_written_anyway() {
        let mut t = gaming_state();
        t.mem.insert(0xF20, 0x77); // not what a controller would believe about the gaming table
        let t = driving(t, |c| {
            assert_eq!(c.fan_table_mismatches(Mode::Gaming).unwrap().len(), 1);
            assert!(!c.table_is_known(), "a table with a differing byte is not known");
            c.switch_mode(Mode::Office, &|_| {}, |_, _, _| {}).unwrap();
            assert!(c.fan_table_mismatches(Mode::Office).unwrap().is_empty());
        });
        assert_eq!(t.mem[&0xF20], tables::OFFICE[0x20]);
    }

    #[test]
    fn when_the_table_already_is_the_modes_nothing_of_it_is_touched() {
        let t = driving(gaming_state(), |c| {
            c.switch_mode(Mode::Gaming, &|_| {}, |_, _, _| {}).unwrap();
            assert!(c.table_is_known());
            let plan = c.plan_mode(Mode::Gaming).unwrap();
            assert!(plan.iter().all(|w| !is_fan_table(w.addr)), "no table byte in the plan");
            assert!(!plan.iter().any(|w| w.addr == regs::FAN_CTRL_7C6 && w.value == 0), "and no unhook");
            let out = c.apply(&plan).unwrap();
            assert!(out.iter().all(|o| !o.written));
        });
        // only the first, full switch wrote anything: the unhook and rehook of its table rewrite
        assert_eq!(t.writes, vec![(regs::FAN_CTRL_7C6, 0x00), (regs::FAN_CTRL_7C6, 0x04)]);
    }

    #[test]
    fn a_switch_that_fails_its_check_forgets_the_table() {
        let mut t = gaming_state();
        t.revert_after_readback = Some((regs::PL4, 165));
        driving(t, |c| {
            assert!(c.fan_table_mismatches(Mode::Gaming).unwrap().is_empty());
            let s = c.switch_mode(Mode::Office, &|_| {}, |_, _, _| {}).unwrap();
            assert_eq!(s.mismatches.len(), 1);
            assert!(!c.table_is_known());
        });
    }

    #[test]
    fn a_checked_switch_makes_the_table_known() {
        driving(gaming_state(), |c| {
            assert!(!c.table_is_known());
            c.switch_mode(Mode::Office, &|_| {}, |_, _, _| {}).unwrap();
            assert!(c.table_is_known());
            c.forget_table();
            assert!(!c.table_is_known());
        });
    }

    #[test]
    fn believed_bytes_answer_only_for_table_addresses() {
        let known = Some(tables::GAMING);
        assert_eq!(believed_byte(0xF00, known), Some(tables::GAMING[0]));
        assert_eq!(believed_byte(0xF5F, known), Some(tables::GAMING[95]));
        assert_eq!(believed_byte(regs::PL1, known), None, "never for a register outside the table");
        assert_eq!(believed_byte(0xEFF, known), None);
        assert_eq!(believed_byte(0xF60, known), None);
        assert_eq!(believed_byte(0xF00, None), None);
        let writes = table_writes(Some(&tables::GAMING), &tables::OFFICE, "t");
        assert_eq!(writes.len(), 44);
        assert!(writes.iter().all(|w| tables::OFFICE[table_index_of(w.addr)] == w.value && tables::GAMING[table_index_of(w.addr)] != w.value));
        assert_eq!(table_writes(Some(&tables::GAMING), &tables::GAMING, "t").len(), 0);
        assert_eq!(table_writes(None, &tables::GAMING, "t").len(), 96);
    }

    fn table_index_of(addr: u16) -> usize {
        usize::from(addr - *FAN_TABLE_RANGE.start())
    }

    #[test]
    fn the_sentinels_tell_the_modes_apart_and_a_reset_table() {
        for i in SENTINELS {
            assert_ne!(tables::GAMING[i], tables::OFFICE[i], "offset {i:#x}");
            assert!(tables::GAMING[i] != 0 && tables::OFFICE[i] != 0, "offset {i:#x}: a reset table is all zero");
        }
    }

    #[test]
    fn a_table_the_ec_was_reset_to_is_noticed_before_it_is_trusted() {
        // one controller throughout: what is known about the table lives in it
        let mut t = gaming_state();
        let table_writes = {
            let mut c = Controller::new(&mut t).unwrap();
            assert!(c.fan_table_mismatches(Mode::Gaming).unwrap().is_empty());
            assert!(c.table_is_known());
            // the EC lost its RAM: the table is all zero, as after a boot without the OEM console
            for a in FAN_TABLE_RANGE {
                c.t.write(a, 0).unwrap();
            }
            let mut table_writes = 0;
            c.switch_mode(Mode::Office, &|_| {}, |_, _, o| {
                if is_fan_table(o.addr) && o.written {
                    table_writes += 1;
                }
            })
            .unwrap();
            assert!(c.fan_table_mismatches(Mode::Office).unwrap().is_empty(), "every byte was written");
            table_writes
        };
        let non_zero = tables::OFFICE.iter().filter(|&&b| b != 0).count();
        assert_eq!(table_writes, non_zero, "the whole table, not just the 44 that differ from gaming");
        assert_eq!(t.mem[&0xF00], tables::OFFICE[0]);
    }

    #[test]
    fn a_table_changed_by_someone_else_is_noticed_too() {
        let mut t = gaming_state();
        {
            let mut c = Controller::new(&mut t).unwrap();
            assert!(c.fan_table_mismatches(Mode::Gaming).unwrap().is_empty());
        }
        // another tool wrote the office table meanwhile
        load_table(&mut t, &tables::OFFICE);
        let t = driving(t, |c| {
            c.switch_mode(Mode::Office, &|_| {}, |_, _, _| {}).unwrap();
            assert!(c.fan_table_mismatches(Mode::Office).unwrap().is_empty());
        });
        assert!(t.writes.iter().filter(|(a, _)| is_fan_table(*a)).count() < tables::TABLE_BYTES, "only what was missing");
        assert_eq!(t.mem[&0xF5D], tables::OFFICE[0x5D]);
    }

    #[test]
    fn profile_mismatch_lists_expected_and_actual() {
        driving(gaming_state(), |c| {
            assert_eq!(
                c.profile_mismatches(Mode::Office).unwrap(),
                vec![
                    (regs::PL4, 110, 165),
                    (regs::PL2, 35, 80),
                    (regs::PL1, 35, 80),
                    (regs::FAN_CTRL_7C5, 0x00, 0x80),
                    (regs::FAN_CTRL_7C6, 0x07, 0x04),
                    (regs::FAN_MODE, 0xA0, 0x00),
                ]
            );
            assert!(c.profile_mismatches(Mode::Gaming).unwrap().is_empty());
        });
    }

    #[test]
    fn boost_running_reads_the_status_bit() {
        driving(gaming_state(), |c| assert!(!c.boost_running().unwrap()));
        let mut t = gaming_state();
        t.mem.insert(regs::STATUS_768, 0x04);
        driving(t, |c| assert!(c.boost_running().unwrap()));
        let mut t = gaming_state();
        t.mem.insert(regs::STATUS_768, 0xFF); // every bit set
        driving(t, |c| assert!(c.boost_running().unwrap()));
        let mut t = gaming_state();
        t.mem.insert(regs::STATUS_768, 0xFB); // every bit but this one
        driving(t, |c| assert!(!c.boost_running().unwrap()));
    }

    #[test]
    fn mode_names_round_trip() {
        assert_eq!(Mode::parse("gaming"), Some(Mode::Gaming));
        assert_eq!(Mode::parse("GAME"), Some(Mode::Gaming));
        assert_eq!(Mode::parse("OFFICE"), Some(Mode::Office));
        assert_eq!(Mode::parse("turbo"), None);
        for m in Mode::ALL {
            assert_eq!(m.profile().mode, m);
            assert_eq!(m.fan_table().len(), tables::TABLE_BYTES);
        }
        assert_eq!(Mode::Gaming.fan_table(), &tables::GAMING);
        assert_eq!(Mode::Office.fan_table(), &tables::OFFICE);
    }
}
