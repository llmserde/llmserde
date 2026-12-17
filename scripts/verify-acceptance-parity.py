#!/usr/bin/env python3
"""Compare complete partial-report envelopes from installed Python, Node and Rust CLI.

Build the CLI and Node addon, install the Python wheel in this interpreter,
and put Node 24 on PATH before running. No provider or registry calls are made.
"""
import argparse
import json
from pathlib import Path
import subprocess
import llmserde

def same_json(actual, expected):
    """Compare JSON kinds; booleans never equal numbers. Int/float may agree."""
    if expected is None:
        return actual is None
    if type(expected) is bool:
        return type(actual) is bool and actual is expected
    if type(expected) in (int, float):
        if type(actual) not in (int, float):
            return False
        # Non-finite floats are not JSON numbers. Reflexive NaN/Infinity must
        # never create a successful envelope comparison.
        return actual == expected and actual not in (float('inf'), float('-inf'))
    if type(expected) is str:
        return type(actual) is str and actual == expected
    if type(expected) is list:
        return type(actual) is list and len(actual) == len(expected) and all(
            same_json(a, e) for a, e in zip(actual, expected))
    if type(expected) is dict:
        return type(actual) is dict and all(type(k) is str for k in actual) and all(
            type(k) is str for k in expected) and actual.keys() == expected.keys() and all(
            same_json(actual[k], expected[k]) for k in expected)
    return False


root = Path(__file__).resolve().parents[2]
parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('--node-module', default=str(root / 'llmserde-bindings/node/report.js'), help='absolute path to an installed llmserde/report module')
parser.add_argument('--cli', default=str(root / 'llmserde-cli/target/debug/llmserde-cli'))
args = parser.parse_args()
cases = json.loads((root / 'llmserde/contract/acceptance-cases.json').read_text(encoding='utf-8'))
expected = json.loads((root / 'llmserde/contract/expected-envelopes.json').read_text(encoding='utf-8'))
for case in cases:
    repair, salvage = case.get('repair', False), case.get('salvage', False)
    python = llmserde.parse_with_report(case['raw'], repair_truncation=repair, salvage_nested=salvage, candidate_selection=case.get('selection', 'reject_ambiguous'))
    command = [args.cli, 'sanitize', '--report', '--candidate-selection', case.get('selection', 'reject_ambiguous')]
    if repair:
        command.append('--repair-truncation')
    if salvage:
        command.append('--salvage-nested')
    rust = subprocess.run(command, input=case['raw'], text=True, capture_output=True)
    assert rust.returncode == (0 if python['status'] == 'accepted' else 1), rust.stderr
    node = subprocess.check_output(['node', '-e',
        'const p=require(process.argv[1]);console.log(JSON.stringify(p.parseWithReport(process.argv[2],undefined,JSON.parse(process.argv[3]))))',
        args.node_module, case['raw'],
        json.dumps({'repairTruncation':repair,'salvageNested':salvage,'candidateSelection':case.get('selection','reject_ambiguous')})], text=True)
    assert all(same_json(envelope, expected[case['id']]) for envelope in [python, json.loads(rust.stdout), json.loads(node)]), case['id']
print(f'{len(cases)} complete envelopes agree across Rust, Python and Node')
