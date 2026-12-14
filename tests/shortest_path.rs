use proptest::prelude::*;
use zk_advice_verify::{
    Edge, Graph, NONE, ShortestPathWitness, UNREACHABLE, encode_shortest_path_hint, shortest_path,
    verify_shortest_path, verify_shortest_path_bytes,
};

fn reference_distances(graph: Graph<'_>, source: usize) -> Vec<u64> {
    let mut distances = vec![UNREACHABLE; graph.vertex_count()];
    distances[source] = 0;
    for _ in 1..graph.vertex_count() {
        let mut changed = false;
        for vertex in 0..graph.vertex_count() {
            if distances[vertex] == UNREACHABLE {
                continue;
            }
            for edge_index in graph.offsets()[vertex] as usize..graph.offsets()[vertex + 1] as usize
            {
                let edge = graph.edges()[edge_index];
                if let Some(candidate) = distances[vertex]
                    .checked_add(edge.weight)
                    .filter(|&candidate| candidate < UNREACHABLE)
                {
                    let target = edge.target as usize;
                    if candidate < distances[target] {
                        distances[target] = candidate;
                        changed = true;
                    }
                }
            }
        }
        if !changed {
            break;
        }
    }
    distances
}

#[test]
fn verifies_medium_graph_with_parent_edges_and_depths() {
    let offsets = [0, 2, 4, 5, 5];
    let edges = [
        Edge {
            target: 1,
            weight: 4,
        },
        Edge {
            target: 2,
            weight: 1,
        },
        Edge {
            target: 3,
            weight: 1,
        },
        Edge {
            target: 2,
            weight: 2,
        },
        Edge {
            target: 3,
            weight: 5,
        },
    ];
    let graph = Graph::new(&offsets, &edges).unwrap();
    let witness = shortest_path(graph, 0).unwrap();
    assert_eq!(witness.distances, [0, 4, 1, 5]);
    assert_eq!(witness.parents, [NONE, 0, 0, 1]);
    assert_eq!(witness.parent_edges, [NONE, 0, 1, 2]);
    assert_eq!(witness.depths, [0, 1, 1, 2]);
    verify_shortest_path(graph, 0, &witness).unwrap();

    let bytes = encode_shortest_path_hint(&witness);
    assert_eq!(
        verify_shortest_path_bytes(graph, 0, &bytes).unwrap(),
        witness.distances
    );
}

#[test]
fn accepts_zero_weight_edges_without_parent_cycles() {
    let offsets = [0, 1, 2, 2];
    let edges = [
        Edge {
            target: 1,
            weight: 0,
        },
        Edge {
            target: 0,
            weight: 0,
        },
    ];
    let graph = Graph::new(&offsets, &edges).unwrap();
    let witness = shortest_path(graph, 0).unwrap();
    assert_eq!(witness.distances, [0, 0, UNREACHABLE]);
    verify_shortest_path(graph, 0, &witness).unwrap();
}

#[test]
fn rejects_a_disconnected_zero_weight_parent_cycle() {
    let offsets = [0, 0, 1, 2];
    let edges = [
        Edge {
            target: 2,
            weight: 0,
        },
        Edge {
            target: 1,
            weight: 0,
        },
    ];
    let graph = Graph::new(&offsets, &edges).unwrap();
    let witness = ShortestPathWitness {
        distances: vec![0, 0, 0],
        parents: vec![NONE, 2, 1],
        parent_edges: vec![NONE, 1, 0],
        depths: vec![0, 1, 2],
    };
    assert!(verify_shortest_path(graph, 0, &witness).is_err());
}

#[test]
fn rejects_nonoptimal_distances_and_bad_parent_edges() {
    let offsets = [0, 1, 2, 2];
    let edges = [
        Edge {
            target: 1,
            weight: 10,
        },
        Edge {
            target: 2,
            weight: 1,
        },
    ];
    let graph = Graph::new(&offsets, &edges).unwrap();
    let mut witness = shortest_path(graph, 0).unwrap();
    witness.distances[2] = 0;
    witness.depths[2] = 1;
    witness.parents[2] = 0;
    witness.parent_edges[2] = 0;
    assert!(verify_shortest_path(graph, 0, &witness).is_err());

    let mut witness = shortest_path(graph, 0).unwrap();
    witness.parent_edges[2] = 0;
    assert!(verify_shortest_path(graph, 0, &witness).is_err());

    let mut witness = shortest_path(graph, 0).unwrap();
    witness.depths[2] = 1;
    assert!(verify_shortest_path(graph, 0, &witness).is_err());
}

#[test]
fn overflowing_paths_are_not_representable() {
    let offsets = [0, 1, 2, 2];
    let edges = [
        Edge {
            target: 1,
            weight: u64::MAX - 2,
        },
        Edge {
            target: 2,
            weight: 10,
        },
    ];
    let graph = Graph::new(&offsets, &edges).unwrap();
    let witness = shortest_path(graph, 0).unwrap();
    assert_eq!(witness.distances, [0, u64::MAX - 2, UNREACHABLE]);
    verify_shortest_path(graph, 0, &witness).unwrap();
}

#[test]
fn sums_equal_to_the_distance_sentinel_are_not_representable() {
    let offsets = [0, 1, 2, 2];
    let edges = [
        Edge {
            target: 1,
            weight: u64::MAX - 1,
        },
        Edge {
            target: 2,
            weight: 1,
        },
    ];
    let graph = Graph::new(&offsets, &edges).unwrap();
    let witness = shortest_path(graph, 0).unwrap();
    assert_eq!(witness.distances, [0, u64::MAX - 1, UNREACHABLE]);
    verify_shortest_path(graph, 0, &witness).unwrap();
}

#[test]
fn verifies_a_deep_chain_without_quadratic_parent_walks() {
    const VERTICES: usize = 512;
    let offsets: Vec<u32> = (0..VERTICES as u32)
        .chain(core::iter::once(VERTICES as u32 - 1))
        .collect();
    let edges: Vec<Edge> = (1..VERTICES as u32)
        .map(|target| Edge { target, weight: 0 })
        .collect();
    let graph = Graph::new(&offsets, &edges).unwrap();
    let witness = shortest_path(graph, 0).unwrap();
    assert_eq!(witness.depths, (0..VERTICES as u32).collect::<Vec<_>>());
    assert!(witness.distances.iter().all(|&distance| distance == 0));
    verify_shortest_path(graph, 0, &witness).unwrap();
}

#[test]
fn rejects_invalid_public_graphs_and_sources() {
    assert!(Graph::new(&[], &[]).is_err());
    assert!(Graph::new(&[1], &[]).is_err());
    assert!(Graph::new(&[0, 1], &[]).is_err());
    assert!(Graph::new(&[0, 1, 0], &[]).is_err());
    assert!(matches!(
        Graph::new(
            &[0, 1],
            &[Edge {
                target: 1,
                weight: 0,
            }],
        ),
        Err(zk_advice_verify::VerifyError::InvalidInput(
            "edge target out of bounds"
        ))
    ));
    let graph = Graph::new(&[0], &[]).unwrap();
    assert!(shortest_path(graph, 0).is_err());
    assert_eq!(
        verify_shortest_path_bytes(graph, 0, &[]),
        Err(zk_advice_verify::VerifyError::InvalidInput(
            "source vertex out of bounds"
        ))
    );
}

#[test]
fn raw_hints_reject_every_truncation_and_trailing_bytes() {
    let offsets = [0, 1, 2];
    let edges = [
        Edge {
            target: 1,
            weight: 2,
        },
        Edge {
            target: 0,
            weight: 3,
        },
    ];
    let graph = Graph::new(&offsets, &edges).unwrap();
    let witness = shortest_path(graph, 0).unwrap();
    let bytes = encode_shortest_path_hint(&witness);
    for end in 0..bytes.len() {
        assert!(verify_shortest_path_bytes(graph, 0, &bytes[..end]).is_err());
    }
    let mut trailing = bytes;
    trailing.push(0);
    assert!(verify_shortest_path_bytes(graph, 0, &trailing).is_err());
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    #[test]
    fn generated_witnesses_match_bellman_ford(
        input in (
            1_usize..=12,
            any::<usize>(),
            prop::collection::vec(
                (
                    any::<bool>(),
                    prop_oneof![
                        4 => 0_u64..20,
                        1 => prop::strategy::Just(u64::MAX),
                        1 => prop::strategy::Just(u64::MAX - 1),
                        1 => prop::strategy::Just(u64::MAX - 2),
                        1 => any::<u64>(),
                    ]
                ),
                144,
            ),
        ),
    ) {
        let (vertex_count, raw_source, choices) = input;
        let source_index = raw_source % vertex_count;
        let source = source_index as u32;
        let mut offsets = Vec::with_capacity(vertex_count + 1);
        let mut edges = Vec::new();
        offsets.push(0_u32);
        for u in 0..vertex_count {
            for target in 0..vertex_count {
                let (present, weight) = choices[u * vertex_count + target];
                if present {
                    edges.push(Edge { target: target as u32, weight });
                }
            }
            offsets.push(edges.len() as u32);
        }
        let graph = Graph::new(&offsets, &edges).unwrap();
        let witness = shortest_path(graph, source).unwrap();
        verify_shortest_path(graph, source, &witness).unwrap();
        let expected = reference_distances(graph, source_index);
        prop_assert_eq!(&witness.distances, &expected);
        let bytes = encode_shortest_path_hint(&witness);
        prop_assert_eq!(verify_shortest_path_bytes(graph, source, &bytes).unwrap(), expected.clone());
        for index in [0, bytes.len() / 2, bytes.len() - 1] {
            let mut mutated = bytes.clone();
            mutated[index] ^= 0x80;
            if let Ok(distances) = verify_shortest_path_bytes(graph, source, &mutated) {
                prop_assert_eq!(distances, expected.clone());
            }
        }

        for vertex in 0..vertex_count {
            if vertex == source_index {
                continue;
            }
            let mut tampered = witness.clone();
            if tampered.distances[vertex] == UNREACHABLE {
                tampered.distances[vertex] = 0;
            } else {
                tampered.distances[vertex] += 1;
            }
            prop_assert!(verify_shortest_path(graph, source, &tampered).is_err());
        }
    }

    #[test]
    fn arbitrary_raw_hints_are_panic_free_and_sound(
        bytes in prop::collection::vec(any::<u8>(), 0..150),
    ) {
        let offsets = [0, 1, 2];
        let edges = [
            Edge { target: 1, weight: 2 },
            Edge { target: 0, weight: 3 },
        ];
        let graph = Graph::new(&offsets, &edges).unwrap();
        if let Ok(distances) = verify_shortest_path_bytes(graph, 0, &bytes) {
            prop_assert_eq!(distances, reference_distances(graph, 0));
        }
    }
}
