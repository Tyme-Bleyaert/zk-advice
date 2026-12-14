//! Integer square-root hint verification.

use crate::{HintReader, U256, VerifyError};

/// Verifies `root = floor(sqrt(value))` without comparing overflowing
/// `Option` values.
///
/// Both `root^2 <= value` and `value < (root + 1)^2` are established. An
/// overflowing square is never treated as smaller than `value`.
pub fn verify_isqrt_u128(value: u128, root: u128) -> Result<(), VerifyError> {
    let square = root
        .checked_mul(root)
        .ok_or(VerifyError::InvalidHint("root square overflows u128"))?;
    if square > value {
        return Err(VerifyError::InvalidHint("root is too large"));
    }

    let next = root
        .checked_add(1)
        .ok_or(VerifyError::InvalidHint("root successor overflows u128"))?;
    if let Some(next_square) = next.checked_mul(next) {
        if next_square <= value {
            return Err(VerifyError::InvalidHint("root is too small"));
        }
    }

    Ok(())
}

/// Computes an integer square root for use by an untrusted hint generator.
///
/// This function is not a verifier. Its output must still be passed to
/// [`verify_isqrt_u128`] inside the constrained guest.
#[must_use]
pub fn isqrt_u128(value: u128) -> u128 {
    value.isqrt()
}

/// Verifies `root = floor(sqrt(value))` with one 128-by-128-bit square.
pub fn verify_isqrt_u256(value: U256, root: U256) -> Result<(), VerifyError> {
    let limbs = root.to_limbs();
    if limbs[2] != 0 || limbs[3] != 0 {
        return Err(VerifyError::InvalidHint("root is too large"));
    }
    let root = (limbs[0] as u128) | ((limbs[1] as u128) << 64);

    let square = U256::widening_square_u128(root);
    if square > value {
        return Err(VerifyError::InvalidHint("root is too large"));
    }

    // (r + 1)^2 = r^2 + 2r + 1. Because `root` fits in 128 bits, `2r + 1` fits
    // in 129 bits without overflow. If `r^2 + 2r + 1` overflows U256, it exceeds `value`.
    let successor_delta = U256::from_limbs([
        (limbs[0] << 1) | 1,
        (limbs[1] << 1) | (limbs[0] >> 63),
        limbs[1] >> 63,
        0,
    ]);
    if let Some(next_square) = square.checked_add(successor_delta) {
        if next_square <= value {
            return Err(VerifyError::InvalidHint("root is too small"));
        }
    }

    Ok(())
}

/// Computes a 256-bit integer square root for an untrusted hint generator.
///
/// The result is not trusted until [`verify_isqrt_u256`] accepts it.
#[must_use]
pub fn isqrt_u256(value: U256) -> U256 {
    // Every root fits in u128. Searching with an inclusive upper bound avoids
    // representing 2^128 while still covering floor(sqrt(U256::MAX)).
    let mut low = 0_u128;
    let mut high = u128::MAX;
    while low < high {
        let midpoint = low + (high - low) / 2 + 1;
        if U256::widening_square_u128(midpoint) <= value {
            low = midpoint;
        } else {
            high = midpoint - 1;
        }
    }
    U256::from(low)
}

/// Reads and verifies a 16-byte little-endian [`u128`] square-root hint.
pub fn verify_isqrt_u128_bytes(value: u128, bytes: &[u8]) -> Result<u128, VerifyError> {
    let mut reader = HintReader::new(bytes);
    let root = reader.read_u128()?;
    reader.finish()?;
    verify_isqrt_u128(value, root)?;
    Ok(root)
}

/// Reads and verifies a 32-byte little-endian [`U256`] square-root hint.
pub fn verify_isqrt_u256_bytes(value: U256, bytes: &[u8]) -> Result<U256, VerifyError> {
    let mut reader = HintReader::new(bytes);
    let root = reader.read_u256()?;
    reader.finish()?;
    verify_isqrt_u256(value, root)?;
    Ok(root)
}
