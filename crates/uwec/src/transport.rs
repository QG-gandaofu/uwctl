//! The transport abstraction: everything in `uwec` reads and writes the EC
//! through this trait, so register logic never depends on the OS.

use crate::error::Result;

pub trait EcTransport {
    /// Short name of the transport, for logs and `--verbose` output.
    fn name(&self) -> &'static str;

    /// Read one EC RAM register.
    fn read(&mut self, addr: u16) -> Result<u8>;

    /// Write one EC RAM register. Transports that cannot write return
    /// [`crate::error::EcError::WritesDisabled`].
    fn write(&mut self, addr: u16, value: u8) -> Result<()>;

    /// Read a 16-bit big-endian value stored in two registers.
    fn read_u16_be(&mut self, hi: u16, lo: u16) -> Result<u16> {
        let hi = self.read(hi)?;
        let lo = self.read(lo)?;
        Ok((u16::from(hi) << 8) | u16::from(lo))
    }

    /// Read a contiguous range of registers into `out`.
    fn read_range(&mut self, start: u16, out: &mut [u8]) -> Result<()> {
        for (i, slot) in out.iter_mut().enumerate() {
            *slot = self.read(start.wrapping_add(i as u16))?;
        }
        Ok(())
    }
}

/// In-memory transport for tests and for replaying recorded dumps.
#[cfg(test)]
pub(crate) struct MockTransport {
    pub mem: std::collections::BTreeMap<u16, u8>,
    /// Reads of this address fail with [`crate::error::EcError::Comm`].
    pub fail_read: Option<u16>,
    /// Writes to this address are recorded but not stored, like a register
    /// that does not keep what was written to it.
    pub discard_writes: Option<u16>,
    /// Writes to this address read back once and the register then returns
    /// to the given byte, like the EC dropping power limits.
    pub revert_after_readback: Option<(u16, u8)>,
    revert_pending: bool,
    pub reads: Vec<u16>,
    pub writes: Vec<(u16, u8)>,
}

#[cfg(test)]
impl MockTransport {
    pub(crate) fn new(mem: &[(u16, u8)]) -> Self {
        Self {
            mem: mem.iter().copied().collect(),
            fail_read: None,
            discard_writes: None,
            revert_after_readback: None,
            revert_pending: false,
            reads: Vec::new(),
            writes: Vec::new(),
        }
    }
}

#[cfg(test)]
impl EcTransport for MockTransport {
    fn name(&self) -> &'static str {
        "mock"
    }

    fn read(&mut self, addr: u16) -> Result<u8> {
        self.reads.push(addr);
        if self.fail_read == Some(addr) {
            return Err(crate::error::EcError::Comm);
        }
        let value = self.mem.get(&addr).copied().ok_or_else(|| crate::error::EcError::Transport(format!("0x{addr:03X} not mapped")))?;
        // this read still sees the written value; the next one sees the EC's own again
        if self.revert_pending && self.revert_after_readback.is_some_and(|(a, _)| a == addr) {
            self.revert_pending = false;
            self.mem.insert(addr, self.revert_after_readback.expect("checked above").1);
        }
        Ok(value)
    }

    fn write(&mut self, addr: u16, value: u8) -> Result<()> {
        self.writes.push((addr, value));
        if self.discard_writes == Some(addr) {
            return Ok(());
        }
        self.mem.insert(addr, value);
        if self.revert_after_readback.is_some_and(|(a, _)| a == addr) {
            self.revert_pending = true;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_write_that_reverts_reads_back_once_then_returns_to_the_old_value() {
        let mut t = MockTransport::new(&[(0x784, 0x00)]);
        t.revert_after_readback = Some((0x784, 0x00));
        t.write(0x784, 35).unwrap();
        assert_eq!(t.read(0x784).unwrap(), 35, "the first read-back sees the written value");
        assert_eq!(t.read(0x784).unwrap(), 0x00, "later reads see the EC's own value again");
    }

    #[test]
    fn read_u16_be_orders_bytes() {
        let mut t = MockTransport::new(&[(0x464, 0x06), (0x465, 0xC1)]);
        assert_eq!(t.read_u16_be(0x464, 0x465).unwrap(), 0x06C1);
        assert_eq!(t.reads, vec![0x464, 0x465]);
    }

    #[test]
    fn read_range_is_sequential() {
        let mut t = MockTransport::new(&[(0xF20, 0x00), (0xF21, 0x3C), (0xF22, 0x50)]);
        let mut out = [0u8; 3];
        t.read_range(0xF20, &mut out).unwrap();
        assert_eq!(out, [0x00, 0x3C, 0x50]);
    }

    #[test]
    fn read_range_stops_at_first_failure() {
        let mut t = MockTransport::new(&[(0xF20, 0x00)]);
        let mut out = [0u8; 3];
        assert!(t.read_range(0xF20, &mut out).is_err());
        assert_eq!(t.reads, vec![0xF20, 0xF21]);
    }
}
