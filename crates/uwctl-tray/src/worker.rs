//! The EC thread of the tray application: the only place that touches the EC.
//!
//! One WMI read takes about 128 ms, so requests are served one at a time on
//! this thread, the sensors are re-read every `poll` when nothing else is
//! asked for, and the UI learns everything through [`Event`]s.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::Arc;
use std::time::{Duration, Instant};

use uwec::control::{Controller, Mode};
use uwec::{OperatingMode, Status};
use uwec_win::WmiTransport;

#[cfg(test)]
use uwec::regs;

/// How often the sensors are read while nothing else is asked for. One
/// read costs about 128 ms and the 11 sensor reads 1.4 s, so the EC is
/// left alone for more than half of every interval.
pub const POLL: Duration = Duration::from_secs(3);

/// What the UI can ask the EC thread to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Request {
    /// Read the sensors and report them.
    Refresh,
    SetMode(Mode),
    Boost(bool),
}

/// Everything the UI learns about the EC arrives as one of these.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// The sensors, the mode, Fan Boost, the activation bit and the power limits.
    Reading(Box<Reading>),
    /// One line while a write is under way.
    Progress(String),
    /// A write is over: what was achieved, or what went wrong.
    Finished(Result<String, String>),
    /// The EC cannot be reached at all; the thread has ended.
    Unreachable(String),
}

/// One full read-out: 15 register reads, about 2 s over WMI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reading {
    pub status: Status,
    /// GPU temperature, power and load from the NVIDIA driver; `None`
    /// without the driver's library.
    pub gpu: Option<uwctl::gpu::GpuReading>,
    /// `0x741` bit 0: the EC keeps power limits only while it is set.
    pub activated: bool,
    /// PL1, PL2, PL4 in watts.
    pub limits: [u8; 3],
}

/// Serve `requests` until `stop` is raised (or their sender is dropped),
/// reading the EC every `poll` in between; everything the UI needs goes
/// through `emit`. The step under way when `stop` is raised is finished.
pub fn serve(requests: Receiver<Request>, poll: Duration, stop: Arc<AtomicBool>, emit: impl Fn(Event)) {
    let mut t = match WmiTransport::connect() {
        Ok(t) => t,
        Err(e) => return emit(Event::Unreachable(explain(e))),
    };
    let mut c = match Controller::new(&mut t) {
        Ok(c) => c,
        Err(e) => return emit(Event::Unreachable(explain(e))),
    };
    let mut poller = match Poller::new(&mut c) {
        Ok(poller) => poller,
        Err(e) => return emit(Event::Unreachable(explain(e))),
    };
    while !stop.load(Ordering::Relaxed) {
        match requests.recv_timeout(poll) {
            Ok(req) => poller.turn(&mut c, Some(req), &std::thread::sleep, &emit),
            Err(RecvTimeoutError::Timeout) => poller.turn(&mut c, None, &std::thread::sleep, &emit),
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
}

/// An EC that is not there: readings that move by themselves and writes
/// that succeed after `switch_delay`. For trying the panel without
/// elevation or hardware (`uwctl-tray --fake`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FakeEc {
    pub tick: u32,
    pub mode: Mode,
    pub boost: bool,
}

impl Default for FakeEc {
    fn default() -> Self {
        Self { tick: 0, mode: Mode::Gaming, boost: false }
    }
}

impl FakeEc {
    #[must_use]
    pub fn reading(&mut self) -> Reading {
        self.tick = self.tick.wrapping_add(1);
        let office = self.mode == Mode::Office;
        let fan_mode = (if office { 0xA0 } else { 0x00 }) | (if self.boost { 0x40 } else { 0 });
        let extra_rpm: u16 = if self.boost { 3_500 } else { 0 };
        let extra_duty: u8 = if self.boost { 40 } else { 0 };
        let wave = (self.tick % 5) as u16;
        let limits = if office { [35, 35, 110] } else { [80, 80, 165] };
        Reading {
            status: Status {
                fan_mode,
                mode: OperatingMode::from_fan_mode(fan_mode),
                fan_boost: self.boost,
                fan_boost_active: self.boost,
                cpu_temp_c: 58 + (self.tick % 7) as u8 + if office { 0 } else { 6 },
                cpu_fan_rpm: 2_100 + wave * 40 + extra_rpm,
                gpu_fan_rpm: 2_080 + wave * 30 + extra_rpm,
                cpu_fan_duty_pct: (30 + (self.tick % 4) as u8) * 2 + extra_duty,
                gpu_fan_duty_pct: (28 + (self.tick % 4) as u8) * 2 + extra_duty,
                ac_present: true,
                battery_pct: 100,
            },
            gpu: Some(uwctl::gpu::GpuReading {
                temp_c: Some(47 + self.tick % 4),
                power_mw: Some(7_000 + (self.tick * 37) % 900),
                utilization: Some(uwctl::gpu::Utilization { gpu: (self.tick * 13) % 60, memory: (self.tick * 7) % 30 }),
            }),
            activated: true,
            limits,
        }
    }
}

/// [`serve`] over a [`FakeEc`]: the same events, no EC.
pub fn serve_fake(
    requests: Receiver<Request>,
    poll: Duration,
    stop: Arc<AtomicBool>,
    switch_delay: Duration,
    emit: impl Fn(Event),
) {
    let mut ec = FakeEc::default();
    let mut next_reading = Instant::now();
    while !stop.load(Ordering::Relaxed) {
        let wait = next_reading.saturating_duration_since(Instant::now()).min(Duration::from_millis(100));
        match requests.recv_timeout(wait) {
            Ok(Request::Refresh) => next_reading = Instant::now(),
            Ok(Request::SetMode(mode)) => {
                for line in [
                    "wrote 0x785: 0x00 -> 0xA5, read back OK",
                    "fan-curve table: 96/96 bytes checked",
                    "wrote 0x751: 0x00 -> 0xA0, read back OK",
                ] {
                    emit(Event::Progress(line.to_string()));
                    std::thread::sleep(switch_delay / 3);
                }
                ec.mode = mode;
                emit(Event::Finished(Ok(format!("{} mode applied", mode.as_str()))));
                next_reading = Instant::now();
            }
            Ok(Request::Boost(on)) => {
                std::thread::sleep(switch_delay.min(Duration::from_millis(400)));
                ec.boost = on;
                emit(Event::Finished(Ok(if on { "Fan Boost running" } else { "Fan Boost stopped" }.to_string())));
                next_reading = Instant::now();
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        if Instant::now() >= next_reading {
            emit(Event::Reading(Box::new(ec.reading())));
            next_reading = Instant::now() + poll;
        }
    }
}

/// The turn-to-turn memory of the EC thread. The activation bit and the
/// power limits change only through writes, so they are read after a write
/// and served from memory in between: a routine poll costs the 11 sensor
/// reads and nothing more.
#[derive(Debug)]
pub struct Poller {
    activated: bool,
    limits: [u8; 3],
}

impl Poller {
    /// Reads the activation bit and the power limits once.
    pub fn new(c: &mut Controller<'_>) -> uwec::Result<Self> {
        Ok(Self { activated: c.activated()?, limits: c.power_limits()? })
    }

    /// One turn of the EC thread: carry out `req` (or only read, when it is
    /// `None`) and end with a fresh [`Event::Reading`] as long as the EC
    /// answers.
    pub fn turn(&mut self, c: &mut Controller<'_>, req: Option<Request>, wait: &impl Fn(Duration), emit: &impl Fn(Event)) {
        if let Some(req) = req {
            let outcome = match req {
                Request::Refresh => None,
                Request::SetMode(mode) => Some(switch_mode(c, mode, wait, emit)),
                Request::Boost(on) => Some(boost(c, on, wait)),
            };
            if let Some(outcome) = outcome {
                emit(Event::Finished(outcome));
            }
        }
        match self.read(c, req.is_some()) {
            Ok(reading) => emit(Event::Reading(Box::new(reading))),
            Err(e) => emit(Event::Finished(Err(format!("cannot read the EC: {e}")))),
        }
    }

    /// The sensors, and after a request also the activation bit and the
    /// power limits.
    fn read(&mut self, c: &mut Controller<'_>, after_request: bool) -> uwec::Result<Reading> {
        let status = c.status()?;
        let gpu = uwctl::gpu::read(0).ok();
        if after_request {
            self.activated = c.activated()?;
            self.limits = c.power_limits()?;
        }
        Ok(Reading { status, gpu, activated: self.activated, limits: self.limits })
    }
}

/// An EC error in the words the panel's one status line has room for; the
/// full text is what the log gets.
#[must_use]
pub fn explain(e: uwec::EcError) -> String {
    let text = e.to_string();
    if text.contains("0x80041003") {
        "the EC only answers administrators: start uwctl-tray elevated".to_string()
    } else if text.contains("no WMI EC interface") {
        "this firmware exposes no EC interface".to_string()
    } else {
        text
    }
}

#[cfg(feature = "writes")]
fn switch_mode(
    c: &mut Controller<'_>,
    mode: Mode,
    wait: &impl Fn(Duration),
    emit: &impl Fn(Event),
) -> Result<String, String> {
    emit(Event::Progress(format!("switching to {}", mode.as_str())));
    let mut table = 0usize;
    let result = c.switch_mode(mode, wait, |_, _, o| {
        // the table's bytes share one progress line per 16 of them, written or already equal
        if uwec::control::is_fan_table(o.addr) {
            table += 1;
            if table % 16 == 0 {
                emit(Event::Progress(format!("fan-curve table: {table}/{}", uwec::FAN_TABLE_BYTES)));
            }
        } else if o.written {
            emit(Event::Progress(format!("wrote 0x{:03X}: 0x{:02X} -> 0x{:02X}", o.addr, o.before, o.after)));
        }
    });
    match result {
        Ok(s) if s.mismatches.is_empty() => Ok(format!("{} mode applied", mode.as_str())),
        Ok(s) => Err(format!(
            "the EC did not keep the {} mode: {}",
            mode.as_str(),
            s.mismatches
                .iter()
                .map(|(a, expected, actual)| format!("0x{a:03X} expected 0x{expected:02X}, read 0x{actual:02X}"))
                .collect::<Vec<_>>()
                .join(", ")
        )),
        Err(e) => Err(e.to_string()),
    }
}

#[cfg(not(feature = "writes"))]
fn switch_mode(_: &mut Controller<'_>, _: Mode, _: &impl Fn(Duration), _: &impl Fn(Event)) -> Result<String, String> {
    Err("this build cannot write to the EC".into())
}

#[cfg(feature = "writes")]
fn boost(c: &mut Controller<'_>, on: bool, wait: &impl Fn(Duration)) -> Result<String, String> {
    c.set_boost(on, wait)
        .map(|(_, running)| {
            if running != on {
                format!("warning: the EC does not report Fan Boost as {}", if on { "running" } else { "stopped" })
            } else if on {
                "Fan Boost running".to_string()
            } else {
                "Fan Boost stopped".to_string()
            }
        })
        .map_err(|e| e.to_string())
}

#[cfg(not(feature = "writes"))]
fn boost(_: &mut Controller<'_>, _: bool, _: &impl Fn(Duration)) -> Result<String, String> {
    Err("this build cannot write to the EC".into())
}

/// The power limits as the panel's footer shows them.
#[must_use]
pub fn describe_limits(limits: [u8; 3]) -> String {
    format!("PL1 {} W  PL2 {} W  PL4 {} W", limits[0], limits[1], limits[2])
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::BTreeMap;
    use uwec::Result;

    /// A GM5TGEO that answers every address (0 where nothing is set) and
    /// remembers what was read.
    #[derive(Default)]
    struct FakeEc {
        mem: BTreeMap<u16, u8>,
        reads: std::rc::Rc<std::cell::RefCell<Vec<u16>>>,
    }

    impl uwec::EcTransport for FakeEc {
        fn name(&self) -> &'static str {
            "fake"
        }
        fn read(&mut self, addr: u16) -> Result<u8> {
            self.reads.borrow_mut().push(addr);
            Ok(self.mem.get(&addr).copied().unwrap_or(0))
        }
        fn write(&mut self, addr: u16, value: u8) -> Result<()> {
            self.mem.insert(addr, value);
            Ok(())
        }
    }

    fn fake() -> FakeEc {
        FakeEc {
            reads: Default::default(),
            mem: [
                (regs::PROJECT_ID, 0x10),
                (regs::BIOS_PROJECT_ID, 0x36),
                (regs::MODULE_ID, 0x90),
                (regs::EC_VERSION, 0x46),
                (regs::SYSTEM_ID, 0xC8),
                (regs::KB_ID, 1),
                (regs::EC_CAPS, 0x6C),
                (regs::DEFAULT_MODE, 0x9F),
                (regs::AP_EXIST, 0x83),
                (regs::FAN_MODE, 0x00),
                (regs::CPU_TEMP, 57),
                (regs::CPU_FAN_RPM_HI, 0x08),
                (regs::CPU_FAN_RPM_LO, 0x47),
                (regs::CPU_FAN_DUTY, 0x3E),
                (regs::AC_PRESENT, 1),
                (regs::BATTERY_SOC, 100),
                (regs::PL1, 80),
                (regs::PL2, 80),
                (regs::PL4, 165),
            ]
            .into_iter()
            .collect(),
        }
    }

    /// Events collected through `Fn` closures, read back afterwards.
    #[derive(Default)]
    struct Events(RefCell<Vec<Event>>);

    impl Events {
        fn emit(&self) -> impl Fn(Event) + '_ {
            |e| self.0.borrow_mut().push(e)
        }
        fn all(&self) -> Vec<Event> {
            self.0.borrow().clone()
        }
    }

    #[test]
    fn a_turn_without_a_request_reads_everything_and_reports_it() {
        let mut t = fake();
        let events = Events::default();
        {
            let mut c = Controller::new(&mut t).unwrap();
            Poller::new(&mut c).unwrap().turn(&mut c, None, &|_| {}, &events.emit());
        }
        let events = events.all();
        assert_eq!(events.len(), 1);
        let Event::Reading(r) = &events[0] else { panic!("{events:?}") };
        assert_eq!(r.status.cpu_temp_c, 57);
        assert_eq!(r.status.cpu_fan_rpm, 0x0847);
        assert_eq!(r.status.cpu_fan_duty_pct, 31);
        assert!(r.activated);
        assert_eq!(r.limits, [80, 80, 165]);
        assert_eq!(describe_limits(r.limits), "PL1 80 W  PL2 80 W  PL4 165 W");
    }

    #[test]
    fn an_error_is_explained_in_one_line_when_the_panel_has_room_for_one() {
        use uwec::EcError;
        let denied = explain(EcError::Transport(
            "access denied (WBEM_E_ACCESS_DENIED 0x80041003): root\\WMI\\AcpiTest_MULong only answers administrators".into(),
        ));
        assert_eq!(denied, "the EC only answers administrators: start uwctl-tray elevated");
        let other = explain(EcError::Comm);
        assert!(other.contains("communication failure"), "{other}");
    }

    #[test]
    fn the_fake_ec_reads_on_its_own_and_applies_what_is_asked() {
        let (tx, rx) = std::sync::mpsc::channel::<Request>();
        let events = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let sink = events.clone();
        let stop = Arc::new(AtomicBool::new(false));
        std::thread::spawn(move || serve_fake(rx, Duration::from_millis(60), stop, Duration::from_millis(60), move |e| sink.lock().unwrap().push(e)));
        std::thread::sleep(Duration::from_millis(250));
        tx.send(Request::SetMode(Mode::Office)).unwrap();
        std::thread::sleep(Duration::from_millis(500));
        let events = events.lock().unwrap().clone();
        let finished = events.iter().find_map(|e| match e {
            Event::Finished(Ok(text)) => Some(text.clone()),
            _ => None,
        });
        assert_eq!(finished.as_deref(), Some("office mode applied"));
        let last = events.iter().rev().find_map(|e| match e {
            Event::Reading(r) => Some(r.status.mode),
            _ => None,
        });
        assert_eq!(last, Some(uwec::OperatingMode::Office), "{events:?}");
    }

    #[test]
    fn a_routine_poll_reads_the_sensors_only_and_a_request_the_rest() {
        let mut t = fake();
        let log = t.reads.clone();
        let reads_of = |addr: u16| log.borrow().iter().filter(|a| **a == addr).count();
        let events = Events::default();
        {
            let mut c = Controller::new(&mut t).unwrap();
            let mut poller = Poller::new(&mut c).unwrap();
            log.borrow_mut().clear();
            poller.turn(&mut c, None, &|_| {}, &events.emit());
            assert_eq!((reads_of(regs::AP_EXIST), reads_of(regs::PL1)), (0, 0), "the activation bit and the limits are served from memory");
            assert_eq!(log.borrow().len(), 11, "exactly the sensor reads");
            log.borrow_mut().clear();
            poller.turn(&mut c, Some(Request::Refresh), &|_| {}, &events.emit());
            assert_eq!((reads_of(regs::AP_EXIST), reads_of(regs::PL1)), (1, 1), "after a request they are read again");
            let Event::Reading(r) = &events.all()[1] else { panic!() };
            assert!(r.activated);
            assert_eq!(r.limits, [80, 80, 165]);
        }
    }

    #[cfg(not(feature = "writes"))]
    #[test]
    fn without_the_writes_feature_a_write_request_is_answered_not_written() {
        let mut t = fake();
        let events = Events::default();
        {
            let mut c = Controller::new(&mut t).unwrap();
            let mut poller = Poller::new(&mut c).unwrap();
            poller.turn(&mut c, Some(Request::SetMode(Mode::Office)), &|_| {}, &events.emit());
            poller.turn(&mut c, Some(Request::Boost(true)), &|_| {}, &events.emit());
        }
        let events = events.all();
        assert_eq!(events[0], Event::Finished(Err("this build cannot write to the EC".into())));
        assert!(matches!(events[1], Event::Reading(_)));
        assert_eq!(events[2], Event::Finished(Err("this build cannot write to the EC".into())));
        assert_eq!(t.mem[&regs::FAN_MODE], 0x00, "nothing was written");
    }

    #[cfg(feature = "writes")]
    #[test]
    fn with_the_writes_feature_a_mode_request_writes_the_mode_and_reports_success() {
        let mut t = fake();
        // the state after a boot without the OEM console
        for a in [regs::AP_EXIST, regs::PL1, regs::PL2, regs::PL4] {
            t.mem.insert(a, if a == regs::AP_EXIST { 0x02 } else { 0 });
        }
        let events = Events::default();
        {
            let mut c = Controller::new(&mut t).unwrap();
            Poller::new(&mut c).unwrap().turn(&mut c, Some(Request::SetMode(Mode::Gaming)), &|_| {}, &events.emit());
        }
        let events = events.all();
        assert!(events.iter().any(|e| matches!(e, Event::Progress(p) if p.contains("0x785"))), "{events:?}");
        assert!(events.iter().any(|e| matches!(e, Event::Progress(p) if p.contains("96/96"))), "{events:?}");
        assert_eq!(events[events.len() - 2], Event::Finished(Ok("gaming mode applied".into())), "{events:?}");
        let Event::Reading(r) = &events[events.len() - 1] else { panic!("{events:?}") };
        assert!(r.activated);
        assert_eq!(r.limits, [80, 80, 165]);
        assert_eq!(t.mem[&regs::AP_EXIST], 0x03);
    }
}
