"""Build the standalone parser contract from immutable Git blobs."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import subprocess
import zipfile

ROOT = Path(__file__).resolve().parents[1]
FILES = (
    "LICENSE-APACHE", "LICENSE-MIT", "contract/README.md",
    "contract/acceptance-cases.json", "contract/acceptance-report.schema.json",
    "contract/expected-envelopes.json", "contract/inspect_envelopes.py",
    "docs/rfcs/0004-acceptance-report.md",
)


def package(revision, output):
    if not re.fullmatch("[0-9a-f]{40}", revision):
        raise ValueError("a full commit SHA is required")
    git = ["git", "-C", str(ROOT)]
    if subprocess.check_output(git + ["cat-file", "-t", revision]).strip() != b"commit":
        raise ValueError("revision must identify a commit")
    entries = {name: subprocess.check_output(git + ["show", f"{revision}:{name}"])
               for name in FILES}
    reports = json.loads(entries["contract/expected-envelopes.json"])
    schema = json.loads(entries["contract/acceptance-report.schema.json"])
    version = schema["$defs"]["report"]["properties"]["contract_version"]["const"]
    if {entry["report"]["contract_version"] for entry in reports.values()} != {version}:
        raise ValueError("expected envelopes must identify the schema's contract version")
    entries["SOURCE.json"] = (json.dumps({
        "repository": "https://github.com/llmserde/llmserde",
        "source_sha": revision, "contract_version": version,
    }, indent=2) + "\n").encode()
    entries["SHA256SUMS"] = "".join(
        f"{hashlib.sha256(data).hexdigest()}  {name}\n"
        for name, data in sorted(entries.items())
    ).encode()
    # Write after every source read succeeds. Fixed entry headers make the
    # bytes identical across checkout mtimes, operating systems and timezones.
    with zipfile.ZipFile(output, "x") as archive:
        for name, data in sorted(entries.items()):
            info = zipfile.ZipInfo(name)
            info.create_system = 3
            info.external_attr = 0o100644 << 16
            archive.writestr(info, data)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("revision")
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    package(args.revision, args.output)
