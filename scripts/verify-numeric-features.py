#!/usr/bin/env python3
"""Consumer feature-unification regressions; no dev-dependency feature inheritance."""
import argparse,hashlib,json,subprocess,tempfile
from pathlib import Path
root=Path(__file__).resolve().parents[1]
p=argparse.ArgumentParser();p.add_argument('--core',type=Path,default=root);p.add_argument('--providers',type=Path,default=root.parent/'llmserde-providers');p.add_argument('--schema',type=Path,default=root.parent/'llmserde-jsonschema');p.add_argument('--target-dir',type=Path,required=True);a=p.parse_args()
with tempfile.TemporaryDirectory(prefix='llmserde-numeric-features-') as tmp:
 dest=Path(tmp);(dest/'tests').mkdir();(dest/'tests/policy.rs').write_bytes((root/'tests/numeric_feature_policy.rs').read_bytes())
 (dest/'Cargo.toml').write_text('[package]\nname="numeric-feature-consumer"\nversion="0.0.0"\nedition="2021"\n[workspace]\n[features]\nprecision=["serde_json/arbitrary_precision"]\nroundtrip=["serde_json/float_roundtrip"]\n[dependencies]\nllmserde={path='+json.dumps(str(a.core.resolve()))+',default-features=false}\nserde={version="1",features=["derive"]}\nserde_json="1"\n[patch.crates-io]\n'+''.join(name+'={path='+json.dumps(str(path.resolve()))+'}\n' for name,path in [('llmserde',a.core),('llmserde-providers',a.providers),('llmserde-jsonschema',a.schema)]))
 for features in [[],['--features','precision'],['--features','roundtrip'],['--features','precision,roundtrip']]:
  subprocess.run(['cargo','test','--offline','--manifest-path',str(dest/'Cargo.toml'),'--target-dir',str(a.target_dir.resolve()),*features],check=True)
 print('Consumer lock SHA256:',hashlib.sha256((dest/'Cargo.lock').read_bytes()).hexdigest())
 print('PASS four isolated consumer feature configurations (default, precision, roundtrip, both)')
