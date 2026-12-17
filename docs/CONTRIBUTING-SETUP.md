# Contributor source setup

Use sibling checkouts to develop across repositories or build the CLI and
language bindings from source. For the Rust libraries, you can also
[install from crates.io](GETTING_STARTED.md#install).

## Build the family

Use Rust 1.88 or newer. Clone the repositories side by side so Cargo can
resolve the local path dependencies.

```bash
mkdir llmserde-family
cd llmserde-family
for repo in llmserde llmserde-providers llmserde-jsonschema llmserde-typed llmserde-client llmserde-cli llmserde-bindings; do
  git clone "https://github.com/llmserde/$repo.git"
done
cargo build --manifest-path llmserde-cli/Cargo.toml --no-default-features --features openai,openai-responses,anthropic
```
