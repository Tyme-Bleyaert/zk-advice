use num_bigint::BigUint;
use proptest::prelude::*;
use zk_advice_verify::{
    U256, isqrt_u128, isqrt_u256, verify_isqrt_u128, verify_isqrt_u128_bytes, verify_isqrt_u256,
    verify_isqrt_u256_bytes,
};

fn big(value: U256) -> BigUint {
    BigUint::from_bytes_le(&value.to_le_bytes())
}

#[test]
fn rejects_the_option_ordering_overflow_attack() {
    assert!(verify_isqrt_u128(0, u128::MAX).is_err());
    assert!(verify_isqrt_u128(u128::MAX, u128::MAX).is_err());
    assert!(verify_isqrt_u256(U256::ZERO, U256::MAX).is_err());
}

#[test]
fn u128_boundaries_have_unique_accepted_roots() {
    let values = [
        0,
        1,
        2,
        3,
        4,
        15,
        16,
        17,
        24,
        25,
        26,
        (u64::MAX as u128) * (u64::MAX as u128),
        u128::MAX,
    ];
    for value in values {
        let root = isqrt_u128(value);
        verify_isqrt_u128(value, root).unwrap();
        if root > 0 {
            assert!(verify_isqrt_u128(value, root - 1).is_err());
        }
        assert!(verify_isqrt_u128(value, root + 1).is_err());
    }
}

#[test]
fn u256_maximum_has_the_expected_root() {
    let root = isqrt_u256(U256::MAX);
    assert_eq!(root, U256::from_limbs([u64::MAX, u64::MAX, 0, 0]));
    verify_isqrt_u256(U256::MAX, root).unwrap();
    assert!(verify_isqrt_u256(U256::MAX, root.checked_add(U256::ONE).unwrap(),).is_err());
}

#[test]
fn raw_square_root_hints_require_exact_lengths() {
    let root = isqrt_u128(81);
    assert_eq!(verify_isqrt_u128_bytes(81, &root.to_le_bytes()), Ok(9));
    assert!(verify_isqrt_u128_bytes(81, &root.to_le_bytes()[..15]).is_err());
    let mut trailing = root.to_le_bytes().to_vec();
    trailing.push(0);
    assert!(verify_isqrt_u128_bytes(81, &trailing).is_err());

    let root = isqrt_u256(U256::from(81_u64));
    assert_eq!(
        verify_isqrt_u256_bytes(U256::from(81_u64), &root.to_le_bytes()),
        Ok(root)
    );
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    #[test]
    fn generated_u128_roots_satisfy_the_definition(value in any::<u128>()) {
        let root = isqrt_u128(value);
        prop_assert_eq!(root, value.isqrt());
        verify_isqrt_u128(value, root).unwrap();
        let value_big = BigUint::from(value);
        let root_big = BigUint::from(root);
        prop_assert!(&root_big * &root_big <= value_big);
        prop_assert!((&root_big + 1_u8) * (&root_big + 1_u8) > value_big);
        if root > 0 {
            prop_assert!(verify_isqrt_u128(value, root - 1).is_err());
        }
        prop_assert!(verify_isqrt_u128(value, root + 1).is_err());
    }

    #[test]
    fn generated_u256_roots_satisfy_the_definition(limbs in any::<[u64; 4]>()) {
        let value = U256::from_limbs(limbs);
        let root = isqrt_u256(value);
        verify_isqrt_u256(value, root).unwrap();
        let value_big = big(value);
        let root_big = big(root);
        prop_assert!(&root_big * &root_big <= value_big);
        prop_assert!((&root_big + 1_u8) * (&root_big + 1_u8) > value_big);
        if root > U256::ZERO {
            let predecessor = U256::from_le_bytes({
                let mut bytes = (&root_big - 1_u8).to_bytes_le();
                bytes.resize(32, 0);
                bytes.try_into().unwrap()
            });
            prop_assert!(verify_isqrt_u256(value, predecessor).is_err());
        }
        prop_assert!(verify_isqrt_u256(value, root.checked_add(U256::ONE).unwrap()).is_err());
    }

    #[test]
    fn accepted_mutated_u128_hints_match_the_reference(
        value in any::<u128>(),
        mutation_index in any::<usize>(),
        mask in 1_u8..=u8::MAX,
    ) {
        let expected = value.isqrt();
        let mut bytes = expected.to_le_bytes();
        bytes[mutation_index % bytes.len()] ^= mask;
        if let Ok(root) = verify_isqrt_u128_bytes(value, &bytes) {
            prop_assert_eq!(root, expected);
        }
    }

    #[test]
    fn accepted_mutated_u256_hints_match_the_reference(
        limbs in any::<[u64; 4]>(),
        mutation_index in any::<usize>(),
        mask in 1_u8..=u8::MAX,
    ) {
        let value = U256::from_limbs(limbs);
        let expected = isqrt_u256(value);
        let mut bytes = expected.to_le_bytes();
        bytes[mutation_index % bytes.len()] ^= mask;
        if let Ok(root) = verify_isqrt_u256_bytes(value, &bytes) {
            prop_assert_eq!(root, expected);
        }
    }

    #[test]
    fn arbitrary_u128_bytes_are_panic_free_and_sound(
        value in any::<u128>(),
        bytes in prop::collection::vec(any::<u8>(), 0..40),
    ) {
        if let Ok(root) = verify_isqrt_u128_bytes(value, &bytes) {
            prop_assert_eq!(root, value.isqrt());
        }
    }

    #[test]
    fn arbitrary_u256_bytes_are_panic_free_and_sound(
        limbs in any::<[u64; 4]>(),
        bytes in prop::collection::vec(any::<u8>(), 0..40),
    ) {
        let value = U256::from_limbs(limbs);
        if let Ok(root) = verify_isqrt_u256_bytes(value, &bytes) {
            prop_assert_eq!(root, isqrt_u256(value));
        }
    }
}
