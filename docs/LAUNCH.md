# Launch readiness

**The five Rust libraries and CLI are on crates.io at 0.1.0.** [Try the Rust quickstart](GETTING_STARTED.md)
or use the [source setup](CONTRIBUTING-SETUP.md). The [signed APT archive](https://llmserde.org/apt/)
serves the CLI for amd64 Debian and Ubuntu. [LLMSerde 0.1.0 for Python is on PyPI](https://pypi.org/project/llmserde/0.1.0/).
[`llmserde@0.1.0` is on npm](https://www.npmjs.com/package/llmserde/v/0.1.0).
[Build the Node.js addon from source](GETTING_STARTED.md#typescript-infer-from-runtime-validation) for Windows x64. An install test does not certify a
live provider deployment.

For general questions, write to [hello@llmserde.org](mailto:hello@llmserde.org).
For confidential vulnerability reports, use [security@llmserde.org](mailto:security@llmserde.org).
The project owner has confirmed both addresses are active.

The first release makes a small, testable promise: turn supplied model output
into the application's types, with explicit parsing policy and inspectable
decisions. Provider conversion and HTTP transport are optional layers; they
do not own the application's original schema or acceptance rules. The three
priority wire surfaces have their own verification gates. A website or a passing
fixture suite alone does not establish production readiness.

Reproduce the evidence behind that promise with [REPRODUCE.md](REPRODUCE.md).
The verification that the source passes its own checks is in
[ACCEPTANCE-VERIFICATION.md](ACCEPTANCE-VERIFICATION.md), and what each piece of
evidence does and does not establish is indexed in
[PUBLIC-EVIDENCE.md](PUBLIC-EVIDENCE.md).

## Release identity

Tag `v0.1.0` identifies the six Rust packages, Python wheels and seven
published native npm packages. The main npm package uses the separate
`npm-root-0.1.0` tag in the bindings repository. All use version `0.1.0`. The wire identifier is `acceptance-report/0.1`.
Published dependencies between family crates select exactly `=0.1.0`.
The provider corpus retains its own format version, `v1`.
The eight repositories are `llmserde`, `llmserde-providers`, `llmserde-client`,
`llmserde-jsonschema`, `llmserde-typed`, `llmserde-cli`, `llmserde-bindings` and
`llmserde-conformance`.

Each implementation repository's `release/manifest.json` pins its sibling inputs. Core's
manifest pins providers and jsonschema. At release time the workflow records
the actual tagged source commit and dependency commits in
`release-resolved.json`. Those two files identify a package release.
The dated checks below refer to the development revisions they exercised.
The public repositories begin with new source snapshots. Earlier revision and
run identifiers are historical references outside this public Git history.

A pinned revision identifies the source a release is built from. It is not by
itself evidence that the corresponding package was published, installed from a
registry, or executed on any platform.

The 3 October bindings rehearsal built eight Node and five Python targets at
`841b0bd3522e810434ee9fb59e77bf8753430047`. It installed archives on Linux,
macOS and Windows smoke hosts. Gate 1.3 below records the December rehearsal
on the tagged source. The October run was `37112134938`.

## Product requirements

| Requirement | Acceptance evidence |
|---|---|
| Predictable parsing | Hostile-input regressions, bounded allocations, opt-in and reported repair |
| Faithful provider conversion | Vendor-derived fixtures assert text, reasoning, tool identity, arguments and retained metadata |
| Complete execution path | Real loopback HTTP tests for client and CLI, including native Responses events |
| Explicit failure | HTTP status/retry data retained; incomplete provider streams fail; oversized bodies/events fail |
| Small dependency surface | Core and adapters have no HTTP dependencies; provider features compile independently |
| Fresh installation | Published artifacts install in an empty consumer project without sibling paths |
| Auditable support | Per-surface support policy, fixture sources, limits and extension criteria |
| Public reference | Readable RFCs, getting started, source links and release status at llmserde.org |

## Initial provider scope

OpenAI Chat Completions, OpenAI Responses and Anthropic Messages are the release
priorities. Existing optional adapters remain available. Their existence is not
an assertion that every deployment or feature has been verified. See the
[support policy](SUPPORT.md) for the evidence and expansion sequence.

The Rust libraries and CLI are the initial adoption path. Python and Node expose
core parsing; they are not claimed to expose the Rust client's provider APIs.
Bindings ship only after their wheel/npm-platform install gates pass.

## Release gates

The 26 November packaged-source rehearsal used core `3638e9574c4d` and the
manifest-selected inputs of each component. The provider test harness has its
own development-only core pin. The 29 November follow-up checked hosted CI,
bindings packaging, the vendor canary and registry metadata. Each run identifies
its source. Later documentation commits have separate identities.
[Current core manifest](../release/manifest.json) · [Current provider manifest](https://github.com/llmserde/llmserde-providers/blob/main/release/manifest.json)

Run the phases in order on the revisions proposed for release. Record a run
URL, artifact hash or dated observation for each gate. PASS and FAIL describe
executed checks, BLOCKED identifies a missing prerequisite, NOT_RUN identifies
an outstanding check, and N/A requires a reason. Keep the corresponding logs and package checksums with each run.

npm provenance and npm trusted publishing are not available from private
repositories, and the bindings release workflow refuses to run while its source
is private. Public source therefore precedes package publication. Do not remove
that guard to change the order.

### Phase 1 — source qualification and owner configuration

| Gate | Requirement | Latest evidence | Remaining action |
|---|---|---|---|
| 1.1 | Rust fmt, tests, strict Clippy, docs and MSRV 1.88 | Public source CI passed. The six locked archives reproduced byte for byte and passed 969 tests, with two ignored documentation examples. The 1.88 checks passed. | Repeat on changed release inputs. |
| 1.2 | Hosted CI on each source revision | PASS for all seven inputs linked below. | Follow release verification separately. |
| 1.3 | Bindings suites, recipes and packaging rehearsal | The GitHub rehearsal passed all 22 jobs. It built eight Node targets and five wheels. Installed archives passed the 18-envelope check on Linux x64, Windows x64 and macOS arm64 with Node 24 and Python 3.10 and 3.13. | Check registry installs separately. |
| 1.4 | Review vendor drift and regenerate the corpus | PASS on 17 December 2026. The [contract check](https://github.com/llmserde/llmserde-providers/blob/main/scripts/check-vendor-contracts.py) reported no differences in its tracked fields or SDK declarations. The [generated corpus](https://github.com/llmserde/llmserde-conformance/blob/973514886744298d9b6a9f57c8152db7556fb53b/SOURCE.json) identifies the release source. | Check deployment behavior separately. |
| 1.5 | Confirm account access for each registry | Rust packages and Python wheels are published. Seven native npm packages are public. | The main npm package is public. Windows x64 remains a source build. |
| 1.6 | Downstream manifests select the reviewed upstream commits | The release manifests pin CLI and bindings to the launch core. | Reconcile manifests and qualify again if the release graph changes. |

## Package verification for 0.1.0

The table links the GitHub CI run for each release input. All six Rust registry downloads matched the archive digests recorded before upload. The original tag workflows for the five Rust libraries failed when Cargo treated the extraction directory as part of the source workspace. The CLI tag passed its build and verification steps and stopped at deployment review.

We kept all six tags unchanged. Each **archive check** below downloaded the published crate, matched its checksum and source revision, then built and tested it in an isolated directory. All six checks passed.

| Package | Source CI | Registry |
|---|---|---|
| llmserde-jsonschema | [5414f2d](https://github.com/llmserde/llmserde-jsonschema/actions/runs/50176998175) | [crates.io 0.1.0](https://crates.io/crates/llmserde-jsonschema/0.1.0) · [archive check](https://github.com/llmserde/llmserde-jsonschema/actions/runs/50178900260) |
| llmserde-providers | [9a772fe](https://github.com/llmserde/llmserde-providers/actions/runs/50177001976) | [crates.io 0.1.0](https://crates.io/crates/llmserde-providers/0.1.0) · [archive check](https://github.com/llmserde/llmserde-providers/actions/runs/50178904774) |
| llmserde | [46c2d8d](https://github.com/llmserde/llmserde/actions/runs/50177009875) | [crates.io 0.1.0](https://crates.io/crates/llmserde/0.1.0) · [archive check](https://github.com/llmserde/llmserde/actions/runs/50178910518) |
| llmserde-typed | [3ba99f6](https://github.com/llmserde/llmserde-typed/actions/runs/50177011113) | [crates.io 0.1.0](https://crates.io/crates/llmserde-typed/0.1.0) · [archive check](https://github.com/llmserde/llmserde-typed/actions/runs/50178915634) |
| llmserde-client | [8b93612](https://github.com/llmserde/llmserde-client/actions/runs/50177014707) | [crates.io 0.1.0](https://crates.io/crates/llmserde-client/0.1.0) · [archive check](https://github.com/llmserde/llmserde-client/actions/runs/50178920483) |
| llmserde-cli | [69ae540](https://github.com/llmserde/llmserde-cli/actions/runs/50177020262) | [crates.io 0.1.0](https://crates.io/crates/llmserde-cli/0.1.0) · [archive check](https://github.com/llmserde/llmserde-cli/actions/runs/50179959845) |
| llmserde-bindings | [d912933](https://github.com/llmserde/llmserde-bindings/actions/runs/50180805634) | [PyPI 0.1.0](https://pypi.org/project/llmserde/0.1.0/) · [wheel upload](https://github.com/llmserde/llmserde-bindings/actions/runs/50248953717) · [installation checks](https://github.com/llmserde/llmserde-bindings/actions/runs/50251596816) · [npm 0.1.0](https://www.npmjs.com/package/llmserde/v/0.1.0) · [Node archive checks](https://github.com/llmserde/llmserde-bindings/actions/runs/50256460451) |

The [Python quickstart](GETTING_STARTED.md#python-compose-a-runtime-decoder) uses
the published wheels for CPython 3.10 or newer. PyPI lists Linux x86_64 and
aarch64, macOS x86_64 and arm64, and Windows x64 wheels.

The original post-upload check expected the value-only parser to accept
`2^64 − 1`. The default policy rejects that value with `unsafe_integer`.
We corrected the check to cover acceptance at `2^53 − 1` and rejection at
`2^53` and `2^64 − 1`. The [repeat checks](https://github.com/llmserde/llmserde-bindings/actions/runs/50251596816) installed the original
PyPI wheels by SHA-256. No wheel or release tag changed.

The [main npm package source](https://github.com/llmserde/llmserde-bindings/tree/92d5ffbc2225a943ede0ce7d9c1c37354df7b8e3) targets
Linux x64 and ARM64 with glibc or musl, macOS x64 and ARM64, and Windows ARM64. npm blocked
publication of `llmserde-win32-x64-msvc`. Windows x64 is deferred for npm.
Use the [Node.js source build](GETTING_STARTED.md#typescript-infer-from-runtime-validation) on that platform.

The [`npm-root-0.1.0` workflow](https://github.com/llmserde/llmserde-bindings/actions/runs/50256460451) installed the local main
archive on Linux x64, macOS ARM64 and Windows ARM64 with Node 24. npm selected
and downloaded the native dependency on each host. All three checks passed
before the workflow signed the archive. A separate install from the public npm registry on Linux x64 matched all 18 reference envelopes.

The provider reference decoder reported **27 pass and
3 unsupported** across its 30 fixtures. The separate nine-case MCP boundary
replay reported 3 pass and 6 unsupported without its optional Python schema
validator. The Rust MCP host recipe passed 33 offline tests.
[Replay instructions](REPRODUCE.md) · [Reviewed vendor dispositions](https://github.com/llmserde/llmserde-providers/blob/main/PROVIDER_MAINTENANCE.md)

### Phase 2 — public source checks

| Gate | Requirement | Status |
|---|---|---|
| 2.1 | Check the exposed source and history of every implementation repository and the site | Public source snapshots. Review each final commit before tagging. |
| 2.2 | Verify anonymous access to every pinned sibling and rerun hosted CI with the default job token | PASS on 17 December 2026. Anonymous clones of the eight source repositories and the website contained all 17 pinned dependency references. The public CI runs above use the default job token. |
| 2.3 | Confirm branch protection and confidential vulnerability reporting | PASS. The eight source repositories, the website and the APT archive block deletion and force pushes on their main branches. Private vulnerability reporting is enabled and the security email is active. |
| 2.4 | Verify the seven release environments | Each requires a reviewer, permits only v* tags and disallows administrator bypass. Registry access and the conformance mirror have separate checks. |

### Phase 3 — publication from verified source

| Gate | Requirement | Latest evidence |
|---|---|---|
| 3.1 | Check registry state before publication | All sixteen names returned 404 before initial publication, with working controls. Check each name again before upload. |
| 3.2 | First publication of new names | The owner publishes Rust packages after checking the archives. The tag workflows for 0.1.0 verify existing bytes and never re-upload them. |
| 3.3 | Publish in dependency order | All six Rust crates, the amd64 Debian package and five Python wheels are published. The main npm package and seven native packages are published. |
| 3.4 | Conformance distribution | The [mirror](https://github.com/llmserde/llmserde-conformance/tree/973514886744298d9b6a9f57c8152db7556fb53b) matches the unpacked corpus. Two local builds produced SHA-256 `783254c6e3489c4a864ec6da51318795725d445ed48a9b7efad5b95b7cf79605`. The downloaded release archive matched the [tagged mirror](https://github.com/llmserde/llmserde-conformance/tree/973514886744298d9b6a9f57c8152db7556fb53b) after extraction. |

### Phase 4 — anonymous verification

| Gate | Requirement | Status |
|---|---|---|
| 4.1 | Fresh consumers without sibling paths or credentials | All five libraries installed from crates.io on Linux x86_64. The 35 feature profiles passed. Core and typed matched 18 reference envelopes each on Rust 1.88 and stable. The default CLI passed 57 offline or loopback checks. The parsing-only CLI passed 11. On a clean Debian 12 amd64 system, apt-get and aptitude each installed and removed the CLI twice from the signed repository. The downloaded package matched the release checksum and the installed CLI passed all 57 checks. Fresh [PyPI installs](https://github.com/llmserde/llmserde-bindings/actions/runs/50251596816) passed on Linux, macOS and Windows with Python 3.10 and 3.13. A fresh npm install on Linux x64 matched all 18 reference envelopes. |
| 4.2 | Site served over HTTPS at llmserde.org; navigation, RFC, source and install links work anonymously | PASS on 17 December 2026 for the [public site export](https://github.com/llmserde/llmserde.github.io/tree/b4e9355058e85a33273dc6288177420ea9ecb8d4). All 29 pages matched the export. We checked 1,115 internal links and 145 distinct project links, including pinned source files. Registry installs remain separate under 4.1. |
| 4.3 | Confirm general and confidential mail delivery and check the advisory route from outside the organization | The owner confirms that `hello@llmserde.org` and `security@llmserde.org` are active. An external advisory test remains unverified. |
| 4.4 | Opt-in live request and stream per priority surface, with date, model, protocol and sanitized provenance | NOT_RUN |

### Phase 5 — announcement

Announce package availability only after phases 1–4 pass for the published versions. Wording follows
verified results, including stated limitations.

### Partial publication

If publication stops part-way: pause any announcement; list which immutable
versions exist on which registries; keep the run logs, artifacts and
`release-resolved.json`; and propose either a reviewed follow-up version or an
owner-authorized registry action (yank/deprecate). Never move or recreate a
tag, and never re-upload a version.

Loopback tests claim no live provider verification, and a successful HTTP
response is not evidence that a deployment honours a guarantee.

The 29 November candidate selected providers `3e5c6077033f` and packaged core `31b925c8c95c`. For the public snapshot, use the [current release manifest](../release/manifest.json) and [compatibility board](PROVIDER-COMPATIBILITY.md).

## After 0.1.0

Stabilize public API names from actual consumers before a stable version. Add
compatibility evidence in the order documented in SUPPORT.md. Track regressions,
provider drift and fresh-install failures continuously. Do not expand into
agents, orchestration, model routing or automatic retries to increase the
launch feature list.

Additional language bindings are a community design question, not a missing
0.1.0 requirement. [RFC 0006](rfcs/0006-typed-admission-across-languages.md)
proposes reusing the Rust core through a C ABI; Zig/C++, other target languages,
packaging and maintenance ownership remain open for review. Launch the bounded
existing surfaces, collect real integration needs, and choose the next surface
with contributors. No parser rewrite or cross-language speed claim follows.
