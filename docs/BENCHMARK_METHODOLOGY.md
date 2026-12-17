# Benchmark methodology

Performance claims in this project are reproducible or they are not made.

## What is measured, and why

Two different things, which are easy to conflate:

**Complexity class.** Whether cost grows linearly with input. This is a
*correctness* property: two separate quadratic paths in this crate were denial
of service vectors at the default 2 MiB input cap — one took 17.2 s, the other
extrapolated to roughly 150 s. These are asserted in the test suite
(`property_tests.rs`, `extraction_semantics_tests.rs`) with deliberately loose
thresholds, because the assertion is about the growth curve, not wall-clock.

**Throughput.** How fast a given workload runs. Measured with criterion in
`benches/core_benchmarks.rs`. Useful for tracking regressions; not a claim
about anyone else's hardware.

## Running them

```bash
cargo bench                       # criterion, in benches/
cargo test --release property_    # complexity-class assertions
```

Criterion writes to `target/criterion/` and compares against the previous run on
the same machine.

## How the numbers in the changelog were produced

Every before/after figure quoted in a commit message or changelog entry was
measured the same way:

- release profile (`--release`), default features unless stated;
- the same machine for both sides of a comparison, in the same session;
- input constructed by the probe described alongside the figure, so it can be
  rebuilt;
- a warm-up run discarded before timing.

Example, the fenced-extraction fix: input is `"```json\n{\"a\":1\n"` repeated to
the stated size, timed around `parse_llm_json::<serde_json::Value>`. Before:
592 ms at 127 KiB. After: 230 µs. Both on the same machine, minutes apart.

## What these numbers are not

They are not a comparison against other libraries. Publishing one would require
running every candidate on identical inputs and hardware with a documented
harness, and being explicit about which cases each library is designed for.
That work has not been done, so no such claim is made.

They are also not a performance guarantee. They are evidence that a specific
defect was fixed and has not returned.

## Adding a benchmark

Prefer a complexity-class assertion in the test suite over a criterion
benchmark: it runs on every push, fails loudly, and expresses the property that
actually matters. Reach for criterion when you need to track a constant factor.
