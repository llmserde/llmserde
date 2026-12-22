"""Run the README Rust examples with each Cargo alternative, using local sources."""

import argparse
import json
import re
import subprocess
import tempfile
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
FAMILY = ("llmserde", "llmserde-providers", "llmserde-jsonschema")


def manifest(block, family):
    package = tomllib.loads(block)
    dependencies = package["dependencies"]
    if "package" not in package:
        block = (
            '[package]\nname = "readme-consumer"\nversion = "0.0.0"\nedition = "2021"\n'
            + block
        )
    # The short alternatives replace just the llmserde dependency.
    if "serde" not in dependencies:
        block += '\nserde = { version = "1", features = ["derive"] }'
    if "serde_json" not in dependencies:
        block += '\nserde_json = "1"'
    patches = [
        f"{name} = {{ path = {json.dumps(str(family / name))} }}" for name in FAMILY
    ]
    return block + "\n\n[patch.crates-io]\n" + "\n".join(patches) + "\n"


# Exercise derived types and rejection under every combination of features.
CONTROLS = r"""
use llmserde::{parse_with_report, ParseConfig};
use serde::Deserialize;

#[derive(Deserialize)]
struct Action { tool: String, args: Vec<String> }

pub fn run() {
    let reply = r#"Here: {"tool":"read_file","args":["src/lib.rs",],}"#;
    let accepted = parse_with_report::<Action>(reply, ParseConfig::new()).unwrap();
    assert_eq!(accepted.value.tool, "read_file");
    assert_eq!(accepted.value.args, ["src/lib.rs"]);
    assert_eq!(accepted.report.checks["deserialization"], "passed");
    assert_eq!(accepted.report.preservation["status"], "unknown");
    let ambiguous = r#"{"city":"Paris"} {"city":"Rome"}"#;
    assert!(parse_with_report::<serde_json::Value>(ambiguous, ParseConfig::new()).is_err());
}
"""


def program(snippets):
    # Keep each snippet in its own scope so it cannot use imports from another.
    quickstart, *examples = snippets
    if "fn main()" not in quickstart:
        raise ValueError("the Rust quickstart needs a main function")
    blocks = "\n".join("{\n" + example + "\n}" for example in examples)
    return f"""
mod check {{
{CONTROLS}
}}

fn main() {{
    check::run();
    {{
        {quickstart}
        main();
    }}
    {blocks}
}}
"""


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--family", type=Path, default=ROOT.parent)
    parser.add_argument("--target-dir", type=Path, required=True)
    args = parser.parse_args()
    readme = (ROOT / "README.md").read_text()
    manifests = re.findall(r"^```toml\n(.*?)\n```$", readme, re.DOTALL | re.MULTILINE)
    snippets = re.findall(r"^```rust\n(.*?)\n```$", readme, re.DOTALL | re.MULTILINE)
    if not manifests or not snippets:
        raise ValueError("missing Cargo or Rust examples in README")
    code = program(snippets)
    with tempfile.TemporaryDirectory(prefix="llmserde-readme-") as work:
        for index, block in enumerate(manifests):
            path = Path(work) / str(index)
            (path / "src").mkdir(parents=True)
            (path / "Cargo.toml").write_text(manifest(block, args.family.resolve()))
            (path / "src/main.rs").write_text(code)
            subprocess.run(
                [
                    "cargo",
                    "run",
                    "--offline",
                    "--quiet",
                    "--target-dir",
                    str(args.target_dir.resolve()),
                ],
                cwd=path,
                check=True,
            )
    print(
        f"Passed {len(snippets)} Rust examples across {len(manifests)} README manifests"
    )


if __name__ == "__main__":
    main()
