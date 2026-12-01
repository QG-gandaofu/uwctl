//! What the panel shows, kept apart from the window toolkit: the view-model
//! turns [`Event`]s from the EC thread into what is on screen, and clicks
//! into [`Request`]s.

use crate::worker::{describe_limits, Event, Reading, Request};
use uwec::control::Mode;
use uwec::OperatingMode;

/// The two modes the panel offers, as buttons.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    Office,
    Gaming,
}

impl From<Choice> for Mode {
    fn from(c: Choice) -> Self {
        match c {
            Choice::Office => Self::Office,
            Choice::Gaming => Self::Gaming,
        }
    }
}

impl Choice {
    /// The button for an operating mode, `None` for a mode the panel does
    /// not offer.
    #[must_use]
    pub fn of(mode: OperatingMode) -> Option<Self> {
        match mode {
            OperatingMode::Office => Some(Self::Office),
            OperatingMode::Gaming => Some(Self::Gaming),
            _ => None,
        }
    }
}

/// What a click asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Mode(Choice),
    Boost(bool),
    Refresh,
}

/// How a button looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonState {
    Off,
    /// Asked for; the write is under way.
    Pending,
    On,
}

/// The outcome of the last write, shown until the next one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    pub ok: bool,
    pub text: String,
}

/// The mode and Fan Boost the panel takes the EC to be in: `None` until the
/// first read-out, and again after a write that failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Known {
    pub mode: Option<Choice>,
    pub boost: Option<bool>,
}

/// Everything the panel draws from.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Panel {
    /// The last read-out, `None` until the EC thread has answered once.
    pub reading: Option<Reading>,
    pub known: Known,
    /// The request under way, if any.
    pub pending: Option<Action>,
    /// The step the EC thread is on while a write is under way.
    pub busy: Option<String>,
    pub message: Option<Message>,
}

/// One sensor line of the panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sensor {
    pub label: &'static str,
    /// e.g. `57 °C`, or `--` without a reading.
    pub temp: String,
    /// e.g. `2119 rpm  31 %`.
    pub fan: String,
}

impl Panel {
    pub fn apply(&mut self, event: Event) {
        match event {
            Event::Reading(r) => {
                self.known = Known { mode: Choice::of(r.status.mode), boost: Some(r.status.fan_boost) };
                self.reading = Some(*r);
            }
            Event::Progress(line) => self.busy = Some(line),
            Event::Finished(result) => {
                self.busy = None;
                if let (Ok(_), Some(action)) = (&result, self.pending) {
                    // The write was checked against the EC: what it asked for is so now,
                    // without waiting for the next read-out.
                    self.assume(action);
                } else {
                    self.known = Known::default();
                }
                self.pending = None;
                self.message = Some(match result {
                    Ok(text) => Message { ok: true, text },
                    Err(text) => Message { ok: false, text },
                });
            }
            Event::Unreachable(text) => {
                self.busy = None;
                self.pending = None;
                self.known = Known::default();
                self.message = Some(Message { ok: false, text });
            }
        }
    }

    fn assume(&mut self, action: Action) {
        match action {
            Action::Mode(choice) => {
                self.known.mode = Some(choice);
                if let Some(r) = &mut self.reading {
                    let p = Mode::from(choice).profile();
                    (r.limits[0], r.limits[1], r.limits[2]) = (p.pl1, p.pl2, p.pl4);
                }
            }
            Action::Boost(on) => {
                self.known.boost = Some(on);
                if let Some(r) = &mut self.reading {
                    r.status.fan_boost = on;
                    r.status.fan_boost_active = on;
                }
            }
            Action::Refresh => {}
        }
    }

    /// The request for `action`: `None` while a write is under way (the EC
    /// serves one request at a time) and when the EC is already in that
    /// state.
    pub fn request(&self, action: Action) -> Option<Request> {
        if self.pending.is_some() {
            return None;
        }
        match action {
            Action::Refresh => Some(Request::Refresh),
            Action::Mode(choice) => (self.known.mode != Some(choice)).then_some(Request::SetMode(choice.into())),
            Action::Boost(on) => (self.known.boost != Some(on)).then_some(Request::Boost(on)),
        }
    }

    /// To call when a request has been sent: its button shows the wait.
    pub fn sent(&mut self, action: Action) {
        self.pending = Some(action);
        self.busy = Some("sending…".to_string());
    }

    /// Which mode button is highlighted.
    #[must_use]
    pub fn current(&self) -> Option<Choice> {
        self.known.mode
    }

    #[must_use]
    pub fn mode_button(&self, choice: Choice) -> ButtonState {
        // a mode switch under way leaves the old mode: only the target is marked
        if let Some(Action::Mode(c)) = self.pending {
            return if c == choice { ButtonState::Pending } else { ButtonState::Off };
        }
        if self.known.mode == Some(choice) { ButtonState::On } else { ButtonState::Off }
    }

    #[must_use]
    pub fn boost_button(&self) -> ButtonState {
        if let Some(Action::Boost(on)) = self.pending {
            return if on { ButtonState::Pending } else { ButtonState::Off };
        }
        if self.known.boost == Some(true) { ButtonState::On } else { ButtonState::Off }
    }

    /// The two sensor lines: CPU from the EC, GPU temperature from the
    /// NVIDIA driver (the EC has none on this board) and its fan from the EC.
    #[must_use]
    pub fn sensors(&self) -> [Sensor; 2] {
        let Some(r) = &self.reading else {
            return [
                Sensor { label: "CPU", temp: String::from("-- °C"), fan: String::from("--") },
                Sensor { label: "GPU", temp: String::from("-- °C"), fan: String::from("--") },
            ];
        };
        let s = &r.status;
        [
            Sensor { label: "CPU", temp: format!("{} °C", s.cpu_temp_c), fan: fan_line(s.cpu_fan_rpm, s.cpu_fan_duty_pct) },
            Sensor {
                label: "GPU",
                temp: r.gpu.as_ref().and_then(|g| g.temp_c).map_or_else(|| String::from("-- °C"), |t| format!("{t} °C")),
                fan: fan_line(s.gpu_fan_rpm, s.gpu_fan_duty_pct),
            },
        ]
    }

    /// One line under the buttons: the power limits, and a warning when the
    /// EC is not activated (power limits would not be kept).
    #[must_use]
    pub fn footer(&self) -> String {
        match &self.reading {
            None => String::from("reading the EC…"),
            Some(r) if !r.activated => {
                format!("EC not activated: {} — switch the mode once to activate it", describe_limits(r.limits))
            }
            Some(r) => describe_limits(r.limits),
        }
    }
}

fn fan_line(rpm: u16, duty: u8) -> String {
    format!("{rpm} rpm  {duty} %")
}

#[cfg(test)]
mod tests {
    use super::*;
    use uwec::Status;

    fn reading(mode: OperatingMode, boost: bool) -> Reading {
        Reading {
            status: Status {
                fan_mode: 0,
                mode,
                fan_boost: boost,
                fan_boost_active: boost,
                cpu_temp_c: 57,
                cpu_fan_rpm: 2119,
                gpu_fan_rpm: 2105,
                cpu_fan_duty_pct: 31,
                gpu_fan_duty_pct: 30,
                ac_present: true,
                battery_pct: 100,
            },
            gpu: None,
            activated: true,
            limits: [80, 80, 165],
        }
    }

    #[test]
    fn events_become_reading_busy_and_message() {
        let mut p = Panel::default();
        assert_eq!(p.sensors()[0].temp, "-- °C");
        assert!(p.request(Action::Refresh).is_some());
        assert_eq!(p.request(Action::Boost(true)), Some(Request::Boost(true)), "nothing is known, so it is worth asking");
        assert_eq!(p.current(), None);
        p.apply(Event::Progress(String::from("wrote 0x785")));
        assert_eq!(p.busy.as_deref(), Some("wrote 0x785"));
        p.apply(Event::Finished(Err(String::from("did not keep"))));
        assert_eq!(p.busy, None);
        assert_eq!(p.message, Some(Message { ok: false, text: "did not keep".into() }));
        p.apply(Event::Reading(Box::new(reading(OperatingMode::Gaming, false))));
        assert_eq!(p.sensors()[0], Sensor { label: "CPU", temp: "57 °C".into(), fan: "2119 rpm  31 %".into() });
        assert_eq!(p.sensors()[1], Sensor { label: "GPU", temp: "-- °C".into(), fan: "2105 rpm  30 %".into() });
        assert_eq!(p.footer(), "PL1 80 W  PL2 80 W  PL4 165 W");
    }

    #[test]
    fn a_click_only_becomes_a_request_when_something_would_change() {
        let mut p = Panel::default();
        p.apply(Event::Reading(Box::new(reading(OperatingMode::Gaming, false))));
        assert_eq!(p.current(), Some(Choice::Gaming));
        assert_eq!(p.mode_button(Choice::Gaming), ButtonState::On);
        assert_eq!(p.request(Action::Mode(Choice::Gaming)), None);
        assert_eq!(p.request(Action::Mode(Choice::Office)), Some(Request::SetMode(Mode::Office)));
        assert_eq!(p.request(Action::Boost(false)), None);
        assert_eq!(p.request(Action::Boost(true)), Some(Request::Boost(true)));
        p.apply(Event::Reading(Box::new(reading(OperatingMode::Office, true))));
        assert_eq!(p.current(), Some(Choice::Office));
        assert_eq!(p.request(Action::Boost(false)), Some(Request::Boost(false)));
    }

    #[test]
    fn a_failed_write_leaves_the_state_unknown_until_the_next_read_out() {
        let mut p = Panel::default();
        p.apply(Event::Reading(Box::new(reading(OperatingMode::Gaming, false))));
        p.sent(Action::Mode(Choice::Office));
        p.apply(Event::Finished(Err(String::from("activation not kept"))));
        assert_eq!(p.pending, None);
        assert_eq!(p.current(), None, "the mode is not claimed after a failed write");
        assert_eq!(p.sensors()[0].temp, "57 °C", "the sensors stay until replaced");
        p.apply(Event::Reading(Box::new(reading(OperatingMode::Gaming, false))));
        assert_eq!(p.current(), Some(Choice::Gaming));
    }

    #[test]
    fn a_sent_request_lights_its_button_and_a_verified_write_confirms_it_at_once() {
        let mut p = Panel::default();
        p.apply(Event::Reading(Box::new(reading(OperatingMode::Gaming, false))));
        // the request is on its way: the old read-out still says gaming
        p.sent(Action::Mode(Choice::Office));
        assert_eq!(p.mode_button(Choice::Office), ButtonState::Pending);
        assert_eq!(p.mode_button(Choice::Gaming), ButtonState::Off);
        assert_eq!(p.request(Action::Mode(Choice::Gaming)), None, "one write at a time");
        p.apply(Event::Progress(String::from("fan-curve table: 16/96")));
        assert_eq!(p.busy.as_deref(), Some("fan-curve table: 16/96"));
        // the EC confirmed the write: the button is on before the next read-out
        p.apply(Event::Finished(Ok(String::from("office mode applied"))));
        assert_eq!(p.pending, None);
        assert_eq!(p.busy, None);
        assert_eq!(p.mode_button(Choice::Office), ButtonState::On);
        assert_eq!(p.footer(), "PL1 35 W  PL2 35 W  PL4 110 W", "the limits shown are the mode's");
        assert_eq!(p.request(Action::Mode(Choice::Office)), None, "nothing left to ask");
        p.sent(Action::Boost(true));
        assert_eq!(p.boost_button(), ButtonState::Pending);
        p.apply(Event::Finished(Ok(String::from("Fan Boost running"))));
        assert_eq!(p.boost_button(), ButtonState::On);
    }

    #[test]
    fn an_inactive_ec_is_called_out() {
        let mut r = reading(OperatingMode::Gaming, false);
        r.activated = false;
        r.limits = [0, 0, 0];
        let mut p = Panel::default();
        p.apply(Event::Reading(Box::new(r)));
        assert!(p.footer().starts_with("EC not activated: PL1 0 W"), "{}", p.footer());
        p.apply(Event::Unreachable(String::from("transport error")));
        assert_eq!(p.message, Some(Message { ok: false, text: "transport error".into() }));
        assert_eq!(p.current(), None);
    }
}
