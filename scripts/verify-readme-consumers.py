#!/usr/bin/env python3
"""Execute each README Cargo alternative in an isolated consumer.

Source-tree check: patches use the specified family, not public registries.
"""
import argparse,json,re,subprocess,tempfile,tomllib
from pathlib import Path
root=Path(__file__).resolve().parents[1]
p=argparse.ArgumentParser();p.add_argument('--family',type=Path,default=root.parent);p.add_argument('--target-dir',type=Path,required=True);a=p.parse_args()
blocks=re.findall(r'```toml\n(.*?)\n```', (root/'README.md').read_text(),re.S)
code='''use llmserde::{parse_with_report, ParseConfig};
use serde::Deserialize;
#[derive(Deserialize)] struct Action { tool: String, args: Vec<String> }
fn main() {
 let accepted = parse_with_report::<Action>(r#"Here: {"tool":"read_file","args":["src/lib.rs",],}"#, ParseConfig::new()).unwrap();
 assert_eq!(accepted.value.tool,"read_file"); assert_eq!(accepted.value.args,vec!["src/lib.rs"]);
 assert_eq!(accepted.report.checks["deserialization"],"passed");
 assert_eq!(accepted.report.preservation["status"],"unknown");
 assert!(parse_with_report::<serde_json::Value>(r#"{"city":"Paris"} {"city":"Rome"}"#,ParseConfig::new()).is_err());
 match parse_with_report::<serde_json::Value>("not json at all",ParseConfig::new()) {
  Ok(value)=>{serde_json::to_string(&value).unwrap();}, Err(error)=>{serde_json::to_string(&error).unwrap();}
 }
}
'''
with tempfile.TemporaryDirectory(prefix='llmserde-readme-') as tmp:
 for index,block in enumerate(blocks):
  parsed=tomllib.loads(block); assert len(parsed['dependencies'])>=1
  path=Path(tmp)/str(index);(path/'src').mkdir(parents=True)
  if 'package' not in parsed:block='[package]\nname="readme-consumer"\nversion="0.0.0"\nedition="2021"\n'+block
  for dependency,line in [('serde','serde = {version="1",features=["derive"]}'),('serde_json','serde_json="1"')]:
   if dependency not in parsed['dependencies']:block+='\n'+line+'\n'
  block+='\n[patch.crates-io]\n'+''.join(f'{name}={{path={json.dumps(str((a.family/name).resolve()))}}}\n' for name in ['llmserde','llmserde-providers','llmserde-jsonschema'])
  (path/'Cargo.toml').write_text(block);(path/'src/main.rs').write_text(code)
  subprocess.run(['cargo','run','--offline','--quiet','--manifest-path',str(path/'Cargo.toml'),'--target-dir',str(a.target_dir.resolve())],check=True)
print(f'PASS {len(blocks)} independent README manifests and report/rejection examples; source patches, not registry verification')
