//! The EC through `/dev/uwec`, the node of the `uwec` kernel module.

use std::fs::{File, OpenOptions};
use std::io;
use std::os::fd::AsRawFd;

use uwec::error::EcError;
use uwec::{EcTransport, Result};

use crate::ioctl::{path_of, Reg, IOC_INFO, IOC_READ};
#[cfg(feature = "writes")]
use crate::ioctl::IOC_WRITE;
use crate::Path;

/// Where the module shows up (misc device `uwec`).
pub const DEVICE: &str = "/dev/uwec";

pub struct LinuxTransport {
    file: File,
    path: Path,
}

impl LinuxTransport {
    /// Connect through [`DEVICE`].
    pub fn connect() -> Result<Self> {
        Self::open_device(DEVICE)
    }

    /// Open a device node and ask which way to the EC it uses.
    pub fn open_device(node: &str) -> Result<Self> {
        let file = OpenOptions::new()
            .read(true)
            .write(cfg!(feature = "writes"))
            .open(node)
            .map_err(|e| open_error(node, &e))?;
        let info = info_of(&file).map_err(|e| io_error(&e, "asking the module how it reaches the EC"))?;
        let path = path_of(info)?;
        Ok(Self { file, path })
    }

    /// Which way to the EC the module took.
    pub fn path(&self) -> Path {
        self.path
    }

    /// `device: path`, for `uwctl id`.
    pub fn describe(&self) -> String {
        format!("{DEVICE}: {}", self.path.describe())
    }
}

/// `UWEC_IOC_INFO`: the interface version and the path, in one `u32`.
fn info_of(file: &File) -> io::Result<u32> {
    let mut info = 0u32;
    // SAFETY: `UWEC_IOC_INFO` is the uwec module's own request; it writes one
    // u32 into `info`, which outlives the call. (The request's type is
    // `c_int` on musl and `c_ulong` on glibc, hence `as _`.)
    if unsafe { libc::ioctl(file.as_raw_fd(), IOC_INFO as _, &mut info as *mut u32) } == -1 {
        return Err(io::Error::last_os_error());
    }
    Ok(info)
}

/// One register request; `reg` is read and, for `UWEC_IOC_READ`, written back.
fn request(file: &File, cmd: u32, reg: &mut Reg) -> io::Result<()> {
    // SAFETY: `cmd` is one of the two register requests of the uwec module and
    // `reg` is exactly what they read and write; it outlives the call.
    if unsafe { libc::ioctl(file.as_raw_fd(), cmd as _, reg as *mut Reg) } == -1 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

fn open_error(node: &str, e: &io::Error) -> EcError {
    match e.kind() {
        io::ErrorKind::NotFound => EcError::Transport(format!(
            "no {node}: the uwec module is not loaded (kernel/ in the uwctl source; see the Linux section of the README)"
        )),
        io::ErrorKind::PermissionDenied => {
            EcError::Transport(format!("permission denied opening {node}: it belongs to root, run uwctl with sudo"))
        }
        _ => EcError::Transport(format!("cannot open {node}: {e}")),
    }
}

/// `ENXIO` and `EIO` are how the module says that the firmware's method did
/// not answer.
fn io_error(e: &io::Error, what: &str) -> EcError {
    match e.raw_os_error() {
        Some(libc::ENXIO | libc::EIO) => EcError::Comm,
        _ => EcError::Transport(format!("{what}: {e}")),
    }
}

impl EcTransport for LinuxTransport {
    fn name(&self) -> &'static str {
        "uwec"
    }

    fn read(&mut self, addr: u16) -> Result<u8> {
        let mut reg = Reg::new(addr)?;
        request(&self.file, IOC_READ, &mut reg).map_err(|e| io_error(&e, &format!("reading 0x{addr:03X}")))?;
        u8::try_from(reg.value).map_err(|_| EcError::Transport(format!("the module returned {} for one byte", reg.value)))
    }

    fn write(&mut self, addr: u16, value: u8) -> Result<()> {
        #[cfg(not(feature = "writes"))]
        {
            let _ = (addr, value);
            Err(EcError::WritesDisabled)
        }
        #[cfg(feature = "writes")]
        {
            let mut reg = Reg::new(addr)?;
            reg.value = u32::from(value);
            request(&self.file, IOC_WRITE, &mut reg).map_err(|e| io_error(&e, &format!("writing 0x{addr:03X}")))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn on_dev_null() -> LinuxTransport {
        LinuxTransport { file: File::open("/dev/null").unwrap(), path: Path::Acpi }
    }

    #[test]
    fn a_missing_node_says_what_to_do() {
        let e = open_error(DEVICE, &io::Error::from(io::ErrorKind::NotFound));
        let msg = e.to_string();
        assert!(msg.contains("/dev/uwec"), "{msg}");
        assert!(msg.contains("not loaded"), "{msg}");
        let msg = open_error(DEVICE, &io::Error::from(io::ErrorKind::PermissionDenied)).to_string();
        assert!(msg.contains("sudo"), "{msg}");
        assert!(open_error(DEVICE, &io::Error::other("odd")).to_string().contains("odd"));
    }

    #[test]
    fn the_module_s_failures_are_communication_failures() {
        let enxio = io::Error::from_raw_os_error(libc::ENXIO);
        assert_eq!(io_error(&enxio, "reading 0x740"), EcError::Comm);
        let eio = io::Error::from_raw_os_error(libc::EIO);
        assert_eq!(io_error(&eio, "x"), EcError::Comm);
        let einval = io::Error::from_raw_os_error(libc::EINVAL);
        assert!(io_error(&einval, "writing 0x700").to_string().contains("writing 0x700"));
    }

    #[test]
    fn an_address_beyond_the_ec_ram_never_reaches_the_module() {
        let mut t = on_dev_null();
        assert!(matches!(t.read(0x1000), Err(EcError::Unsupported(_))));
        // /dev/null answers no uwec request
        let msg = t.read(0x740).unwrap_err().to_string();
        assert!(msg.contains("reading 0x740"), "{msg}");
        assert_eq!(t.describe(), "/dev/uwec: the ACPI methods ECRR/ECRW of INOU0000");
    }

    #[cfg(not(feature = "writes"))]
    #[test]
    fn without_the_feature_nothing_can_be_written() {
        assert_eq!(on_dev_null().write(0x751, 0x40), Err(EcError::WritesDisabled));
    }

    #[test]
    fn without_the_node_the_error_names_the_module() {
        // holds wherever no uwec module is loaded, as on a test machine
        if std::path::Path::new(DEVICE).exists() {
            return;
        }
        let msg = LinuxTransport::connect().err().expect("no node").to_string();
        assert!(msg.contains("the uwec module is not loaded"), "{msg}");
    }
}
