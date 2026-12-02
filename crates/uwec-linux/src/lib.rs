//! `uwec-linux` carries the Linux EC transport for [`uwec`]: the `uwec`
//! kernel module (`kernel/` in the uwctl repository). The module reaches
//! the EC through the firmware's own ACPI methods (`ECRR` / `ECRW` of the
//! device `INOU0000`, a few milliseconds an access) and shows it as
//! `/dev/uwec`. On other platforms a stub with the same API keeps dependents
//! building.
//!
//! The crate is read-only unless it is built with the `writes` feature; only
//! [`uwec::control`] is meant to use [`EcTransport::write`].

/// The ioctl interface, with its tests, is the same on every platform.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
mod ioctl;

/// Which way to the EC the module took.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Path {
    /// The ACPI methods `ECRR` / `ECRW` of `INOU0000`: a few milliseconds an
    /// access.
    Acpi,
    /// The WMI method `GetSetULong`, as on Windows: about 125 ms an access.
    Wmi,
}

impl Path {
    /// One line for `uwctl id`.
    pub fn describe(self) -> &'static str {
        match self {
            Self::Acpi => "the ACPI methods ECRR/ECRW of INOU0000",
            Self::Wmi => "the WMI method GetSetULong",
        }
    }
}

#[cfg(target_os = "linux")]
mod dev;
#[cfg(target_os = "linux")]
pub use dev::{LinuxTransport, DEVICE};

#[cfg(not(target_os = "linux"))]
mod stub;
#[cfg(not(target_os = "linux"))]
pub use stub::{LinuxTransport, DEVICE};
