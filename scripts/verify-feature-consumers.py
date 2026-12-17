#!/usr/bin/env python3
"""Check core's public feature facade without dev-dependency feature unification.

Build isolated consumers and inspect their resolved graphs. No model calls or
registry-install claim. --out must name a new directory; receipts stay there.
"""
import argparse
import json
from pathlib import Path
import subprocess


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--core', type=Path, default=Path(__file__).resolve().parent.parent)
    parser.add_argument('--out', type=Path, required=True)
    parser.add_argument('--toolchain', default='stable')
    parser.add_argument('--offline', action='store_true')
    args = parser.parse_args()
    out = args.out.resolve()
    out.mkdir(parents=True, exist_ok=False)
    provider_groups = {'openai', 'anthropic', 'google', 'mistral', 'ollama'}
    profiles = ['default', 'none', *sorted(provider_groups), 'schema', 'all-providers']
    report = {'core': str(args.core.resolve()), 'toolchain': args.toolchain, 'results': []}
    for profile in profiles:
        root = out / profile
        (root / 'src').mkdir(parents=True)
        features = [] if profile in ('default', 'none') else [profile]
        (root / 'Cargo.toml').write_text(
            '[package]\nname="core-feature-consumer"\nversion="0.0.0"\nedition="2021"\n'
            '[workspace]\n[dependencies.llmserde]\n'
            f'path={json.dumps(str(args.core.resolve()))}\n'
            f'default-features={str(profile == "default").lower()}\n'
            f'features={json.dumps(features)}\n')
        source = 'fn main() { assert_eq!(llmserde::parse_llm_json::<bool>("true").unwrap(), true);'
        if profile in provider_groups or profile == 'all-providers':
            source += ' let _ = llmserde::types::ChatRequest::default();'
        if profile in ('openai', 'all-providers'):
            source += ' let _ = llmserde::providers::vllm::Vllm; let _ = llmserde::providers::llama_cpp::LlamaCpp;'
        if profile == 'schema':
            source += ' let _schema = llmserde::schema::json_schema_for::<bool>();'
        (root / 'src/main.rs').write_text(source + '}\n')
        cargo = ['cargo', '+' + args.toolchain]
        metadata_command = cargo + ['metadata', '--format-version', '1', '--manifest-path', str(root / 'Cargo.toml')]
        if args.offline:
            metadata_command.append('--offline')
        metadata = json.loads(subprocess.check_output(metadata_command, stderr=subprocess.PIPE))
        packages = {p['id']: p['name'] for p in metadata['packages']}
        nodes = metadata['resolve']['nodes']
        active_names = {packages[n['id']] for n in nodes}
        provider = next((n for n in nodes if packages[n['id']] == 'llmserde-providers'), None)
        active = set(provider['features']) if provider else set()
        expected = provider_groups if profile == 'all-providers' else set(features)
        # The facade deliberately exposes five Chat feature groups, not Responses.
        actual = active & (provider_groups | {'openai-responses', 'schema'})
        forbidden = active_names & {'reqwest', 'hyper', 'tokio', 'rustls', 'native-tls', 'openssl'}
        entry = {'profile': profile, 'provider_features': sorted(active), 'expected': sorted(expected),
                 'transport_dependencies': sorted(forbidden)}
        report['results'].append(entry)
        (out / 'evidence.json').write_text(json.dumps(report, indent=2) + '\n')
        if actual != expected or forbidden or (not expected and provider is not None):
            raise SystemExit(f'{profile}: unexpected dependency graph: {entry}')
        command = cargo + ['run', '--locked', '--manifest-path', str(root / 'Cargo.toml'),
                           '--target-dir', str(out / 'target')]
        if args.offline:
            command.append('--offline')
        with (root / 'build.log').open('w') as log:
            result = subprocess.run(command, stdout=log, stderr=subprocess.STDOUT)
        entry['exit_code'] = result.returncode
        (out / 'evidence.json').write_text(json.dumps(report, indent=2) + '\n')
        if result.returncode:
            raise SystemExit(f'{profile}: build failed; see {root / "build.log"}')
        print(f'{profile}: PASS', flush=True)


if __name__ == '__main__':
    main()
