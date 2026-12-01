//! One-shot sensor, fan and mode read-out.

use crate::regs;
use crate::transport::EcTransport;
use crate::Result;

/// Operating mode encoded in [`regs::FAN_MODE`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OperatingMode {
    Office,
    Gaming,
    Turbo,
    /// The mode-select bits hold a value no reference project documents.
    Unknown(u8),
}

impl OperatingMode {
    /// Decode the mode-select bits (mask [`regs::MODE_SELECT_MASK`]).
    #[must_use]
    pub fn from_fan_mode(byte: u8) -> Self {
        match byte & regs::MODE_SELECT_MASK {
            regs::MODE_BYTE_OFFICE => Self::Office,
            regs::MODE_BYTE_GAMING => Self::Gaming,
            regs::MODE_BYTE_TURBO => Self::Turbo,
            other => Self::Unknown(other),
        }
    }

    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Office => "office",
            Self::Gaming => "gaming",
            Self::Turbo => "turbo",
            Self::Unknown(_) => "unknown",
        }
    }
}

/// Snapshot of everything `uwctl status` reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Status {
    pub fan_mode: u8,
    pub mode: OperatingMode,
    /// Fan Boost requested (`FAN_MODE` bit 6).
    pub fan_boost: bool,
    /// Fan Boost actually running (`STATUS_768` bit 2).
    pub fan_boost_active: bool,
    pub cpu_temp_c: u8,
    pub cpu_fan_rpm: u16,
    pub gpu_fan_rpm: u16,
    pub cpu_fan_duty_pct: u8,
    pub gpu_fan_duty_pct: u8,
    pub ac_present: bool,
    pub battery_pct: u8,
}

impl Status {
    /// Read the snapshot: 11 register reads (about 1.4 s over WMI).
    pub fn read(t: &mut dyn EcTransport) -> Result<Self> {
        let fan_mode = t.read(regs::FAN_MODE)?;
        let status_768 = t.read(regs::STATUS_768)?;
        let cpu_temp_c = t.read(regs::CPU_TEMP)?;
        let cpu_fan_rpm = t.read_u16_be(regs::CPU_FAN_RPM_HI, regs::CPU_FAN_RPM_LO)?;
        let gpu_fan_rpm = t.read_u16_be(regs::GPU_FAN_RPM_HI, regs::GPU_FAN_RPM_LO)?;
        let cpu_fan_duty_pct = t.read(regs::CPU_FAN_DUTY)? / 2;
        let gpu_fan_duty_pct = t.read(regs::GPU_FAN_DUTY)? / 2;
        let ac_present = t.read(regs::AC_PRESENT)? & regs::AC_PRESENT_BIT != 0;
        let battery_pct = t.read(regs::BATTERY_SOC)?;
        Ok(Self {
            mode: OperatingMode::from_fan_mode(fan_mode),
            fan_mode,
            fan_boost: fan_mode & regs::FAN_MODE_BIT_BOOST != 0,
            fan_boost_active: status_768 & regs::STATUS_BIT_BOOST_ACTIVE != 0,
            cpu_temp_c,
            cpu_fan_rpm,
            gpu_fan_rpm,
            cpu_fan_duty_pct,
            gpu_fan_duty_pct,
            ac_present,
            battery_pct,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transport::MockTransport;

    fn sample() -> MockTransport {
        MockTransport::new(&[
            (regs::FAN_MODE, 0xA0),
            (regs::STATUS_768, 0x00),
            (regs::CPU_TEMP, 47),
            // 0x44F is deliberately not mapped: status must not read it.
            (regs::CPU_FAN_RPM_HI, 0x06),
            (regs::CPU_FAN_RPM_LO, 0xC1),
            (regs::GPU_FAN_RPM_HI, 0x00),
            (regs::GPU_FAN_RPM_LO, 0x00),
            (regs::CPU_FAN_DUTY, 0x3C),
            (regs::GPU_FAN_DUTY, 0x00),
            (regs::AC_PRESENT, 0x01),
            (regs::BATTERY_SOC, 97),
        ])
    }

    #[test]
    fn mode_decode_matches_documented_values() {
        assert_eq!(OperatingMode::from_fan_mode(0x00), OperatingMode::Gaming);
        assert_eq!(OperatingMode::from_fan_mode(0xA0), OperatingMode::Office);
        assert_eq!(OperatingMode::from_fan_mode(0x10), OperatingMode::Turbo);
    }

    #[test]
    fn boost_bit_does_not_change_the_mode() {
        assert_eq!(OperatingMode::from_fan_mode(0x50), OperatingMode::Turbo);
        assert_eq!(OperatingMode::from_fan_mode(0xE0), OperatingMode::Office);
        assert_eq!(OperatingMode::from_fan_mode(0x40), OperatingMode::Gaming);
        assert_eq!(OperatingMode::from_fan_mode(0x80), OperatingMode::Unknown(0x80));
    }

    #[test]
    fn status_read_decodes_every_field() {
        let mut t = sample();
        let s = Status::read(&mut t).unwrap();
        assert_eq!(s.mode, OperatingMode::Office);
        assert!(!s.fan_boost);
        assert_eq!(s.cpu_temp_c, 47);
        assert_eq!(s.cpu_fan_rpm, 0x06C1); // 1729 rpm, the value in the reference notes
        assert_eq!(s.gpu_fan_rpm, 0);
        assert_eq!(s.cpu_fan_duty_pct, 30); // 0x3C / 2
        assert_eq!(s.gpu_fan_duty_pct, 0);
        assert!(s.ac_present);
        assert_eq!(s.battery_pct, 97);
        assert!(t.writes.is_empty(), "status must never write");
        assert!(!t.reads.contains(&regs::GPU_TEMP), "0x44F is not the GPU temperature on this board");
    }

    #[test]
    fn boost_flags_come_from_separate_registers() {
        let mut t = sample();
        t.mem.insert(regs::FAN_MODE, 0x50);
        t.mem.insert(regs::STATUS_768, 0x04);
        let s = Status::read(&mut t).unwrap();
        assert_eq!(s.mode, OperatingMode::Turbo);
        assert!(s.fan_boost);
        assert!(s.fan_boost_active);
    }

    #[test]
    fn a_failed_read_propagates() {
        let mut t = sample();
        t.fail_read = Some(regs::CPU_TEMP);
        assert!(Status::read(&mut t).is_err());
    }
}
