use std::sync::Arc;

use sp1_core_executor::{
    ExecutionError, ExecutionReport, GasEstimatingVMEnum, MinimalExecutorEnum, Program, SP1CoreOpts,
};
use zk_advice_verify::{Edge, U256};

pub const GUEST_ELF: &[u8] = include_bytes!(env!("SP1_ELF_zk-advice-sp1-guest"));

pub const OP_TEST_READ_ALL: u32 = 1;
pub const OP_TEST_HINTED_ALL: u32 = 2;
pub const OP_TEST_INVALID_INPUT_CATCHABLE: u32 = 3;
pub const OP_TEST_BAD_SORT_HINT: u32 = 4;
pub const OP_TEST_BAD_ISQRT_U128_HINT: u32 = 5;
pub const OP_TEST_BAD_ISQRT_U256_HINT: u32 = 6;
pub const OP_TEST_BAD_MODINV_HINT: u32 = 7;
pub const OP_TEST_BAD_SHORTEST_PATH_HINT: u32 = 8;

pub const OP_BENCH_SORT: u32 = 100;
pub const OP_BENCH_ISQRT_U128: u32 = 101;
pub const OP_BENCH_ISQRT_U256: u32 = 102;
pub const OP_BENCH_MODINV_U256: u32 = 103;
pub const OP_BENCH_SHORTEST_PATH: u32 = 104;

pub struct GuestRun {
    pub exit_code: u32,
    pub public_values: Vec<u8>,
    pub cycles: u64,
    pub prover_gas: u64,
    pub report: ExecutionReport,
}

pub fn encode_u32_header(words: &[u32]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(words.len() * 4);
    for &word in words {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    bytes
}

pub fn execute_guest(frames: &[Vec<u8>]) -> Result<GuestRun, ExecutionError> {
    let program = Arc::new(Program::from(GUEST_ELF).expect("valid SP1 guest ELF"));
    let opts = SP1CoreOpts::default();
    let mut executor = MinimalExecutorEnum::new(program.clone(), false, Some(1 << 20));
    for frame in frames {
        executor.with_input(frame);
    }

    let mut report = ExecutionReport::default();
    while let Some(chunk) = executor.execute_chunk() {
        let mut gas_vm =
            GasEstimatingVMEnum::new(&chunk, program.clone(), [0_u32; 4], opts.clone());
        match gas_vm.execute() {
            Ok(chunk_report) => report += chunk_report,
            Err(ExecutionError::UnexpectedExitCode(code)) => {
                // Report non-zero exit codes cleanly via GuestRun so tests can assert exit_code == 3.
                return Ok(GuestRun {
                    exit_code: code,
                    public_values: executor.into_public_values_stream(),
                    cycles: report.total_instruction_count(),
                    prover_gas: report.gas().unwrap_or(0),
                    report,
                });
            }
            Err(err) => return Err(err),
        }
    }

    let exit_code = executor.exit_code();
    let cycles = report.total_instruction_count();
    let prover_gas = report.gas().unwrap_or(0);
    let public_values = executor.into_public_values_stream();
    Ok(GuestRun {
        exit_code,
        public_values,
        cycles,
        prover_gas,
        report,
    })
}

pub fn graph_5v() -> ([u32; 6], [Edge; 5]) {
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

pub fn graph_4v() -> ([u32; 5], [Edge; 5]) {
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

fn next_lcg(state: &mut u64) -> u64 {
    *state = state
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407);
    *state
}

pub fn build_sort_input(n: usize, dist: u32) -> Vec<u64> {
    let mut state = 0x1234_5678_9ABC_DEF0_u64;
    match dist {
        0 => (0..n as u64).rev().collect(),
        1 => (0..n).map(|_| next_lcg(&mut state)).collect(),
        _ => (0..n).map(|_| next_lcg(&mut state) % 16).collect(),
    }
}

pub fn build_isqrt_u128_inputs(count: usize) -> Vec<u128> {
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

pub fn build_isqrt_u256_inputs(count: usize) -> Vec<U256> {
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

pub fn build_modinv_input(case_kind: u32) -> (U256, U256) {
    if case_kind == 0 {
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

pub fn build_graph_input(v: usize, avg_degree: usize) -> (Vec<u32>, Vec<Edge>) {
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
