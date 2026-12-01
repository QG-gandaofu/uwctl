//! Pieces of the `uwctl` package that other programs can use too (the tray
//! application depends on them): the GPU readings taken through the NVIDIA
//! driver's management library. Everything else lives in the command-line
//! binary in `main.rs`.

pub mod gpu;
