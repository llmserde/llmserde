"""AirLLM receiving example regressions. No inference or network access."""
import copy
import hashlib
import json
import os
from pathlib import Path
import runpy
import subprocess
import sys
import tempfile
import unittest

EXAMPLE = Path(__file__).resolve().parents[1] / "examples/airllm_receiving"
replay = runpy.run_path(str(EXAMPLE / "replay.py"))
checkpoint = runpy.run_path(str(EXAMPLE / "checkpoint.py"))


class ReceivingTests(unittest.TestCase):
    def setUp(self):
        self.reference = replay["read_reference"]()

    @unittest.skipUnless(sys.version_info >= (3, 11), "checkpoint verification uses Python 3.11+")
    def test_staged_loader_sees_only_verified_private_copies(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            source = root / "snapshot"
            source.mkdir()
            blob = root / "blob"
            blob.write_bytes(b"reviewed")
            (source / "config.json").symlink_to(blob)
            (source / "chat_template.jinja").write_text("an unrelated template")
            (source / "pytorch_model.bin.index.json").write_text("{}")
            hashes = {"config.json": hashlib.sha256(b"reviewed").hexdigest()}
            staged = root / "staged"
            checkpoint["stage_files"](source, staged, hashes)
            blob.write_bytes(b"changed")
            self.assertEqual(list(staged.iterdir()), [staged / "config.json"])
            self.assertFalse((staged / "config.json").is_symlink())
            self.assertEqual((staged / "config.json").read_bytes(), b"reviewed")
            with self.assertRaisesRegex(ValueError, "config.json"):
                checkpoint["stage_files"](source, root / "second-copy", hashes)

    def test_historical_control_is_the_same_request_through_the_closing_brace(self):
        cases = {case["id"]: case for case in self.reference["cases"]}
        full, cutoff, prefix = (cases[name] for name in ("with-order", "json-at-limit", "one-token"))
        for case in (cutoff, prefix):
            self.assertEqual((case["note"], case["prompt_tokens"]), (full["note"], full["prompt_tokens"]))
        self.assertEqual(cutoff["new_token_ids"], full["new_token_ids"][:-1])
        self.assertEqual(prefix["new_token_ids"], full["new_token_ids"][:1])
        self.assertEqual(cutoff["text"], full["text"])
        self.assertIn(full["new_token_ids"][-1], self.reference["runtime"]["eos_token_ids"])

    def test_strict_replay_catches_wrong_identity_request_and_nonterminal_token(self):
        for field, wrong in (("model_revision", "other"), ("note", "Another delivery"),
                             ("new_token_ids", [15] * 16), ("prompt_tokens", 110)):
            with self.subTest(field=field):
                data = copy.deepcopy(self.reference)
                target = data if field == "model_revision" else data["cases"][-1]
                target[field] = wrong
                with self.assertRaisesRegex(ValueError, field if field != "note" else "request"):
                    replay["checked_cases"](data, self.reference, observing=False)

    def test_gpu_repeat_matches_history_and_rejects_a_substituted_prompt_token(self):
        data = json.loads((EXAMPLE / "verified-run.json").read_bytes())
        historical = replay["checked_cases"](data, self.reference, observing=False)
        for case in data["cases"]:
            self.assertEqual(len(case["prompt_token_ids"]), historical[case["id"]]["prompt_tokens"])
        first_prompt = data["cases"][0]["prompt_token_ids"]
        first_prompt[0] += 1
        with self.assertRaisesRegex(ValueError, "prompt token IDs differ"):
            replay["checked_cases"](data, self.reference, observing=False)

    def test_token_types_budgets_and_terminal_positions(self):
        reason = replay["stop_reason"]
        for ids, budget, eos in (([], 0, [9]), ([True], 1, [1]), ([1], True, [9]),
                                 ([1], 1, [1.0]), ([-1], 1, [9]), ([9, 1], 2, [9])):
            with self.subTest(ids=ids, budget=budget, eos=eos), self.assertRaises(ValueError):
                reason({"id": "control", "new_token_ids": ids, "max_new_tokens": budget}, eos)
        for ids, budget, expected in (([9], 1, "eos"), ([2], 1, "token_limit"), ([2], 2, "unknown")):
            self.assertEqual(reason({"id": "control", "new_token_ids": ids, "max_new_tokens": budget}, [9]), expected)

    def test_wheel_replays_five_historical_answers_and_the_joined_prompt(self):
        self.require_binding()
        result = subprocess.run([sys.executable, str(EXAMPLE / "replay.py"), "--reports"],
                                capture_output=True, text=True, check=True)
        reports = [json.loads(line) for line in result.stdout.splitlines() if line.startswith("{")]
        self.assertEqual(len(reports), 6)
        self.assertEqual(reports[0], reports[-1])
        self.assertEqual(reports[3]["error"]["code"], "ambiguous_candidates")
        self.assertIn("json-at-limit: token_limit, accepted, hold_incomplete", result.stdout)

    @staticmethod
    def require_binding():
        try:
            from llmserde import parse_with_report
        except ImportError:
            raise unittest.SkipTest("requires the optional installed LLMSerde Python binding")

    @unittest.skipUnless(os.environ.get("LLMSERDE_AIRLLM_TOKENIZER"), "optional pinned tokenizer files")
    def test_pinned_tokenizer_independently_decodes_all_five_original_answers(self):
        self.require_binding()
        command = [sys.executable, str(EXAMPLE / "replay.py"), "--reports", "--observe",
                   os.environ["LLMSERDE_AIRLLM_TOKENIZER"]]
        result = subprocess.run(command, check=True, capture_output=True, text=True)
        reports = [json.loads(line) for line in result.stdout.splitlines() if line.startswith("{")]
        self.assertEqual(len(reports), 6)
        self.assertEqual(reports[1]["value"], {"cartons": 8, "order_ref": "ORDERNUMBERTOFOLLOW"})
        self.assertEqual(reports[3]["error"]["code"], "ambiguous_candidates")
        self.assertEqual(reports[0], reports[-1])

    @unittest.skipUnless(os.environ.get("LLMSERDE_AIRLLM_TOKENIZER"), "optional pinned tokenizer files")
    def test_fresh_observation_allows_a_different_valid_answer_and_checks_its_decode(self):
        self.require_binding()
        model = os.environ["LLMSERDE_AIRLLM_TOKENIZER"]
        fresh = copy.deepcopy(self.reference)
        case = fresh["cases"][1]
        case.update(text='{"cartons":8}', new_token_ids=[4913, 11452, 2382, 788, 23, 92, 151645])
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "fresh.json"
            command = [sys.executable, str(EXAMPLE / "replay.py"), str(path), "--observe", model, "--reports"]
            path.write_text(json.dumps(fresh), encoding="utf-8")
            result = subprocess.run(command, capture_output=True, text=True, check=True)
            self.assertIn("missing-order: eos, accepted, review_reference -> review_reference", result.stdout)
            self.assertEqual(sum(line.startswith("{") for line in result.stdout.splitlines()), 6)
            case["new_token_ids"][-2] = 15
            path.write_text(json.dumps(fresh), encoding="utf-8")
            changed = subprocess.run(command, capture_output=True, text=True)
            self.assertNotEqual(changed.returncode, 0)
            self.assertIn("token IDs do not decode to the saved text", changed.stderr)


if __name__ == "__main__":
    unittest.main()
