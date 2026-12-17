# Assistant integration check

Run on AMD Ryzen 9 7900, rustc 1.98.1, cargo 1.98.1, Linux.

This page records a repeatable check on the integration documentation: build a
minimal integration using only
[`INTEGRATION-REFERENCE.md`](INTEGRATION-REFERENCE.md) and
[`GETTING_STARTED.md`](GETTING_STARTED.md), consulting no other source in this
repository or its siblings while writing the integration itself. It is a check
on the two documents, not a claim about model reliability. The procedure and
the result of the recorded run are both below, so the check can be repeated
against a later revision of either document.

## The task

Build a minimal Rust binary that:

- reads model text from stdin,
- parses it with an acceptance report,
- prints the accepted typed value or the rejection with its exact code and
  stage,
- refuses to print `DISPATCH` unless a `--completed` flag is given, so a
  syntactically complete accepted value with no completion evidence is still
  refused.

## What the docs were sufficient for

Both documents together were sufficient for the whole task. No API had to be
guessed and no source file had to be opened to write the binary:

- The dependency declaration (`llmserde-typed = { path = ... }`) came
  straight from `INTEGRATION-REFERENCE.md`'s crate table.
- The typed accepted path (`from_llm_with_report::<T>(raw, ParseConfig::new())`,
  reading `accepted.value` and `accepted.report.disposition`) came from
  `INTEGRATION-REFERENCE.md`'s "Accepted example" and matches
  `GETTING_STARTED.md`'s Rust example (`Answer`/`count`) in shape.
- The exact rejection fields (`rejection.error["code"]`,
  `rejection.error["stage"]`) came from `INTEGRATION-REFERENCE.md`'s
  "Explained rejection" section, which also documents the specific
  `ambiguous_candidates`/`selection` pair used in test input 3 below.
- The reason a `--completed` gate is needed at all — that parser acceptance
  is not completion evidence — came from `INTEGRATION-REFERENCE.md`'s
  "Refusing dispatch on incomplete generation" section. That section's own
  code example talks to `llmserde-providers`' `StreamAccumulator`/
  `FinishReason`, which a stdin-only tool has no real stream to produce; the
  `--completed` CLI flag stands in for that provider-layer evidence, as the
  task specifies, and is not an API the docs had to supply.

## Doc gaps found

None. No point in writing the binary required opening `src/lib.rs`,
`src/acceptance.rs`, `src/sanitize/*.rs`, `llmserde-typed/src/lib.rs`, or the
`mcp-host` recipe. No edit to `INTEGRATION-REFERENCE.md` was needed as a
result of the run.

One near-gap is worth flagging: `GETTING_STARTED.md` alone documents the
Python/TypeScript/CLI surfaces and a `count`-typed example, not the
`ambiguous_candidates`/`selection` rejection pair or the completion-evidence
caveat. An integrator with only `GETTING_STARTED.md` and no
`INTEGRATION-REFERENCE.md` would have had to read `src/acceptance.rs` to get
the exact rejection code, or guess. Closing that gap is what
`INTEGRATION-REFERENCE.md` exists for, and the run confirms it does.

## The binary

A standalone crate outside this repository, not committed here, with a path
dependency on `llmserde-typed` only:

```rust
use llmserde_typed::{from_llm_with_report, ParseConfig};
use serde::{Deserialize, Serialize};
use std::io::Read;

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct ToolCall {
    tool: String,
    args: Vec<String>,
}

fn main() {
    let completed = std::env::args().any(|a| a == "--completed");
    let mut raw = String::new();
    std::io::stdin().read_to_string(&mut raw).expect("read stdin");

    match from_llm_with_report::<ToolCall>(&raw, ParseConfig::new()) {
        Ok(accepted) => {
            println!(
                "ACCEPTED value={} disposition={}",
                serde_json::to_string(&accepted.value).unwrap(),
                accepted.report.disposition,
            );
            if completed {
                println!("DISPATCH");
            } else {
                println!(
                    "NO DISPATCH: parser acceptance is not completion evidence \
                     (pass --completed to supply it)"
                );
            }
        }
        Err(rejection) => {
            println!(
                "REJECTED code={} stage={}",
                rejection.error["code"], rejection.error["stage"],
            );
            println!("NO DISPATCH: rejected input has no executable value");
            std::process::exit(1);
        }
    }
}
```

It built against the sibling path crates (`llmserde`, `llmserde-typed`
resolved transitively) with `cargo build` and no warnings beyond the ordinary
unused-field lint, which does not affect behavior.

## The three inputs, exact outputs, exit codes

**1. Valid, `--completed`:**

Input: `{"tool":"read_file","args":["Cargo.toml"]}`

```
ACCEPTED value={"tool":"read_file","args":["Cargo.toml"]} disposition=accepted
DISPATCH
```

Exit code: 0.

**2. Trailing-comma prose, no `--completed`:**

Input:
````
Sure, here you go:
```json
{"tool":"read_file","args":["Cargo.toml",],}
```
````

```
ACCEPTED value={"tool":"read_file","args":["Cargo.toml"]} disposition=accepted
NO DISPATCH: parser acceptance is not completion evidence (pass --completed to supply it)
```

Exit code: 0. This is the case the check exists for: the value is
syntactically complete and structurally accepted, and dispatch is still
refused because no completion evidence was supplied.

**3. Two candidates:**

Input: `{"tool":"a","args":[]} {"tool":"b","args":[]}`

```
REJECTED code="ambiguous_candidates" stage="selection"
NO DISPATCH: rejected input has no executable value
```

Exit code: 1.

## Verdict

Both documents, used together and without reading source, were sufficient to
build a correct integration, including the one behavior (refusing dispatch on
a syntactically complete but completion-unverified value) that is easy to get
wrong. No fix to `INTEGRATION-REFERENCE.md` was required by the run.
