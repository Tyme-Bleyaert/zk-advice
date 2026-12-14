//! Arbitrary-modulus 256-bit modular inverse verification.
//!
//! This module deliberately verifies number-theoretic identities rather than
//! performing 256-bit division in the constrained guest. It is not intended to
//! replace fixed-modulus zkVM precompiles.

use alloc::vec::Vec;

use crate::{HintReader, HintWriter, U256, U512, VerifyError};

const INVERSE_TAG: u32 = 0;
const NON_INVERTIBLE_TAG: u32 = 1;

/// A prover-supplied certificate for either outcome of modular inversion.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ModinvHint {
    /// `a * inverse = quotient * modulus + 1` over the integers.
    Inverse {
        /// The claimed inverse, which must be smaller than the modulus.
        inverse: U256,
        /// The quotient in the 512-bit product identity.
        quotient: U256,
    },
    /// A common divisor greater than one proves that no inverse exists.
    NonInvertible {
        /// Any common divisor greater than one; it need not be the full gcd.
        common_divisor: U256,
        /// `a / common_divisor`.
        a_quotient: U256,
        /// `modulus / common_divisor`.
        modulus_quotient: U256,
    },
}

/// A verified, prover-independent modular-inversion result.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Modinverse {
    /// The unique inverse in `[0, modulus)`.
    Inverse(U256),
    /// No inverse exists. The particular common-divisor witness is deliberately
    /// not exposed because any common divisor greater than one proves this case.
    NonInvertible,
}

/// Verifies an arbitrary-modulus modular inversion certificate.
///
/// The inverse case checks the full 512-bit identity
/// `a * inverse = quotient * modulus + 1`, avoiding both truncated arithmetic
/// and 256-bit division. The non-invertible case checks exact 512-bit products
/// showing that `common_divisor > 1` divides both inputs. `a` need not be
/// reduced first. Moduli zero and one are rejected as invalid public inputs.
pub fn verify_modinv_u256(
    a: U256,
    modulus: U256,
    hint: &ModinvHint,
) -> Result<Modinverse, VerifyError> {
    if modulus <= U256::ONE {
        return Err(VerifyError::InvalidInput(
            "modulus must be greater than one",
        ));
    }

    match *hint {
        ModinvHint::Inverse { inverse, quotient } => {
            if inverse >= modulus {
                return Err(VerifyError::InvalidHint("inverse is not canonical"));
            }
            let left = a.widening_mul(inverse);
            let right = quotient
                .widening_mul(modulus)
                .checked_add_u64(1)
                .ok_or(VerifyError::InvalidHint("product identity overflows U512"))?;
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
            if common_divisor.widening_mul(a_quotient) != U512::from(a)
                || common_divisor.widening_mul(modulus_quotient) != U512::from(modulus)
            {
                return Err(VerifyError::InvalidHint(
                    "common divisor does not divide inputs",
                ));
            }
            Ok(Modinverse::NonInvertible)
        }
    }
}

/// Encodes a modular-inversion hint using a little-endian `u32` tag followed
/// by two (inverse) or three (non-invertible) 32-byte integers.
#[must_use]
pub fn encode_modinv_hint(hint: &ModinvHint) -> Vec<u8> {
    let mut writer = HintWriter::with_capacity(100);
    match *hint {
        ModinvHint::Inverse { inverse, quotient } => {
            writer.write_u32(INVERSE_TAG);
            writer.write_u256(inverse);
            writer.write_u256(quotient);
        }
        ModinvHint::NonInvertible {
            common_divisor,
            a_quotient,
            modulus_quotient,
        } => {
            writer.write_u32(NON_INVERTIBLE_TAG);
            writer.write_u256(common_divisor);
            writer.write_u256(a_quotient);
            writer.write_u256(modulus_quotient);
        }
    }
    writer.into_vec()
}

/// Decodes and fully consumes a raw modular-inversion certificate.
pub fn decode_modinv_hint(bytes: &[u8]) -> Result<ModinvHint, VerifyError> {
    if bytes.len() < 4 {
        return Err(VerifyError::UnexpectedEnd);
    }
    let tag = u32::from_le_bytes(bytes[..4].try_into().expect("the tag length was checked"));
    let expected = match tag {
        INVERSE_TAG => 68,
        NON_INVERTIBLE_TAG => 100,
        _ => {
            return Err(VerifyError::InvalidHint(
                "unknown modular-inversion hint tag",
            ));
        }
    };
    if bytes.len() < expected {
        return Err(VerifyError::UnexpectedEnd);
    }
    if bytes.len() > expected {
        return Err(VerifyError::TrailingBytes);
    }

    let mut reader = HintReader::new(bytes);
    let hint = match reader.read_u32()? {
        INVERSE_TAG => ModinvHint::Inverse {
            inverse: reader.read_u256()?,
            quotient: reader.read_u256()?,
        },
        NON_INVERTIBLE_TAG => ModinvHint::NonInvertible {
            common_divisor: reader.read_u256()?,
            a_quotient: reader.read_u256()?,
            modulus_quotient: reader.read_u256()?,
        },
        _ => unreachable!("the tag was validated above"),
    };
    reader.finish()?;
    Ok(hint)
}

/// Decodes, fully consumes, and verifies a raw modular-inversion hint.
pub fn verify_modinv_u256_bytes(
    a: U256,
    modulus: U256,
    bytes: &[u8],
) -> Result<Modinverse, VerifyError> {
    if modulus <= U256::ONE {
        return Err(VerifyError::InvalidInput(
            "modulus must be greater than one",
        ));
    }
    let hint = decode_modinv_hint(bytes)?;
    verify_modinv_u256(a, modulus, &hint)
}

/// Computes an extended-Euclidean certificate for an untrusted prover hint.
///
/// Available with the `hint-gen` feature. All arithmetic uses fixed-size stack
/// storage; heap-based big integers are only used as a test oracle. The returned
/// certificate must still be checked with [`verify_modinv_u256`] in the guest.
#[cfg(feature = "hint-gen")]
pub fn modinv_hint(a: U256, modulus: U256) -> Result<ModinvHint, VerifyError> {
    if modulus <= U256::ONE {
        return Err(VerifyError::InvalidInput(
            "modulus must be greater than one",
        ));
    }

    let (gcd, coefficient) = extended_gcd(a, modulus)?;
    if gcd > U256::ONE {
        let (a_quotient, a_remainder) = a.div_rem(gcd).expect("the gcd is nonzero");
        let (modulus_quotient, modulus_remainder) =
            modulus.div_rem(gcd).expect("the gcd is nonzero");
        debug_assert!(a_remainder.is_zero() && modulus_remainder.is_zero());
        return Ok(ModinvHint::NonInvertible {
            common_divisor: gcd,
            a_quotient,
            modulus_quotient,
        });
    }

    debug_assert!(gcd == U256::ONE, "Euclid returns one for coprime inputs");
    let (_, coefficient_modulus) = coefficient
        .magnitude
        .div_rem(modulus)
        .expect("the modulus is nonzero");
    let inverse = if coefficient.negative && !coefficient_modulus.is_zero() {
        modulus.wrapping_sub(coefficient_modulus)
    } else {
        coefficient_modulus
    };

    let numerator = a
        .widening_mul(inverse)
        .checked_sub_u64(1)
        .ok_or(VerifyError::InvalidInput("inverse product is zero"))?;
    let (quotient, remainder) = numerator
        .div_rem_u256(modulus)
        .expect("the modulus is nonzero");
    if !remainder.is_zero() {
        return Err(VerifyError::InvalidInput(
            "extended-Euclidean identity failed",
        ));
    }
    let quotient = quotient.low_u256().ok_or(VerifyError::InvalidInput(
        "inverse quotient exceeds 256 bits",
    ))?;

    Ok(ModinvHint::Inverse { inverse, quotient })
}

#[cfg(feature = "hint-gen")]
#[derive(Clone, Copy)]
struct Coefficient {
    negative: bool,
    magnitude: U256,
}

#[cfg(feature = "hint-gen")]
impl Coefficient {
    const ZERO: Self = Self {
        negative: false,
        magnitude: U256::ZERO,
    };
    const ONE: Self = Self {
        negative: false,
        magnitude: U256::ONE,
    };

    fn new(negative: bool, magnitude: U256) -> Self {
        Self {
            negative: negative && !magnitude.is_zero(),
            magnitude,
        }
    }

    fn checked_add(self, rhs: Self) -> Option<Self> {
        use core::cmp::Ordering;

        if self.negative == rhs.negative {
            return Some(Self::new(
                self.negative,
                self.magnitude.checked_add(rhs.magnitude)?,
            ));
        }
        match self.magnitude.cmp(&rhs.magnitude) {
            Ordering::Greater => Some(Self::new(
                self.negative,
                self.magnitude.wrapping_sub(rhs.magnitude),
            )),
            Ordering::Less => Some(Self::new(
                rhs.negative,
                rhs.magnitude.wrapping_sub(self.magnitude),
            )),
            Ordering::Equal => Some(Self::ZERO),
        }
    }

    fn checked_sub(self, rhs: Self) -> Option<Self> {
        self.checked_add(Self::new(!rhs.negative, rhs.magnitude))
    }

    fn checked_mul(self, rhs: U256) -> Option<Self> {
        Some(Self::new(self.negative, self.magnitude.checked_mul(rhs)?))
    }
}

#[cfg(feature = "hint-gen")]
fn extended_gcd(a: U256, modulus: U256) -> Result<(U256, Coefficient), VerifyError> {
    let (mut old_r, mut r) = (a, modulus);
    let (mut old_s, mut s) = (Coefficient::ONE, Coefficient::ZERO);

    while !r.is_zero() {
        let (quotient, remainder) = old_r.div_rem(r).expect("the divisor is nonzero");
        old_r = r;
        r = remainder;

        let next_s = old_s
            .checked_sub(
                s.checked_mul(quotient)
                    .ok_or(VerifyError::InvalidInput("Euclidean coefficient overflow"))?,
            )
            .ok_or(VerifyError::InvalidInput("Euclidean coefficient overflow"))?;
        old_s = s;
        s = next_s;
    }

    Ok((old_r, old_s))
}
