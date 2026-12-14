# Raw hint format, version 1

All integers are unsigned little-endian. There is no `bincode`, padding, or
self-describing header. `N` is the number of public values and `V` the number
of CSR vertices. Each convenience `verify_*_bytes` function consumes exactly
one complete buffer and rejects trailing bytes.

| Primitive | Layout | Exact size |
| --- | --- | --- |
| `sort_indices` | `N × u32` original indices | `4*N` bytes |
| `isqrt_u128` | one `u128` root | 16 bytes |
| `isqrt_u256` | one 32-byte `U256` root | 32 bytes |
| inverse `modinv_u256` | `u32 tag = 0`, `U256 inverse`, `U256 quotient` | 68 bytes |
| non-invertible `modinv_u256` | `u32 tag = 1`, `U256 common_divisor`, `U256 a_quotient`, `U256 modulus_quotient` | 100 bytes |
| `shortest_path` | `V × u64 distances`, then `V × u32 parents`, `V × u32 parent_edges`, `V × u32 depths` | `20*V` bytes |

`U256` is 32 little-endian bytes. In shortest-path witnesses, `u64::MAX` means
that no path with total weight strictly below `u64::MAX` is represented; it does
not prove graph-theoretic unreachability. `u32::MAX` is the
parent/parent-edge/depth sentinel. Parent edges are global indices into the
public CSR edge array, not row-local indices.

The non-invertible modular-inverse result deliberately omits the certified
common divisor, which is not necessarily the gcd and therefore is not canonical.
Shortest-path raw verification returns only distances. Parents, parent edges,
and depths are valid but prover-chosen witness data, not canonical outputs.

Formats are composable through `HintReader`/`HintWriter`: concatenated calls
read fields in the same order, and the final caller invokes `finish`. Size
calculations must use checked arithmetic. Changing a layout requires a new
format version rather than silently reinterpreting old witnesses.
