# Launch readiness

**The source is public. Packages for 0.1.0 are unpublished.** Use the
[source setup](CONTRIBUTING-SETUP.md) to build locally. Registry installation,
public CI on the selected commits and live checks on the priority provider
surfaces have separate gates below.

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

The planned package release tag is `v0.1.0`. The six Rust packages, Python distribution and nine
npm packages use `0.1.0`. The wire identifier is `acceptance-report/0.1`.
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
macOS and Windows smoke hosts. Gate 1.3 below records the later rehearsal
on the November bindings candidate. The October run was `37112134938`.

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
| 1.1 | Rust fmt, tests, strict Clippy, docs and MSRV 1.88 on the manifest-selected graphs | The 12 December graph at core `3fa8265f0f76` passed locally. All six crates passed formatting, all-feature tests, strict Clippy, warning-denied docs and the 1.88 check. Cargo reported 31 ignored in providers: 29 opt-in deployment tests and two documentation examples. The separate Linux packaged-source rehearsal completed all 57 steps. | Repeat on changed package inputs. |
| 1.2 | Hosted CI completes all substantive jobs on the candidate commits | PASS on 17 December 2026 for the seven public source snapshots linked below. | Check the exact release commits again before tagging. |
| 1.3 | Bindings suites, recipes and packaging rehearsal on installed artifacts | The previous candidate passed at bindings `933ab37ef20b`. The November rehearsal `46316906592` passed all 24 jobs. It built eight Node targets and five wheels. Nine installed-archive jobs each matched 18 reference envelopes across Linux x64, macOS arm64 and Windows x64. An earlier November rehearsal ran as `46311732707`. | Repeat the hosted matrix on the public revisions. Public registry installs belong to gate 4.1. |
| 1.4 | Review vendor drift with regressions and regenerate the provider mirror | PASS on 12 December. The local [upstream comparison](https://github.com/llmserde/llmserde-providers/blob/main/scripts/check-vendor-contracts.py) reported no remaining differences after review. See the [current mirror record](https://github.com/llmserde/llmserde-conformance/blob/main/SOURCE.json) for the provider revision and fixture index digest. The [board](PROVIDER-COMPATIBILITY.md) records replay limits for signed turns, native tool IDs and opaque fields. | Continue scheduled checks. Review behavior separately from declaration changes. |
| 1.5 | Confirm crates.io, PyPI and npm publishers and first-publication route | BLOCKED pending owner verification. | Configure publishers and decide the bootstrap route. |
| 1.6 | Downstream manifests select the reviewed upstream commits | The release manifests pin CLI and bindings to the launch core. | Reconcile manifests and qualify again if the release graph changes. |

The seven initial public CI runs completed 43 jobs on 17 December 2026.
The following links identify the revisions and the checks GitHub ran.

- [Core at 7b8dbdc](https://github.com/llmserde/llmserde/actions/runs/50170326534)
- [Provider adapters at a37bddb](https://github.com/llmserde/llmserde-providers/actions/runs/50170327151)
- [JSON Schema at f47938d](https://github.com/llmserde/llmserde-jsonschema/actions/runs/50170052430)
- [Typed API at 3901f6f](https://github.com/llmserde/llmserde-typed/actions/runs/50170329642)
- [Client at c5b00c8](https://github.com/llmserde/llmserde-client/actions/runs/50170331789)
- [CLI at 07d1e97](https://github.com/llmserde/llmserde-cli/actions/runs/50170335056)
- [Python and Node bindings at 5da9763](https://github.com/llmserde/llmserde-bindings/actions/runs/50170332371)

The provider reference decoder reported **27 pass and
3 unsupported** across its 30 fixtures. The separate nine-case MCP boundary
replay reported 3 pass and 6 unsupported without its optional Python schema
validator. The Rust MCP host recipe passed 33 offline tests.
[Replay instructions](REPRODUCE.md) · [Reviewed vendor dispositions](https://github.com/llmserde/llmserde-providers/blob/main/PROVIDER_MAINTENANCE.md)

### Phase 2 — public source checks

| Gate | Requirement | Status |
|---|---|---|
| 2.1 | Check the exposed source and history of every implementation repository and the site | Public source snapshots. Review each final commit before tagging. |
| 2.2 | Verify anonymous access to every pinned sibling and rerun hosted CI with the default job token | PASS on 17 December 2026. Anonymous clones of all nine public repositories contained all 17 pinned dependency references. The public CI runs above use the default job token. |
| 2.3 | Confirm branch protection and confidential vulnerability reporting | Security email is active. Check repository protections separately. |
| 2.4 | Configure each publishing repository’s protected `release` environment with a required reviewer, deployments limited to `v*` tags, no administrator bypass and only the required publishing credentials | Pending owner verification. |

### Phase 3 — publication from verified source

| Gate | Requirement | Latest evidence |
|---|---|---|
| 3.1 | Check registry state before publication to prevent overwrites | On 29 November anonymous metadata requests returned HTTP 404 for the six crate names, the PyPI name and all nine npm names. Known-package controls returned 200 at each registry. Repeat immediately before publication. |
| 3.2 | First-publication bootstrap for names that do not exist yet (crates.io trusted publishing applies only after a first release) | BLOCKED: owner decision |
| 3.3 | Tag `v0.1.0` and publish in dependency order derived from manifests: jsonschema → providers → core → typed → client → CLI → bindings. Each release verifies the packaged artifact before upload | NOT_RUN |
| 3.4 | Conformance distribution: providers release asset, SHA-256, mirror commit and immutable tag | NOT_RUN |

### Phase 4 — anonymous verification

| Gate | Requirement | Status |
|---|---|---|
| 4.1 | Fresh registry consumers for Rust feature sets, Python wheels and Node root/platform packages on each promised platform, without sibling paths or credentials | NOT_RUN. The November consumers installed local files. |
| 4.2 | Site served over HTTPS at llmserde.org; navigation, RFC, source and install links work anonymously | PASS on 17 December 2026 for the [public site export](https://github.com/llmserde/llmserde.github.io/tree/8b12a9cb68f67186fa4d080ced3327d2dcdc895b). All 29 pages matched the export. We checked internal links and 135 distinct project links, including pinned source files. Registry installs remain separate under 4.1. |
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
