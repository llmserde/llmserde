#!/usr/bin/env python3
"""Promote fuzz crashes into Chaos Corpus vectors.

A crash that is not captured as a regression vector will be rediscovered. This
reads `fuzz/artifacts/<target>/` and appends any new reproducer to
`tests/chaos_corpus/vectors.json` with `tier: "fuzz"`.

Deterministic: vectors are keyed by a hash of the input, so re-running adds
nothing new, and the corpus stays stable in review.

    python3 scripts/promote-fuzz-crashes.py [--check]

`--check` exits non-zero if any crash is unpromoted, without writing — for CI.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import pathlib
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
ARTIFACTS = ROOT / "fuzz" / "artifacts"
CORPUS = ROOT / "tests" / "chaos_corpus" / "vectors.json"


def load_corpus() -> list[dict]:
    if not CORPUS.exists():
        return []
    return json.loads(CORPUS.read_text())


def decode(raw: bytes) -> str | None:
    """Fuzz inputs are arbitrary bytes; the corpus stores text."""
    try:
        return raw.decode("utf-8")
    except UnicodeDecodeError:
        # Non-UTF-8 reproducers cannot reach the &str API, so they are not
        # corpus material. The fuzz target rejects them before parsing.
        return None


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()

    corpus = load_corpus()
    known = {v["input"] for v in corpus}
    added = []

    if not ARTIFACTS.exists():
        print("no fuzz artifacts directory; nothing to promote")
        return 0

    for target_dir in sorted(ARTIFACTS.iterdir()):
        if not target_dir.is_dir():
            continue
        for artifact in sorted(target_dir.iterdir()):
            if not artifact.is_file():
                continue
            text = decode(artifact.read_bytes())
            if text is None or text in known:
                continue

            digest = hashlib.sha256(text.encode("utf-8")).hexdigest()[:12]
            added.append(
                {
                    "name": f"fuzz_{target_dir.name}_{digest}",
                    "tier": "fuzz",
                    "input": text,
                    # A crash means the parser must not panic. Whether the input
                    # yields a value or an error is decided when the vector is
                    # reviewed; until then the only claim is "does not crash".
                    "expect_error": True,
                    "note": (
                        f"Promoted from fuzz target `{target_dir.name}`. "
                        "Review the expectation: if this input should parse, "
                        "replace expect_error with expected_output."
                    ),
                }
            )
            known.add(text)

    if not added:
        print("no new fuzz crashes to promote")
        return 0

    if args.check:
        print(f"{len(added)} unpromoted fuzz crash(es):", file=sys.stderr)
        for vector in added:
            print(f"  {vector['name']}", file=sys.stderr)
        print(
            "run `python3 scripts/promote-fuzz-crashes.py` and commit the result",
            file=sys.stderr,
        )
        return 1

    corpus.extend(added)
    CORPUS.write_text(json.dumps(corpus, indent=2, ensure_ascii=False) + "\n")
    print(f"promoted {len(added)} crash(es) into {CORPUS.relative_to(ROOT)}")
    for vector in added:
        print(f"  {vector['name']}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
