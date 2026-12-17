#!/usr/bin/env python3
"""Linux Rust package verification, using immutable HEAD snapshots.

Requires Python >=3.11, Cargo/Rust, git, and Linux unshare with user/network
namespaces. Never publishes. A supported crates.io [patch] points exclusively
to extracted Cargo archives. This does NOT prove crates.io availability,
registry resolution, or public installation. All output lives in a new --out
outside the family checkout. Working-tree edits are never packaged.
"""
import argparse
import hashlib
import io
import json
from pathlib import Path
import platform
import shutil
import subprocess
import sys
import tarfile
import time
import tomllib

REPOS = ['llmserde-jsonschema', 'llmserde-providers', 'llmserde', 'llmserde-typed', 'llmserde-client', 'llmserde-cli']


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest() if path.exists() else None


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--family', type=Path, default=Path(__file__).resolve().parents[2])
    parser.add_argument('--out', type=Path, required=True)
    args = parser.parse_args()
    family, out = args.family.resolve(), args.out.resolve()
    if out.exists() or out.is_relative_to(family):
        parser.error('--out must be new and outside the family checkout')
    out.mkdir(parents=True)
    logs = out / 'logs'
    logs.mkdir()
    evidence = {'status': 'running', 'scope': 'local packaged-source verification; not public registry verification',
                'platform': platform.platform(), 'sources': {}, 'commands': [], 'artifacts': {},
                'limits': ['Only this host executes; no cross-platform result is implied.',
                           'crates.io patches resolve unpublished siblings to extracted archives, not the registry.',
                           'Initial package resolution may update snapshot lock metadata; original and final locks are identified.',
                           'No release tags, publication, settings changes or live-provider calls.']}

    def save():
        (out / 'evidence.json').write_text(json.dumps(evidence, indent=2) + '\n')

    def run(argv, cwd=out, input=None):
        number = len(evidence['commands']) + 1
        log = logs / f'{number:03}.log'
        item = {'argv': list(map(str, argv)), 'cwd': str(cwd), 'log': str(log)}
        evidence['commands'].append(item)
        print(f'[{number}] ' + ' '.join(item['argv']), flush=True)
        started = time.monotonic()
        result = subprocess.run(item['argv'], cwd=cwd, text=True, input=input, capture_output=True)
        item.update(exit_code=result.returncode, seconds=round(time.monotonic() - started, 3))
        log.write_text(result.stdout + result.stderr)
        save()
        if result.returncode:
            raise RuntimeError(f'command {number} failed; see {log}: {result.stderr[-1800:]}')
        return result.stdout

    extracted = {}

    def patch_config():
        config = out / 'patches.toml'
        config.write_text('[patch.crates-io]\n' + ''.join(
            f'{json.dumps(name)} = {{ path = {json.dumps(str(path))} }}\n'
            for name, path in sorted(extracted.items())))
        return config

    def cargo(args_, cwd):
        return run(['cargo', *args_, '--config', patch_config()], cwd=cwd)

    try:
        evidence['rustc'] = run(['rustc', '--version']).strip()
        evidence['cargo'] = run(['cargo', '--version']).strip()
        evidence['minimum_rustc'] = run(['rustc', '+1.88.0', '--version']).strip()
        run(['unshare', '--user', '--map-root-user', '--net', 'true'])
        snapshots = out / 'snapshots'
        snapshots.mkdir()
        manifests = {}
        for name in REPOS:
            repo = family / name
            sha = run(['git', 'rev-parse', 'HEAD'], cwd=repo).strip()
            dirty = run(['git', 'status', '--porcelain'], cwd=repo)
            if dirty:
                raise RuntimeError(f'{name} has working-tree changes; commit them before packaging')
            data = subprocess.check_output(['git', '-C', str(repo), 'archive', sha])
            dest = snapshots / name
            dest.mkdir()
            with tarfile.open(fileobj=io.BytesIO(data)) as archive:
                archive.extractall(dest, filter='data')
            manifest = tomllib.loads((dest / 'Cargo.toml').read_text())
            manifests[name] = manifest
            evidence['sources'][name] = {'sha': sha, 'dirty': False, 'version': manifest['package']['version'],
                'manifest_sha256': digest(dest / 'Cargo.toml'), 'original_lock_sha256': digest(dest / 'Cargo.lock')}
        # Include optional and target-specific normal/build edges. Dev-only
        # backedges do not create a registry publication cycle.
        edges, dev_edges = {}, {}
        for name, manifest in manifests.items():
            edges[name], dev_edges[name] = set(), set()
            tables = [manifest, *manifest.get('target', {}).values()]
            for table in tables:
                for kind in ['dependencies', 'build-dependencies', 'dev-dependencies']:
                    for alias, dependency in table.get(kind, {}).items():
                        package = dependency.get('package', alias) if isinstance(dependency, dict) else alias
                        if package in manifests:
                            (dev_edges if kind == 'dev-dependencies' else edges)[name].add(package)
        order, remaining = [], set(manifests)
        while remaining:
            ready = sorted(name for name in remaining if not (edges[name] & remaining))
            if not ready:
                raise RuntimeError('normal/build dependency cycle: ' + repr(edges))
            order.extend(ready)
            remaining.difference_update(ready)
        evidence.update(release_order=order, normal_build_edges={k: sorted(v) for k, v in edges.items()},
                        development_edges={k: sorted(v) for k, v in dev_edges.items()})
        packages = out / 'packages'
        packages.mkdir()
        target = out / 'target'
        for name in order:
            source = snapshots / name
            # Cargo checks normalized registry requirements during packaging.
            # The patch can change lock bookkeeping, so allow resolution in
            # this disposable immutable-source snapshot and record both locks.
            cargo(['package', '--no-verify', '--target-dir', target], source)
            version = manifests[name]['package']['version']
            archive = target / 'package' / f'{name}-{version}.crate'
            saved = packages / archive.name
            shutil.copyfile(archive, saved)
            with tarfile.open(saved) as tar:
                tar.extractall(packages, filter='data')
            extracted[name] = packages / f'{name}-{version}'
            normalized = tomllib.loads((extracted[name] / 'Cargo.toml').read_text())
            for table in [normalized, *normalized.get('target', {}).values()]:
                for kind in ['dependencies', 'build-dependencies', 'dev-dependencies']:
                    for dependency in table.get(kind, {}).values():
                        if isinstance(dependency, dict) and 'path' in dependency:
                            raise RuntimeError(f'packaged manifest retains development path: {name}')
            evidence['artifacts'][name] = {'path': str(saved), 'sha256': digest(saved),
                'normalized_manifest_sha256': digest(extracted[name] / 'Cargo.toml'),
                'packaged_lock_sha256': digest(extracted[name] / 'Cargo.lock'),
                'snapshot_resolved_lock_sha256': digest(source / 'Cargo.lock')}
            save()
        # Separate roots prevent dev-dependency feature unification from hiding
        # broken optional-provider boundaries in the distributed crate.
        for toolchain in ['stable', '1.88.0']:
            run(['python3', extracted['llmserde-providers'] / 'scripts/verify-feature-consumers.py',
                 '--providers', extracted['llmserde-providers'],
                 '--schema', extracted['llmserde-jsonschema'],
                 '--out', out / ('provider-consumers-' + toolchain),
                 '--toolchain', toolchain, '--offline'])
        # Resolve local archive patches, then run locked builds from those
        # resolved inputs. No source snapshot path appears in this patch map.
        for name in order:
            cwd = extracted[name]
            cargo(['build', '--all-features', '--target-dir', target], cwd)
            evidence['artifacts'][name]['packaged_lock_sha256'] = digest(cwd / 'Cargo.lock')
            cargo(['build', '--locked', '--offline', '--all-features', '--target-dir', target], cwd)
            cargo(['+1.88.0', 'check', '--locked', '--offline', '--all-features', '--target-dir', target], cwd)
        # Test the exact unpacked sources as well as building them. This catches
        # omitted regression fixtures and dependencies that development checkouts
        # can accidentally supply. All sibling patches point to these archives.
        for name in order:
            cargo(['test', '--locked', '--offline', '--all-features', '--target-dir', target], extracted[name])
        installs = {}
        for mode, features in [('model', ['--all-features']), ('parsing', ['--no-default-features'])]:
            install = out / ('install-' + mode)
            cargo(['install', '--path', extracted['llmserde-cli'], '--root', install,
                   '--locked', '--offline', '--target-dir', target, *features], out)
            binary = install / 'bin/llmserde-cli'
            installs[mode] = {'path': str(binary), 'sha256': digest(binary)}
            verifier = extracted['llmserde-cli'] / 'scripts/verify-installed-cli.py'
            command = ['python3', verifier, binary]
            if mode == 'parsing':
                command = ['unshare', '--user', '--map-root-user', '--net', *command, '--parsing-only']
            installs[mode]['journey'] = run(command).strip()
        evidence['installed_cli'] = installs
        # A real downstream crate knows only package names and versions. Its
        # runtime test calls core and typed from packaged library contents.
        consumer = out / 'consumer'
        (consumer / 'src').mkdir(parents=True)
        (consumer / 'Cargo.toml').write_text('[package]\nname="standalone-parser-consumer"\nversion="0.0.0"\nedition="2021"\n[dependencies]\n'
            + ''.join(f'{json.dumps(n)} = {{ version = "={manifests[n]["package"]["version"]}", default-features = false }}\n' for n in ['llmserde', 'llmserde-typed'])
            + 'serde = {version="1",features=["derive"]}\nserde_json="1"\n')
        for fixture in ['acceptance-cases.json', 'expected-envelopes.json']:
            shutil.copyfile(extracted['llmserde'] / 'contract' / fixture, consumer / 'src' / fixture)
        evidence['acceptance_vectors'] = {fixture: digest(consumer / 'src' / fixture)
            for fixture in ['acceptance-cases.json', 'expected-envelopes.json']}
        (consumer / 'src/main.rs').write_text('''use serde::Deserialize;
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Action { a: u64 }
fn main() {
 let accepted = llmserde::parse_with_report::<Action>("{\\"a\\":1}", Default::default()).unwrap();
 assert_eq!(accepted.value.a, 1);
 let typed = llmserde_typed::from_llm_with_report::<Action>("{\\"a\\":1}", Default::default()).unwrap();
 assert_eq!(typed.value.a, 1);
 let report = serde_json::to_value(typed).unwrap();
 assert_eq!(report["report"]["preservation"]["status"], "unknown");
 let rejected = llmserde::parse_with_report::<Action>("{\\"a\\":\\"wrong\\"}", Default::default()).unwrap_err();
 assert_eq!(serde_json::to_value(rejected).unwrap()["status"], "rejected");
 let cases: Vec<serde_json::Value> = serde_json::from_str(include_str!("acceptance-cases.json")).unwrap();
 let expected: serde_json::Value = serde_json::from_str(include_str!("expected-envelopes.json")).unwrap();
 for case in &cases {
   let config = llmserde::ParseConfig::new()
     .with_candidate_selection(match case["selection"].as_str() {
       Some("first") => llmserde::CandidateSelection::First,
       Some("last") => llmserde::CandidateSelection::Last,
       _ => llmserde::CandidateSelection::RejectAmbiguous,
     })
     .with_json5_fallback(false)
     .with_repair_truncated(case["repair"].as_bool().unwrap_or(false))
     .with_salvage_nested(case["salvage"].as_bool().unwrap_or(false));
   let input = case["raw"].as_str().unwrap();
   for result in [llmserde::parse_with_report::<serde_json::Value>(input, config.clone()),
                  llmserde_typed::from_llm_with_report::<serde_json::Value>(input, config)] {
     let envelope = match result { Ok(value) => serde_json::to_value(value).unwrap(),
                                  Err(error) => serde_json::to_value(error).unwrap() };
     assert_eq!(envelope, expected[case["id"].as_str().unwrap()], "{}", case["id"]);
   }
 }
 println!("PASS packaged core+typed: {} complete envelopes each, application decoder and rejection", cases.len());
}
'''.replace('Debug, Deserialize', 'Debug, Deserialize, serde::Serialize'))
        cargo(['build', '--target-dir', target], consumer)
        evidence['consumer_lock_sha256'] = digest(consumer / 'Cargo.lock')
        cargo(['build', '--locked', '--offline', '--target-dir', target], consumer)
        evidence['library_consumer'] = run(['unshare', '--user', '--map-root-user', '--net', target / 'debug/standalone-parser-consumer']).strip()
        prohibited = {'reqwest', 'hyper', 'hyper-util', 'rustls', 'native-tls', 'openssl', 'tokio', 'llmserde-client'}
        graphs = {}
        for name, cwd, flags in [('parser-consumer', consumer, []), ('parsing-cli', extracted['llmserde-cli'], ['--no-default-features'])]:
            graph = cargo(['tree', '--locked', '--offline', '--edges', 'normal,build', '--prefix', 'none', '--format', '{p}', *flags], cwd)
            dependencies = {line.split()[0] for line in graph.splitlines() if line.strip()}
            unexpected = dependencies & prohibited
            if unexpected:
                raise RuntimeError(f'{name} links transport: {sorted(unexpected)}')
            path = out / (name + '-dependencies.txt')
            path.write_text(graph)
            graphs[name] = {'path': str(path), 'sha256': digest(path), 'transport_dependencies': []}
        evidence['dependency_independence'] = graphs
        evidence['patch_config_sha256'] = digest(patch_config())
        evidence['status'] = 'passed-packaged-source-verification'
        save()
        print('PASS packaged-source verification: ' + str(out / 'evidence.json'))
    except Exception as error:
        evidence.update(status='failed', failure=str(error))
        save()
        print(str(error), file=sys.stderr)
        return 1
    return 0


if __name__ == '__main__':
    raise SystemExit(main())
