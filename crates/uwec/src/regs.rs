//! EC RAM register map for the Uniwill "RamFan 1.5" EC family.
//!
//! Addresses are 16-bit EC RAM offsets. The same map is used by the OEM
//! service (`GCUService`), by the MIT-licensed open-uniwill-cc, by
//! MechControl-RE and by tuxedo-drivers; no per-generation variation has been
//! reported. Bits that are not documented here are reserved or unknown.
//!
//! Only registers that `uwctl` actually uses are listed. The full map with
//! per-register notes lives in `docs/PROTOCOL.md`.

#![allow(non_upper_case_globals)]

// --- identification ---------------------------------------------------------
pub const BAT_DESIGN_VOLT_LO: u16 = 0x408; // +0x409: design voltage, mV
pub const BAT_CURRENT_LO: u16 = 0x434; // +0x435
pub const CPU_TEMP: u16 = 0x43E; // °C
pub const SYSTEM_ID: u16 = 0x456; // bit 7 set on some boards
pub const EC_VERSION: u16 = 0x454; // EC firmware version
pub const EC_SUBVERSION: u16 = 0x47D; // EC sub-version
pub const CPU_FAN_RPM_HI: u16 = 0x464; // CPU fan speed, high byte
pub const CPU_FAN_RPM_LO: u16 = 0x465; // low byte
/// Named "GPU temperature" by MechControl-RE and the register notes, but on
/// the GM5TGEO (EC 0x46) it is a constant 32 through a whole GPU load cycle.
/// `uwctl` does not report it; the GPU temperature comes from the graphics
/// driver. `0x44C` rises with GPU load but is far too noisy to be one.
pub const GPU_TEMP: u16 = 0x44F;
pub const GPU_FAN_RPM_HI: u16 = 0x46C; // GPU fan speed, high byte
pub const GPU_FAN_RPM_LO: u16 = 0x46D; // low byte (0x46B is a constant, not part of it)
pub const CPU_TEMP_LIMIT_READBACK: u16 = 0x463; // 105 - (value & 0x7F) = limit in °C
pub const AC_PRESENT: u16 = 0x490; // bit 0: mains adapter connected
pub const ADAPTER_CAPS: u16 = 0x49F; // bit 1: Turbo mode supported; bits 3..6: adapter power code
pub const BATTERY_CYCLE_LO: u16 = 0x4A6; // +0x4A7: charge cycles
pub const BATTERY_SOC: u16 = 0x4AB; // battery charge, %
pub const SSD_TEMP: u16 = 0x7D1; // °C

// --- control block -----------------------------------------------------------
pub const CUSTOM_MODE: u16 = 0x706;
pub const HWOC_708: u16 = 0x708; // liquid-overclocking state, meaning not fully known
pub const HWOC_709: u16 = 0x709;
pub const BALANCED_PROTECT: u16 = 0x726; // bit 3 power-on-with-AC, bits 4..5 protection, bit 6 thermal protection, bit 7 Custom mode
pub const PL_DEFAULT_GAMING: u16 = 0x730; // PL1, PL2, PL4, DState
pub const PL_DEFAULT_OFFICE: u16 = 0x734; // PL1, PL2, PL4, DState
pub const KB_ID: u16 = 0x73C; // ITE keyboard sub-type
pub const PROJECT_ID: u16 = 0x740; // Uniwill project number
pub const AP_EXIST: u16 = 0x741; // bit 0: control application present
pub const EC_CAPS_742: u16 = 0x742;
pub const GPU_FEATURE_CTRL: u16 = 0x743; // bit 0/1 Dynamic Boost, bit 2 cTGP
pub const GPU_CTGP_TARGET: u16 = 0x744;
pub const GPU_DB_TPP_TARGET: u16 = 0x745;
pub const GPU_DB_MAX_TGP: u16 = 0x746;
pub const FN_LOCK: u16 = 0x74E; // bit 4
pub const BIOS_PROJECT_ID: u16 = 0x74C; // project number written by the BIOS
pub const FAN_MODE: u16 = 0x751; // operating mode and Fan Boost, see the FAN_MODE_* bits
pub const CPU_FAN_DUTY: u16 = 0x75B; // duty % × 2, read-only
pub const GPU_FAN_DUTY: u16 = 0x75C; // duty % × 2, read-only
pub const EC_CAPS_766: u16 = 0x766; // bit 2: one-zone RGB keyboard on the EC
pub const TRIGGER_767: u16 = 0x767;
pub const STATUS_768: u16 = 0x768; // bit 0 Win key locked, bit 1 light bar on, bit 2 Fan Boost active
pub const DEFAULT_MODE: u16 = 0x782; // bit 4: default Gaming, bit 1: Q-key definition
pub const PL1: u16 = 0x783; // applied PL1, W
pub const PL2: u16 = 0x784; // applied PL2, W
pub const PL4: u16 = 0x785; // applied PL4, W
pub const TCC_OFFSET: u16 = 0x786; // bit 7 enable, bits 0..6: °C below TjMax
pub const FAN_SWITCH_SPEED: u16 = 0x787; // bit 7 enable, bits 0..6 value (units disputed)
pub const KB_SINGLE: u16 = 0x78C; // single-colour backlight: bit 1 off, bit 4 apply, bits 5..7 level
pub const EC_CAPS: u16 = 0x78E; // bit 4 RGB light bar, bit 6 RamFan 1.5, bit 7 LED vendor
pub const BATTERY_MODE: u16 = 0x7A6; // bit 3 touchpad LED, bits 4..5 battery protection, bit 6 touchpad off
pub const FAN_SAFETY: u16 = 0x7A5; // bit 3: fan safety protection triggered
pub const PL_DEFAULT_TURBO: u16 = 0x7A7; // PL1, PL2, PL4, DState
pub const CHARGE_LIMIT_UP: u16 = 0x7B9; // bits 0..6: upper charge limit %, 0 = 100 %
pub const FAN_CTRL_7C5: u16 = 0x7C5; // bit 4 skip safety protection, bit 7 separate CPU/GPU curves
pub const FAN_CTRL_7C6: u16 = 0x7C6; // bit 2: fan table from RAM is active
pub const TYPEC_PRIORITY: u16 = 0x7CC; // bit 7
pub const CHARGE_LIMIT_DOWN: u16 = 0x7D0; // lower charge limit, 1..95 %
pub const GPU_MODULE_ID: u16 = 0x7D2;
pub const MODULE_ID: u16 = 0x7D3;
pub const TCC_DEFAULT: u16 = 0x7D8; // default TCC offset: Gaming / Office / Turbo

/// Old-style direct fan duty set-points used by tuxedo-drivers on ECs without
/// RamFan 1.5 (duty % × 2, combined with `FAN_MODE` bit 6).
pub const FAN1_SETPOINT: u16 = 0x1804;
pub const FAN2_SETPOINT: u16 = 0x1809;

// --- fan curve tables (RamFan 1.5) -------------------------------------------
pub const FT_CPU_UP: u16 = 0xF00; // [i] = start temperature of level i+1, 0xFF = none
pub const FT_CPU_DOWN: u16 = 0xF10; // [i+1] = temperature to drop back from level i
pub const FT_CPU_DUTY: u16 = 0xF20; // [i] = duty of level i × 2, 0xFF = none
pub const FT_GPU_UP: u16 = 0xF30;
pub const FT_GPU_DOWN: u16 = 0xF40;
pub const FT_GPU_DUTY: u16 = 0xF50; // 0xF5D..0xF5F double as a handshake with the EC
pub const FT_HS_A: u16 = 0xF5D; // handshake: write 0xFD / 0xC9, the EC clears them when done
pub const FT_HS_B: u16 = 0xF5E;
pub const FT_HS_MODE: u16 = 0xF5F; // factory table selector (1 Turbo / 2 Gaming / 3 Office; 5/6/7 also reported)
pub const FT_ENTRIES: usize = 16;

// --- bits and values ----------------------------------------------------------
pub const FAN_MODE_BIT_TURBO: u8 = 1 << 4;
pub const FAN_MODE_BIT_OFFICE: u8 = 1 << 7; // Office is bits 7 and 5 together
pub const FAN_MODE_BIT_BOOST: u8 = 1 << 6;
pub const MODE_BYTE_GAMING: u8 = 0x00;
pub const MODE_BYTE_OFFICE: u8 = 0xA0;
pub const MODE_BYTE_TURBO: u8 = 0x10;
/// Bits of `FAN_MODE` that select the operating mode (bits 7, 5, 4).
pub const MODE_SELECT_MASK: u8 = 0xB0;

pub const EC_CAPS_BIT_LIGHTBAR: u8 = 1 << 4;
pub const EC_CAPS_BIT_RAMFAN: u8 = 1 << 6;
pub const EC_CAPS_BIT_LED_VENDOR: u8 = 1 << 7;
pub const ADAPTER_CAPS_BIT_TURBO: u8 = 1 << 1;
pub const AP_EXIST_BIT_PRESENT: u8 = 1 << 0;
pub const STATUS_BIT_BOOST_ACTIVE: u8 = 1 << 2;
pub const FAN_CTRL_7C5_BIT_RESPECTIVE: u8 = 1 << 7;
pub const FAN_CTRL_7C6_BIT_CUSTOM_TABLE: u8 = 1 << 2;
pub const AC_PRESENT_BIT: u8 = 1 << 0;
