"""Inspect reference expectations, or compare one observed envelope. Python 3."""
import argparse
from decimal import Decimal
import json
from pathlib import Path

ROOT = Path(__file__).resolve().parent


def unique(pairs):
    result = {}
    for key, value in pairs:
        if key in result:
            raise ValueError("duplicate JSON member")
        result[key] = value
    return result


def read(path):
    return json.loads(path.read_bytes(), object_pairs_hook=unique,
                      parse_float=Decimal, parse_constant=invalid_number)


def invalid_number(_value):
    raise ValueError("non-JSON numeric constant")


def same_json(left, right):
    """JSON has one numeric kind. Python also needs to distinguish booleans."""
    if isinstance(left, bool) or isinstance(right, bool):
        return left is right
    if isinstance(left, dict) and isinstance(right, dict):
        return left.keys() == right.keys() and all(same_json(left[k], right[k]) for k in left)
    if isinstance(left, list) and isinstance(right, list):
        return len(left) == len(right) and all(same_json(a, b) for a, b in zip(left, right))
    return left == right


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--compare", nargs=2, metavar=("CASE", "OBSERVED_JSON"))
    args = parser.parse_args()
    cases = read(ROOT / "acceptance-cases.json")
    expected = read(ROOT / "expected-envelopes.json")
    ids = [case["id"] for case in cases]
    if len(set(ids)) != len(ids) or set(ids) != set(expected):
        parser.exit(1, "case and envelope inventories disagree\n")
    if args.compare:
        key, observed = args.compare
        if key not in expected:
            parser.error("unknown case")
        if not same_json(read(Path(observed)), expected[key]):
            parser.exit(1, f"{key}: envelope differs from reference\n")
        print(f"{key}: matches reference")
    else:
        for case in cases:
            report = expected[case["id"]]
            if report["status"] != case["status"]:
                parser.exit(1, f"{case['id']}: inconsistent reference status\n")
            print(case["id"], report["status"], report["report"]["disposition"], sep="\t")


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, KeyError) as error:
        raise SystemExit(str(error))
