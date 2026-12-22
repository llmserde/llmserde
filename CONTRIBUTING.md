# Contributing

## Start with the smallest contribution

### Reproduce a parser decision

Try a small synthetic reply in the [browser parser](https://llmserde.org/#try).
[Open an issue](https://github.com/llmserde/llmserde/issues/new?template=bug.yml)
with the exact text, parser version, options, expected decision and observed
check or error code. If you used a decoder, include the target type. A second
input that changes just one thing helps isolate the behavior.

**Save test includes the raw reply.** Only share examples you created for
public use. [Report suspected vulnerabilities privately](SECURITY.md).

### Fix docs or contribute a provider case

Edit site pages in [llmserde.github.io](https://github.com/llmserde/llmserde.github.io).
The site renders documentation and RFCs from a pinned commit of this repository.

Author protocol cases in
[llmserde-providers/conformance](https://github.com/llmserde/llmserde-providers/tree/main/conformance).
The standalone conformance repository is a generated mirror. Run these offline
checks from the providers repository with Python.

```bash
python3 scripts/build-conformance-index.py --check
python3 conformance/examples/replay.py
python3 scripts/test_replay.py
```

For implementation work, start with the component's README and its declared
sibling dependencies. The full layout below is for coordinated Rust changes.

Maintainers listed in `.github/CODEOWNERS` review contributions. A useful first
PR fixes one documented mismatch or adds one independently specified fixture
with provenance and a failing/passing control. A contributor need not implement
a provider or operate a paid endpoint to contribute that evidence.

## The family layout

Each crate lives in its own repository under
[llmserde](https://github.com/llmserde), and they depend on each other
through sibling `path` dependencies. Clone them next to one another:

```bash
mkdir llmserde-family && cd llmserde-family
for repo in llmserde llmserde-providers llmserde-jsonschema \
            llmserde-typed llmserde-client llmserde-cli llmserde-bindings; do
  git clone "https://github.com/llmserde/$repo.git"
done
```

CI reproduces this layout by checking out the siblings alongside the repo under
test. A change spanning crates needs a PR per repository; link them to each
other in the descriptions.

## What CI enforces

For Rust changes, run the checks below from the core repository.

```bash
cargo test --all-features
cargo clippy --all-features --all-targets -- -D warnings
cargo fmt --all --check
cargo doc --no-deps --all-features
cargo build --all-features            # on the crate's MSRV toolchain
```

`llmserde` additionally must pass `cargo test --no-default-features --all-targets`.

When editing the Rust examples in the README, run
`python3 scripts/verify-readme-consumers.py --target-dir target/readme`.
It uses cached Cargo dependencies and local sibling sources.

## What we look for

**Tests must be able to fail for the right reason.** An earlier audit found the
suite green while real OpenAI, Gemini and Anthropic payloads were being rejected
or silently stripped, because the fixtures encoded the implementation's
assumptions instead of the vendors' contracts. Similarly, GBNF tests searched
for substrings and so passed against a grammar that could not parse anything.

Concretely:

- Vendor behaviour is proven with payloads copied from vendor documentation, in
  the providers repository's `tests/vendor_wire_contract_tests.rs` and the
  conformance corpus it feeds. Do not derive a fixture from what the code
  currently produces.
- Assert structural properties, not substring presence.
- A performance fix needs a test that pins the complexity class, not the
  wall-clock time.

**Untrusted input.** Model output and provider responses are attacker-
influenceable. New parsing paths need bounds, and anything reachable from a
parse must not panic. See `SECURITY.md` for the threat model.

**Approximations are explicit.** Anything that guesses is opt-in, defaults to
off, and is reported through the outcome type. Do not add silent recovery.

## Commit messages

Explain why the change is correct, not only what changed. If you are fixing a
defect, state how it manifested — a reproduction in the message is worth more
than a description.

## Licence

By contributing you agree that your contributions are dual-licensed under
MIT OR Apache-2.0, matching the project.
