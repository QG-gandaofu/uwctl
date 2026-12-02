//! Stand-in used on platforms where the module does not exist, so that
//! dependents build everywhere. The names are the same as on Linux; every
//! call reports "unsupported".

use uwec::error::EcError;
use uwec::{EcTransport, Result};

use crate::Path;

pub const DEVICE: &str = "/dev/uwec";

pub struct LinuxTransport;

impl LinuxTransport {
    pub fn connect() -> Result<Self> {
        Err(EcError::Unsupported(
            "the uwec module exists only on Linux (kernel/ in the uwctl source)".into(),
        ))
    }

    pub fn open_device(_node: &str) -> Result<Self> {
        Self::connect()
    }

    pub fn path(&self) -> Path {
        unreachable!("LinuxTransport cannot be constructed on this platform")
    }

    pub fn describe(&self) -> String {
        unreachable!("LinuxTransport cannot be constructed on this platform")
    }
}

impl EcTransport for LinuxTransport {
    fn name(&self) -> &'static str {
        "none"
    }

    fn read(&mut self, _addr: u16) -> Result<u8> {
        Err(EcError::Unsupported("no EC transport on this platform".into()))
    }

    fn write(&mut self, _addr: u16, _value: u8) -> Result<()> {
        Err(EcError::WritesDisabled)
    }
}
