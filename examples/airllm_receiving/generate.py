"""Repeat the recorded AirLLM requests with a local Qwen3-4B checkpoint."""
import argparse
from datetime import datetime, timezone
import hashlib
from importlib.metadata import version
import json
import os
from pathlib import Path
import platform
import tempfile
from time import monotonic

from checkpoint import chat_inputs, stage_files
from replay import read_reference


def generate(source, reference):
    os.environ["HF_HUB_OFFLINE"] = "1"
    import torch
    from airllm import AutoModel

    if not torch.cuda.is_available():
        raise ValueError("this experiment uses a PyTorch GPU")
    packages = {p: version(p) for p in
                ("airllm", "torch", "transformers", "accelerate", "safetensors", "tokenizers")}
    scripts = {name: hashlib.sha256(Path(__file__).with_name(name).read_bytes()).hexdigest()
               for name in ("generate.py", "checkpoint.py", "replay.py")}
    torch.set_num_threads(4)
    torch.manual_seed(0)
    device = 0
    total = torch.cuda.get_device_properties(device).total_memory
    limit = 4 * 1024 ** 3
    torch.cuda.set_per_process_memory_fraction(min(1.0, limit / total), device)
    torch.cuda.reset_peak_memory_stats(device)
    started = datetime.now(timezone.utc).isoformat()
    cases = []
    with tempfile.TemporaryDirectory(prefix="airllm-generation-") as tmp:
        staged = Path(tmp) / "checkpoint"
        stage_files(source, staged, reference["checkpoint_files_sha256"])
        weight_bytes = sum(p.stat().st_size for p in staged.glob("*.safetensors"))
        shards = Path(tmp) / "layers"
        shards.mkdir()
        start = monotonic()
        model = AutoModel.from_pretrained(
            str(staged), device="cuda:0", dtype=torch.bfloat16,
            layer_shards_saving_path=str(shards), max_seq_len=256,
            prefetching=False, clean_memory_per_layer=False,
        )
        initialization_seconds = round(monotonic() - start, 3)
        attention = getattr(model.config, "_attn_implementation", None)
        tokenizer = model.tokenizer
        eos = model.generation_config.eos_token_id
        eos = [eos] if isinstance(eos, int) else list(eos)
        for request in reference["cases"]:
            inputs = chat_inputs(tokenizer, reference["system_prompt"], request["note"],
                                 return_tensors="pt").to(model.device)
            prompt_ids = inputs["input_ids"][0].tolist()
            start = monotonic()
            with torch.inference_mode():
                result = model.generate(
                    **inputs, max_new_tokens=request["max_new_tokens"], do_sample=False,
                    use_cache=True, eos_token_id=eos, pad_token_id=tokenizer.pad_token_id,
                )
            ids = result[0].tolist()
            elapsed = round(monotonic() - start, 3)
            if ids[:len(prompt_ids)] != prompt_ids:
                raise RuntimeError("generation did not return the original input prefix")
            suffix = ids[len(prompt_ids):]
            case = {key: request[key] for key in ("id", "note", "max_new_tokens")}
            case.update(prompt_tokens=len(prompt_ids), prompt_token_ids=prompt_ids, new_token_ids=suffix,
                        text=tokenizer.decode(suffix, skip_special_tokens=True),
                        generation_seconds=elapsed)
            if case["id"] == "missing-quantity":
                case["prompt_and_reply"] = tokenizer.decode(ids, skip_special_tokens=True)
            cases.append(case)
            print(case["id"], repr(case["text"]), flush=True)

    record = {key: reference[key] for key in
              ("model", "model_revision", "checkpoint_files_sha256", "system_prompt")}
    record["runtime"] = {
        "started_utc": started, "python": platform.python_version(), "system": platform.system(),
        "packages": packages, "scripts_sha256": scripts, "weight_bytes": weight_bytes,
        "gpu": torch.cuda.get_device_name(device), "hip": torch.version.hip, "cuda": torch.version.cuda,
        "model_class": type(model).__name__, "attention": attention,
        "dtype": str(model.dtype), "eos_token_ids": eos, "pad_token_id": tokenizer.pad_token_id,
        "device_total_bytes": total, "allocator_budget_bytes": min(limit, total),
        "peak_torch_allocated_bytes": torch.cuda.max_memory_allocated(device),
        "peak_torch_reserved_bytes": torch.cuda.max_memory_reserved(device),
        "initialization_seconds": initialization_seconds,
    }
    record["cases"] = cases
    return record


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("checkpoint", type=Path)
    parser.add_argument("output", type=Path, help="new capture file")
    args = parser.parse_args()
    if os.path.lexists(args.output) or not args.output.parent.is_dir():
        parser.error("choose a new capture file in an existing directory")
    reference = read_reference()
    # Prepare the destination first. Publish complete JSON without replacing a
    # different run that may have claimed the same name in the meantime.
    with tempfile.TemporaryDirectory(dir=args.output.parent, prefix=".airllm-output-") as tmp:
        record = generate(args.checkpoint, reference)
        saved = Path(tmp) / "capture.json"
        saved.write_text(json.dumps(record, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
        os.link(saved, args.output)


if __name__ == "__main__":
    main()
