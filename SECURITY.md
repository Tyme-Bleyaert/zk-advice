# Security model

The security property is **soundness against a malicious prover**: no supplied
hint may make a verifier accept a false statement about the public inputs.
Witness generators, host adapters, byte streams, array entries, and arithmetic
quotients are untrusted. Values, graph topology, source vertex, and modulus
passed by the guest are public inputs and must themselves be constrained by the
calling application.

## Core invariants and canonical outputs

- Sorting requires exact length, in-bounds indices, and strict canonical
  `(value, index)` ordering. Those conditions imply index uniqueness by
  transitivity and the pigeonhole principle, so no bitset is needed. **Soundness
  precondition:** `T: Ord` must implement a lawful transitive total order; a
  broken `Ord` implementation could otherwise admit duplicate or dropped
  elements.
- Square roots require both neighboring square bounds. Overflow rejects a
  `u128` root square; `U256` roots are restricted to 128 bits and squared into
  256 bits without truncation.
- Inverse certificates use an exact 512-bit integer identity, not
  `a * inverse mod m` with truncated operands. Non-invertibility requires an
  exactly certified common divisor greater than one. The verified result does
  not expose that divisor: different valid divisors all produce the same
  `Modinverse::NonInvertible` value.
- Shortest paths require attainable parent edges, exact checked distance and
  depth relations, and relaxation of every representable edge. Depth makes a
  parent cycle impossible without walking chains.
- Only shortest-path **distances** are canonical. Parents, parent-edge indices,
  and depths in `ShortestPathWitness` are prover-chosen even after verification;
  equal-cost paths and zero-weight edges permit multiple valid trees. Raw byte
  verification returns only distances. Applications must not hash, commit, or
  branch on a structured witness's parent tree as though it were unique.
- Composite raw hints have public-input-determined lengths and are fully
  consumed. Length and public-input checks occur before witness allocation.
  Shortest-path raw verification borrows the encoded witness arrays.

`UNREACHABLE == u64::MAX` means **no representable path**, not necessarily no
graph path. Only paths with total weight strictly less than `u64::MAX` are in
the distance domain. Therefore `distances[v] == UNREACHABLE` proves only that no
path to `v` has total weight below `u64::MAX`; a graph path whose weight equals
or exceeds that boundary may still exist. Applications needing graph
reachability or larger distances must use a different statement or wider
arithmetic.

## Backend failure semantics

The core returns `VerifyError` so each backend can enforce its own failure
policy. Integrations must distinguish caller-owned `InvalidInput` from every
prover-controlled length, codec, or verification failure. Bad prover data must
halt proof execution; it must never select a catchable guest branch or leave a
hint stream desynchronized for subsequent reads.

The SP1 v6.10 adapter under `crates/zk-advice-sp1` implements this policy via
`sp1_zkvm::lib::invalid_hint!` (exit code 3) and delegates hint reads to
`sp1_zkvm::io::read_vec` after checking frame lengths with
`sp1_zkvm::syscalls::syscall_hint_len`. Its ABI, stream handling, and exit code
3 behavior are tested on a real `riscv64im-succinct-zkvm-elf` guest binary in
`crates/zk-advice-sp1/host/tests/sp1_guest.rs`. No other backend adapter is
shipped yet.

The crate does not provide confidentiality, zero-knowledge, canonical JSON/RLP
parsing, or protection against a malicious **public input**. Arithmetic is not
promised to be constant-time; do not use these APIs to process secrets whose
timing must be hidden.

## Assurance status

Version 0.1 is unaudited. Property tests are not formal proofs. Kani has not
been run, and unbounded arithmetic/graph claims are not yet mechanically
verified. The SP1 v6.10 adapter's runtime ABI, exit-code-3 halts, and
performance have been validated by real `riscv64im-succinct-zkvm-elf` executor
tests and benchmarks (see `docs/benchmarking.md`); no other zkVM backend has
been validated yet.

Report vulnerabilities through the repository's GitHub Security Advisory flow
when available. Include the affected primitive, a minimal witness, expected
versus actual verification, and the commit hash; do not publish an exploit in a
regular issue first.
