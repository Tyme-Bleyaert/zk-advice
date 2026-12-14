//! Small fixed-width integers used by the verifiers.
//!
//! Limbs and byte encodings are little-endian. Ordering is numeric, not the
//! lexicographic ordering of the limb array.

use core::{cmp::Ordering, fmt};

/// An unsigned 256-bit integer backed by four little-endian 64-bit limbs.
#[derive(Clone, Copy, Default, Eq, Hash, PartialEq)]
pub struct U256(pub(crate) [u64; 4]);

impl U256 {
    /// Zero.
    pub const ZERO: Self = Self([0; 4]);
    /// One.
    pub const ONE: Self = Self([1, 0, 0, 0]);
    /// The maximum 256-bit unsigned integer.
    pub const MAX: Self = Self([u64::MAX; 4]);

    /// Creates an integer from little-endian 64-bit limbs.
    #[must_use]
    pub const fn from_limbs(limbs: [u64; 4]) -> Self {
        Self(limbs)
    }

    /// Returns the little-endian 64-bit limbs.
    #[must_use]
    pub const fn to_limbs(self) -> [u64; 4] {
        self.0
    }

    /// Decodes a little-endian 32-byte integer.
    #[must_use]
    pub const fn from_le_bytes(bytes: [u8; 32]) -> Self {
        let mut limbs = [0_u64; 4];
        let mut i = 0;
        while i < 4 {
            let mut j = 0;
            while j < 8 {
                limbs[i] |= (bytes[i * 8 + j] as u64) << (j * 8);
                j += 1;
            }
            i += 1;
        }
        Self(limbs)
    }

    /// Encodes the integer as 32 little-endian bytes.
    #[must_use]
    pub const fn to_le_bytes(self) -> [u8; 32] {
        let mut bytes = [0_u8; 32];
        let mut i = 0;
        while i < 4 {
            let mut j = 0;
            while j < 8 {
                bytes[i * 8 + j] = (self.0[i] >> (j * 8)) as u8;
                j += 1;
            }
            i += 1;
        }
        bytes
    }

    /// Returns `true` when the integer is zero.
    #[must_use]
    pub const fn is_zero(self) -> bool {
        self.0[0] == 0 && self.0[1] == 0 && self.0[2] == 0 && self.0[3] == 0
    }

    /// Adds two integers, returning `None` on a 256-bit overflow.
    #[must_use]
    pub const fn checked_add(self, rhs: Self) -> Option<Self> {
        let mut output = [0_u64; 4];
        let mut carry = false;
        let mut i = 0;
        while i < 4 {
            let (sum, carry_a) = self.0[i].overflowing_add(rhs.0[i]);
            let (sum, carry_b) = sum.overflowing_add(carry as u64);
            output[i] = sum;
            carry = carry_a || carry_b;
            i += 1;
        }
        if carry { None } else { Some(Self(output)) }
    }

    /// Multiplies two integers, returning `None` when the product exceeds 256 bits.
    #[cfg(any(feature = "hint-gen", test))]
    #[must_use]
    pub(crate) fn checked_mul(self, rhs: Self) -> Option<Self> {
        self.widening_mul(rhs).low_u256()
    }

    /// Multiplies two integers without truncation, producing 512 bits.
    #[must_use]
    pub fn widening_mul(self, rhs: Self) -> U512 {
        let mut output = [0_u64; 8];

        for (i, &left) in self.0.iter().enumerate() {
            let mut carry = 0_u128;
            for (j, &right) in rhs.0.iter().enumerate() {
                let index = i + j;
                let accumulator =
                    (left as u128) * (right as u128) + (output[index] as u128) + carry;
                output[index] = accumulator as u64;
                carry = accumulator >> 64;
            }

            let mut index = i + 4;
            while carry != 0 && index < 8 {
                let accumulator = (output[index] as u128) + carry;
                output[index] = accumulator as u64;
                carry = accumulator >> 64;
                index += 1;
            }
            debug_assert_eq!(carry, 0, "a 256-by-256-bit product fits in 512 bits");
        }

        U512(output)
    }

    /// Squares a 128-bit integer without truncation, producing 256 bits.
    #[must_use]
    pub(crate) fn widening_square_u128(value: u128) -> Self {
        let limbs = [value as u64, (value >> 64) as u64];
        let mut output = [0_u64; 4];
        for (i, &left) in limbs.iter().enumerate() {
            let mut carry = 0_u128;
            for (j, &right) in limbs.iter().enumerate() {
                let index = i + j;
                let accumulator =
                    (left as u128) * (right as u128) + (output[index] as u128) + carry;
                output[index] = accumulator as u64;
                carry = accumulator >> 64;
            }
            let index = i + 2;
            let accumulator = (output[index] as u128) + carry;
            output[index] = accumulator as u64;
            if index + 1 < 4 {
                output[index + 1] = (accumulator >> 64) as u64;
            }
        }
        Self(output)
    }

    #[cfg(any(feature = "hint-gen", test))]
    pub(crate) const fn wrapping_sub(self, rhs: Self) -> Self {
        let mut output = [0_u64; 4];
        let mut borrow = false;
        let mut i = 0;
        while i < 4 {
            let (difference, borrow_a) = self.0[i].overflowing_sub(rhs.0[i]);
            let (difference, borrow_b) = difference.overflowing_sub(borrow as u64);
            output[i] = difference;
            borrow = borrow_a || borrow_b;
            i += 1;
        }
        Self(output)
    }

    #[cfg(any(feature = "hint-gen", test))]
    pub(crate) const fn shl1_with_bit(self, bit: u64) -> (bool, Self) {
        let mut output = [0_u64; 4];
        let mut carry = bit;
        let mut i = 0;
        while i < 4 {
            let next_carry = self.0[i] >> 63;
            output[i] = (self.0[i] << 1) | carry;
            carry = next_carry;
            i += 1;
        }
        (carry != 0, Self(output))
    }

    /// Divides by a nonzero integer using fixed-storage binary long division.
    #[cfg(any(feature = "hint-gen", test))]
    #[must_use]
    pub(crate) fn div_rem(self, rhs: Self) -> Option<(Self, Self)> {
        if rhs.is_zero() {
            return None;
        }
        if self < rhs {
            return Some((Self::ZERO, self));
        }

        let top_limb = self
            .0
            .iter()
            .rposition(|&limb| limb != 0)
            .expect("self is at least the nonzero divisor");
        let mut bit = top_limb * 64 + (64 - self.0[top_limb].leading_zeros() as usize);
        let mut quotient = Self::ZERO;
        let mut remainder = Self::ZERO;
        while bit > 0 {
            bit -= 1;
            let input_bit = (self.0[bit / 64] >> (bit % 64)) & 1;
            let (overflow, shifted) = remainder.shl1_with_bit(input_bit);
            remainder = shifted;
            if overflow || remainder >= rhs {
                remainder = remainder.wrapping_sub(rhs);
                quotient.0[bit / 64] |= 1_u64 << (bit % 64);
            }
        }
        Some((quotient, remainder))
    }

    pub(crate) fn fmt_hex(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("0x")?;
        for limb in self.0.iter().rev() {
            write!(f, "{limb:016x}")?;
        }
        Ok(())
    }
}

impl From<u64> for U256 {
    fn from(value: u64) -> Self {
        Self([value, 0, 0, 0])
    }
}

impl From<u128> for U256 {
    fn from(value: u128) -> Self {
        Self([value as u64, (value >> 64) as u64, 0, 0])
    }
}

impl Ord for U256 {
    fn cmp(&self, other: &Self) -> Ordering {
        for (left, right) in self.0.iter().rev().zip(other.0.iter().rev()) {
            match left.cmp(right) {
                Ordering::Equal => {}
                ordering => return ordering,
            }
        }
        Ordering::Equal
    }
}

impl PartialOrd for U256 {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl fmt::Debug for U256 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("U256(")?;
        self.fmt_hex(f)?;
        f.write_str(")")
    }
}

impl fmt::LowerHex for U256 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.fmt_hex(f)
    }
}

/// The full 512-bit product of two [`U256`] values.
#[derive(Clone, Copy, Default, Eq, Hash, PartialEq)]
pub struct U512(pub(crate) [u64; 8]);

impl U512 {
    /// Zero.
    pub const ZERO: Self = Self([0; 8]);
    /// The maximum 512-bit unsigned integer.
    pub const MAX: Self = Self([u64::MAX; 8]);

    /// Creates an integer from little-endian 64-bit limbs.
    #[must_use]
    pub const fn from_limbs(limbs: [u64; 8]) -> Self {
        Self(limbs)
    }

    /// Returns the little-endian 64-bit limbs.
    #[must_use]
    pub const fn to_limbs(self) -> [u64; 8] {
        self.0
    }

    /// Returns `true` when the integer is zero.
    #[must_use]
    pub const fn is_zero(self) -> bool {
        let mut i = 0;
        while i < 8 {
            if self.0[i] != 0 {
                return false;
            }
            i += 1;
        }
        true
    }

    /// Adds a 64-bit integer, returning `None` on a 512-bit overflow.
    #[must_use]
    pub const fn checked_add_u64(self, rhs: u64) -> Option<Self> {
        let mut output = self.0;
        let (sum, mut carry) = output[0].overflowing_add(rhs);
        output[0] = sum;
        let mut i = 1;
        while carry && i < 8 {
            let (sum, next_carry) = output[i].overflowing_add(1);
            output[i] = sum;
            carry = next_carry;
            i += 1;
        }
        if carry { None } else { Some(Self(output)) }
    }

    #[cfg(any(feature = "hint-gen", test))]
    pub(crate) const fn checked_sub_u64(self, rhs: u64) -> Option<Self> {
        let mut output = self.0;
        let (difference, mut borrow) = output[0].overflowing_sub(rhs);
        output[0] = difference;
        let mut i = 1;
        while borrow && i < 8 {
            let (difference, next_borrow) = output[i].overflowing_sub(1);
            output[i] = difference;
            borrow = next_borrow;
            i += 1;
        }
        if borrow { None } else { Some(Self(output)) }
    }

    #[cfg(any(feature = "hint-gen", test))]
    pub(crate) const fn low_u256(self) -> Option<U256> {
        let mut i = 4;
        while i < 8 {
            if self.0[i] != 0 {
                return None;
            }
            i += 1;
        }
        Some(U256([self.0[0], self.0[1], self.0[2], self.0[3]]))
    }

    /// Divides a 512-bit integer by a nonzero 256-bit integer.
    #[cfg(any(feature = "hint-gen", test))]
    #[must_use]
    pub(crate) fn div_rem_u256(self, rhs: U256) -> Option<(Self, U256)> {
        if rhs.is_zero() {
            return None;
        }
        let Some(top_limb) = self.0.iter().rposition(|&limb| limb != 0) else {
            return Some((Self::ZERO, U256::ZERO));
        };

        let mut quotient = Self::ZERO;
        let mut remainder = U256::ZERO;
        let mut bit = top_limb * 64 + (64 - self.0[top_limb].leading_zeros() as usize);
        while bit > 0 {
            bit -= 1;
            let input_bit = (self.0[bit / 64] >> (bit % 64)) & 1;
            let (overflow, shifted) = remainder.shl1_with_bit(input_bit);
            remainder = shifted;
            if overflow || remainder >= rhs {
                remainder = remainder.wrapping_sub(rhs);
                quotient.0[bit / 64] |= 1_u64 << (bit % 64);
            }
        }
        Some((quotient, remainder))
    }
}

impl From<U256> for U512 {
    fn from(value: U256) -> Self {
        let mut limbs = [0; 8];
        limbs[..4].copy_from_slice(&value.0);
        Self(limbs)
    }
}

impl Ord for U512 {
    fn cmp(&self, other: &Self) -> Ordering {
        for (left, right) in self.0.iter().rev().zip(other.0.iter().rev()) {
            match left.cmp(right) {
                Ordering::Equal => {}
                ordering => return ordering,
            }
        }
        Ordering::Equal
    }
}

impl PartialOrd for U512 {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl fmt::Debug for U512 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("U512(0x")?;
        for limb in self.0.iter().rev() {
            write!(f, "{limb:016x}")?;
        }
        f.write_str(")")
    }
}

#[cfg(test)]
mod tests {
    use alloc::{format, vec::Vec};
    use num_bigint::BigUint;
    use proptest::prelude::*;

    use super::{U256, U512};

    fn big_u256(value: U256) -> BigUint {
        BigUint::from_bytes_le(&value.to_le_bytes())
    }

    fn big_u512(value: U512) -> BigUint {
        let mut bytes = Vec::new();
        for limb in value.to_limbs() {
            bytes.extend_from_slice(&limb.to_le_bytes());
        }
        BigUint::from_bytes_le(&bytes)
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(64))]

        #[test]
        fn square_u128_matches_biguint(value in any::<u128>()) {
            let value_big = BigUint::from(value);
            prop_assert_eq!(
                big_u256(U256::widening_square_u128(value)),
                &value_big * &value_big,
            );
        }

        #[test]
        fn checked_mul_matches_biguint(left in any::<[u64; 4]>(), right in any::<[u64; 4]>()) {
            let left = U256::from_limbs(left);
            let right = U256::from_limbs(right);
            let expected = big_u256(left) * big_u256(right);
            let modulus = BigUint::from(1_u8) << 256;
            match left.checked_mul(right) {
                Some(product) => {
                    prop_assert!(expected < modulus);
                    prop_assert_eq!(big_u256(product), expected);
                }
                None => prop_assert!(expected >= modulus),
            }
        }

        #[test]
        fn division_matches_biguint(numerator in any::<[u64; 4]>(), divisor in any::<[u64; 4]>()) {
            let numerator = U256::from_limbs(numerator);
            let divisor = U256::from_limbs(divisor);
            if divisor.is_zero() {
                prop_assert!(numerator.div_rem(divisor).is_none());
            } else {
                let (quotient, remainder) = numerator.div_rem(divisor).unwrap();
                prop_assert_eq!(big_u256(quotient), &big_u256(numerator) / &big_u256(divisor));
                prop_assert_eq!(big_u256(remainder), &big_u256(numerator) % &big_u256(divisor));
            }
        }

        #[test]
        fn wide_division_matches_biguint(numerator in any::<[u64; 8]>(), divisor in any::<[u64; 4]>()) {
            let numerator = U512::from_limbs(numerator);
            let divisor = U256::from_limbs(divisor);
            if divisor.is_zero() {
                prop_assert!(numerator.div_rem_u256(divisor).is_none());
            } else {
                let (quotient, remainder) = numerator.div_rem_u256(divisor).unwrap();
                prop_assert_eq!(big_u512(quotient), &big_u512(numerator) / &big_u256(divisor));
                prop_assert_eq!(big_u256(remainder), &big_u512(numerator) % &big_u256(divisor));
            }
        }
    }

    #[test]
    fn checked_sub_u64_boundaries() {
        assert_eq!(U512::ZERO.checked_sub_u64(1), None);
        assert_eq!(
            U512::MAX.checked_sub_u64(u64::MAX),
            Some(U512::from_limbs([
                0,
                u64::MAX,
                u64::MAX,
                u64::MAX,
                u64::MAX,
                u64::MAX,
                u64::MAX,
                u64::MAX,
            ]))
        );
        assert_eq!(
            U512::from_limbs([0, 1, 0, 0, 0, 0, 0, 0]).checked_sub_u64(1),
            Some(U512::from_limbs([u64::MAX, 0, 0, 0, 0, 0, 0, 0])),
        );
    }

    #[test]
    fn maximum_square_and_division_boundaries() {
        let square = U256::widening_square_u128(u128::MAX);
        let expected =
            (BigUint::from(1_u8) << 256) - (BigUint::from(1_u8) << 129) + BigUint::from(1_u8);
        assert_eq!(big_u256(square), expected);

        let (quotient, remainder) = U256::MAX.div_rem(U256::MAX).unwrap();
        assert_eq!(quotient, U256::ONE);
        assert_eq!(remainder, U256::ZERO);
        let (quotient, remainder) = U512::MAX.div_rem_u256(U256::MAX).unwrap();
        assert_eq!(big_u512(quotient), (BigUint::from(1_u8) << 256) + 1_u8);
        assert_eq!(remainder, U256::ZERO);
    }
}
