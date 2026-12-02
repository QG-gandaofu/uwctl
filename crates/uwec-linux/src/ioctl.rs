//! The ioctl interface of `/dev/uwec`, mirrored from `kernel/uwec_ioctl.h`.
//! x86-64 and every architecture except MIPS and PowerPC use this encoding.

use uwec::error::EcError;
use uwec::Result;

use crate::Path;

/// The highest address the module accepts: the EC RAM ends at `0xFFF`.
const ADDR_MAX: u16 = 0x0FFF;

/// One register: the address goes in, and the value read or to be written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub(crate) struct Reg {
    pub addr: u32,
    pub value: u32,
}

impl Reg {
    /// A request for `addr`. Addresses beyond the EC RAM are refused here
    /// rather than by the module.
    pub fn new(addr: u16) -> Result<Self> {
        if addr > ADDR_MAX {
            return Err(EcError::Unsupported(format!("register 0x{addr:04X} is beyond the EC RAM (0x000-0xFFF)")));
        }
        Ok(Self { addr: u32::from(addr), value: 0 })
    }
}

/// The interface version of `kernel/uwec_ioctl.h`, and where it sits in the
/// answer of `UWEC_IOC_INFO`, next to the path in use.
const VERSION: u32 = 1;
const INFO_VERSION: u32 = 0x0000_00FF;
const INFO_PATH_ACPI: u32 = 0x0000_0100;
const INFO_PATH_WMI: u32 = 0x0000_0200;

/// Direction bits, as in `asm-generic/ioctl.h`.
const WRITE: u32 = 1;
const READ: u32 = 2;
const MAGIC: u32 = 0x55; // 'U'

const fn ioc(dir: u32, nr: u32, size: u32) -> u32 {
    (dir << 30) | (size << 16) | (MAGIC << 8) | nr
}

pub(crate) const IOC_INFO: u32 = ioc(READ, 0x00, 4);
pub(crate) const IOC_READ: u32 = ioc(READ | WRITE, 0x01, 8);
#[cfg_attr(not(feature = "writes"), allow(dead_code))]
pub(crate) const IOC_WRITE: u32 = ioc(WRITE, 0x02, 8);

/// The path an `UWEC_IOC_INFO` answer names, or an error quoting it.
pub(crate) fn path_of(info: u32) -> Result<Path> {
    let path = match info & (INFO_PATH_ACPI | INFO_PATH_WMI) {
        INFO_PATH_ACPI => Path::Acpi,
        INFO_PATH_WMI => Path::Wmi,
        _ => {
            return Err(EcError::Transport(format!(
                "not a uwec device: it answered 0x{info:08X} where the version and the path were expected"
            )));
        }
    };
    let version = info & INFO_VERSION;
    if version != VERSION {
        return Err(EcError::Transport(format!(
            "the uwec module speaks interface version {version}, this uwctl speaks {VERSION}"
        )));
    }
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_pointer_width = "64")]
    #[test]
    fn the_numbers_are_what_the_c_macros_give() {
        // _IOR('U', 0x00, __u32), _IOWR('U', 0x01, struct uwec_reg) and
        // _IOW('U', 0x02, struct uwec_reg), printed by a C program on x86-64
        assert_eq!(IOC_INFO, 0x8004_5500);
        assert_eq!(IOC_READ, 0xC008_5501);
        assert_eq!(IOC_WRITE, 0x4008_5502);
    }

    #[test]
    fn the_register_struct_is_two_u32() {
        assert_eq!(std::mem::size_of::<Reg>(), 8);
        assert_eq!(std::mem::offset_of!(Reg, addr), 0);
        assert_eq!(std::mem::offset_of!(Reg, value), 4);
    }

    #[test]
    fn addresses_beyond_the_ec_ram_are_refused_before_the_ioctl() {
        assert!(Reg::new(0x000).is_ok());
        assert!(Reg::new(0x740).is_ok());
        let r = Reg::new(0xFFF).unwrap();
        assert_eq!((r.addr, r.value), (0xFFF, 0));
        assert!(Reg::new(0x1000).is_err());
        assert!(Reg::new(u16::MAX).is_err());
    }

    #[test]
    fn the_info_word_names_the_path() {
        assert_eq!(path_of(0x101).unwrap(), Path::Acpi);
        assert_eq!(path_of(0x201).unwrap(), Path::Wmi);
        // bits outside the version and the path do not matter
        assert_eq!(path_of(0xFFFF_8101).unwrap(), Path::Acpi);
        assert!(path_of(0).is_err(), "no path");
        assert!(path_of(0x301).is_err(), "both paths at once");
        let msg = path_of(0x102).unwrap_err().to_string();
        assert!(msg.contains("version 2"), "{msg}");
    }
}
