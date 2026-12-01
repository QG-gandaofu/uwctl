//! The fan-curve tables the OEM console loads for each mode, exactly as they
//! were read from the EC's RAM while the OEM console was in that mode
//! (`docs/VALIDATION.md`, section 4; regenerated with
//! `scripts/tables_from_snapshot.py` from the snapshot files).
//!
//! Layout per mode, 96 bytes at `0xF00..0xF5F` (16 levels each):
//!
//! | address range    | contents                                   |
//! |------------------|--------------------------------------------|
//! | `0xF00..0xF0F`   | CPU start temperatures, `0xFF` = no level  |
//! | `0xF10..0xF1F`   | CPU drop-back temperatures                 |
//! | `0xF20..0xF2F`   | CPU duty × 2, byte 0 is a fixed marker `0` |
//! | `0xF30..0xF3F`   | GPU start temperatures                     |
//! | `0xF40..0xF4F`   | GPU drop-back temperatures                 |
//! | `0xF50..0xF5F`   | GPU duty × 2, byte 0 is a fixed marker `0` |

pub const TABLE_BYTES: usize = 96;

/// Gaming mode: the OEM's table `M1T1`. Fans off below 48 °C, 30 % from
/// 53 °C, 85 % from 85 °C (CPU) respectively 68 °C (GPU).
pub const GAMING: [u8; TABLE_BYTES] = [
    // 0xF00  CPU UpT
    0x35, 0x39, 0x3D, 0x41, 0x45, 0x49, 0x4D, 0x51,
    0x55, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF,
    // 0xF10  CPU DownT
    0x00, 0x30, 0x32, 0x3C, 0x40, 0x44, 0x48, 0x4C,
    0x50, 0x54, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF,
    // 0xF20  CPU duty
    0x00, 0x3C, 0x3C, 0x46, 0x5A, 0x60, 0x64, 0x6E,
    0x8C, 0xAA, 0xAA, 0xAA, 0xAA, 0xAA, 0xAA, 0xAA,
    // 0xF30  GPU UpT
    0x32, 0x32, 0x35, 0x38, 0x3A, 0x3C, 0x3E, 0x41,
    0x44, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF,
    // 0xF40  GPU DownT
    0x00, 0x30, 0x30, 0x34, 0x37, 0x39, 0x3B, 0x3C,
    0x40, 0x43, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF,
    // 0xF50  GPU duty
    0x00, 0x00, 0x3C, 0x46, 0x5A, 0x60, 0x64, 0x6E,
    0x8C, 0xAA, 0xAA, 0xAA, 0xAA, 0xAA, 0xAA, 0xAA,
];

/// Office mode: the OEM's table `M2T1`. Fans off below 48 °C, 30 % from
/// 53 °C, capped at 55 %.
pub const OFFICE: [u8; TABLE_BYTES] = [
    // 0xF00  CPU UpT
    0x35, 0x39, 0x3B, 0x3D, 0x3F, 0x41, 0x43, 0x45,
    0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF,
    // 0xF10  CPU DownT
    0x00, 0x30, 0x32, 0x3C, 0x3E, 0x40, 0x42, 0x44,
    0x46, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF,
    // 0xF20  CPU duty
    0x00, 0x3C, 0x3C, 0x46, 0x5A, 0x60, 0x64, 0x6E,
    0x6E, 0x6E, 0x6E, 0x6E, 0x6E, 0x6E, 0x6E, 0x6E,
    // 0xF30  GPU UpT
    0x31, 0x33, 0x34, 0x36, 0x38, 0x3A, 0x3C, 0x3E,
    0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF,
    // 0xF40  GPU DownT
    0x00, 0x30, 0x34, 0x35, 0x37, 0x39, 0x3B, 0x3D,
    0x3F, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF,
    // 0xF50  GPU duty
    0x00, 0x3C, 0x3C, 0x46, 0x5A, 0x60, 0x64, 0x6E,
    0x6E, 0x6E, 0x6E, 0x6E, 0x6E, 0x6E, 0x6E, 0x6E,
];

#[cfg(test)]
mod tests {
    use super::*;

    /// The six 16-byte arrays of a table, in address order.
    fn arrays(table: &[u8; TABLE_BYTES]) -> [&[u8]; 6] {
        let mut out = [&table[0..16]; 6];
        for (i, slot) in out.iter_mut().enumerate() {
            *slot = &table[i * 16..i * 16 + 16];
        }
        out
    }

    /// Start temperatures: never falling up to the `0xFF` padding (the OEM's
    /// GPU curve starts with the same value twice).
    fn check_start_temperatures(start: &[u8]) {
        let real: Vec<u8> = start.iter().copied().take_while(|&b| b != 0xFF).collect();
        assert!(real.len() >= 4, "a curve needs several levels");
        assert!(real.windows(2).all(|w| w[0] <= w[1]), "start temperatures must not fall: {real:?}");
        assert!(start[real.len()..].iter().all(|&b| b == 0xFF), "padding must be 0xFF");
        assert!(real.iter().all(|&b| (40..=95).contains(&b)), "implausible start temperature in {real:?}");
    }

    /// Duty: a zero marker, then non-decreasing even bytes (percent × 2) up
    /// to at most 100 %.
    fn check_duty(duty: &[u8]) {
        assert_eq!(duty[0], 0, "byte 0 is the EC's marker");
        assert!(duty[1..].windows(2).all(|w| w[0] <= w[1]), "duty must never fall: {duty:?}");
        assert!(duty.iter().all(|&b| b % 2 == 0), "duty is stored × 2: {duty:?}");
        assert!(duty.iter().all(|&b| b <= 200), "duty above 100 %: {duty:?}");
    }

    #[test]
    fn both_tables_are_well_formed() {
        for table in [&GAMING, &OFFICE] {
            let a = arrays(table);
            check_start_temperatures(a[0]);
            check_start_temperatures(a[3]);
            check_duty(a[2]);
            check_duty(a[5]);
            assert!(
                a[1].iter().chain(a[4]).all(|&b| b == 0xFF || b <= 95),
                "implausible drop-back temperature"
            );
        }
    }

    #[test]
    fn the_tables_are_the_ones_decoded_from_the_snapshots() {
        // Gaming: fans off below 48 °C, 30 % at 53 °C; the CPU side reaches
        // 85 % at level 9 (from 85 °C), the GPU side only 70 % at level 8
        // (from 68 °C). Office: capped at 55 %.
        assert_eq!(GAMING[0x00], 53);
        assert_eq!(GAMING[0x08], 85);
        assert_eq!(GAMING[0x28], 0x8C);
        assert_eq!(GAMING[0x29], 0xAA);
        assert_eq!(GAMING[0x38], 68);
        assert_eq!(GAMING[0x58], 0x8C);
        assert_eq!(GAMING[0x59], 0xAA);
        assert_eq!(OFFICE[0x07], 69);
        assert_eq!(OFFICE[0x08], 0xFF);
        assert_eq!(OFFICE[0x28], 0x6E);
        assert_eq!(OFFICE[0x38], 0xFF);
        assert_eq!(OFFICE[0x58], 0x6E);
    }

    #[test]
    fn the_tables_differ_in_44_bytes() {
        assert_eq!(GAMING.iter().zip(&OFFICE).filter(|(a, b)| a != b).count(), 44);
    }
}
