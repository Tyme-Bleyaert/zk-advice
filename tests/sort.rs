use proptest::prelude::*;
use zk_advice_verify::{
    encode_sort_indices_hint, sort_indices, verify_sort_indices, verify_sort_indices_bytes,
};

#[test]
fn permutation_checks_cover_non_multiples_of_64() {
    for length in [0, 1, 63, 64, 65, 127, 128, 129] {
        let values: Vec<u64> = (0..length).rev().map(|value| value as u64).collect();
        let indices = sort_indices(&values).unwrap();
        verify_sort_indices(&values, &indices).unwrap();
        assert_eq!(indices.len(), length);
    }
}

#[test]
fn ties_use_the_original_index() {
    let values = [7, 7, 3, 7, 3];
    let indices = sort_indices(&values).unwrap();
    assert_eq!(indices, [2, 4, 0, 1, 3]);
    verify_sort_indices(&values, &indices).unwrap();

    let mut wrong_tie_break = indices.clone();
    wrong_tie_break.swap(0, 1);
    assert!(verify_sort_indices(&values, &wrong_tie_break).is_err());
}

#[test]
fn supports_non_integer_ord_values() {
    let values = [[7_u8; 32], [3_u8; 32], [7_u8; 32], [1_u8; 32]];
    let indices = sort_indices(&values).unwrap();
    assert_eq!(indices, [3, 1, 0, 2]);
    verify_sort_indices(&values, &indices).unwrap();
    let bytes = encode_sort_indices_hint(&indices);
    assert_eq!(verify_sort_indices_bytes(&values, &bytes).unwrap(), indices);
}

#[test]
fn rejects_malformed_permutations() {
    let values = [4, 1, 9, 1, 5];
    let indices = sort_indices(&values).unwrap();

    assert!(verify_sort_indices(&values, &indices[..indices.len() - 1]).is_err());
    let mut duplicate = indices.clone();
    duplicate[1] = duplicate[0];
    assert!(verify_sort_indices(&values, &duplicate).is_err());
    assert!(verify_sort_indices(&[7, 7, 7, 7], &[0, 1, 0, 2]).is_err());
    let mut out_of_bounds = indices.clone();
    out_of_bounds[0] = values.len() as u32;
    assert!(verify_sort_indices(&values, &out_of_bounds).is_err());
    let mut unsorted = indices;
    unsorted.swap(0, 1);
    assert!(verify_sort_indices(&values, &unsorted).is_err());
}

#[test]
fn raw_hints_reject_truncation_and_trailing_bytes() {
    let values: Vec<u64> = (0..65).rev().collect();
    let indices = sort_indices(&values).unwrap();
    let bytes = encode_sort_indices_hint(&indices);
    assert_eq!(verify_sort_indices_bytes(&values, &bytes).unwrap(), indices);
    assert!(verify_sort_indices_bytes(&values, &bytes[..bytes.len() - 1]).is_err());
    let mut trailing = bytes;
    trailing.push(0);
    assert!(verify_sort_indices_bytes(&values, &trailing).is_err());
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    #[test]
    fn generated_permutations_verify(values in prop::collection::vec(any::<u64>(), 0..130)) {
        let indices = sort_indices(&values).unwrap();
        verify_sort_indices(&values, &indices).unwrap();
        for pair in indices.windows(2) {
            prop_assert!((values[pair[0] as usize], pair[0]) < (values[pair[1] as usize], pair[1]));
        }
        let bytes = encode_sort_indices_hint(&indices);
        prop_assert_eq!(verify_sort_indices_bytes(&values, &bytes).unwrap(), indices.clone());
        if indices.len() > 1 {
            let mut tampered = indices;
            tampered.swap(0, 1);
            prop_assert!(verify_sort_indices(&values, &tampered).is_err());
        }
    }

    #[test]
    fn accepted_mutated_hints_match_the_canonical_permutation(
        values in prop::collection::vec(any::<u64>(), 1..65),
        mutation_index in any::<usize>(),
        mask in 1_u8..=u8::MAX,
    ) {
        let expected = sort_indices(&values).unwrap();
        let mut bytes = encode_sort_indices_hint(&expected);
        let index = mutation_index % bytes.len();
        bytes[index] ^= mask;
        if let Ok(result) = verify_sort_indices_bytes(&values, &bytes) {
            prop_assert_eq!(result, expected);
        }
    }

    #[test]
    fn arbitrary_hints_are_panic_free_and_sound(
        values in prop::collection::vec(any::<u64>(), 0..20),
        bytes in prop::collection::vec(any::<u8>(), 0..100),
    ) {
        if let Ok(result) = verify_sort_indices_bytes(&values, &bytes) {
            prop_assert_eq!(result, sort_indices(&values).unwrap());
        }
    }
}
