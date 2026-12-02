//! Reads the 96-byte fan table with 1, 2, 4 and 8 WMI connections at once
//! and prints the time per register: tells whether the firmware's ~128 ms
//! per call overlap between connections. Read-only; run elevated.
//!
//!   cargo build --release -p uwctl --example wmi_parallel
//!   scripts\launch-wmi-parallel.ps1
#[cfg(windows)]
use std::time::Instant;

#[cfg(windows)]
use uwec::EcTransport;
#[cfg(windows)]
use uwec_win::WmiTransport;

#[cfg(not(windows))]
fn main() {
    eprintln!("wmi_parallel measures the Windows WMI transport; there is nothing to measure here");
}

#[cfg(windows)]
fn read_share(addresses: Vec<u16>) -> Vec<(u16, u8)> {
    let mut transport = WmiTransport::connect().expect("the EC through WMI");
    addresses.into_iter().map(|a| (a, transport.read(a).expect("a register read"))).collect()
}

#[cfg(windows)]
fn main() {
    let table: Vec<u16> = (0xF00..=0xF5F).collect();
    for workers in [1usize, 1, 2, 4, 8] {
        let shares: Vec<Vec<u16>> = (0..workers).map(|i| table.iter().copied().skip(i).step_by(workers).collect()).collect();
        let start = Instant::now();
        let handles: Vec<_> = shares.into_iter().map(|share| std::thread::spawn(move || read_share(share))).collect();
        let mut values = vec![0u8; table.len()];
        for handle in handles {
            for (address, value) in handle.join().expect("a reader thread") {
                values[(address - 0xF00) as usize] = value;
            }
        }
        let elapsed = start.elapsed().as_millis();
        println!(
            "{workers} connection(s): {elapsed} ms for 96 reads = {} ms per read; first bytes {:02X?}",
            elapsed / 96,
            &values[..4]
        );
    }
}
