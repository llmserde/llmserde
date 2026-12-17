"""Replay captured AirLLM answers through an installed LLMSerde Python binding."""
import argparse
from dataclasses import asdict, dataclass
import hashlib
from importlib import import_module
from importlib.metadata import version
import json
from pathlib import Path

# Original Git capture, with LF line endings. The prompt digest was reconstructed
# later with its pinned tokenizer; the original capture stored only prompt lengths.
CAPTURE_SHA256 = "8a2db4a7326543883f7e7d405b7d2440aeecd249731f5482c54c55f039b766f7"
PROMPTS_SHA256 = "c10765d01d3143605eee5385b41cf7f634ff9dc033e66a20dc8b12e08d22fff2"


def read_reference():
    recorded = Path(__file__).with_name("capture.json").read_text(encoding="utf-8")
    if hashlib.sha256(recorded.encode("utf-8")).hexdigest() != CAPTURE_SHA256:
        raise ValueError("the checked-in historical capture has changed")
    return json.loads(recorded)


@dataclass(frozen=True)
class DeliveryDraft:
    order_ref: str | None
    cartons: int


def decode_draft(value):
    if not isinstance(value, dict) or value.keys() - {"order_ref", "cartons"}:
        raise ValueError("expected a receiving draft")
    cartons = value.get("cartons")
    if type(cartons) is not int or cartons < 1:
        raise ValueError("cartons must be a positive integer")
    ref = value.get("order_ref")
    if ref is not None and (not isinstance(ref, str) or not ref.strip()):
        raise ValueError("order_ref must be a nonblank string")
    return DeliveryDraft(ref, cartons)


def parse(text):
    import llmserde
    return llmserde.parse_with_report(text, decoder=decode_draft, capture_error_input=False)


def token_list(value):
    return isinstance(value, list) and all(type(token) is int and token >= 0 for token in value)


def stop_reason(case, eos):
    ids, budget = case["new_token_ids"], case["max_new_tokens"]
    if (not token_list(ids) or not token_list(eos) or not eos or len(set(eos)) != len(eos)
            or type(budget) is not int or budget <= 0
            or len(ids) > budget or any(token in eos for token in ids[:-1])):
        raise ValueError(f"inconsistent generation record for {case['id']}")
    if ids and ids[-1] in eos:
        return "eos"
    return "token_limit" if len(ids) == budget else "unknown"


def route(envelope, stop, known_orders=None):
    if stop != "eos":
        return "hold_incomplete"
    if envelope["status"] == "rejected":
        return "review_output"
    ref = envelope["value"].order_ref
    if not ref or (known_orders is not None and ref not in known_orders):
        return "review_reference"
    return "ready_to_confirm"


# Replay expectations for the saved answers. The delivery notes specify the
# business truth separately. One emitted reference below has no matching order.
GOOD = DeliveryDraft("00417", 12)
EXPECTED = {
    # stop, typed draft, parser error, presence-only routing, order-register routing
    "with-order": ("eos", GOOD, None, "ready_to_confirm", "ready_to_confirm"),
    "missing-order": ("eos", DeliveryDraft("ORDERNUMBERTOFOLLOW", 8), None,
                      "ready_to_confirm", "review_reference"),
    "missing-quantity": ("eos", None, "application_type_rejected", "review_output", "review_output"),
    "one-token": ("token_limit", None, "extraction_failed", "hold_incomplete", "hold_incomplete"),
    "json-at-limit": ("token_limit", GOOD, None, "hold_incomplete", "hold_incomplete"),
}


def checked_cases(data, reference, observing):
    for key in ("model", "model_revision", "checkpoint_files_sha256", "system_prompt"):
        if data[key] != reference[key]:
            raise ValueError(f"{key} differs from the fixed experiment")
    runtime = data["runtime"]
    eos = runtime["eos_token_ids"]
    pad = runtime["pad_token_id"]
    if (eos != reference["runtime"]["eos_token_ids"] or type(pad) is not int
            or pad != reference["runtime"]["pad_token_id"]):
        raise ValueError("generation EOS or padding configuration differs from the checkpoint")
    baseline = {c["id"]: c for c in reference["cases"]}
    if sorted(c["id"] for c in data["cases"]) != sorted(baseline):
        raise ValueError("the five named observations must each occur once")
    prompts = {}
    for case in data["cases"]:
        name = case["id"]
        original = baseline[name]
        stop_reason(case, eos)
        if case["note"] != original["note"] or case["max_new_tokens"] != original["max_new_tokens"]:
            raise ValueError(f"{name}: request or token budget differs from the fixed experiment")
        count = case["prompt_tokens"]
        if type(count) is not int or count <= 0:
            raise ValueError(f"{name}: invalid prompt token count")
        if "prompt_token_ids" in case:
            ids = case["prompt_token_ids"]
            if not token_list(ids) or len(ids) != count:
                raise ValueError(f"{name}: invalid prompt token IDs")
            prompts[name] = ids
        if not observing:
            for key in ("prompt_tokens", "new_token_ids", "text", "prompt_and_reply"):
                if case.get(key) != original.get(key):
                    raise ValueError(f"{name}: {key} differs from the historical capture; "
                                     "use --observe TOKENIZER_DIR to inspect fresh output")
    if prompts and prompts.keys() != baseline.keys():
        raise ValueError("prompt token IDs must be recorded for all five cases or omitted throughout")
    if prompts and not observing:
        encoded = json.dumps(prompts, sort_keys=True, separators=(",", ":")).encode("ascii")
        if hashlib.sha256(encoded).hexdigest() != PROMPTS_SHA256:
            raise ValueError("prompt token IDs differ from the historical template reconstruction")
    return baseline


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("capture", nargs="?", type=Path, help="capture to compare with the historical run")
    parser.add_argument("--reports", action="store_true", help="also print the complete parser envelopes")
    parser.add_argument("--observe", metavar="TOKENIZER_DIR", type=Path,
                        help="verify a fresh capture with the pinned tokenizer and show its actual outcomes")
    args = parser.parse_args()
    import llmserde
    reference = read_reference()
    data = json.loads(args.capture.read_text(encoding="utf-8")) if args.capture else reference
    observing = args.observe is not None
    baseline = checked_cases(data, reference, observing)
    if observing:
        from checkpoint import verify_token_text
        verify_token_text(data, args.observe, reference["checkpoint_files_sha256"])
    native = Path(import_module(llmserde.parse_with_report.__module__).__file__)
    print(f"LLMSerde {version('llmserde')} · {native.name} SHA-256 {hashlib.sha256(native.read_bytes()).hexdigest()}")
    print("Tokenizer verified · fresh output allowed" if observing else "Historical token, text and outcome comparison")
    envelopes = {}
    for case in data["cases"]:
        name = case["id"]
        envelope = parse(case["text"])
        envelopes[name] = envelope
        report = envelope["report"]
        checks = report["checks"]
        boundaries = (checks["schema"], checks["application_rules"],
                      report["provider"]["status"], report["preservation"]["status"])
        if boundaries != ("not_run", "not_run", "unavailable", "unknown"):
            raise ValueError(f"{name}: unexpected schema, application, provider or preservation evidence")
        stop = stop_reason(case, data["runtime"]["eos_token_ids"])
        basic = route(envelope, stop)
        checked = route(envelope, stop, known_orders={"00417"})
        result = (stop, envelope.get("value"), envelope.get("error", {}).get("code"), basic, checked)
        if report["contract_version"] != "acceptance-report/0.1":
            raise ValueError(f"{name}: unexpected parser report contract version")
        if not observing:
            expected = EXPECTED[name]
            status = "accepted" if expected[1] is not None else "rejected"
            stage = {"application_type_rejected": "failed", "extraction_failed": "not_run", None: "passed"}[expected[2]]
            if (result != expected or (envelope["status"], report["disposition"], checks["application_type"])
                    != (status, status, stage)):
                raise ValueError(f"{name}: historical parser or application outcome differs")
        print(f"{name}: {stop}, {envelope['status']}, {basic} -> {checked}")
        if observing and case["new_token_ids"] != baseline[name]["new_token_ids"]:
            print(f"  new tokens differ from the historical answer: {case['text']!r}")
        if args.reports:
            print(json.dumps(envelope, default=asdict, ensure_ascii=False))
        if name == "missing-quantity":
            joined = parse(case["prompt_and_reply"])
            outcome = joined.get("error", {}).get("code", joined["status"])
            if not observing and outcome != "ambiguous_candidates":
                raise ValueError("expected ambiguity when including the prompt's example order")
            print(f"prompt and reply together: {outcome}")
            if args.reports:
                print(json.dumps(joined, default=asdict, ensure_ascii=False))
    if not observing and envelopes["with-order"] != envelopes["json-at-limit"]:
        raise ValueError("the completed and token-limited replies should have identical parser envelopes")


if __name__ == "__main__":
    main()
