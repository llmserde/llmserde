"""Verified model inputs shared by the optional AirLLM and tokenizer paths."""
import hashlib
import json
import os
from pathlib import Path
import shutil
import tempfile


TOKENIZER_FILES = ("config.json", "generation_config.json", "tokenizer_config.json",
                   "tokenizer.json", "merges.txt", "vocab.json")


def stage_files(source, destination, hashes):
    """Give the loader private copies of exactly the files verified here."""
    destination.mkdir()
    for name, expected in hashes.items():
        if not name or Path(name).name != name:
            raise ValueError("expected a checkpoint filename")
        staged = destination / name
        shutil.copyfile(source / name, staged)
        with staged.open("rb") as stream:
            if hashlib.file_digest(stream, "sha256").hexdigest() != expected:
                raise ValueError(f"checkpoint file does not match the recorded revision: {name}")


def chat_inputs(tokenizer, system_prompt, note, **options):
    messages = [{"role": "system", "content": system_prompt}, {"role": "user", "content": note}]
    return tokenizer.apply_chat_template(messages, add_generation_prompt=True, enable_thinking=False,
                                         return_dict=True, **options)


def verify_token_text(data, source, hashes):
    """Reconstruct prompts and decode the saved outputs without loading weights."""
    os.environ["HF_HUB_OFFLINE"] = "1"
    from transformers import AutoTokenizer

    with tempfile.TemporaryDirectory(prefix="airllm-tokenizer-") as tmp:
        staged = Path(tmp) / "tokenizer"
        stage_files(source, staged, {name: hashes[name] for name in TOKENIZER_FILES})
        tokenizer = AutoTokenizer.from_pretrained(staged, local_files_only=True, trust_remote_code=False)
        config = json.loads((staged / "generation_config.json").read_text(encoding="utf-8"))
        if data["runtime"]["eos_token_ids"] != config["eos_token_id"]:
            raise ValueError("EOS IDs differ from the verified generation configuration")
        for case in data["cases"]:
            prompt = chat_inputs(tokenizer, data["system_prompt"], case["note"])["input_ids"]
            if len(prompt) != case["prompt_tokens"] or case.get("prompt_token_ids", prompt) != prompt:
                raise ValueError(f"{case['id']}: prompt differs from the verified template")
            ids = case["new_token_ids"]
            if any(token >= len(tokenizer) for token in ids):
                raise ValueError(f"{case['id']}: token outside the verified vocabulary")
            if tokenizer.decode(ids, skip_special_tokens=True) != case["text"]:
                raise ValueError(f"{case['id']}: token IDs do not decode to the saved text")
            if case["id"] == "missing-quantity":
                if tokenizer.decode(prompt + ids, skip_special_tokens=True) != case["prompt_and_reply"]:
                    raise ValueError("the complete prompt and reply differ from the token decode")
