//! Canonical sorting-permutation hints.

use alloc::vec::Vec;
use core::cmp::Ordering;

use crate::{HintWriter, VerifyError};

fn validate_input_len(length: usize) -> Result<(), VerifyError> {
    if length > u32::MAX as usize {
        return Err(VerifyError::InvalidInput("more than u32::MAX elements"));
    }
    Ok(())
}

fn check_next_index<'a, T: Ord>(
    values: &'a [T],
    index: u32,
    previous: &mut Option<(&'a T, u32)>,
) -> Result<(), VerifyError> {
    let index_usize = index as usize;
    if index_usize >= values.len() {
        return Err(VerifyError::InvalidHint("permutation index out of bounds"));
    }

    let value = &values[index_usize];
    if let Some((previous_value, previous_index)) = *previous {
        match previous_value.cmp(value) {
            Ordering::Greater => {
                return Err(VerifyError::InvalidHint(
                    "permutation is not strictly ordered by (value, index)",
                ));
            }
            Ordering::Equal if previous_index >= index => {
                return Err(VerifyError::InvalidHint(
                    "permutation is not strictly ordered by (value, index)",
                ));
            }
            Ordering::Less | Ordering::Equal => {}
        }
    }
    *previous = Some((value, index));
    Ok(())
}

/// Computes the canonical permutation sorted by `(value, original_index)`.
///
/// The result is untrusted until checked with [`verify_sort_indices`].
pub fn sort_indices<T: Ord>(values: &[T]) -> Result<Vec<u32>, VerifyError> {
    validate_input_len(values.len())?;

    let mut indices: Vec<u32> = (0..values.len())
        .map(|index| u32::try_from(index).expect("the input length was checked"))
        .collect();
    indices.sort_unstable_by(|&left, &right| {
        values[left as usize]
            .cmp(&values[right as usize])
            .then_with(|| left.cmp(&right))
    });
    Ok(indices)
}

/// Verifies that `indices` is the canonical sorted permutation of `values`.
///
/// Every index is bounds-checked before indexing `values`, and equal values are
/// resolved by ascending original index. `N` in-bounds indices in strictly
/// increasing `(value, index)` order are necessarily unique, so no bitset or
/// other auxiliary storage is needed. Verification takes `O(N)` time and `O(1)`
/// additional space.
pub fn verify_sort_indices<T: Ord>(values: &[T], indices: &[u32]) -> Result<(), VerifyError> {
    validate_input_len(values.len())?;
    if values.len() != indices.len() {
        return Err(VerifyError::InvalidHint("permutation length mismatch"));
    }

    let mut previous = None;
    for &index in indices {
        check_next_index(values, index, &mut previous)?;
    }

    Ok(())
}

/// Encodes a permutation as exactly `4 * N` little-endian bytes.
#[must_use]
pub fn encode_sort_indices_hint(indices: &[u32]) -> Vec<u8> {
    let mut writer = HintWriter::with_capacity(indices.len().saturating_mul(4));
    for &index in indices {
        writer.write_u32(index);
    }
    writer.into_vec()
}

/// Reads `N` little-endian `u32` indices, rejects trailing bytes, and verifies
/// the resulting permutation.
pub fn verify_sort_indices_bytes<T: Ord>(
    values: &[T],
    bytes: &[u8],
) -> Result<Vec<u32>, VerifyError> {
    validate_input_len(values.len())?;
    let expected = values
        .len()
        .checked_mul(4)
        .ok_or(VerifyError::InvalidInput("hint length overflow"))?;
    if bytes.len() < expected {
        return Err(VerifyError::UnexpectedEnd);
    }
    if bytes.len() > expected {
        return Err(VerifyError::TrailingBytes);
    }

    let mut indices = Vec::with_capacity(values.len());
    let mut previous = None;
    for chunk in bytes.chunks_exact(4) {
        let index = u32::from_le_bytes(chunk.try_into().expect("chunks_exact yields four bytes"));
        check_next_index(values, index, &mut previous)?;
        indices.push(index);
    }
    Ok(indices)
}
