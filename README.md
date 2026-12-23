# Basan

**Basan** (from *basanite*, the dark touchstone used to test the purity of gold) is a **verified micro-module language that compiles to drop-in, zero-dependency Rust**.

Write small, bug-prone logic (pricing math, interval bounds, state machines, validators, collection transforms) with simple `requires` and `ensures` contracts. Basan automatically checks them with a **two-tier verification engine** — **Tier-1 Z3 SMT proofs** for pure scalar/struct/enum logic and **Tier-2 compiled shrinking property fuzzing** for loops, lists, strings, and maps — surfaces exact minimal counterexamples in `--json` and in your editor via `basan lsp`, and emits clean `pub` `.rs` modules you can commit straight into any existing Rust codebase.

No borrow-checker fighting, no proof scripts, no runtime dependencies, and no "rewrite your whole app" adoption cliff.

---

[Visit the Basan website](https://crz-dev.github.io/basan/) · [Website source and deployment](website/)

## Quick Example

```basan
// examples/verify/discount.bsn
fn apply_discount(price: int, pct: int) -> int
  requires price >= 0 && price <= 1000000000
  requires pct >= 0 && pct <= 100
  ensures result >= 0 && result <= price
{
  let cut = (price * pct) / 100;
  price - cut
}
```

Verify it with Z3:

```sh
$ basan verify examples/verify/discount.bsn
PROVED      apply_discount (5 obligation(s), 0 panics) [z3]
PROVED      prorate (4 obligation(s), 0 panics) [z3]
```

And emit a drop-in, zero-dependency Rust module (`basan emit` refuses to emit if any contract fails):

```sh
$ basan emit examples/verify/discount.bsn --out src/generated/discount.rs
```

```rust
/// Verified by Basan [z3]: 5 obligation(s) proved, 0 panics.
/// - `requires ((price >= 0) && (price <= 1000000000))`
/// - `requires ((pct >= 0) && (pct <= 100))`
/// - `ensures ((result >= 0) && (result <= price))`
pub fn apply_discount(mut price: i64, mut pct: i64) -> i64 {
    debug_assert!(((price >= 0) && (price <= 1000000000)), "Basan precondition violated: ...");
    debug_assert!(((pct >= 0) && (pct <= 100)), "Basan precondition violated: ...");
    let mut cut: i64 = ((price * pct) / 100);
    return (price - cut);
}
```

---

## Catching Subtle Bugs Automatically

Basan checks **division/modulo by zero**, **`i64` arithmetic overflow** (including `i64::MIN / -1`), **index out-of-bounds**, **assertions**, and **`ensures` postconditions** — returning exact minimal counterexamples in both terminal and `--json` (for AI-agent repair loops) and live red squiggles in `basan lsp`.

```sh
$ basan verify examples/verify/buggy_demo.bsn
FALSIFIED   buggy_discount [z3]
  line 9:18  violated postcondition `(result >= 0)`
  counterexample: buggy_discount(price = 1000000, pct = 105)
  actual return:  -50000
FALSIFIED   buggy_div [z3]
  line 19:5  violated division by zero in `(a / b)`
  counterexample: buggy_div(a = 0, b = 0)
FALSIFIED   buggy_midpoint [z3]
  line 26:7  violated integer overflow in `(lo + hi)`
  counterexample: buggy_midpoint(lo = 4611686018427387904, hi = 4611686018427387904)
```

For functions with loops, lists, strings, or maps, `basan verify` seamlessly falls back to the **Tier-2 compiled shrinking property fuzzer** (`rustc -C overflow-checks=on`, hash-cached):

```sh
$ basan verify examples/verify/collections_fuzz.bsn
PROVED      clamp (1 obligation(s), 0 panics) [z3]
CHECKED     sum_positive (2000 cases, 0 panics) [fuzz]
CHECKED     normalize_tag (2000 cases, 0 panics) [fuzz]
CHECKED     count_keys (2000 cases, 0 panics) [fuzz]

$ basan verify examples/verify/buggy_collections.bsn
FALSIFIED   buggy_first [fuzz]
  line 5:1  violated index out of bounds: the len is 0 but the index is 0
  counterexample: buggy_first(xs = [])
FALSIFIED   buggy_sum_nonneg [fuzz]
  line 13:18  violated postcondition `(result >= 0)`
  counterexample: buggy_sum_nonneg(xs = [-1])
  actual return:  -1
```

---

## Usage

```sh
# Build / install (zero external Rust crate dependencies)
cargo build --release        # or: cargo install --path crates/basan-cli

# Verification & drop-in Rust export
basan verify prog.bsn                     # two-tier verification (Z3 + shrinking fuzzer)
basan verify prog.bsn --json              # machine-readable JSON for AI agent repair loops
basan verify prog.bsn --all               # also check uncontracted pure functions for panics
basan verify prog.bsn --cases 5000        # set Tier-2 fuzzer case count
basan emit prog.bsn --out src/pricing.rs  # verify & emit drop-in `pub` Rust module

# Development, testing & editor tooling
basan check prog.bsn --json               # fast front-end type check
basan run prog.bsn --json [-- args...]    # compile via rustc (hash-cached) and run
basan test prog.bsn                       # run `test_*` functions
basan fmt prog.bsn --write                # format source
basan ir prog.bsn                         # inspect canonical S-expression IR
basan rust prog.bsn                       # inspect generated Rust
basan build prog.bsn [--out DIR]          # emit a standalone Cargo crate
basan lsp                                 # Language Server Protocol (live Z3 diagnostics + hover)
```

**Requirements:** `rustc` on `PATH` (for `run`, `test`, and Tier-2 fuzzing) and `z3` on `PATH` or `BASAN_Z3` (for Tier-1 SMT proofs; installable via `winget install Microsoft.Z3`, `brew install z3`, or `apt install z3`).

---

## Repository Layout

```
crates/basan-core/    zero-dep lexer, parser, checker, IR, Z3 SMT verifier, Tier-2 shrinking fuzzer, Rust codegen, formatter
crates/basan-cli/     basan verify|emit|check|run|test|rust|ir|fmt|build|prompt|lsp
crates/basan-bench/   empirical LLM evaluation harness & task runner
examples/verify/      verified micro-modules & counterexample demos (.bsn)
examples/             runnable programs
docs/                 SPEC, RESULTS, COST-AUDIT, raw JSONL logs
```

Run the full test suite:

```sh
cargo test --workspace
```

MIT.
