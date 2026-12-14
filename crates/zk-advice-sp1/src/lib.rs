#![cfg_attr(target_os = "zkvm", no_std)]
//! SP1 v6.10 raw-byte hint adapter using raw hint frames, never `bincode`.
//!
//! `read_*` functions consume one `SP1Stdin::write_slice` buffer via SP1's
//! aligned, padded `sp1_zkvm::io::read_vec` routine after checking the frame
//! length with `sp1_zkvm::syscalls::syscall_hint_len`. Functions prefixed
//! `hinted_` generate a witness inside SP1's `unconstrained!` block and
//! immediately verify it in constrained code. Call hint-reading functions only
//! in an SP1 guest, not on the native host.
//!
//! # Error semantics
//!
//! `Result` is reserved for `VerifyError::InvalidInput` caused by caller-owned
//! public inputs. Every prover-controlled length, codec, or verification failure
//! invokes `sp1_zkvm::lib::invalid_hint!` and halts with exit code 3. Guests must
//! not catch bad hints and branch on them; the adapter makes that impossible.

#[cfg(not(target_endian = "little"))]
compile_error!("zk-advice-sp1 requires a little-endian target");

extern crate alloc;

use alloc::vec::Vec;

#[cfg(not(target_os = "zkvm"))]
use zk_advice_verify::verify_modinv_u256_bytes;
use zk_advice_verify::{
    Graph, Modinverse, U256, VerifyError, verify_isqrt_u128_bytes, verify_isqrt_u256_bytes,
    verify_shortest_path_bytes, verify_shortest_path_slices, verify_sort_indices,
    verify_sort_indices_bytes,
};
#[cfg(target_os = "zkvm")]
use zk_advice_verify::{ModinvHint, modinv::decode_modinv_hint};
#[cfg(feature = "inline")]
use zk_advice_verify::{
    encode_modinv_hint, encode_shortest_path_hint, isqrt_u256, modinv_hint, shortest_path,
    sort_indices,
};

fn expected_hint_len(count: usize, width: usize) -> Result<usize, VerifyError> {
    count
        .checked_mul(width)
        .ok_or(VerifyError::InvalidInput("hint length overflow"))
}

fn hint_failure(error: VerifyError) -> ! {
    #[cfg(target_os = "zkvm")]
    sp1_zkvm::lib::invalid_hint!("{error}");
    #[cfg(not(target_os = "zkvm"))]
    panic!("invalid prover hint: {error}");
}

fn unwrap_hint<T>(result: Result<T, VerifyError>) -> T {
    match result {
        Ok(value) => value,
        Err(error) => hint_failure(error),
    }
}

/// Reads one prover frame using SP1's aligned, padded, fresh-memory routine.
///
/// SP1 v6's `HINT_READ` syscall requires 8-byte aligned, doubleword-padded,
/// previously unwritten memory (for STARK memory-init soundness), so buffers
/// cannot be reused across calls. Under SP1's default embedded allocator,
/// `read_vec` allocates from the dedicated reserved input region rather than
/// the general heap; under the `bump` feature, every read consumes fresh bump
/// heap space. Checking `syscall_hint_len` up front ensures an oversized or
/// mismatched frame halts with exit code 3 (`invalid_hint!`) before allocation.
fn read_raw_hint(expected_lengths: &[usize]) -> Vec<u8> {
    #[cfg(target_os = "zkvm")]
    {
        let length = sp1_zkvm::syscalls::syscall_hint_len();
        if !expected_lengths.contains(&length) {
            hint_failure(VerifyError::InvalidHint("hint byte length mismatch"));
        }
        sp1_zkvm::io::read_vec()
    }
    #[cfg(not(target_os = "zkvm"))]
    {
        let _ = expected_lengths;
        panic!("SP1 hint I/O is only available in an SP1 guest")
    }
}

fn le_bytes_as_u32_slice(bytes: &[u8]) -> Option<&[u32]> {
    if !bytes.len().is_multiple_of(4)
        || !(bytes.as_ptr() as usize).is_multiple_of(core::mem::align_of::<u32>())
    {
        return None;
    }
    // SAFETY: The crate enforces `target_endian = "little"`, `bytes.len()` is a
    // multiple of 4, `bytes.as_ptr()` is aligned to `align_of::<u32>()`, all
    // bytes are initialized, and the returned slice borrows `bytes`.
    Some(unsafe { core::slice::from_raw_parts(bytes.as_ptr().cast::<u32>(), bytes.len() / 4) })
}

fn le_bytes_as_u64_slice(bytes: &[u8]) -> Option<&[u64]> {
    if !bytes.len().is_multiple_of(8)
        || !(bytes.as_ptr() as usize).is_multiple_of(core::mem::align_of::<u64>())
    {
        return None;
    }
    // SAFETY: The crate enforces `target_endian = "little"`, `bytes.len()` is a
    // multiple of 8, `bytes.as_ptr()` is aligned to `align_of::<u64>()`, all
    // bytes are initialized, and the returned slice borrows `bytes`.
    Some(unsafe { core::slice::from_raw_parts(bytes.as_ptr().cast::<u64>(), bytes.len() / 8) })
}

#[cfg(target_os = "zkvm")]
fn sp1_mul_add_u256(a: [u64; 4], b: [u64; 4], addend: [u64; 4]) -> ([u64; 4], [u64; 4]) {
    let mut lo = [0_u64; 4];
    let mut hi = [0_u64; 4];
    sp1_zkvm::syscalls::syscall_uint256_mul_with_carry(&a, &b, &addend, &mut lo, &mut hi);
    (lo, hi)
}

#[cfg(target_os = "zkvm")]
fn verify_modinv_u256_sp1(a: U256, modulus: U256, bytes: &[u8]) -> Result<Modinverse, VerifyError> {
    let hint = decode_modinv_hint(bytes)?;
    match hint {
        ModinvHint::Inverse { inverse, quotient } => {
            if inverse >= modulus {
                return Err(VerifyError::InvalidHint("inverse is not canonical"));
            }
            let left = sp1_mul_add_u256(a.to_limbs(), inverse.to_limbs(), [0; 4]);
            let right = sp1_mul_add_u256(quotient.to_limbs(), modulus.to_limbs(), [1, 0, 0, 0]);
            if left != right {
                return Err(VerifyError::InvalidHint("inverse product identity failed"));
            }
            Ok(Modinverse::Inverse(inverse))
        }
        ModinvHint::NonInvertible {
            common_divisor,
            a_quotient,
            modulus_quotient,
        } => {
            if common_divisor <= U256::ONE {
                return Err(VerifyError::InvalidHint(
                    "non-invertibility requires a common divisor greater than one",
                ));
            }
            let d = common_divisor.to_limbs();
            if sp1_mul_add_u256(d, a_quotient.to_limbs(), [0; 4]) != (a.to_limbs(), [0; 4])
                || sp1_mul_add_u256(d, modulus_quotient.to_limbs(), [0; 4])
                    != (modulus.to_limbs(), [0; 4])
            {
                return Err(VerifyError::InvalidHint(
                    "common divisor does not divide inputs",
                ));
            }
            Ok(Modinverse::NonInvertible)
        }
    }
}

#[cfg(any(feature = "inline", test))]
fn u32_slice_as_le_bytes(words: &[u32]) -> &[u8] {
    // SAFETY: This crate refuses to compile on big-endian targets, every `u32`
    // element is initialized with no padding bytes, `u8` has alignment 1, and
    // `core::mem::size_of_val(words)` matches the live allocation of `words`.
    unsafe {
        core::slice::from_raw_parts(words.as_ptr().cast::<u8>(), core::mem::size_of_val(words))
    }
}

/// Reads and verifies a raw sorting-permutation hint.
///
/// Only invalid public input returns `Err`; malformed prover data halts.
pub fn read_sort_indices<T: Ord>(values: &[T]) -> Result<Vec<u32>, VerifyError> {
    if values.len() > u32::MAX as usize {
        return Err(VerifyError::InvalidInput("more than u32::MAX elements"));
    }
    let expected = expected_hint_len(values.len(), 4)?;
    let bytes = read_raw_hint(&[expected]);
    if let Some(indices) = le_bytes_as_u32_slice(&bytes) {
        unwrap_hint(verify_sort_indices(values, indices));
        Ok(indices.to_vec())
    } else {
        Ok(unwrap_hint(verify_sort_indices_bytes(values, &bytes)))
    }
}

/// Reads and verifies a raw 128-bit integer-square-root hint.
pub fn read_isqrt_u128(value: u128) -> Result<u128, VerifyError> {
    let bytes = read_raw_hint(&[16]);
    Ok(unwrap_hint(verify_isqrt_u128_bytes(value, &bytes)))
}

/// Reads and verifies a raw 256-bit integer-square-root hint.
pub fn read_isqrt_u256(value: U256) -> Result<U256, VerifyError> {
    let bytes = read_raw_hint(&[32]);
    Ok(unwrap_hint(verify_isqrt_u256_bytes(value, &bytes)))
}

/// Reads and verifies a raw modular-inversion hint.
///
/// On SP1 guests (`target_os = "zkvm"`), the 512-bit product checks use SP1's
/// `syscall_uint256_mul_with_carry` precompile.
pub fn read_modinv_u256(a: U256, modulus: U256) -> Result<Modinverse, VerifyError> {
    if modulus <= U256::ONE {
        return Err(VerifyError::InvalidInput(
            "modulus must be greater than one",
        ));
    }
    let bytes = read_raw_hint(&[68, 100]);
    #[cfg(target_os = "zkvm")]
    let result = verify_modinv_u256_sp1(a, modulus, &bytes);
    #[cfg(not(target_os = "zkvm"))]
    let result = verify_modinv_u256_bytes(a, modulus, &bytes);
    Ok(unwrap_hint(result))
}

/// Reads and verifies a raw shortest-path hint, returning canonical distances.
pub fn read_shortest_path(graph: Graph<'_>, source: u32) -> Result<Vec<u64>, VerifyError> {
    if source as usize >= graph.vertex_count() {
        return Err(VerifyError::InvalidInput("source vertex out of bounds"));
    }
    let vertex_count = graph.vertex_count();
    let expected = expected_hint_len(vertex_count, 20)?;
    let bytes = read_raw_hint(&[expected]);
    let distances_len = vertex_count * 8;
    let array_len = vertex_count * 4;
    let (distances_bytes, rest) = bytes.split_at(distances_len);
    let (parents_bytes, rest) = rest.split_at(array_len);
    let (parent_edges_bytes, depths_bytes) = rest.split_at(array_len);
    if let (Some(distances), Some(parents), Some(parent_edges), Some(depths)) = (
        le_bytes_as_u64_slice(distances_bytes),
        le_bytes_as_u32_slice(parents_bytes),
        le_bytes_as_u32_slice(parent_edges_bytes),
        le_bytes_as_u32_slice(depths_bytes),
    ) {
        match verify_shortest_path_slices(graph, source, distances, parents, parent_edges, depths) {
            Err(error @ VerifyError::InvalidInput(_)) => Err(error),
            result => {
                unwrap_hint(result);
                Ok(distances.to_vec())
            }
        }
    } else {
        match verify_shortest_path_bytes(graph, source, &bytes) {
            Err(error @ VerifyError::InvalidInput(_)) => Err(error),
            result => Ok(unwrap_hint(result)),
        }
    }
}

/// Generates and verifies a sorting permutation in one SP1 guest call.
#[cfg(feature = "inline")]
pub fn hinted_sort_indices<T: Ord>(values: &[T]) -> Result<Vec<u32>, VerifyError> {
    if values.len() > u32::MAX as usize {
        return Err(VerifyError::InvalidInput("more than u32::MAX elements"));
    }
    let _ = expected_hint_len(values.len(), 4)?;
    if values.len() < 2 {
        return sort_indices(values);
    }
    sp1_zkvm::lib::unconstrained!({
        let indices = sort_indices(values).expect("the public input length was checked");
        sp1_zkvm::io::hint_slice(u32_slice_as_le_bytes(&indices));
    });
    read_sort_indices(values)
}

/// Computes a 128-bit integer square root directly.
///
/// Rust 1.85 provides `u128::isqrt`; paying hint I/O for it is not justified
/// without an SP1 measurement showing a win. The raw hint verifier remains
/// available for host-provided witnesses and other backends.
#[cfg(feature = "inline")]
pub fn hinted_isqrt_u128(value: u128) -> Result<u128, VerifyError> {
    Ok(value.isqrt())
}

/// Generates and verifies a 256-bit integer square root in one SP1 guest call.
#[cfg(feature = "inline")]
pub fn hinted_isqrt_u256(value: U256) -> Result<U256, VerifyError> {
    sp1_zkvm::lib::unconstrained!({
        let root = isqrt_u256(value);
        sp1_zkvm::io::hint_slice(&root.to_le_bytes());
    });
    read_isqrt_u256(value)
}

/// Generates and verifies an arbitrary-modulus inverse in one SP1 guest call.
#[cfg(feature = "inline")]
pub fn hinted_modinv_u256(a: U256, modulus: U256) -> Result<Modinverse, VerifyError> {
    if modulus <= U256::ONE {
        return Err(VerifyError::InvalidInput(
            "modulus must be greater than one",
        ));
    }
    sp1_zkvm::lib::unconstrained!({
        let hint = modinv_hint(a, modulus).expect("the public modulus was checked");
        let bytes = encode_modinv_hint(&hint);
        sp1_zkvm::io::hint_slice(&bytes);
    });
    read_modinv_u256(a, modulus)
}

/// Generates and verifies shortest paths in one SP1 guest call, returning only
/// canonical distances rather than the prover-chosen parent tree.
#[cfg(feature = "inline")]
pub fn hinted_shortest_path(graph: Graph<'_>, source: u32) -> Result<Vec<u64>, VerifyError> {
    if source as usize >= graph.vertex_count() {
        return Err(VerifyError::InvalidInput("source vertex out of bounds"));
    }
    let _ = expected_hint_len(graph.vertex_count(), 20)?;
    sp1_zkvm::lib::unconstrained!({
        let witness =
            shortest_path(graph, source).expect("the public graph and source were checked");
        let bytes = encode_shortest_path_hint(&witness);
        sp1_zkvm::io::hint_slice(&bytes);
    });
    read_shortest_path(graph, source)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn public_input_errors_remain_catchable() {
        assert_eq!(
            read_modinv_u256(U256::ONE, U256::ZERO),
            Err(VerifyError::InvalidInput(
                "modulus must be greater than one"
            ))
        );
        let graph = Graph::new(&[0], &[]).unwrap();
        assert_eq!(
            read_shortest_path(graph, 0),
            Err(VerifyError::InvalidInput("source vertex out of bounds"))
        );
    }

    #[test]
    fn hint_errors_panic_on_the_host_instead_of_returning() {
        for error in [
            VerifyError::InvalidHint("bad witness"),
            VerifyError::UnexpectedEnd,
            VerifyError::TrailingBytes,
        ] {
            let result = std::panic::catch_unwind(|| unwrap_hint::<()>(Err(error)));
            assert!(result.is_err());
        }
    }

    #[test]
    fn u32_slice_reinterpretation_matches_canonical_le_encoding() {
        use zk_advice_verify::encode_sort_indices_hint;

        for words in [
            &[][..],
            &[0][..],
            &[0x0102_0304][..],
            &[0, 1, 0xDEAD_BEEF, u32::MAX][..],
        ] {
            assert_eq!(
                u32_slice_as_le_bytes(words),
                encode_sort_indices_hint(words).as_slice()
            );
        }
    }

    #[cfg(feature = "inline")]
    #[test]
    fn direct_u128_square_root_matches_known_answers() {
        let cases = [
            (0, 0),
            (1, 1),
            (2, 1),
            (3, 1),
            (4, 2),
            (15, 3),
            (16, 4),
            (17, 4),
            (u128::MAX, u64::MAX as u128),
        ];
        for (value, root) in cases {
            assert_eq!(hinted_isqrt_u128(value), Ok(root));
        }
    }
}
