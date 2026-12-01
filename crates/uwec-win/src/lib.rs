//! `uwec-win` carries the Windows EC transport for [`uwec`]: ACPI-WMI
//! (`root\WMI\AcpiTest_MULong.GetSetULong`). On other platforms a stub with
//! the same API keeps dependents building.

#[cfg(windows)]
mod wmi;
#[cfg(windows)]
pub use wmi::{Instance, WmiTransport, CLASS, METHOD, NAMESPACE, PREFERRED_INSTANCE_SUFFIX};

#[cfg(not(windows))]
mod stub;
#[cfg(not(windows))]
pub use stub::{CLASS, Instance, METHOD, NAMESPACE, PREFERRED_INSTANCE_SUFFIX, WmiTransport};
