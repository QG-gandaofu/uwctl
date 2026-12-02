//! Error type shared by every transport and by the core.

use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EcError {
    /// The firmware reported a communication failure with the EC (the WMI
    /// method returned `0xFEFEFEFE`, or the ACPI method no value).
    Comm,
    /// A transport-level problem: WMI class or instance missing, permission
    /// denied, device node absent, ioctl failure, ...
    Transport(String),
    /// The register or operation is not available on this machine.
    Unsupported(String),
    /// This build does not perform writes.
    WritesDisabled,
}

impl fmt::Display for EcError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            EcError::Comm => write!(f, "the firmware reported an EC communication failure"),
            EcError::Transport(msg) => write!(f, "transport error: {msg}"),
            EcError::Unsupported(msg) => write!(f, "unsupported on this machine: {msg}"),
            EcError::WritesDisabled => write!(f, "this build cannot write to the EC"),
        }
    }
}

impl std::error::Error for EcError {}

pub type Result<T> = std::result::Result<T, EcError>;
