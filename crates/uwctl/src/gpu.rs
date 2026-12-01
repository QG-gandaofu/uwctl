//! GPU readings from the NVIDIA driver (NVML, the library behind
//! `nvidia-smi`), not from the EC: no EC register on the measured board
//! holds the dGPU temperature (see `docs/VALIDATION.md`).
//!
//! The library is loaded at run time, so a machine without an NVIDIA driver
//! just gets a clear "unavailable" instead of a program that will not start.
//! The bindings are hand-written for the few calls needed; NVML is a stable
//! C ABI. Nothing here needs administrator rights.

#![allow(non_camel_case_types)]

use std::ffi::{CStr, CString, c_char, c_void};
use std::sync::OnceLock;

/// Values of `nvmlReturn_t`, as far as this module needs them.
const NVML_SUCCESS: i32 = 0;
/// The GPU is asleep or cannot be reached right now; the reading is simply
/// unavailable, not an error.
const NVML_NOT_READY: [i32; 3] = [6 /* TIMEOUT */, 12 /* NOT_SUPPORTED */, 14 /* GPU_IS_LOST */];
/// `NVML_TEMPERATURE_GPU`
const TEMPERATURE_GPU: i32 = 0;
/// `NVML_DEVICE_NAME_BUFFER_SIZE`
const NAME_BUFFER_SIZE: usize = 96;

const LIBRARY: &str = if cfg!(windows) { "nvml.dll" } else { "libnvidia-ml.so.1" };

/// `nvmlDevice_t`: an opaque handle owned by the library.
type nvmlDevice_t = *mut c_void;
/// `nvmlUtilization_t`: two `unsigned int`s.
#[repr(C)]
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Utilization {
    pub gpu: u32,
    pub memory: u32,
}

/// The NVML functions `uwctl` calls, resolved once per process. The library
/// is never shut down explicitly: the process exit does that.
struct Nvml {
    error_string: unsafe extern "C" fn(i32) -> *const c_char,
    device_get_handle_by_index: unsafe extern "C" fn(u32, *mut nvmlDevice_t) -> i32,
    device_get_name: unsafe extern "C" fn(nvmlDevice_t, *mut c_char, u32) -> i32,
    device_get_temperature: unsafe extern "C" fn(nvmlDevice_t, i32, *mut u32) -> i32,
    device_get_power_usage: unsafe extern "C" fn(nvmlDevice_t, *mut u32) -> i32,
    device_get_utilization_rates: unsafe extern "C" fn(nvmlDevice_t, *mut Utilization) -> i32,
    device_count: u32,
}

#[derive(Debug)]
pub enum GpuError {
    /// There is no NVML library, or it could not be loaded or initialised:
    /// typically "no NVIDIA driver".
    Unavailable(String),
    /// NVML is there but refused a call.
    Nvml(String),
}

impl std::fmt::Display for GpuError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unavailable(msg) => write!(f, "NVIDIA management library unavailable ({msg})"),
            Self::Nvml(msg) => write!(f, "NVML error: {msg}"),
        }
    }
}

impl std::error::Error for GpuError {}

/// One reading of one NVIDIA GPU.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GpuReading {
    /// °C; `None` while the GPU is asleep.
    pub temp_c: Option<u32>,
    /// milliwatts.
    pub power_mw: Option<u32>,
    pub utilization: Option<Utilization>,
}

static LIB: OnceLock<Result<Nvml, String>> = OnceLock::new();

/// Load and initialise NVML, once per process.
fn library() -> Result<&'static Nvml, GpuError> {
    LIB.get_or_init(init)
        .as_ref()
        .map_err(|e| GpuError::Unavailable(e.clone()))
}

/// How this platform hands out a symbol from a loaded library.
trait DynLib {
    /// The address of `symbol`, or `None` if the library does not export it.
    fn symbol(&self, symbol: &str) -> Option<*const c_void>;
}

#[cfg(windows)]
struct WinLib(*mut c_void);

#[cfg(windows)]
impl DynLib for WinLib {
    fn symbol(&self, symbol: &str) -> Option<*const c_void> {
        let name = CString::new(symbol).ok()?;
        // SAFETY: the handle comes from a successful `LoadLibraryA` and the
        // library is never unloaded, so it stays valid.
        let proc = unsafe { windows_sys::Win32::System::LibraryLoader::GetProcAddress(self.0, name.as_ptr().cast()) }?;        // A function pointer cast through an integer is always allowed.
        Some(proc as usize as *const c_void)
    }
}

#[cfg(not(windows))]
struct UnixLib(*mut c_void);

// `dlopen` handles may be used from any thread; the library is never unloaded.
#[cfg(not(windows))]
unsafe impl Send for UnixLib {}
#[cfg(not(windows))]
unsafe impl Sync for UnixLib {}
#[cfg(not(windows))]
impl DynLib for UnixLib {
    fn symbol(&self, symbol: &str) -> Option<*const c_void> {
        let name = CString::new(symbol).ok()?;
        // SAFETY: the handle comes from a successful `dlopen` and is never closed.
        Some(unsafe { libc::dlsym(self.0, name.as_ptr()) }.cast_const())
    }
}

fn init() -> Result<Nvml, String> {
    #[cfg(windows)]
    let (lib, init_v2) = {
        let name = CString::new(LIBRARY).map_err(|_| "bad library name".to_string())?;
        // SAFETY: `name` is a valid NUL-terminated string.
        let handle = unsafe { windows_sys::Win32::System::LibraryLoader::LoadLibraryA(name.as_ptr().cast()) };
        if handle.is_null() {
            return Err(format!("{LIBRARY} not found: no NVIDIA driver"));
        }
        (WinLib(handle), "nvmlInit_v2")
    };
    #[cfg(not(windows))]
    let (lib, init_v2) = {
        let name = CString::new(LIBRARY).map_err(|_| "bad library name".to_string())?;
        // SAFETY: `name` is a valid NUL-terminated string.
        let handle = unsafe { libc::dlopen(name.as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL) };
        if handle.is_null() {
            // SAFETY: `dlerror` returns a valid string after a failed call.
            let reason = unsafe { CStr::from_ptr(libc::dlerror()) }.to_string_lossy().into_owned();
            return Err(format!("{LIBRARY} could not be loaded: {reason}"));
        }
        (UnixLib(handle), "nvmlInit_v2")
    };

    macro_rules! bind {
        ($lib:expr, $name:expr, $ty:ty) => {{
            let addr = $lib.symbol($name)
                .ok_or_else(|| format!("{LIBRARY} does not export {}", $name))?;
            // SAFETY: the symbol exists in a loaded NVML library, which
            // documents exactly this signature for it.
            unsafe { std::mem::transmute::<*const c_void, $ty>(addr) }
        }};
    }

    let init: unsafe extern "C" fn() -> i32 = bind!(lib, init_v2, unsafe extern "C" fn() -> i32);
    let error_string: unsafe extern "C" fn(i32) -> *const c_char = bind!(lib, "nvmlErrorString", unsafe extern "C" fn(i32) -> *const c_char);
    let describe = |rc: i32| {
        // SAFETY: `nvmlErrorString` returns a static string for any code.
        let text = unsafe { CStr::from_ptr(error_string(rc)) }.to_string_lossy().into_owned();
        format!("{} (code {rc})", text.trim())
    };
    // SAFETY: NVML is initialised exactly once here, through its documented entry point.
    unsafe {
        let rc = init();
        if rc != NVML_SUCCESS {
            return Err(format!("initialisation failed: {}", describe(rc)));
        }
    }
    let device_get_count: unsafe extern "C" fn(*mut u32) -> i32 = bind!(lib, "nvmlDeviceGetCount_v2", unsafe extern "C" fn(*mut u32) -> i32);
    let mut device_count = 0u32;
    // SAFETY: NVML is initialised and the pointer is valid for writing.
    let rc = unsafe { device_get_count(&mut device_count) };
    if rc != NVML_SUCCESS {
        return Err(format!("counting the GPUs failed: {}", describe(rc)));
    }
    Ok(Nvml {
        error_string,
        device_get_handle_by_index: bind!(lib, "nvmlDeviceGetHandleByIndex_v2", unsafe extern "C" fn(u32, *mut nvmlDevice_t) -> i32),
        device_get_name: bind!(lib, "nvmlDeviceGetName", unsafe extern "C" fn(nvmlDevice_t, *mut c_char, u32) -> i32),
        device_get_temperature: bind!(lib, "nvmlDeviceGetTemperature", unsafe extern "C" fn(nvmlDevice_t, i32, *mut u32) -> i32),
        device_get_power_usage: bind!(lib, "nvmlDeviceGetPowerUsage", unsafe extern "C" fn(nvmlDevice_t, *mut u32) -> i32),
        device_get_utilization_rates: bind!(lib, "nvmlDeviceGetUtilizationRates", unsafe extern "C" fn(nvmlDevice_t, *mut Utilization) -> i32),
        device_count,
    })
}

/// Number of NVIDIA GPUs the driver reports.
pub fn count() -> Result<u32, GpuError> {
    library().map(|l| l.device_count)
}

fn describe(lib: &Nvml, rc: i32) -> String {
    // SAFETY: `nvmlErrorString` returns a static string for any code.
    let text = unsafe { CStr::from_ptr((lib.error_string)(rc)) }.to_string_lossy().into_owned();
    format!("{} (code {rc})", text.trim())
}

/// Name of GPU `index`, for display.
pub fn name(index: u32) -> Result<String, GpuError> {
    let lib = library()?;
    let dev = open(lib, index)?;
    let mut buffer = [0 as c_char; NAME_BUFFER_SIZE];
    // SAFETY: the buffer is valid for `NAME_BUFFER_SIZE` bytes.
    let rc = unsafe { (lib.device_get_name)(dev, buffer.as_mut_ptr(), buffer.len() as u32) };
    if rc != NVML_SUCCESS {
        return Err(GpuError::Nvml(describe(lib, rc)));
    }
    // SAFETY: NVML NUL-terminates the name inside the buffer.
    Ok(unsafe { CStr::from_ptr(buffer.as_ptr()) }.to_string_lossy().trim().to_string())
}

/// Read GPU `index` (0 is the first one). A value the GPU cannot give right
/// now, for instance its temperature while it is asleep, is `None`.
pub fn read(index: u32) -> Result<GpuReading, GpuError> {
    let lib = library()?;
    let dev = open(lib, index)?;
    let mut value = 0u32;
    // SAFETY: NVML is initialised and every pointer below is valid.
    unsafe {
        let temp_c = match (lib.device_get_temperature)(dev, TEMPERATURE_GPU, &mut value) {
            NVML_SUCCESS => Some(value),
            rc if NVML_NOT_READY.contains(&rc) => None,
            rc => return Err(GpuError::Nvml(describe(lib, rc))),
        };
        let power_mw = if (lib.device_get_power_usage)(dev, &mut value) == NVML_SUCCESS {
            Some(value)
        } else {
            None
        };
        let mut util = Utilization::default();
        let utilization = if (lib.device_get_utilization_rates)(dev, &mut util) == NVML_SUCCESS {
            Some(util)
        } else {
            None
        };
        Ok(GpuReading { temp_c, power_mw, utilization })
    }
}

fn open(lib: &'static Nvml, index: u32) -> Result<nvmlDevice_t, GpuError> {
    if index >= lib.device_count {
        return Err(GpuError::Nvml(format!(
            "there is no GPU #{index}: the driver reports {}",
            lib.device_count
        )));
    }
    let mut dev: nvmlDevice_t = std::ptr::null_mut();
    // SAFETY: NVML is initialised and `dev` is valid for writing.
    let rc = unsafe { (lib.device_get_handle_by_index)(index, &mut dev) };
    if rc != NVML_SUCCESS {
        return Err(GpuError::Nvml(describe(lib, rc)));
    }
    Ok(dev)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// With an NVIDIA driver: the readings are plausible. Without one: the
    /// error is the clear "unavailable", never a panic or a crash.
    #[test]
    fn first_gpu_reads_or_reports_cleanly() {
        match read(0) {
            Ok(r) => {
                if let Some(t) = r.temp_c {
                    assert!((0..=120).contains(&t), "implausible GPU temperature {t}");
                }
                if let Some(p) = r.power_mw {
                    assert!(p < 400_000, "implausible GPU power {p} mW");
                }
                let n = name(0).unwrap();
                assert!(!n.is_empty());
            }
            Err(GpuError::Unavailable(msg)) => assert!(!msg.is_empty(), "the reason must be given"),
            Err(e) => panic!("unexpected error: {e}"),
        }
    }

    #[test]
    fn an_index_past_the_end_is_an_error() {
        if let Ok(n) = count() {
            assert!(matches!(read(n), Err(GpuError::Nvml(_))));
            assert!(name(n).is_err());
        }
    }

    #[test]
    fn errors_are_worded_for_users() {
        let e = GpuError::Unavailable("nvml.dll not found".into());
        assert_eq!(e.to_string(), "NVIDIA management library unavailable (nvml.dll not found)");
        assert_eq!(GpuError::Nvml("x (code 2)".into()).to_string(), "NVML error: x (code 2)");
    }
}
