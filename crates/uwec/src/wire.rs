//! Wire encoding of the EC WMI method `AcpiTest_MULong.GetSetULong`.
//!
//! `GetSetULong` takes one `uint64 Data` and returns one `uint32 Return`.
//! Laid out from the least significant byte (Linux kernel documentation,
//! `Documentation/wmi/devices/uniwill-laptop.rst`):
//!
//! | bits    | field     | read      | write             |
//! |---------|-----------|-----------|-------------------|
//! | 0..16   | address   | EC address| EC address        |
//! | 16..32  | data      | `0x0000`  | value in bits 16..24 |
//! | 32..48  | operation | `0x0100`  | `0x0000`          |
//! | 48..64  | reserved  | `0x0000`  | `0x0000`          |
//!
//! On a read the low 8 bits of `Return` hold the register value;
//! `0xFEFEFEFE` signals a communication failure.

use crate::error::{EcError, Result};

/// Operation word for reads: `0x0100` in bits 32..48.
pub const READ_OP: u64 = 0x0100 << 32;

/// Operation word for writes: zero.
pub const WRITE_OP: u64 = 0x0000;

/// `Return` value that reports an EC communication failure.
pub const COMM_FAILURE: u32 = 0xFEFE_FEFE;

/// Build the `Data` word for reading one register.
#[must_use]
pub fn read_request(addr: u16) -> u64 {
    READ_OP | u64::from(addr)
}

/// Build the `Data` word for writing one register.
#[must_use]
pub fn write_request(addr: u16, value: u8) -> u64 {
    WRITE_OP | (u64::from(value) << 16) | u64::from(addr)
}

/// Interpret the `Return` value of a read request.
pub fn decode_read(ret: u32) -> Result<u8> {
    if ret == COMM_FAILURE {
        Err(EcError::Comm)
    } else {
        Ok(ret as u8)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_request_sets_operation_bit_40_only() {
        assert_eq!(read_request(0x0000), 1u64 << 40);
        assert_eq!(read_request(0x0751), (1u64 << 40) | 0x0751);
        assert_eq!(read_request(0xFFFF), (1u64 << 40) | 0xFFFF);
        // data field must stay zero on reads
        assert_eq!(read_request(0x0001) & 0xFFFF_0000, 0);
    }

    #[test]
    fn write_request_puts_value_in_bits_16_to_23() {
        assert_eq!(write_request(0x0751, 0x00), 0x0751);
        assert_eq!(write_request(0x0751, 0xA0), (0xA0u64 << 16) | 0x0751);
        assert_eq!(write_request(0xFFFF, 0xFF), (0xFFu64 << 16) | 0xFFFF);
        assert_eq!(write_request(0x0001, 0x01) >> 32, 0);
    }

    #[test]
    fn round_trip_layout_matches_kernel_documentation() {
        // address, then data, then operation, LSB first
        let d = write_request(0x1804, 0xC8);
        assert_eq!((d & 0xFFFF) as u16, 0x1804);
        assert_eq!(((d >> 16) & 0xFFFF) as u8, 0xC8);
        assert_eq!((d >> 32) & 0xFFFF, 0x0000);
        let d = read_request(0x1804);
        assert_eq!((d >> 32) & 0xFFFF, 0x0100);
        assert_eq!(d >> 48, 0);
    }

    #[test]
    fn decode_read_distinguishes_failure_from_data() {
        assert_eq!(decode_read(0x0000_005A).unwrap(), 0x5A);
        assert_eq!(decode_read(0x1234_00FF).unwrap(), 0xFF);
        assert_eq!(decode_read(0x0000_0000).unwrap(), 0x00);
        assert!(matches!(decode_read(COMM_FAILURE), Err(EcError::Comm)));
        // a value that merely ends in FEFEFE is data, not a failure code
        assert_eq!(decode_read(0x0000_FEFE).unwrap(), 0xFE);
    }
}
