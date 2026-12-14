use zk_advice_sp1_host::{
    OP_TEST_BAD_ISQRT_U128_HINT, OP_TEST_BAD_ISQRT_U256_HINT, OP_TEST_BAD_MODINV_HINT,
    OP_TEST_BAD_SHORTEST_PATH_HINT, OP_TEST_BAD_SORT_HINT, OP_TEST_HINTED_ALL,
    OP_TEST_INVALID_INPUT_CATCHABLE, OP_TEST_READ_ALL, encode_u32_header, execute_guest, graph_4v,
    graph_5v,
};
use zk_advice_verify::{
    Graph, ModinvHint, Modinverse, U256, encode_modinv_hint, encode_shortest_path_hint,
    encode_sort_indices_hint, isqrt_u128, isqrt_u256, modinv_hint, shortest_path, sort_indices,
    verify_modinv_u256,
};

fn build_read_all_frames() -> (Vec<Vec<u8>>, Vec<u8>) {
    let mut frames = vec![encode_u32_header(&[OP_TEST_READ_ALL])];
    let mut expected = Vec::new();

    let empty: [u64; 0] = [];
    let singleton = [42_u64];
    let odd_dups = [9_u64, 2, 9, 1, 2];
    let even_rev = [8_u64, 7, 6, 5, 4, 3, 2, 1];
    for slice in [&empty[..], &singleton[..], &odd_dups[..], &even_rev[..]] {
        let indices = sort_indices(slice).unwrap();
        frames.push(encode_sort_indices_hint(&indices));
        expected.extend_from_slice(&(indices.len() as u32).to_le_bytes());
        for &idx in &indices {
            expected.extend_from_slice(&idx.to_le_bytes());
        }
    }

    for value in [0_u128, 1, 81, u128::MAX] {
        let root = isqrt_u128(value);
        frames.push(root.to_le_bytes().to_vec());
        expected.extend_from_slice(&root.to_le_bytes());
    }

    for value in [
        U256::ZERO,
        U256::from(81_u64),
        U256::from_limbs([u64::MAX, u64::MAX, 0, 0]),
        U256::MAX,
    ] {
        let root = isqrt_u256(value);
        frames.push(root.to_le_bytes().to_vec());
        expected.extend_from_slice(&root.to_le_bytes());
    }

    for (a, modulus) in [
        (U256::from(15_u64), U256::from(17_u64)),
        (U256::from(12_u64), U256::from(30_u64)),
        (U256::from(2_u64), U256::MAX),
    ] {
        let hint = modinv_hint(a, modulus).unwrap();
        let res = verify_modinv_u256(a, modulus, &hint).unwrap();
        frames.push(encode_modinv_hint(&hint));
        match res {
            Modinverse::Inverse(inv) => {
                expected.push(0);
                expected.extend_from_slice(&inv.to_le_bytes());
            }
            Modinverse::NonInvertible => {
                expected.push(1);
                expected.extend_from_slice(&[0_u8; 32]);
            }
        }
    }

    let (offsets5, edges5) = graph_5v();
    let g5 = Graph::new(&offsets5, &edges5).unwrap();
    let (offsets4, edges4) = graph_4v();
    let g4 = Graph::new(&offsets4, &edges4).unwrap();
    for graph in [g5, g4] {
        let witness = shortest_path(graph, 0).unwrap();
        frames.push(encode_shortest_path_hint(&witness));
        expected.extend_from_slice(&(witness.distances.len() as u32).to_le_bytes());
        for &dist in &witness.distances {
            expected.extend_from_slice(&dist.to_le_bytes());
        }
    }

    (frames, expected)
}

#[test]
fn read_and_hinted_suites_execute_cleanly_on_sp1_and_agree() {
    let (read_frames, expected) = build_read_all_frames();
    let read_run = execute_guest(&read_frames).expect("SP1 execution failed");
    assert_eq!(read_run.exit_code, 0, "read_* guest exited non-zero");
    assert_eq!(read_run.public_values, expected);
    assert!(read_run.cycles > 0);
    assert!(read_run.prover_gas > 0);

    let hinted_frames = vec![encode_u32_header(&[OP_TEST_HINTED_ALL])];
    let hinted_run = execute_guest(&hinted_frames).expect("SP1 execution failed");
    assert_eq!(hinted_run.exit_code, 0, "hinted_* guest exited non-zero");
    assert_eq!(hinted_run.public_values, expected);
}

#[test]
fn public_input_errors_remain_catchable_without_consuming_hints() {
    let frames = vec![
        encode_u32_header(&[OP_TEST_INVALID_INPUT_CATCHABLE]),
        9_u128.to_le_bytes().to_vec(),
    ];
    let run = execute_guest(&frames).expect("SP1 execution failed");
    assert_eq!(run.exit_code, 0);
    assert_eq!(run.public_values, 9_u128.to_le_bytes());
}

fn assert_invalid_hint_halt(opcode: u32, bad_frame: Option<Vec<u8>>, label: &str) {
    let mut frames = vec![encode_u32_header(&[opcode])];
    if let Some(frame) = bad_frame {
        frames.push(frame);
    }
    let run = execute_guest(&frames).expect("executor should report halt cleanly");
    assert_eq!(
        run.exit_code, 3,
        "{label}: expected exit code 3 (invalid_hint!), got {}",
        run.exit_code
    );
}

#[test]
fn bad_sort_hints_halt_with_exit_code_3() {
    let valid = encode_sort_indices_hint(&sort_indices(&[9_u64, 2, 9, 1, 2]).unwrap());
    assert_invalid_hint_halt(OP_TEST_BAD_SORT_HINT, None, "sort missing frame");
    assert_invalid_hint_halt(
        OP_TEST_BAD_SORT_HINT,
        Some(valid[..valid.len() - 1].to_vec()),
        "sort truncated frame",
    );
    let mut trailing = valid.clone();
    trailing.push(0);
    assert_invalid_hint_halt(OP_TEST_BAD_SORT_HINT, Some(trailing), "sort trailing byte");
    // Swap equal-value tie-break order (indices 1 and 4 both have value 2)
    let bad_tie = encode_sort_indices_hint(&[3, 4, 1, 0, 2]);
    assert_invalid_hint_halt(OP_TEST_BAD_SORT_HINT, Some(bad_tie), "sort wrong tie break");
    let dup_index = encode_sort_indices_hint(&[3, 1, 1, 0, 2]);
    assert_invalid_hint_halt(
        OP_TEST_BAD_SORT_HINT,
        Some(dup_index),
        "sort duplicate index",
    );
}

#[test]
fn bad_isqrt_hints_halt_with_exit_code_3() {
    assert_invalid_hint_halt(OP_TEST_BAD_ISQRT_U128_HINT, None, "isqrt128 missing");
    assert_invalid_hint_halt(
        OP_TEST_BAD_ISQRT_U128_HINT,
        Some(vec![0_u8; 15]),
        "isqrt128 short",
    );
    assert_invalid_hint_halt(
        OP_TEST_BAD_ISQRT_U128_HINT,
        Some(vec![0_u8; 17]),
        "isqrt128 long",
    );
    assert_invalid_hint_halt(
        OP_TEST_BAD_ISQRT_U128_HINT,
        Some(vec![0_u8; 1024 * 1024]),
        "isqrt128 oversized 1 MiB frame rejected before allocation",
    );
    assert_invalid_hint_halt(
        OP_TEST_BAD_ISQRT_U128_HINT,
        Some(8_u128.to_le_bytes().to_vec()),
        "isqrt128 too small",
    );
    assert_invalid_hint_halt(
        OP_TEST_BAD_ISQRT_U128_HINT,
        Some(u128::MAX.to_le_bytes().to_vec()),
        "isqrt128 overflow",
    );

    assert_invalid_hint_halt(OP_TEST_BAD_ISQRT_U256_HINT, None, "isqrt256 missing");
    assert_invalid_hint_halt(
        OP_TEST_BAD_ISQRT_U256_HINT,
        Some(vec![0_u8; 31]),
        "isqrt256 short",
    );
    assert_invalid_hint_halt(
        OP_TEST_BAD_ISQRT_U256_HINT,
        Some(U256::from_limbs([9, 0, 1, 0]).to_le_bytes().to_vec()),
        "isqrt256 high limb set",
    );
    assert_invalid_hint_halt(
        OP_TEST_BAD_ISQRT_U256_HINT,
        Some(U256::from(8_u64).to_le_bytes().to_vec()),
        "isqrt256 too small",
    );
}

#[test]
fn bad_modinv_and_shortest_path_hints_halt_with_exit_code_3() {
    let valid_modinv = encode_modinv_hint(&ModinvHint::Inverse {
        inverse: U256::from(8_u64),
        quotient: U256::from(7_u64),
    });
    assert_invalid_hint_halt(OP_TEST_BAD_MODINV_HINT, None, "modinv missing");
    assert_invalid_hint_halt(
        OP_TEST_BAD_MODINV_HINT,
        Some(valid_modinv[..67].to_vec()),
        "modinv short",
    );
    let mut bad_tag = valid_modinv.clone();
    bad_tag[0] = 2;
    assert_invalid_hint_halt(OP_TEST_BAD_MODINV_HINT, Some(bad_tag), "modinv bad tag");
    let forged_noninv = encode_modinv_hint(&ModinvHint::NonInvertible {
        common_divisor: U256::from(17_u64),
        a_quotient: U256::ZERO,
        modulus_quotient: U256::ONE,
    });
    assert_invalid_hint_halt(
        OP_TEST_BAD_MODINV_HINT,
        Some(forged_noninv),
        "modinv forged non-invertible",
    );

    let (offsets5, edges5) = graph_5v();
    let g5 = Graph::new(&offsets5, &edges5).unwrap();
    let mut witness = shortest_path(g5, 0).unwrap();
    let valid_sp = encode_shortest_path_hint(&witness);
    assert_invalid_hint_halt(OP_TEST_BAD_SHORTEST_PATH_HINT, None, "sp missing");
    assert_invalid_hint_halt(
        OP_TEST_BAD_SHORTEST_PATH_HINT,
        Some(valid_sp[..valid_sp.len() - 1].to_vec()),
        "sp short",
    );
    witness.distances[2] = 10;
    witness.parents[2] = 0;
    witness.parent_edges[2] = 1;
    witness.depths[2] = 1;
    assert_invalid_hint_halt(
        OP_TEST_BAD_SHORTEST_PATH_HINT,
        Some(encode_shortest_path_hint(&witness)),
        "sp non-optimal distance",
    );
}
