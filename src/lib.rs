#![no_std]
#![forbid(unsafe_code)]
//! Soundness-first verifiers for untrusted zkVM prover hints.
//!
//! The crate is backend-independent and uses only `core` and `alloc`. Hint
//! generators are convenience functions for an unconstrained region or host;
//! their outputs are never trusted by the corresponding verifier. Raw hint
//! codecs use fixed little-endian fields rather than `bincode`.
//!
//! This release has not been independently audited. See `docs/benchmarking.md`
//! for measured SP1 v6.10 cycle and `prover_gas` results.

extern crate alloc;

mod error;
pub mod io;
pub mod isqrt;
pub mod modinv;
pub mod shortest_path;
pub mod sort;
mod uint;

pub use error::VerifyError;
pub use io::{HintReader, HintWriter};
pub use isqrt::{
    isqrt_u128, isqrt_u256, verify_isqrt_u128, verify_isqrt_u128_bytes, verify_isqrt_u256,
    verify_isqrt_u256_bytes,
};
#[cfg(feature = "hint-gen")]
pub use modinv::modinv_hint;
pub use modinv::{
    ModinvHint, Modinverse, encode_modinv_hint, verify_modinv_u256, verify_modinv_u256_bytes,
};
pub use shortest_path::{
    Edge, Graph, NONE, ShortestPathWitness, UNREACHABLE, encode_shortest_path_hint, shortest_path,
    verify_shortest_path, verify_shortest_path_bytes, verify_shortest_path_slices,
};
pub use sort::{
    encode_sort_indices_hint, sort_indices, verify_sort_indices, verify_sort_indices_bytes,
};
pub use uint::{U256, U512};
