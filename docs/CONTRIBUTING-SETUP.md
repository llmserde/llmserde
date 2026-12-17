# Contributor source setup

Use these sibling checkouts to build the public source while packages are unpublished.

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
