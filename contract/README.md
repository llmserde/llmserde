# Acceptance report 0.1

Package `0.1.0` uses the wire identifier `acceptance-report/0.1`. Validate stored
envelopes against this release’s schema before reading their fields. An earlier
private draft used the same identifier with a legacy selection policy. Archived
pre-release reports retain their original identifier and source revision.

- `acceptance-report.schema.json` describes accepted and rejected envelopes.
- `acceptance-cases.json` holds portable inputs and expected outcomes.
- `expected-envelopes.json` holds complete, independently specified reference
  reports, including unknowns and checks not run.

The default refuses ambiguity, checks duplicate keys and interoperable numbers
before conversion, and reports selected UTF-8 ranges and observed pipeline
stages. The [normative clauses](../docs/rfcs/0004-acceptance-report.md) define
candidate discovery and the limits of numeric and transformation evidence.

Core, Python and Node tests compare complete envelopes and validate the schema.
The schema enforces cross-field relationships it can express. Rust consumers
can additionally call `validate_acceptance_envelope_consistency` to check
ordered spans and the same semantic relationships, optionally against the
original input's UTF-8 byte length. Structural validity, internal consistency,
and trustworthy evidence that checks ran are three separate questions; neither
validator establishes the third.
After rebuilding the CLI/addon and installing the matching wheel, run
`scripts/verify-acceptance-parity.py` with that Python interpreter and Node on
PATH. Do not regenerate expected envelopes from actual output to make tests
pass: change the contract and independently review each expected observation.

Provider transcript conformance is separate. Selected-field assertions do not
prove preservation. Neither do these parser fixtures establish custom decoder
coercions, exact decimal preservation, application authorization, or model intent.

## Use the standalone bundle

From a source checkout run the command below with an output path that does
not yet exist. It reads the named commit's Git objects. The protected core
release workflow prepares the same ZIP alongside its checksums.

```sh
python3 scripts/package-acceptance.py "$(git rev-parse HEAD)" /tmp/llmserde-acceptance-report-0.1.zip
```

Extract the ZIP in a fresh directory. It includes RFC 0004 and both project
licenses. Read `SOURCE.json` for the full source commit and contract identity.
From the extraction root run:

```sh
sha256sum -c SHA256SUMS
python3 contract/inspect_envelopes.py
python3 contract/inspect_envelopes.py --compare clean /path/to/your-envelope.json
```

The first Python command lists the expectations. The second compares the
complete JSON record with the expectation for one case and its declared policy.
It exits nonzero on a difference. For example, `incomplete` and `repair` use
the same input bytes. The default policy rejects them and explicit repair
yields a recovered value. Each result has its own reference.

A copied expectation also matches. To establish that a particular parser ran
the recorded checks, retain separate evidence of the execution. The ZIP’s
checksums identify the distributed files. Its release provenance concerns who
produced that distribution. Both reader commands work offline with Python’s
standard library.
