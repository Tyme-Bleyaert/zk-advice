#![no_main]
sp1_zkvm::entrypoint!(main);

use zk_advice_sp1::{
    hinted_isqrt_u128, hinted_isqrt_u256, hinted_modinv_u256, hinted_shortest_path,
    hinted_sort_indices, read_isqrt_u128, read_isqrt_u256, read_modinv_u256, read_shortest_path,
    read_sort_indices,
};
use zk_advice_verify::{Edge, Graph, Modinverse, U256, VerifyError, shortest_path, sort_indices};

const OP_TEST_READ_ALL: u32 = 1;
const OP_TEST_HINTED_ALL: u32 = 2;
const OP_TEST_INVALID_INPUT_CATCHABLE: u32 = 3;
const OP_TEST_BAD_SORT_HINT: u32 = 4;
const OP_TEST_BAD_ISQRT_U128_HINT: u32 = 5;
const OP_TEST_BAD_ISQRT_U256_HINT: u32 = 6;
const OP_TEST_BAD_MODINV_HINT: u32 = 7;
const OP_TEST_BAD_SHORTEST_PATH_HINT: u32 = 8;

const OP_BENCH_SORT: u32 = 100;
const OP_BENCH_ISQRT_U128: u32 = 101;
const OP_BENCH_ISQRT_U256: u32 = 102;
const OP_BENCH_MODINV_U256: u32 = 103;
const OP_BENCH_SHORTEST_PATH: u32 = 104;

fn read_header_u32s() -> Vec<u32> {
    let bytes = sp1_zkvm::io::read_vec();
    assert!(
        bytes.len().is_multiple_of(4),
        "header frame must be 4-byte aligned"
    );
    bytes
        .chunks_exact(4)
        .map(|chunk| u32::from_le_bytes(chunk.try_into().unwrap()))
        .collect()
}

fn graph_5v() -> ([u32; 6], [Edge; 5]) {
    let offsets = [0, 2, 3, 4, 4, 5];
    let edges = [
        Edge {
            target: 1,
            weight: 3,
        },
        Edge {
            target: 2,
            weight: 10,
        },
        Edge {
            target: 2,
            weight: 0,
        },
        Edge {
            target: 3,
            weight: 4,
        },
        Edge {
            target: 4,
            weight: 0,
        },
    ];
    (offsets, edges)
}

fn graph_4v() -> ([u32; 5], [Edge; 5]) {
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
    (offsets, edges)
}

fn commit_u32_slice(out: &mut Vec<u8>, values: &[u32]) {
    out.extend_from_slice(&(values.len() as u32).to_le_bytes());
    for &value in values {
        out.extend_from_slice(&value.to_le_bytes());
    }
}

fn commit_u64_slice(out: &mut Vec<u8>, values: &[u64]) {
    out.extend_from_slice(&(values.len() as u32).to_le_bytes());
    for &value in values {
        out.extend_from_slice(&value.to_le_bytes());
    }
}

fn commit_modinv(out: &mut Vec<u8>, result: Modinverse) {
    match result {
        Modinverse::Inverse(inv) => {
            out.push(0);
            out.extend_from_slice(&inv.to_le_bytes());
        }
        Modinverse::NonInvertible => {
            out.push(1);
            out.extend_from_slice(&[0_u8; 32]);
        }
    }
}

fn run_all_suite(use_hinted: bool) {
    let mut out = Vec::new();
    let empty: [u64; 0] = [];
    let singleton = [42_u64];
    let odd_dups = [9_u64, 2, 9, 1, 2];
    let even_rev = [8_u64, 7, 6, 5, 4, 3, 2, 1];
    let (offsets5, edges5) = graph_5v();
    let g5 = Graph::new(&offsets5, &edges5).unwrap();
    let (offsets4, edges4) = graph_4v();
    let g4 = Graph::new(&offsets4, &edges4).unwrap();

    // Place a stack canary around hint reads to confirm no stack smashing.
    let stack_canary: [u64; 4] = [
        0xCAFE_BABE_1234_5678,
        0xDEAD_BEEF_9ABC_DEF0,
        0x0123_4567_89AB_CDEF,
        0xFEDC_BA98_7654_3210,
    ];

    let s0 = if use_hinted {
        hinted_sort_indices(&empty).unwrap()
    } else {
        read_sort_indices(&empty).unwrap()
    };
    let s1 = if use_hinted {
        hinted_sort_indices(&singleton).unwrap()
    } else {
        read_sort_indices(&singleton).unwrap()
    };
    let s5 = if use_hinted {
        hinted_sort_indices(&odd_dups).unwrap()
    } else {
        read_sort_indices(&odd_dups).unwrap()
    };
    let s8 = if use_hinted {
        hinted_sort_indices(&even_rev).unwrap()
    } else {
        read_sort_indices(&even_rev).unwrap()
    };
    commit_u32_slice(&mut out, &s0);
    commit_u32_slice(&mut out, &s1);
    commit_u32_slice(&mut out, &s5);
    commit_u32_slice(&mut out, &s8);

    for value in [0_u128, 1, 81, u128::MAX] {
        let root = if use_hinted {
            hinted_isqrt_u128(value).unwrap()
        } else {
            read_isqrt_u128(value).unwrap()
        };
        out.extend_from_slice(&root.to_le_bytes());
    }

    for value in [
        U256::ZERO,
        U256::from(81_u64),
        U256::from_limbs([u64::MAX, u64::MAX, 0, 0]),
        U256::MAX,
    ] {
        let root = if use_hinted {
            hinted_isqrt_u256(value).unwrap()
        } else {
            read_isqrt_u256(value).unwrap()
        };
        out.extend_from_slice(&root.to_le_bytes());
    }

    for (a, modulus) in [
        (U256::from(15_u64), U256::from(17_u64)),
        (U256::from(12_u64), U256::from(30_u64)),
        (U256::from(2_u64), U256::MAX),
    ] {
        let res = if use_hinted {
            hinted_modinv_u256(a, modulus).unwrap()
        } else {
            read_modinv_u256(a, modulus).unwrap()
        };
        commit_modinv(&mut out, res);
    }

    let d5 = if use_hinted {
        hinted_shortest_path(g5, 0).unwrap()
    } else {
        read_shortest_path(g5, 0).unwrap()
    };
    let d4 = if use_hinted {
        hinted_shortest_path(g4, 0).unwrap()
    } else {
        read_shortest_path(g4, 0).unwrap()
    };
    commit_u64_slice(&mut out, &d5);
    commit_u64_slice(&mut out, &d4);

    assert_eq!(
        stack_canary,
        [
            0xCAFE_BABE_1234_5678,
            0xDEAD_BEEF_9ABC_DEF0,
            0x0123_4567_89AB_CDEF,
            0xFEDC_BA98_7654_3210,
        ]
    );

    sp1_zkvm::io::commit_slice(&out);
}

fn next_lcg(state: &mut u64) -> u64 {
    *state = state
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407);
    *state
}

fn build_sort_input(n: usize, dist: u32) -> Vec<u64> {
    let mut state = 0x1234_5678_9ABC_DEF0_u64;
    match dist {
        0 => (0..n as u64).rev().collect(),
        1 => (0..n).map(|_| next_lcg(&mut state)).collect(),
        _ => (0..n).map(|_| next_lcg(&mut state) % 16).collect(),
    }
}

fn build_isqrt_u128_inputs(count: usize) -> Vec<u128> {
    let mut state = 0xA5A5_5A5A_1357_2468_u64;
    (0..count)
        .map(|i| {
            if i == 0 {
                u128::MAX - 7
            } else {
                let lo = next_lcg(&mut state) as u128;
                let hi = next_lcg(&mut state) as u128;
                lo | (hi << 64)
            }
        })
        .collect()
}

fn build_isqrt_u256_inputs(count: usize) -> Vec<U256> {
    let mut state = 0x0F0F_F0F0_2468_1357_u64;
    (0..count)
        .map(|i| {
            if i == 0 {
                U256::from_limbs([u64::MAX - 5, u64::MAX, u64::MAX, u64::MAX])
            } else {
                U256::from_limbs([
                    next_lcg(&mut state),
                    next_lcg(&mut state),
                    next_lcg(&mut state),
                    next_lcg(&mut state),
                ])
            }
        })
        .collect()
}

fn build_modinv_input(case_kind: u32) -> (U256, U256) {
    if case_kind == 0 {
        // Arbitrary 256-bit coprime pair with odd modulus.
        let a = U256::from_limbs([
            0x9E37_79B9_7F4A_7C15,
            0xD1B5_4A32_D192_ED03,
            0x94D0_49BB_1331_11EB,
            0x6A09_E667_F3BC_C908,
        ]);
        let modulus = U256::from_limbs([
            0xBB67_AE85_84CA_A73B,
            0x3C6E_F372_FE94_F82B,
            0xA54F_F53A_5F1D_36F1,
            0x9B05_688C_2B3E_6C1F,
        ]);
        (a, modulus)
    } else {
        // Non-coprime 256-bit odd pair sharing a large odd common factor so
        // binary GCD cannot short-circuit on a trivial factor of 2.
        let g = U256::from_limbs([0x1357_9BDF_0246_8ACF, 0x0000_0000_0000_0005, 0, 0]);
        let q_a = U256::from_limbs([
            0xABCD_EF01_2345_6789,
            0x1122_3344_5566_7788,
            0x0000_0000_0000_0007,
            0,
        ]);
        let q_m = U256::from_limbs([
            0xFEDC_BA98_7654_3211,
            0x8877_6655_4433_2211,
            0x0000_0000_0000_0009,
            0,
        ]);
        let a_prod = g.widening_mul(q_a).to_limbs();
        let m_prod = g.widening_mul(q_m).to_limbs();
        (
            U256::from_limbs([a_prod[0], a_prod[1], a_prod[2], a_prod[3]]),
            U256::from_limbs([m_prod[0], m_prod[1], m_prod[2], m_prod[3]]),
        )
    }
}

fn build_graph_input(v: usize, avg_degree: usize) -> (Vec<u32>, Vec<Edge>) {
    let mut state = 0x5555_AAAA_3333_CCCC_u64;
    let mut offsets = Vec::with_capacity(v + 1);
    let mut edges = Vec::with_capacity(v * avg_degree);
    offsets.push(0_u32);
    for u in 0..v {
        if u + 1 < v {
            edges.push(Edge {
                target: (u + 1) as u32,
                weight: (next_lcg(&mut state) % 100) + 1,
            });
        }
        for _ in 1..avg_degree {
            let target = (next_lcg(&mut state) as usize % v) as u32;
            let weight = next_lcg(&mut state) % 1000;
            edges.push(Edge { target, weight });
        }
        offsets.push(edges.len() as u32);
    }
    (offsets, edges)
}

#[inline]
fn sub_u256(a: [u64; 4], b: [u64; 4]) -> [u64; 4] {
    let mut out = [0_u64; 4];
    let mut borrow = false;
    for i in 0..4 {
        let (d1, b1) = a[i].overflowing_sub(b[i]);
        let (d2, b2) = d1.overflowing_sub(borrow as u64);
        out[i] = d2;
        borrow = b1 || b2;
    }
    out
}

#[inline]
fn add_u256_carry(a: [u64; 4], b: [u64; 4]) -> ([u64; 4], bool) {
    let mut out = [0_u64; 4];
    let mut carry = false;
    for i in 0..4 {
        let (s1, c1) = a[i].overflowing_add(b[i]);
        let (s2, c2) = s1.overflowing_add(carry as u64);
        out[i] = s2;
        carry = c1 || c2;
    }
    (out, carry)
}

#[inline]
fn shr1_u256(a: [u64; 4], carry_in: bool) -> [u64; 4] {
    [
        (a[0] >> 1) | (a[1] << 63),
        (a[1] >> 1) | (a[2] << 63),
        (a[2] >> 1) | (a[3] << 63),
        (a[3] >> 1) | ((carry_in as u64) << 63),
    ]
}

#[inline]
fn is_zero_limbs(a: [u64; 4]) -> bool {
    (a[0] | a[1] | a[2] | a[3]) == 0
}

#[inline]
fn is_one_limbs(a: [u64; 4]) -> bool {
    a[0] == 1 && (a[1] | a[2] | a[3]) == 0
}

#[inline]
fn ge_limbs(a: [u64; 4], b: [u64; 4]) -> bool {
    for i in (0..4).rev() {
        if a[i] != b[i] {
            return a[i] > b[i];
        }
    }
    true
}

/// Standard shift-and-subtract (digit-by-digit) U256 integer square root.
/// Uses zero multiplications and zero divisions—a realistic constrained baseline.
fn direct_isqrt_u256(value: U256) -> U256 {
    let mut rem = value.to_limbs();
    let Some(top_limb) = rem.iter().rposition(|&limb| limb != 0) else {
        return U256::ZERO;
    };
    let top_bit = top_limb * 64 + (63 - rem[top_limb].leading_zeros() as usize);
    let mut bit_pos = top_bit & !1;
    let mut res = [0_u64; 4];

    loop {
        let mut bit = [0_u64; 4];
        bit[bit_pos / 64] = 1_u64 << (bit_pos % 64);
        let (cand, _) = add_u256_carry(res, bit);
        res = shr1_u256(res, false);
        if ge_limbs(rem, cand) {
            rem = sub_u256(rem, cand);
            let (next_res, _) = add_u256_carry(res, bit);
            res = next_res;
        }
        if bit_pos == 0 {
            break;
        }
        bit_pos -= 2;
    }
    U256::from_limbs(res)
}

#[inline]
fn halve_mod_odd(x: [u64; 4], m: [u64; 4]) -> [u64; 4] {
    if (x[0] & 1) == 0 {
        shr1_u256(x, false)
    } else {
        let (sum, carry) = add_u256_carry(x, m);
        shr1_u256(sum, carry)
    }
}

#[inline]
fn sub_mod_u256(a: [u64; 4], b: [u64; 4], m: [u64; 4]) -> [u64; 4] {
    if ge_limbs(a, b) {
        sub_u256(a, b)
    } else {
        let (sum, _) = add_u256_carry(sub_u256(m, b), a);
        sum
    }
}

/// Division-free Binary Extended GCD (Stein's algorithm) for odd moduli > 1.
/// A realistic constrained baseline with zero multiplications and zero divisions.
fn direct_modinv_u256_odd(a: U256, modulus: U256) -> Modinverse {
    let m = modulus.to_limbs();
    assert!(
        (m[0] & 1) == 1,
        "direct_modinv_u256_odd requires odd modulus"
    );
    let mut u = a.to_limbs();
    if is_zero_limbs(u) {
        return Modinverse::NonInvertible;
    }
    let mut v = m;
    let mut x1 = [1_u64, 0, 0, 0];
    let mut x2 = [0_u64; 4];

    while !is_one_limbs(u) && !is_one_limbs(v) {
        while (u[0] & 1) == 0 {
            u = shr1_u256(u, false);
            x1 = halve_mod_odd(x1, m);
        }
        while (v[0] & 1) == 0 {
            v = shr1_u256(v, false);
            x2 = halve_mod_odd(x2, m);
        }
        if ge_limbs(u, v) {
            u = sub_u256(u, v);
            x1 = sub_mod_u256(x1, x2, m);
            if is_zero_limbs(u) {
                return Modinverse::NonInvertible;
            }
        } else {
            v = sub_u256(v, u);
            x2 = sub_mod_u256(x2, x1, m);
            if is_zero_limbs(v) {
                return Modinverse::NonInvertible;
            }
        }
    }

    if is_one_limbs(u) {
        Modinverse::Inverse(U256::from_limbs(x1))
    } else {
        Modinverse::Inverse(U256::from_limbs(x2))
    }
}

fn main() {
    let header = read_header_u32s();
    let opcode = header[0];

    match opcode {
        OP_TEST_READ_ALL => run_all_suite(false),
        OP_TEST_HINTED_ALL => run_all_suite(true),
        OP_TEST_INVALID_INPUT_CATCHABLE => {
            assert!(matches!(
                read_modinv_u256(U256::ONE, U256::ZERO),
                Err(VerifyError::InvalidInput(_))
            ));
            assert!(matches!(
                read_modinv_u256(U256::ONE, U256::ONE),
                Err(VerifyError::InvalidInput(_))
            ));
            assert!(matches!(
                hinted_modinv_u256(U256::ONE, U256::ZERO),
                Err(VerifyError::InvalidInput(_))
            ));
            let empty_graph = Graph::new(&[0], &[]).unwrap();
            assert!(matches!(
                read_shortest_path(empty_graph, 0),
                Err(VerifyError::InvalidInput(_))
            ));
            assert!(matches!(
                hinted_shortest_path(empty_graph, 0),
                Err(VerifyError::InvalidInput(_))
            ));
            // Must still cleanly read the valid hint frame that follows.
            let root = read_isqrt_u128(81).unwrap();
            assert_eq!(root, 9);
            sp1_zkvm::io::commit_slice(&root.to_le_bytes());
        }
        OP_TEST_BAD_SORT_HINT => {
            let _ = read_sort_indices(&[9_u64, 2, 9, 1, 2]).unwrap();
        }
        OP_TEST_BAD_ISQRT_U128_HINT => {
            let _ = read_isqrt_u128(81).unwrap();
        }
        OP_TEST_BAD_ISQRT_U256_HINT => {
            let _ = read_isqrt_u256(U256::from(81_u64)).unwrap();
        }
        OP_TEST_BAD_MODINV_HINT => {
            let _ = read_modinv_u256(U256::from(15_u64), U256::from(17_u64)).unwrap();
        }
        OP_TEST_BAD_SHORTEST_PATH_HINT => {
            let (offsets, edges) = graph_5v();
            let graph = Graph::new(&offsets, &edges).unwrap();
            let _ = read_shortest_path(graph, 0).unwrap();
        }
        OP_BENCH_SORT => {
            let mode = header[1];
            let n = header[2] as usize;
            let dist = header[3];
            let values = build_sort_input(n, dist);
            if mode == 3 {
                let acc = values.len() as u64;
                sp1_zkvm::io::commit_slice(&acc.to_le_bytes());
                return;
            }
            let indices = match mode {
                0 => sort_indices(&values).unwrap(),
                1 => hinted_sort_indices(&values).unwrap(),
                2 => read_sort_indices(&values).unwrap(),
                _ => panic!("unknown mode"),
            };
            let mut acc = 0_u64;
            for (pos, &idx) in indices.iter().enumerate() {
                acc = acc
                    .wrapping_mul(131)
                    .wrapping_add((pos as u64) ^ (idx as u64));
            }
            sp1_zkvm::io::commit_slice(&acc.to_le_bytes());
        }
        OP_BENCH_ISQRT_U128 => {
            let mode = header[1];
            let count = header[2] as usize;
            let values = build_isqrt_u128_inputs(count);
            if mode == 3 {
                let acc = values.len() as u128;
                sp1_zkvm::io::commit_slice(&acc.to_le_bytes());
                return;
            }
            let mut acc = 0_u128;
            for value in values {
                let root = match mode {
                    0 => value.isqrt(),
                    1 => read_isqrt_u128(value).unwrap(),
                    _ => panic!("unknown mode"),
                };
                acc = acc.rotate_left(7) ^ root;
            }
            sp1_zkvm::io::commit_slice(&acc.to_le_bytes());
        }
        OP_BENCH_ISQRT_U256 => {
            let mode = header[1];
            let count = header[2] as usize;
            let values = build_isqrt_u256_inputs(count);
            if mode == 3 {
                let acc = U256::from(values.len() as u64);
                sp1_zkvm::io::commit_slice(&acc.to_le_bytes());
                return;
            }
            let mut acc = [0_u64; 4];
            for value in values {
                let root = match mode {
                    0 => direct_isqrt_u256(value),
                    1 => hinted_isqrt_u256(value).unwrap(),
                    2 => read_isqrt_u256(value).unwrap(),
                    _ => panic!("unknown mode"),
                };
                let limbs = root.to_limbs();
                for i in 0..4 {
                    acc[i] = acc[i].rotate_left(5) ^ limbs[i];
                }
            }
            sp1_zkvm::io::commit_slice(&U256::from_limbs(acc).to_le_bytes());
        }
        OP_BENCH_MODINV_U256 => {
            let mode = header[1];
            let case_kind = header[2];
            let (a, modulus) = build_modinv_input(case_kind);
            if mode == 3 {
                let mut out = Vec::with_capacity(33);
                commit_modinv(&mut out, Modinverse::Inverse(a));
                sp1_zkvm::io::commit_slice(&out);
                return;
            }
            let result = match mode {
                0 => direct_modinv_u256_odd(a, modulus),
                1 => hinted_modinv_u256(a, modulus).unwrap(),
                2 => read_modinv_u256(a, modulus).unwrap(),
                _ => panic!("unknown mode"),
            };
            let mut out = Vec::with_capacity(33);
            commit_modinv(&mut out, result);
            sp1_zkvm::io::commit_slice(&out);
        }
        OP_BENCH_SHORTEST_PATH => {
            let mode = header[1];
            let v = header[2] as usize;
            let avg_degree = header[3] as usize;
            let (offsets, edges) = build_graph_input(v, avg_degree);
            let graph = Graph::new(&offsets, &edges).unwrap();
            if mode == 3 {
                let acc = graph.edges().len() as u64;
                sp1_zkvm::io::commit_slice(&acc.to_le_bytes());
                return;
            }
            let distances = match mode {
                0 => shortest_path(graph, 0).unwrap().distances,
                1 => hinted_shortest_path(graph, 0).unwrap(),
                2 => read_shortest_path(graph, 0).unwrap(),
                _ => panic!("unknown mode"),
            };
            let mut acc = 0_u64;
            for (pos, &dist) in distances.iter().enumerate() {
                acc = acc.wrapping_mul(131).wrapping_add((pos as u64) ^ dist);
            }
            sp1_zkvm::io::commit_slice(&acc.to_le_bytes());
        }
        _ => panic!("unknown opcode {opcode}"),
    }
}
