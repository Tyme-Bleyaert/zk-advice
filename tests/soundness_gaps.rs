use zk_advice_verify::{
    Edge, Graph, ModinvHint, NONE, ShortestPathWitness, U256, UNREACHABLE, verify_isqrt_u256,
    verify_modinv_u256, verify_shortest_path,
};

#[test]
fn shortest_path_rejects_a_distance_improved_by_another_edge() {
    let graph = Graph::new(
        &[0, 2, 2],
        &[
            Edge {
                target: 1,
                weight: 1,
            },
            Edge {
                target: 1,
                weight: 5,
            },
        ],
    )
    .unwrap();
    let witness = ShortestPathWitness {
        distances: vec![0, 5],
        parents: vec![NONE, 0],
        parent_edges: vec![NONE, 1],
        depths: vec![0, 1],
    };

    // The weight-5 parent certificate is internally consistent. Only the
    // weight-1 edge relaxation proves that the claimed distance is not shortest.
    assert!(verify_shortest_path(graph, 0, &witness).is_err());
}

#[test]
fn shortest_path_rejects_a_parent_distance_mismatch() {
    let graph = Graph::new(
        &[0, 1, 1],
        &[Edge {
            target: 1,
            weight: 5,
        }],
    )
    .unwrap();
    let witness = ShortestPathWitness {
        distances: vec![0, 4],
        parents: vec![NONE, 0],
        parent_edges: vec![NONE, 0],
        depths: vec![0, 1],
    };

    // Relaxation accepts distance 4 because it is below the edge's candidate 5.
    // The parent-distance equality is the check that rejects this witness.
    assert!(verify_shortest_path(graph, 0, &witness).is_err());
}

#[test]
fn shortest_path_rejects_a_parent_edge_with_the_wrong_target() {
    let graph = Graph::new(
        &[0, 2, 2, 2],
        &[
            Edge {
                target: 1,
                weight: 1,
            },
            Edge {
                target: 2,
                weight: 1,
            },
        ],
    )
    .unwrap();
    let witness = ShortestPathWitness {
        distances: vec![0, 1, 1],
        parents: vec![NONE, 0, 0],
        parent_edges: vec![NONE, 1, 1],
        depths: vec![0, 1, 1],
    };

    // Vertex 1 points to vertex 2's edge. Its row, weight, depth, and distance
    // relations all remain consistent, isolating the target check.
    assert!(verify_shortest_path(graph, 0, &witness).is_err());
}

#[test]
fn shortest_path_rejects_a_parent_edge_outside_the_parent_row() {
    let graph = Graph::new(
        &[0, 1, 2, 2],
        &[
            Edge {
                target: 2,
                weight: 5,
            },
            Edge {
                target: 2,
                weight: 5,
            },
        ],
    )
    .unwrap();
    let witness = ShortestPathWitness {
        distances: vec![UNREACHABLE, 0, 5],
        parents: vec![NONE, NONE, 1],
        parent_edges: vec![NONE, NONE, 0],
        depths: vec![NONE, 0, 1],
    };

    // Edge 0 has the right target and weight but belongs to vertex 0, not the
    // claimed parent vertex 1. Every other certificate relation is consistent.
    assert!(verify_shortest_path(graph, 1, &witness).is_err());
}

#[test]
fn non_invertibility_requires_the_divisor_to_divide_a() {
    let hint = ModinvHint::NonInvertible {
        common_divisor: U256::from(17_u64),
        a_quotient: U256::ZERO,
        modulus_quotient: U256::ONE,
    };

    assert!(verify_modinv_u256(U256::from(15_u64), U256::from(17_u64), &hint).is_err());
}

#[test]
fn non_invertibility_requires_the_divisor_to_divide_the_modulus() {
    let hint = ModinvHint::NonInvertible {
        common_divisor: U256::from(15_u64),
        a_quotient: U256::ONE,
        modulus_quotient: U256::ZERO,
    };

    assert!(verify_modinv_u256(U256::from(15_u64), U256::from(17_u64), &hint).is_err());
}

#[test]
fn inverse_certificates_require_a_canonical_inverse() {
    let hint = ModinvHint::Inverse {
        inverse: U256::from(15_u64),
        quotient: U256::from(4_u64),
    };

    // 3 * 15 = 4 * 11 + 1, so only the canonical range check rejects this.
    assert!(verify_modinv_u256(U256::from(3_u64), U256::from(11_u64), &hint).is_err());
}

#[test]
fn u256_square_root_rejects_nonzero_high_limbs() {
    let root = U256::from_limbs([0, 0, 1, 0]);

    // Truncating this root to 128 bits would turn it into a valid root of zero.
    assert!(verify_isqrt_u256(U256::ZERO, root).is_err());
}
