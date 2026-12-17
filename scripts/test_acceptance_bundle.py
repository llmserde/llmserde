import hashlib
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
import zipfile

ROOT = Path(__file__).resolve().parents[1]


class AcceptanceBundleTests(unittest.TestCase):
    def test_reproducible_bundle_and_standalone_consumer(self):
        rev = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip()
        with tempfile.TemporaryDirectory() as directory:
            dest = Path(directory)
            archives = [dest / name for name in ("first.zip", "second.zip")]
            for path in archives:
                subprocess.run([sys.executable, ROOT / "scripts/package-acceptance.py", rev, path], check=True)
            self.assertEqual(archives[0].read_bytes(), archives[1].read_bytes())
            with zipfile.ZipFile(archives[0]) as bundle:
                sums = dict(line.split("  ", 1)[::-1] for line in bundle.read("SHA256SUMS").decode().splitlines())
                self.assertEqual(set(sums), set(bundle.namelist()) - {"SHA256SUMS"})
                for name, digest in sums.items():
                    self.assertEqual(hashlib.sha256(bundle.read(name)).hexdigest(), digest)
                    if name != "SOURCE.json":
                        self.assertEqual(bundle.read(name), subprocess.check_output(
                            ["git", "show", f"{rev}:{name}"], cwd=ROOT))
                identity = json.loads(bundle.read("SOURCE.json"))
                self.assertEqual(identity["source_sha"], rev)
                self.assertEqual(identity["contract_version"], "acceptance-report/0.1")
                bundle.extractall(dest)
            check = [sys.executable, dest / "contract/inspect_envelopes.py"]
            expected = json.loads((dest / "contract/expected-envelopes.json").read_text())
            lines = subprocess.check_output(check, text=True).splitlines()
            self.assertEqual(len(lines), len(expected))
            observed = dest / "observed.json"
            envelope = expected["clean"]
            observed.write_text(json.dumps(envelope))
            compare = check + ["--compare", "clean", observed]
            self.assertEqual(subprocess.run(compare, capture_output=True).returncode, 0)
            envelope["report"]["contract_version"] = "acceptance-report/0.2"
            observed.write_text(json.dumps(envelope))
            self.assertEqual(subprocess.run(compare, capture_output=True).returncode, 1)
            envelope["report"]["contract_version"] = "acceptance-report/0.1"
            envelope["report"]["checks"]["schema"] = "passed"
            observed.write_text(json.dumps(envelope))
            self.assertEqual(subprocess.run(compare, capture_output=True).returncode, 1)
            envelope = expected["safe_boundary_decimal"]
            compare = check + ["--compare", "safe_boundary_decimal", observed]
            for spelling, exit_code in [("9007199254740991", 0), ("9.007199254740991e15", 0),
                                        ("9007199254740991.1", 1)]:
                observed.write_text(json.dumps(envelope).replace("9007199254740991.0", spelling))
                self.assertEqual(subprocess.run(compare, capture_output=True).returncode, exit_code)
            envelope = expected["clean"]
            envelope["report"]["checks"]["schema"] = "not_run"
            envelope["value"]["a"] = True
            observed.write_text(json.dumps(envelope))
            compare = check + ["--compare", "clean", observed]
            self.assertEqual(subprocess.run(compare, capture_output=True).returncode, 1)
