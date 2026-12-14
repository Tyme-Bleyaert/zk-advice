# Benchmarking protocol and SP1 v6.10.0 measurements

A credible SP1 comparison runs the same guest statement in two ways on the same
compiled RISC-V guest ELF, with realistic constrained baselines and kernel cost
isolated from guest startup and input construction:

1. Compute the result directly in constrained guest code using a real
   in-guest algorithm:
   - `modinv_u256`: division-free **Binary Extended GCD (Stein's algorithm)**
     (zero multiplications, zero divisions, zero wasted quotient computation).
   - `isqrt_u256`: shift-and-subtract (digit-by-digit) 256-bit integer square
     root (zero multiplications, zero divisions).
   - `isqrt_u128`: Rust standard `u128::isqrt`.
   - `sort_indices`: Rust `slice::sort_unstable_by`.
   - `shortest_path`: binary-heap Dijkstra over CSR.
2. Generate raw hints (inline `unconstrained!` via `hinted_*`, or host-provided
   via `read_*`) and run the verifier (using aligned slice verification for
   `sort_indices`/`shortest_path` and SP1's `syscall_uint256_mul_with_carry`
   precompile for `modinv_u256`).
3. Measure a `setup`-only mode (`mode == 3`) executing the exact same guest
   startup, input generation (`build_*_input` + `Graph::new`), and public-value
   commit without the kernel, then report **net cycles** (`total - setup`) and
   **net `prover_gas`** (`total - setup`) alongside `setup` gas.

Reproduce locally (with `sp1up -v v6.10.0` installed):

```bash
cargo run --manifest-path crates/zk-advice-sp1/host/Cargo.toml --bin bench
```

## Measured SP1 v6.10.0 results (net of startup & input setup)

- **SP1 version / target:** `sp1-zkvm` / `sp1-core-executor` `6.10.0`,
  `riscv64im-succinct-zkvm-elf` (`rustc +succinct 1.96.0-dev`, release guest ELF)
- **Executor:** `MinimalExecutorEnum` + `GasEstimatingVMEnum`
- Every row below was verified by the harness to produce byte-for-byte identical
  committed outputs across `direct`, `hinted_*`, and `read_*`.

### `modinv_u256` (Binary Extended GCD baseline vs SP1 `uint256` precompile verifier)

| Case | Setup gas | Direct net cycles | Hinted net cycles (speedup) | Direct net `prover_gas` | Hinted net `prover_gas` (speedup) | Read net `prover_gas` (speedup) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `coprime-256b` | 8,139 | 24,118 | 1,182 (**20.40x**) | 22,811 | 1,962 (**11.63x**) | 1,680 (**13.58x**) |
| `non-coprime-256b` (odd gcd) | 8,423 | 12,070 | 1,789 (**6.75x**) | 11,196 | 2,518 (**4.45x**) | 2,277 (**4.92x**) |

### `isqrt_u256` (shift-and-subtract direct baseline vs hinted/read)

| Batch | Setup gas | Direct net cycles | Hinted net cycles (speedup) | Direct net `prover_gas` | Hinted net `prover_gas` (speedup) | Read net `prover_gas` (speedup) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `count=1` | 7,945 | 10,161 | 425 (**23.91x**) | 8,982 | 418 (**21.49x**) | 398 (**22.57x**) |
| `count=16` | 8,790 | 133,688 | 6,248 (**21.40x**) | 120,296 | 6,002 (**20.04x**) | 5,672 (**21.21x**) |

*(Note: on RV64IM, a ~7-step Newton-Raphson implementation using 64-bit hardware
multiplies may narrow the direct `isqrt_u256` baseline further; verification
remains ~400 net gas per root regardless.)*

### `isqrt_u128` (`u128::isqrt` vs `read_isqrt_u128`)

| Batch | Setup gas | Direct net cycles | Read net cycles (speedup) | Direct net `prover_gas` | Read net `prover_gas` (speedup) |
| --- | ---: | ---: | ---: | ---: | ---: |
| `count=1` | 7,874 | 470 | 235 (**2.00x**) | 483 | 216 (**2.24x**) |
| `count=16` | 8,336 | 6,331 | 3,397 (**1.86x**) | 6,668 | 3,246 (**2.05x**) |

### `sort_indices` (`u64` elements, aligned `&[u32]` verifier)

| Case | Setup gas | Direct net cycles | Hinted net cycles (speedup) | Direct net `prover_gas` | Hinted net `prover_gas` (speedup) | Read net `prover_gas` (speedup) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `reverse N=16` | 8,087 | 2,980 | 1,186 (2.51x) | 2,574 | 1,164 (2.21x) | 1,139 (2.26x) |
| `reverse N=64` | 8,709 | 2,586 | 2,554 (1.01x) | 2,452 | 2,750 (0.89x) | 2,726 (0.90x) |
| `reverse N=256` | 11,198 | 8,634 | 8,026 (1.08x) | 8,274 | 9,094 (0.91x) | 9,069 (0.91x) |
| `reverse N=1024` | 21,154 | 32,826 | 29,914 (1.10x) | 31,563 | 34,469 (0.92x) | 34,445 (0.92x) |
| `random N=16` | 8,149 | 2,132 | 1,186 (1.80x) | 1,871 | 1,164 (1.61x) | 1,139 (1.64x) |
| `random N=64` | 8,851 | 8,555 | 2,554 (3.35x) | 7,602 | 2,749 (2.77x) | 2,725 (2.79x) |
| `random N=256` | 11,658 | 40,171 | 8,026 (5.01x) | 35,734 | 9,094 (3.93x) | 9,070 (3.94x) |
| `random N=1024` | 22,889 | 191,977 | 29,914 (**6.42x**) | 169,338 | 34,469 (**4.91x**) | 34,445 (**4.92x**) |
| `dups-16 N=16` | 8,163 | 2,140 | 1,186 (1.80x) | 1,877 | 1,164 (1.61x) | 1,140 (1.65x) |
| `dups-16 N=64` | 8,909 | 8,931 | 2,650 (3.37x) | 7,907 | 2,814 (2.81x) | 2,790 (2.83x) |
| `dups-16 N=256` | 11,890 | 45,367 | 8,506 (5.33x) | 40,289 | 9,418 (4.28x) | 9,394 (4.29x) |
| `dups-16 N=1024` | 23,816 | 195,466 | 31,930 (**6.12x**) | 171,859 | 35,831 (**4.80x**) | 35,807 (**4.80x**) |

### `shortest_path` (CSR Dijkstra vs aligned slice verifier)

| Graph | Setup gas | Direct net cycles | Hinted net cycles (speedup) | Direct net `prover_gas` | Hinted net `prover_gas` (speedup) | Read net `prover_gas` (speedup) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `V=64, E=255` | 22,042 | 33,044 | 10,353 (3.19x) | 32,060 | 11,247 (**2.85x**) | 11,083 (**2.89x**) |
| `V=256, E=1023` | 62,891 | 140,485 | 39,153 (3.59x) | 135,193 | 42,646 (**3.17x**) | 42,482 (**3.18x**) |
| `V=1024, E=4095` | 226,290 | 617,057 | 154,353 (4.00x) | 587,560 | 168,240 (**3.49x**) | 168,075 (**3.50x**) |
| `V=2048, E=8191` | 444,156 | 1,316,077 | 307,953 (**4.27x**) | 1,243,982 | 335,697 (**3.71x**) | 335,532 (**3.71x**) |
| `V=256, E=4095` | 213,677 | 256,718 | 85,233 (3.01x) | 245,375 | 80,603 (**3.04x**) | 80,439 (**3.05x**) |
| `V=1024, E=16383` | 829,432 | 1,154,488 | 338,673 (3.41x) | 1,090,392 | 320,070 (**3.41x**) | 319,905 (**3.41x**) |

## Takeaways & memory trade-offs

- **All four primitives win in net `prover_gas` on realistic unsorted/general inputs:**
  - `isqrt_u256`: **20.0x–22.6x** net `prover_gas` (~400 net gas per root).
  - `modinv_u256`: **11.6x–13.6x** net `prover_gas` (coprime) and **4.45x–4.92x** (non-coprime with odd gcd) against division-free Binary Extended GCD, using SP1's `syscall_uint256_mul_with_carry` precompile.
  - `sort_indices`: **1.6x** (`N=16`) to **4.9x** (`N=1024`) net `prover_gas` on random/duplicate `u64` inputs, and **0.89x–0.92x** on already reverse-sorted slices where `sort_unstable` detects descending runs in `O(N)`.
  - `shortest_path`: **2.85x** (`V=64`) to **3.71x** (`V=2048`) net `prover_gas` once aligned slice verification replaces byte-by-byte decoding.
  - `isqrt_u128`: **2.05x–2.24x** net `prover_gas` (~216 net gas per root via `read_isqrt_u128`), though `hinted_isqrt_u128` still calls `u128::isqrt()` directly to avoid reserving fresh input-region memory for a ~480-gas operation.
- **SP1 input-region memory accounting:** SP1 v6's `HINT_READ` syscall requires fresh, uninitialized, 8-byte-aligned, doubleword-padded memory for STARK memory-init soundness. Every `read_*` call therefore consumes `(len / 8 + 1) * 8` bytes from SP1's dedicated reserved input region (default embedded allocator) or bump heap (`bump` feature) and cannot reuse buffers across calls.
- RISC Zero, OpenVM, and Jolt are not yet benchmarked.
