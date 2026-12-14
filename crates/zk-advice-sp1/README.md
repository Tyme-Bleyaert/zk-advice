# `zk-advice-sp1`

Raw-byte hint adapter for SP1 v6.10 (`riscv64im-succinct-zkvm-elf`). It is kept
as a standalone package outside the root Cargo workspace so the `no_std` core
crate (`zk-advice-verify`) keeps its Rust 1.85 MSRV and zero default
dependencies.

## Hint ABI and failure semantics

- `read_*` checks the next frame length with `sp1_zkvm::syscalls::syscall_hint_len()`
  and delegates aligned, padded, fresh-memory buffer allocation to
  `sp1_zkvm::io::read_vec()`. `read_sort_indices` and `read_shortest_path`
  verify aligned `&[u32]`/`&[u64]` slices directly without byte-by-byte
  decoding, and `read_modinv_u256` uses SP1's `syscall_uint256_mul_with_carry`
  precompile on `target_os = "zkvm"`.
- `hinted_*` generates the witness inside `sp1_zkvm::lib::unconstrained!` and
  verifies it in constrained code (`hinted_isqrt_u128` calls `u128::isqrt()`
  directly; `hinted_sort_indices` slices the little-endian `u32` buffer directly
  without a second `4 * N` copy).
- Caller-owned `VerifyError::InvalidInput` errors return `Err(...)` without
  consuming a hint frame. Every prover-controlled length, codec, or verification
  failure halts the guest with SP1 exit code `3` (`sp1_zkvm::lib::invalid_hint!`).

## Guest integration tests and benchmarks

Requires the SP1 v6.10.0 toolchain (`sp1up -v v6.10.0`):

```bash
# Compile-check the adapter for target_os = "zkvm"
RUSTFLAGS='--cfg getrandom_backend="custom"' \
  cargo +succinct check --target riscv64im-succinct-zkvm-elf --all-features

# Build the real SP1 guest ELF and run end-to-end executor tests
cargo test --manifest-path host/Cargo.toml --test sp1_guest

# Run the cycle + prover_gas benchmark suite
cargo run --manifest-path host/Cargo.toml --bin bench
```

See [`../../docs/benchmarking.md`](../../docs/benchmarking.md) for measured
SP1 v6.10.0 cycle and `prover_gas` results.
