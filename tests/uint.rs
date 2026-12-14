use num_bigint::BigUint;
use proptest::prelude::*;
use zk_advice_verify::{U256, U512};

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
    #[test]
    fn widening_product_matches_biguint(left in any::<[u64; 4]>(), right in any::<[u64; 4]>()) {
        let left = U256::from_limbs(left);
        let right = U256::from_limbs(right);
        prop_assert_eq!(big_u512(left.widening_mul(right)), big_u256(left) * big_u256(right));
    }

    #[test]
    fn checked_add_matches_biguint(left in any::<[u64; 4]>(), right in any::<[u64; 4]>()) {
        let left = U256::from_limbs(left);
        let right = U256::from_limbs(right);
        let expected = big_u256(left) + big_u256(right);
        let modulus = BigUint::from(1_u8) << 256;
        match left.checked_add(right) {
            Some(sum) => {
                prop_assert!(expected < modulus);
                prop_assert_eq!(big_u256(sum), expected);
            }
            None => prop_assert!(expected >= modulus),
        }
    }

    #[test]
    fn checked_add_u64_matches_biguint(left in any::<[u64; 8]>(), right in any::<u64>()) {
        let left = U512::from_limbs(left);
        let expected = big_u512(left) + BigUint::from(right);
        let modulus = BigUint::from(1_u8) << 512;
        match left.checked_add_u64(right) {
            Some(sum) => {
                prop_assert!(expected < modulus);
                prop_assert_eq!(big_u512(sum), expected);
            }
            None => prop_assert!(expected >= modulus),
        }
    }

    #[test]
    fn ordering_is_numeric(left in any::<[u64; 4]>(), right in any::<[u64; 4]>()) {
        let left = U256::from_limbs(left);
        let right = U256::from_limbs(right);
        prop_assert_eq!(left.cmp(&right), big_u256(left).cmp(&big_u256(right)));
    }

    #[test]
    fn u512_ordering_is_numeric(left in any::<[u64; 8]>(), right in any::<[u64; 8]>()) {
        let left = U512::from_limbs(left);
        let right = U512::from_limbs(right);
        prop_assert_eq!(left.cmp(&right), big_u512(left).cmp(&big_u512(right)));
    }

    #[test]
    fn byte_encoding_round_trips(limbs in any::<[u64; 4]>()) {
        let value = U256::from_limbs(limbs);
        prop_assert_eq!(U256::from_le_bytes(value.to_le_bytes()), value);
        prop_assert_eq!(big_u256(value), BigUint::from_bytes_le(&value.to_le_bytes()));
    }
}

#[test]
fn maximum_product_is_not_truncated() {
    let product = U256::MAX.widening_mul(U256::MAX);
    let expected =
        (BigUint::from(1_u8) << 512) - (BigUint::from(1_u8) << 257) + BigUint::from(1_u8);
    assert_eq!(big_u512(product), expected);
}

#[test]
fn checked_add_u64_covers_carry_chains_and_overflow() {
    let carry = U512::from_limbs([u64::MAX, u64::MAX, u64::MAX, 0, 0, 0, 0, 0]);
    assert_eq!(
        carry.checked_add_u64(1),
        Some(U512::from_limbs([0, 0, 0, 1, 0, 0, 0, 0]))
    );
    assert_eq!(U512::MAX.checked_add_u64(1), None);
    assert_eq!(U512::MAX.checked_add_u64(0), Some(U512::MAX));
    assert_eq!(
        U512::ZERO.checked_add_u64(u64::MAX),
        Some(U512::from_limbs([u64::MAX, 0, 0, 0, 0, 0, 0, 0]))
    );
}

#[test]
fn zero_checks_cover_every_limb() {
    assert!(U256::ZERO.is_zero());
    assert!(U512::ZERO.is_zero());
    for limb in 0..4 {
        let mut limbs = [0; 4];
        limbs[limb] = 1;
        assert!(!U256::from_limbs(limbs).is_zero());
    }
    for limb in 0..8 {
        let mut limbs = [0; 8];
        limbs[limb] = 1;
        assert!(!U512::from_limbs(limbs).is_zero());
    }
}
