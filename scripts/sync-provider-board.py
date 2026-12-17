#!/usr/bin/env python3
"""Refresh or check the documentation snapshot from the release manifest's Git object."""
import argparse
import hashlib
import html
import json
import re
import subprocess
from pathlib import Path, PurePosixPath

ROOT = Path(__file__).resolve().parents[1]
PAGE = ROOT / "docs/PROVIDER-COMPATIBILITY.md"
REGISTRY = "conformance/provider-registry.json"
REPOSITORY = "https://github.com/llmserde/llmserde-providers"
GROUPS = {
    "Wire codecs": {"native_codec", "compatible_codec"},
    "Named client profiles": {"client_profile"},
    "Documented endpoints": {"documented_target"},
    "Open integration work": {"open_target", "agent_harness"},
}
LEVELS = {"fixture": "Offline fixture", "loopback": "Loopback HTTP", "sdk_replay": "SDK replay",
          "historical_deployment": "Historical deployment"}
KINDS = {"native_codec": "Native codec", "compatible_codec": "Compatibility codec",
         "client_profile": "Client profile", "documented_target": "Documented route",
         "open_target": "Open target", "agent_harness": "Proposed agent integration"}
BEGIN, END = "<!-- BEGIN PROVIDER REGISTRY -->", "<!-- END PROVIDER REGISTRY -->"


def source_link(source, sha, files):
    if source.startswith("https://"):
        if not re.fullmatch(r"https://github\.com/llmserde/[a-z0-9-]+/blob/[a-f0-9]{40}/[A-Za-z0-9_./#-]+", source):
            raise ValueError(f"expected a pinned project source: {source}")
        path = source.split("/blob/", 1)[1].split("/", 1)[1]
    else:
        path = source
        if path.split("#")[0] not in files:
            raise ValueError(f"missing provider source: {source}")
        source = f"{REPOSITORY}/blob/{sha}/{source}"
    if ".." in PurePosixPath(path).parts:
        raise ValueError("parent traversal in a source link")
    return html.escape(source, quote=True)


def render(raw, sha, files):
    data = json.loads(raw)
    rows = data["surfaces"]
    ids = [row["id"] for row in rows]
    if data["format_version"] != 1 or len(set(ids)) != len(ids):
        raise ValueError("unsupported registry format or duplicate ID")
    for row in rows:
        if not re.fullmatch(r"[a-z][a-z0-9-]*", row["id"]) or row["kind"] not in KINDS:
            raise ValueError("unknown surface kind or invalid fragment")

    parts = []
    for group, kinds in GROUPS.items():
        parts.append(f"## {group}")
        for row in rows:
            if row["kind"] not in kinds:
                continue
            kind = KINDS[row["kind"]]
            # Several distinct fixtures can support the same evidence level.
            levels = dict.fromkeys(LEVELS[e["kind"]] for e in row["evidence"])
            # A local fixture cannot turn a documented route into a shipped adapter.
            status = " · ".join(levels) or kind
            if row["kind"] == "documented_target" and levels:
                status = f"{kind} · {status}"
            anchor = row["id"]
            lines = [
                f'<details class="provider-entry" id="{anchor}">',
                f'<summary><strong>{html.escape(row["name"])}</strong> · {html.escape(row["surface"])}'
                f'<small>{html.escape(status)}</small></summary>',
                f'<p>{kind} · <a href="{source_link(row["source"], sha, files)}">Scope and source</a>'
                f' · <a href="#{anchor}">Link to this surface</a></p>',
            ]
            for observation in row["evidence"]:
                link = source_link(observation["source"], sha, files)
                lines.append(f'<p><strong>{LEVELS[observation["kind"]]}</strong> · {html.escape(observation["detail"])}'
                             f' <a href="{link}">Evidence</a></p>')
            if not row["evidence"]:
                lines.append('<p>Execution evidence for this entry: none recorded.</p>')
            if "review" in row:
                review = row["review"]
                if review not in data["reviewed_declarations"] or not re.fullmatch("[a-z0-9-]+", review):
                    raise ValueError("unknown declaration review")
                lines.append(f'<p><a href="#review-{review}">Pinned upstream declaration and digest</a></p>')
            task = f' ({html.escape(row["roadmap"])})' if row["roadmap"] else ""
            lines.extend([f'<p><strong>Limit</strong> · {html.escape(row["limit"])}</p>',
                          f'<p><strong>External check requested{task}</strong> · {html.escape(row["next"])}</p>',
                          '</details>'])
            parts.append("\n".join(lines))

    parts.append("## Reviewed declarations and upstream watch")
    for key, review in data["reviewed_declarations"].items():
        repo, rev, path, digest = (review[k] for k in ("repository", "revision", "path", "sha256"))
        if not (re.fullmatch(r"[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+", repo)
                and re.fullmatch("[0-9a-f]{40}", rev) and re.fullmatch("[0-9a-f]{64}", digest)
                and re.fullmatch(r"[A-Za-z0-9_./-]+", path) and ".." not in PurePosixPath(path).parts
                and re.fullmatch("[a-z0-9-]+", key)):
            raise ValueError("invalid immutable declaration identity")
        parts.append(f'<p id="review-{key}"><a href="https://github.com/{repo}/blob/{rev}/{path}">{repo} · {path}</a>. '
                     f'{html.escape(review["scope"])} SHA-256 <code>{digest}</code>.</p>')
    parts.append("The [scheduled comparison](" + f"{REPOSITORY}/blob/{sha}/scripts/check-vendor-contracts.py) "
                 "watches moving upstream documents. It checks selected names and types. "
                 "The shared Rust field inventory can hide a same-named field in another adapter. "
                 "The [Gemini v1beta REST check](https://generativelanguage.googleapis.com/$discovery/rest?version=v1beta) "
                 "checks the JSON response format, MIME enum, signed Parts and function arguments separately from the SDK. "
                 "Separate SDK checks compare selected Google tool and generation types, Anthropic tool results, "
                 "Ollama messages and calls, Mistral requests and tiers, and OpenAI Responses output and stream "
                 "union members. Deployment behavior and full event lifecycles need independent verification.")
    parts.append(f"[Provider registry]({REPOSITORY}/blob/{sha}/{REGISTRY}) · "
                 f"[Registry schema]({REPOSITORY}/blob/{sha}/conformance/provider-registry.schema.json) · "
                 f"format `1`, provider commit `{sha}`, registry SHA-256 `{hashlib.sha256(raw).hexdigest()}`.")
    return "\n\n".join(parts)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--providers", type=Path, default=ROOT.parent / "llmserde-providers")
    parser.add_argument("--write", action="store_true", help="update the committed documentation snapshot")
    args = parser.parse_args()
    sha = json.loads((ROOT / "release/manifest.json").read_bytes())["siblings"]["llmserde-providers"]["sha"]
    if not re.fullmatch("[0-9a-f]{40}", sha):
        parser.error("release manifest must pin providers by full commit")
    git = ["git", "-C", str(args.providers)]
    raw = subprocess.check_output(git + ["show", f"{sha}:{REGISTRY}"])
    files = set(subprocess.check_output(git + ["ls-tree", "-r", "--name-only", sha], text=True).splitlines())
    current = PAGE.read_text(encoding="utf-8")
    if current.count(BEGIN) != 1 or current.count(END) != 1 or current.index(BEGIN) >= current.index(END):
        parser.error("expected one delimited registry section")
    before, after = current.split(BEGIN)[0], current.split(END)[1]
    expected = before + BEGIN + "\n\n" + render(raw, sha, files) + "\n\n" + END + after
    if args.write:
        PAGE.write_text(expected, encoding="utf-8")
    elif expected != current:
        parser.exit(1, "Provider board is stale. Run with --write and review the diff.\n")
    print(f"Provider board matches {sha}")


if __name__ == "__main__":
    main()
