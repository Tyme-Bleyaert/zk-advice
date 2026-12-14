use num_bigint::BigUint;
use proptest::prelude::*;
#[cfg(feature = "hint-gen")]
use zk_advice_verify::modinv_hint;
use zk_advice_verify::{
    ModinvHint, Modinverse, U256, VerifyError, encode_modinv_hint, verify_modinv_u256,
    verify_modinv_u256_bytes,
};

fn big(value: U256) -> BigUint {
    BigUint::from_bytes_le(&value.to_le_bytes())
}

fn gcd(mut a: BigUint, mut b: BigUint) -> BigUint {
    while b != BigUint::from(0_u8) {
        let remainder = a % &b;
        a = b;
        b = remainder;
    }
    a
}

fn assert_valid_result(a: U256, modulus: U256, result: Modinverse) {
    let a_big = big(a);
    let modulus_big = big(modulus);
    match result {
        Modinverse::Inverse(inverse) => {
            assert!(inverse < modulus);
            assert_eq!((a_big * big(inverse)) % modulus_big, BigUint::from(1_u8));
        }
        Modinverse::NonInvertible => {
            assert!(gcd(a_big, modulus_big) > BigUint::from(1_u8));
        }
    }
}

#[test]
fn checks_a_512_bit_boundary_identity() {
    let inverse = U256::from_limbs([0, 0, 0, 1 << 63]);
    let hint = ModinvHint::Inverse {
        inverse,
        quotient: U256::ONE,
    };
    let result = verify_modinv_u256(U256::from(2_u64), U256::MAX, &hint).unwrap();
    assert_eq!(result, Modinverse::Inverse(inverse));
    #[cfg(feature = "hint-gen")]
    assert_eq!(modinv_hint(U256::from(2_u64), U256::MAX).unwrap(), hint);
}

#[test]
#[cfg(feature = "hint-gen")]
fn handles_zero_and_non_coprime_inputs() {
    let hint = modinv_hint(U256::ZERO, U256::from(17_u64)).unwrap();
    assert_eq!(
        verify_modinv_u256(U256::ZERO, U256::from(17_u64), &hint).unwrap(),
        Modinverse::NonInvertible
    );
    assert!(modinv_hint(U256::ONE, U256::ZERO).is_err());
    assert!(modinv_hint(U256::ONE, U256::ONE).is_err());
}

#[test]
#[cfg(feature = "hint-gen")]
fn exhaustive_small_inputs_match_the_reference() {
    for modulus in 2_u64..=64 {
        for a in 0_u64..=128 {
            let a = U256::from(a);
            let modulus = U256::from(modulus);
            let hint = modinv_hint(a, modulus).unwrap();
            let result = verify_modinv_u256(a, modulus, &hint).unwrap();
            assert_valid_result(a, modulus, result);
            let bytes = encode_modinv_hint(&hint);
            assert_eq!(
                verify_modinv_u256_bytes(a, modulus, &bytes).unwrap(),
                result
            );
        }
    }
}

#[test]
fn rejects_forged_inverse_and_non_invertibility_proofs() {
    let a = U256::from(15_u64);
    let modulus = U256::from(17_u64);
    let hint = ModinvHint::Inverse {
        inverse: U256::from(8_u64),
        quotient: U256::from(7_u64),
    };
    verify_modinv_u256(a, modulus, &hint).unwrap();
    let ModinvHint::Inverse { inverse, quotient } = hint else {
        unreachable!();
    };
    let wrong_inverse = ModinvHint::Inverse {
        inverse: inverse.checked_add(U256::ONE).unwrap(),
        quotient,
    };
    assert!(verify_modinv_u256(a, modulus, &wrong_inverse).is_err());
    let wrong_quotient = ModinvHint::Inverse {
        inverse,
        quotient: quotient.checked_add(U256::ONE).unwrap(),
    };
    assert!(verify_modinv_u256(a, modulus, &wrong_quotient).is_err());
    let forged_non_inverse = ModinvHint::NonInvertible {
        common_divisor: U256::from(2_u64),
        a_quotient: U256::from(7_u64),
        modulus_quotient: U256::from(8_u64),
    };
    assert!(verify_modinv_u256(a, modulus, &forged_non_inverse).is_err());
    let divisor_one = ModinvHint::NonInvertible {
        common_divisor: U256::ONE,
        a_quotient: a,
        modulus_quotient: modulus,
    };
    assert!(verify_modinv_u256(a, modulus, &divisor_one).is_err());
}

#[test]
fn common_divisor_choice_does_not_malleate_the_result() {
    let a = U256::from(12_u64);
    let modulus = U256::from(30_u64);
    for (divisor, a_quotient, modulus_quotient) in [(2, 6, 15), (3, 4, 10), (6, 2, 5)] {
        let hint = ModinvHint::NonInvertible {
            common_divisor: U256::from(divisor as u64),
            a_quotient: U256::from(a_quotient as u64),
            modulus_quotient: U256::from(modulus_quotient as u64),
        };
        let result = verify_modinv_u256(a, modulus, &hint).unwrap();
        assert_eq!(result, Modinverse::NonInvertible);
        assert_valid_result(a, modulus, result);
    }
}

#[test]
fn raw_hints_reject_bad_tags_and_lengths() {
    let a = U256::from(3_u64);
    let modulus = U256::from(11_u64);
    let bytes = encode_modinv_hint(&ModinvHint::Inverse {
        inverse: U256::from(4_u64),
        quotient: U256::ONE,
    });
    assert!(verify_modinv_u256_bytes(a, modulus, &bytes[..bytes.len() - 1]).is_err());
    let mut trailing = bytes.clone();
    trailing.push(0);
    assert!(verify_modinv_u256_bytes(a, modulus, &trailing).is_err());
    let mut bad_tag = bytes;
    bad_tag[0] = 2;
    assert!(verify_modinv_u256_bytes(a, modulus, &bad_tag).is_err());
}

#[test]
fn invalid_public_modulus_is_reported_before_hint_decoding() {
    assert_eq!(
        verify_modinv_u256_bytes(U256::ONE, U256::ZERO, &[]),
        Err(VerifyError::InvalidInput(
            "modulus must be greater than one"
        ))
    );
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    #[test]
    #[cfg(feature = "hint-gen")]
    fn arbitrary_inputs_generate_valid_certificates(
        a in any::<[u64; 4]>(),
        modulus in any::<[u64; 4]>(),
    ) {
        let a = U256::from_limbs(a);
        let mut modulus = U256::from_limbs(modulus);
        if modulus <= U256::ONE {
            modulus = U256::from(2_u64);
        }
        let hint = modinv_hint(a, modulus).unwrap();
        let result = verify_modinv_u256(a, modulus, &hint).unwrap();
        assert_valid_result(a, modulus, result);
        prop_assert_eq!(verify_modinv_u256_bytes(a, modulus, &encode_modinv_hint(&hint)).unwrap(), result);
        if let ModinvHint::Inverse { inverse, quotient } = hint {
            let tampered = ModinvHint::Inverse {
                inverse: inverse.checked_add(U256::ONE).unwrap(),
                quotient,
            };
            prop_assert!(verify_modinv_u256(a, modulus, &tampered).is_err());
        }
    }

    #[test]
    #[cfg(feature = "hint-gen")]
    fn accepted_mutated_hints_match_the_reference(
        a in any::<[u64; 4]>(),
        modulus in any::<[u64; 4]>(),
        mutation_index in any::<usize>(),
        mask in 1_u8..=u8::MAX,
    ) {
        let a = U256::from_limbs(a);
        let mut modulus = U256::from_limbs(modulus);
        if modulus <= U256::ONE {
            modulus = U256::from(2_u64);
        }
        let hint = modinv_hint(a, modulus).unwrap();
        let expected = verify_modinv_u256(a, modulus, &hint).unwrap();
        let mut bytes = encode_modinv_hint(&hint);
        let index = mutation_index % bytes.len();
        bytes[index] ^= mask;
        if let Ok(result) = verify_modinv_u256_bytes(a, modulus, &bytes) {
            assert_valid_result(a, modulus, result);
            prop_assert_eq!(result, expected);
        }
    }

    #[test]
    fn arbitrary_raw_hints_are_panic_free_and_sound(
        a in any::<[u64; 4]>(),
        modulus in any::<[u64; 4]>(),
        bytes in prop::collection::vec(any::<u8>(), 0..110),
    ) {
        let a = U256::from_limbs(a);
        let mut modulus = U256::from_limbs(modulus);
        if modulus <= U256::ONE {
            modulus = U256::from(2_u64);
        }
        if let Ok(result) = verify_modinv_u256_bytes(a, modulus, &bytes) {
            assert_valid_result(a, modulus, result);
        }
    }
}
