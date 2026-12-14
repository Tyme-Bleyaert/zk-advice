# zk-advice

Soundness-checked, reusable **hint-and-verify** algorithms for Rust zkVMs. A
prover computes an expensive result outside the constrained guest; the guest
checks a compact certificate against the original public inputs.

> **Status:** early, unaudited software. The core is tested against adversarial
> cases and `num-bigint`/Bellman-Ford references, and the SP1 v6.10 adapter is
> validated by real `riscv64im-succinct-zkvm-elf` guest execution tests and
> measured in [`docs/benchmarking.md`](docs/benchmarking.md). It has not
> received an independent security audit.

## Architecture

The repository contains two crates:

- **`zk-advice-verify` (root crate):** backend-independent `#![no_std]` + `alloc`
  verifiers, fixed-width arithmetic, raw codecs, and untrusted witness
  generators. Zero default dependencies, Rust 1.85 MSRV.
- **`zk-advice-sp1` (`crates/zk-advice-sp1`):** standalone SP1 v6.10 raw-byte
  hint adapter using `sp1_zkvm::io::read_vec`, aligned slice verification, and
  SP1's `syscall_uint256_mul_with_carry` precompile, kept outside the root
  workspace so the core crate preserves its 1.85 MSRV and zero-dep lockfile.

The optional `hint-gen` modular-inverse generator uses fixed-width stack
arithmetic; `num-bigint` is only a development oracle. Sorting, integer square
root, and Dijkstra witness generation are always available. OpenVM/Jolt/RISC Zero
integrations can reuse the same raw formats with host-side hint providers.

## Included primitives

- **Canonical `sort_indices`:** verifies a permutation of `&[T]` (`T: Ord`) in
  one `O(N)` pass with constant auxiliary space. Strict `(value, original_index)`
  ordering makes equal-value results deterministic and, together with bounds
  checks and the exact length, proves index uniqueness without a bitset.
- **`isqrt_u128` / `isqrt_u256`:** proves `r² <= x < (r + 1)²`; overflow never
  turns a square into an accepted smaller value. `U256` roots are range-checked,
  squared once with a 128-by-128-bit product, and checked against the successor
  using `(r + 1)² = r² + 2r + 1`. The `u128` generator uses `u128::isqrt`.
- **`modinv_u256`:** checks `a * inverse = quotient * modulus + 1` with full
  512-bit products. Non-invertibility accepts any certified common divisor
  greater than one but returns only the unit `Modinverse::NonInvertible`, so the
  chosen divisor cannot malleate guest output. This targets arbitrary runtime
  moduli, not fixed-modulus application-specific circuits.
- **`shortest_path`:** verifies CSR Dijkstra witnesses in `O(V + E)` using
  distances, parents, global parent-edge indices, and depths. Depths prevent
  zero-weight parent cycles; every edge is checked for a possible improvement.
  Raw verification borrows the encoded arrays and returns only canonical
  distances, not the prover-chosen shortest-path tree.

JSON/RLP byte-offset hints and first-occurrence substring proofs are
intentionally excluded: local delimiter checks are not sound for those claims.

## Local dependency

The crate is not yet published on crates.io. From a neighboring checkout:

```toml
[dependencies]
zk-advice-verify = { path = "../zk-advice" }
```

## Core example

```rust
use zk_advice_verify::{
    encode_sort_indices_hint, sort_indices, verify_sort_indices_bytes,
};

let values = [9, 2, 9, 1];
let witness = sort_indices(&values)?; // untrusted host/unconstrained work
let bytes = encode_sort_indices_hint(&witness);

// This is the constrained guest boundary. Malformed bytes return an error.
let sorted = verify_sort_indices_bytes(&values, &bytes)?;
assert_eq!(sorted, [3, 1, 0, 2]);
# Ok::<(), zk_advice_verify::VerifyError>(())
```

All decoders require exact consumption: truncation and trailing bytes are
rejected. See [`docs/hint-format.md`](docs/hint-format.md) for the raw layouts.

## Backend adapter status

An SP1 v6.10 raw-byte adapter lives under [`crates/zk-advice-sp1`](crates/zk-advice-sp1),
kept as a standalone package so `zk-advice-verify` preserves its Rust 1.85 MSRV
and zero default dependencies. Its guest integration suite
(`crates/zk-advice-sp1/host/tests/sp1_guest.rs`) compiles a real
`riscv64im-succinct-zkvm-elf` binary and verifies every `read_*` and `hinted_*`
function, exit-code-3 (`invalid_hint!`) halts on malformed/missing hints, and
catchable `InvalidInput` handling without stream desynchronization.

Measured SP1 v6.10.0 **net `prover_gas`** speedups (isolated from guest startup
and input setup, against realistic in-guest baselines; see
[`docs/benchmarking.md`](docs/benchmarking.md) for full tables):

- `isqrt_u256`: **20.0x–22.6x** (vs. shift-and-subtract direct baseline)
- `modinv_u256`: **11.6x–13.6x** (coprime) and **4.45x–4.92x** (non-coprime odd
  gcd) vs. division-free Binary Extended GCD, using SP1's
  `syscall_uint256_mul_with_carry` precompile
- `sort_indices` (`u64`): **2.77x** (`N=64`) to **4.92x** (`N=1024`) on random
  and duplicate-heavy slices, and **0.89x–0.92x** on reverse-sorted slices where
  `sort_unstable` runs in `O(N)`
- `shortest_path`: **2.85x** (`V=64`) to **3.71x** (`V=2048`) over CSR Dijkstra
  using aligned slice verification
- `isqrt_u128`: **2.05x–2.24x** via `read_isqrt_u128` (`hinted_isqrt_u128`
  remains direct `u128::isqrt()` to avoid fresh input-region allocation for a
  ~480-gas op)

No RISC Zero, OpenVM, or Jolt adapter is currently shipped. Backend integrations
must supply raw hints through their supported host or unconstrained execution
mechanisms and halt on every prover-controlled failure rather than exposing a
catchable error branch. The core MSRV is 1.85; the SP1 adapter MSRV is 1.91.1.

## Shortest-path domain and canonicality

`u64::MAX` is the `UNREACHABLE` sentinel. Only path totals strictly below
`u64::MAX` are representable. A checked sum that overflows or equals `u64::MAX`
is ignored, both by Dijkstra generation and by edge-relaxation verification.
Consequently, `distances[v] == UNREACHABLE` proves only that there is **no path
with total weight below `u64::MAX`**. It does not prove that `v` is absent from
the graph or unreachable by an arbitrary-weight path. Callers needing larger
distances must choose a wider witness format.

Only distances are uniquely determined by the graph and source. If the
structured `ShortestPathWitness` API is used directly, its parents, parent-edge
indices, and depths remain prover-chosen even after successful verification;
do not hash, commit, or branch on them as canonical outputs.

## Validation

```text
cargo test -p zk-advice-verify
cargo test --workspace --all-features
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo check -p zk-advice-verify --no-default-features --target wasm32-unknown-unknown
```

Tests include the original overflowing-`Option` square-root forge, duplicate
and out-of-range permutations, generic values, forged 512-bit inverse
identities, fixed-width division and carry boundaries, disconnected zero-weight
cycles, exact distance-sentinel boundaries, malformed streams, and randomized
differential checks. Accepted mutated/random hints are checked against the
reference result rather than discarded.

CI checks the core on stable Rust and Rust 1.85.0 (`cargo test`), checks the SP1
adapter on Rust 1.91.1, compiles `zk-advice-sp1` for `riscv64im-succinct-zkvm-elf`,
and runs the real SP1 v6.10.0 guest integration tests. Kani/Verus proofs and an
independent audit remain follow-up work.

## License

Apache-2.0. See [`LICENSE`](LICENSE).
