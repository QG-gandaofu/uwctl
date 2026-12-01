//! `uwec` is the platform-independent core for talking to the Embedded
//! Controller (EC) used by Uniwill-built laptops (sold as MECHREVO, XMG,
//! TUXEDO, Eluktronics, Schenker and others).
//!
//! Nothing in this crate performs I/O. Every access goes through the
//! [`transport::EcTransport`] trait, so the same register logic runs on
//! Windows (ACPI-WMI) and Linux (kernel module ioctl).
//!
//! The register map and wire encoding are documented, with their sources, in
//! `docs/PROTOCOL.md` at the repository root.

pub mod control;
pub mod error;
pub mod model;
pub mod regs;
pub mod status;
pub mod tables;
pub mod transport;
pub mod wire;

pub use control::{Controller, Mode, ModeProfile, PlannedWrite, WriteOutcome};
pub use error::{EcError, Result};
pub use model::Identity;
pub use status::{OperatingMode, Status};
pub use transport::EcTransport;
pub use tables::{GAMING as FAN_TABLE_GAMING, OFFICE as FAN_TABLE_OFFICE, TABLE_BYTES as FAN_TABLE_BYTES};
