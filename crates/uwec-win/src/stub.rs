//! Stand-in used on platforms where the WMI transport does not exist, so the
//! command-line crate builds everywhere. The names are the same as on
//! Windows; every call reports "unsupported".

use uwec::error::EcError;
use uwec::{EcTransport, Result};

pub const NAMESPACE: &str = "root\\WMI";
pub const CLASS: &str = "AcpiTest_MULong";
pub const METHOD: &str = "GetSetULong";
pub const PREFERRED_INSTANCE_SUFFIX: &str = "1_1";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Instance {
    pub name: String,
    pub path: String,
}

pub struct WmiTransport;

impl WmiTransport {
    pub fn connect() -> Result<Self> {
        Err(EcError::Unsupported(
            "the WMI transport exists only on Windows; the Linux transport is a separate crate".into(),
        ))
    }

    pub fn with_instance(_namespace: &str, _instance: Instance) -> Result<Self> {
        Self::connect()
    }

    pub fn list_instances(_namespace: &str) -> Result<Vec<Instance>> {
        Ok(Vec::new())
    }

    pub fn instance(&self) -> &Instance {
        unreachable!("WmiTransport cannot be constructed on this platform")
    }
}

impl EcTransport for WmiTransport {
    fn name(&self) -> &'static str {
        "none"
    }

    fn read(&mut self, _addr: u16) -> Result<u8> {
        Err(EcError::Unsupported("no EC transport on this platform yet".into()))
    }

    fn write(&mut self, _addr: u16, _value: u8) -> Result<()> {
        Err(EcError::WritesDisabled)
    }
}
