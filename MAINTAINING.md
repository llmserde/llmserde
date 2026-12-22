# Maintaining LLMSerde

[Contributor setup](CONTRIBUTING.md) · [Governance](GOVERNANCE.md) · [Compatibility](COMPATIBILITY_POLICY.md) · [Security](SECURITY.md)

## Reviewing a change

- Start with a failing input and a nearby example that should succeed.
  Record where the expectation came from. For provider payloads, use an
  upstream specification or a redacted capture. A round trip through the
  same encoder and decoder can reproduce the same mistake on both sides.
- Check time and allocation growth at the input limits. Keep the CLI and
  bindings on the core parser so they do not bypass those limits.
- Keep approximations opt-in and observable in the result. Add a case with
  the option disabled. Check both the value and the report.
- Run `cargo test --test chaos_corpus_tests` for historical regressions.
  See [the test setup](docs/CONTRIBUTING-SETUP.md) for feature combinations.

## What each crate owns

| Component | Responsibility |
| --- | --- |
| [llmserde](README.md) | JSON parsing, acceptance reports and SSE event assembly |
| [llmserde-typed](https://github.com/llmserde/llmserde-typed) | Convenience functions and per-type configuration |
| [llmserde-jsonschema](https://github.com/llmserde/llmserde-jsonschema) | Schema generation, projection for providers and GBNF |
| [llmserde-providers](https://github.com/llmserde/llmserde-providers) | Chat types, adapters and provider-specific stream decoding |
| [llmserde-client](https://github.com/llmserde/llmserde-client) | HTTP, authentication headers and SSE transport |
| [llmserde-cli](https://github.com/llmserde/llmserde-cli) | Local shell commands and model calls through the client |
| [llmserde-bindings](https://github.com/llmserde/llmserde-bindings) | Python and Node bindings and runtime decoders |

Keep HTTP dependencies in the client. The CLI uses the core directly for
offline parsing. Applications own conversation state, retries and tool execution.

## Release

Check [the release inputs](release/README.md) and [release record](docs/LAUNCH.md).
Use the matching version tag in each repository. The Rust publication order
follows the dependencies.

1. Publish `llmserde-jsonschema`, then `llmserde-providers`, then `llmserde`.
   The providers crate has a versionless dev-dependency on the core. Cargo omits
   it when packaging, which avoids a publication cycle.
2. Publish `llmserde-typed` and `llmserde-client` after the core. The CLI needs
   the client first. The [bindings](https://github.com/llmserde/llmserde-bindings/blob/main/MAINTAINING.md)
   have separate Python and npm packaging checks.
3. Inspect the packaged README, homepage, documentation link, repository and
   license. Install each candidate into a clean consumer and run the documented
   examples. Repeat against the registry after publication. A working local
   path dependency does not establish that a registry install will work.

## Scheduled jobs to watch

| Check | What to investigate |
| --- | --- |
| Daily [vendor canary](https://github.com/llmserde/llmserde-providers/blob/main/PROVIDER_MAINTENANCE.md) | Inspect the changed declaration and test a representative payload before concluding that decoding broke. |
| Weekly [registry consumer](.github/workflows/registry-consumer.yml) | Reproduce the failure in a fresh project using the published packages. |
| [Fuzzing in CI](.github/workflows/ci.yml) | Follow the private reporting process for suspected vulnerabilities. Use [the promotion script](scripts/promote-fuzz-crashes.py) to retain safe regression inputs. |
