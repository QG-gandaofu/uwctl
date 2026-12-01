//! Windows transport for [`uwec`]: the EC through the built-in ACPI-WMI
//! driver (`wmiacpi.sys`), namespace `root\WMI`, class `AcpiTest_MULong`,
//! method `GetSetULong`. Calling it needs administrator rights, and every
//! call takes about 125 ms because the firmware waits inside the method.
//!
//! The crate is read-only unless it is built with the `writes` feature; only
//! [`uwec::control`] is meant to use [`EcTransport::write`].

use serde::{Deserialize, Serialize};
use uwec::error::EcError;
use uwec::{wire, EcTransport, Result};
use wmi::{WMIConnection, WMIError};

pub const NAMESPACE: &str = "root\\WMI";
pub const CLASS: &str = "AcpiTest_MULong";
pub const METHOD: &str = "GetSetULong";
/// Instance name suffix the reference implementations prefer (the ACPI WMI
/// device `ACPI\PNP0C14\1`). Any instance answers on the tested firmware.
pub const PREFERRED_INSTANCE_SUFFIX: &str = "1_1";

/// `WBEM_E_ACCESS_DENIED`: the caller is not an administrator.
const WBEM_E_ACCESS_DENIED: i32 = 0x8004_1003_u32 as i32;
/// `WBEM_E_INVALID_CLASS`: the firmware does not expose the class.
const WBEM_E_INVALID_CLASS: i32 = 0x8004_1010_u32 as i32;

/// One instance of `AcpiTest_MULong`. The struct name is what the `wmi` crate
/// uses to build its query, so it has to stay exactly as it is.
#[allow(non_camel_case_types, non_snake_case)]
#[derive(Debug, Deserialize)]
struct AcpiTest_MULong {
    InstanceName: String,
    __Path: String,
}

/// Output object of `GetSetULong`.
#[allow(non_snake_case)]
#[derive(Debug, Deserialize)]
struct GetSetULongOutput {
    Return: u32,
}

/// Input object of `GetSetULong`. The `wmi` crate only serializes structs
/// into method parameters, and the field name has to match the parameter.
#[allow(non_snake_case)]
#[derive(Serialize)]
struct GetSetULongInput {
    Data: u64,
}

/// A WMI instance that exposes the EC.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Instance {
    pub name: String,
    pub path: String,
}

pub struct WmiTransport {
    con: WMIConnection,
    instance: Instance,
}

impl WmiTransport {
    /// Connect through the preferred instance (name ending in `1_1`), or the
    /// first one if there is no such instance.
    pub fn connect() -> Result<Self> {
        let instances = Self::list_instances(NAMESPACE)?;
        let instance = pick_instance(&instances, PREFERRED_INSTANCE_SUFFIX).ok_or_else(|| {
            EcError::Unsupported(format!(
                "{NAMESPACE}\\{CLASS} has no instances: this firmware exposes no WMI EC interface"
            ))
        })?;
        Self::with_instance(NAMESPACE, instance.clone())
    }

    /// Connect through a specific instance.
    pub fn with_instance(namespace: &str, instance: Instance) -> Result<Self> {
        let con = WMIConnection::with_namespace_path(namespace).map_err(to_ec_error)?;
        Ok(Self { con, instance })
    }

    /// All instances of the EC class in `namespace`.
    pub fn list_instances(namespace: &str) -> Result<Vec<Instance>> {
        let con = WMIConnection::with_namespace_path(namespace).map_err(to_ec_error)?;
        let rows: Vec<AcpiTest_MULong> = con.query().map_err(|e| match e {
            WMIError::HResultError { hres } if hres == WBEM_E_INVALID_CLASS => EcError::Unsupported(format!(
                "{namespace}\\{CLASS} does not exist: this firmware exposes no WMI EC interface"
            )),
            other => to_ec_error(other),
        })?;
        Ok(rows.into_iter().map(|r| Instance { name: r.InstanceName, path: r.__Path }).collect())
    }

    pub fn instance(&self) -> &Instance {
        &self.instance
    }

    fn call(&self, data: u64) -> Result<u32> {
        let out: GetSetULongOutput = self
            .con
            .exec_instance_method::<AcpiTest_MULong, _>(&self.instance.path, METHOD, GetSetULongInput { Data: data })
            .map_err(to_ec_error)?;
        Ok(out.Return)
    }
}

impl EcTransport for WmiTransport {
    fn name(&self) -> &'static str {
        "wmi"
    }

    fn read(&mut self, addr: u16) -> Result<u8> {
        wire::decode_read(self.call(wire::read_request(addr))?)
    }

    fn write(&mut self, addr: u16, value: u8) -> Result<()> {
        #[cfg(not(feature = "writes"))]
        {
            let _ = (addr, value);
            Err(EcError::WritesDisabled)
        }
        #[cfg(feature = "writes")]
        {
            let ret = self.call(wire::write_request(addr, value))?;
            if ret == wire::COMM_FAILURE {
                return Err(EcError::Comm);
            }
            Ok(())
        }
    }
}

/// The instance whose name ends with `suffix`, else the first one.
fn pick_instance(instances: &[Instance], suffix: &str) -> Option<Instance> {
    instances
        .iter()
        .find(|i| i.name.ends_with(suffix))
        .or_else(|| instances.first())
        .cloned()
}

fn to_ec_error(e: WMIError) -> EcError {
    match e {
        WMIError::HResultError { hres } if hres == WBEM_E_ACCESS_DENIED => EcError::Transport(format!(
            "access denied (WBEM_E_ACCESS_DENIED 0x80041003): {NAMESPACE}\\{CLASS} only answers administrators"
        )),
        other => EcError::Transport(other.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inst(name: &str) -> Instance {
        Instance { name: name.into(), path: format!("root\\WMI:AcpiTest_MULong.InstanceName=\"{name}\"") }
    }

    #[test]
    fn preferred_instance_wins_over_order() {
        let list = vec![inst("ACPI\\PNP0C14\\SAMPLEDEV_0"), inst("ACPI\\PNP0C14\\TESTDEV_0"), inst("ACPI\\PNP0C14\\1_1")];
        assert_eq!(pick_instance(&list, "1_1").unwrap().name, "ACPI\\PNP0C14\\1_1");
    }

    #[test]
    fn falls_back_to_the_first_instance() {
        let list = vec![inst("ACPI\\PNP0C14\\SAMPLEDEV_0"), inst("ACPI\\PNP0C14\\TESTDEV_0")];
        assert_eq!(pick_instance(&list, "1_1").unwrap().name, "ACPI\\PNP0C14\\SAMPLEDEV_0");
        assert!(pick_instance(&[], "1_1").is_none());
    }

    #[test]
    fn access_denied_is_explained() {
        let e = to_ec_error(WMIError::HResultError { hres: WBEM_E_ACCESS_DENIED });
        let msg = e.to_string();
        assert!(msg.contains("0x80041003"), "{msg}");
        assert!(msg.contains("AcpiTest_MULong"), "{msg}");
        assert!(msg.contains("administrator"), "{msg}");
    }

    #[test]
    fn other_hresults_keep_their_code() {
        let e = to_ec_error(WMIError::HResultError { hres: 0x80041010_u32 as i32 });
        assert!(e.to_string().contains("80041010"), "{}", e);
    }
}
