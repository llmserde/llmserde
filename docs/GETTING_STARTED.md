# Getting started

Your model speaks text. Your application speaks types. LLMSerde brings the
model's JSON into your application's objects, with an inspectable report beside
each result. Keep your model SDK; supply the text where your code needs it.

## From proposed JSON arguments to your object

The existing
[MCP host recipe](https://github.com/llmserde/llmserde-client/tree/main/recipes/mcp-host)
uses `ForecastArgs` for a tool's arguments. Its first offline fixture assembles
this model proposal:

```json
{"location":"Boston, MA","days":3}
```

Start with the parsing step: turn those arguments into a `ForecastArgs` object
and access `location` and `days` in your code. The examples below print
`Boston, MA: 3 days` and reject `days: "three"` at the type boundary.

The full recipe adds checks before `tools/call`: it retains the tool's original
schema, validates the parsed arguments, converts them to `ForecastArgs`, then
revalidates the object intended for dispatch. For example, `days: 30` fits the
Rust `u8` field but fails the original schema's maximum of 14. These standalone
quickstarts run parsing and type conversion; they do not run that schema check
or call the tool.

All three examples parse supplied text offline: no model request, provider
account or hosted LLMSerde service. Rust deserializes into a Serde type;
Python and TypeScript use runtime decoders you supply. These paths share the
parsing contract while retaining their language's type semantics.

## Install

Choose just one path: [Rust](#rust-deserialize-and-inspect),
[Python](#python-compose-a-runtime-decoder),
[TypeScript / Node](#typescript-infer-from-runtime-validation), or
[CLI](#inspect-a-cli-result). Each section puts its dependencies next to its task.
Provider conversion, model transport and schema utilities are optional; none is
needed for these parsing examples.

**The Rust libraries are on crates.io at version 0.1.0.** Start with
[`llmserde-typed`](https://crates.io/crates/llmserde-typed/0.1.0) for the example
below or [`llmserde`](https://crates.io/crates/llmserde/0.1.0) for the parser API.
Use Rust 1.88 or newer. A Cargo project can use either directly.

**[Python wheels for 0.1.0](https://pypi.org/project/llmserde/0.1.0/) are on PyPI.** Use the
[Python example](#python-compose-a-runtime-decoder) without a Rust toolchain.
[`llmserde@0.1.0` is on npm](https://www.npmjs.com/package/llmserde/v/0.1.0). For Node.js or Python source builds,
start from the [sibling source checkouts](CONTRIBUTING-SETUP.md). For matching
bindings inputs, use the revisions in
[`llmserde-bindings/release/manifest.json`](https://github.com/llmserde/llmserde-bindings/blob/main/release/manifest.json).
Start source builds in the directory containing those checkouts.

The [release record](LAUNCH.md) tracks package availability and installation
checks. The report contract `acceptance-report/0.1` and provider corpus format
`v1` have their own versions. The [verification record](ACCEPTANCE-VERIFICATION.md)
identifies the platforms and revisions used for source tests.

## Rust: deserialize and inspect

Create a new Cargo project with the [published typed library](#install).

```bash
cargo new llmserde-example
cd llmserde-example
cargo add 'llmserde-typed@=0.1.0'
cargo add serde --features derive
```

Replace `src/main.rs` with this example, then run `cargo run`:

```rust
use llmserde_typed::{from_llm_with_report, ParseConfig};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ForecastArgs { location: String, days: u8 }

fn main() -> Result<(), Box<llmserde_typed::ParseRejection>> {
    let raw = r#"{"location":"Boston, MA","days":3}"#;
    let accepted = from_llm_with_report::<ForecastArgs>(raw, ParseConfig::new())?;
    let args: ForecastArgs = accepted.value;
    println!("{}: {} days", args.location, args.days);
    assert_eq!(accepted.report.checks["deserialization"], "passed");
    assert_eq!(accepted.report.checks["schema"], "not_run");
    assert_eq!(accepted.report.preservation["status"], "unknown");

    let invalid = r#"{"location":"Boston, MA","days":"three"}"#;
    let rejected = from_llm_with_report::<ForecastArgs>(invalid, ParseConfig::new())
        .err().expect("days must be an integer");
    assert_eq!(rejected.error["code"], "parse_failed");
    assert_eq!(rejected.error["stage"], "deserialization");
    println!("rejected at deserialization");

    let duplicate = r#"{"location":"Boston, MA","days":3,"days":30}"#;
    let rejected = from_llm_with_report::<ForecastArgs>(duplicate, ParseConfig::new())
        .err().expect("duplicate members are ambiguous");
    assert_eq!(rejected.error["code"], "duplicate_key");
    assert_eq!(rejected.report.checks["deserialization"], "not_run");
    println!("rejected duplicate before deserialization");
    Ok(())
}
```

Expected output: `Boston, MA: 3 days`, `rejected at deserialization`, then
`rejected duplicate before deserialization`. A lossy JSON decoder would keep
one of the two `days` values; the parser refuses the input instead.
`accepted.value` is your `ForecastArgs`, ready for ordinary Rust functions.
Serde checks the required fields, string and `u8`; `deny_unknown_fields` refuses
extra fields. The type permits days from 0 to 255. The recipe's narrower 1–14
schema constraint requires separate validation. Custom deserializer effects
remain outside the report's observation.

The [integration reference](INTEGRATION-REFERENCE.md) covers the Rust integration
path and distinguishes the Python/Node parsing and validation entry points.
It is a focused reference, not a complete API inventory.

## Python: compose a runtime decoder

Install [llmserde 0.1.0 from PyPI](https://pypi.org/project/llmserde/0.1.0/) in a new directory using
CPython 3.10 or newer. In a POSIX shell, run

```bash
python3 -m venv .venv
. .venv/bin/activate
python -m pip install llmserde==0.1.0
```

On Windows x64, run `py -3 -m venv .venv` and then
`.\.venv\Scripts\python.exe -m pip install llmserde==0.1.0`.
Use `.\.venv\Scripts\python.exe example.py` to run the example on Windows.

If a wheel is unavailable for your platform, you can try building one locally.
From the [source checkouts](#install), use a fresh POSIX virtual environment
and the Rust toolchain.

```bash
python3 -m venv .venv
. .venv/bin/activate
python -m pip install 'maturin==1.15.0'
cd llmserde-bindings/python
maturin build --release --locked --out "$VIRTUAL_ENV/wheels"
python -m pip install --no-index "$VIRTUAL_ENV"/wheels/llmserde-0.1.0-*.whl
```

After either installation path, save the following as `example.py` and run `python example.py` in the active environment.

```python
from dataclasses import dataclass
import llmserde

@dataclass(frozen=True)
class ForecastArgs:
    location: str
    days: int

def decode_forecast(value) -> ForecastArgs:
    if not isinstance(value, dict) or set(value) != {"location", "days"}:
        raise ValueError("expected location and days")
    if type(value["location"]) is not str or type(value["days"]) is not int:
        raise ValueError("expected a string location and integer days")
    if not 0 <= value["days"] <= 255:
        raise ValueError("days must fit the recipe's u8 field")
    return ForecastArgs(value["location"], value["days"])

raw = '{"location":"Boston, MA","days":3}'
result = llmserde.parse_with_report(raw, decoder=decode_forecast)
assert result["status"] == "accepted"
args = result["value"]
print(f"{args.location}: {args.days} days")
assert result["report"]["checks"]["application_type"] == "passed"
assert result["report"]["checks"]["schema"] == "not_run"
assert result["report"]["preservation"]["status"] == "unknown"
invalid = '{"location":"Boston, MA","days":"three"}'
rejected = llmserde.parse_with_report(invalid, decoder=decode_forecast)
assert rejected["error"]["code"] == "application_type_rejected"
print(rejected["error"]["code"])
duplicate = '{"location":"Boston, MA","days":3,"days":30}'
refused = llmserde.parse_with_report(duplicate, decoder=decode_forecast)
assert refused["report"]["checks"]["application_type"] == "not_run"
print(refused["error"]["code"])
```

Expected output: `Boston, MA: 3 days`, `application_type_rejected`, then
`duplicate_key`; the decoder never sees the ambiguous input. The callback validates fields and constructs your
dataclass; annotations alone do not validate. It requires an exact Python
`int`, excluding booleans and floats, within the Rust field's range. It does not
check the schema's maximum of 14. Callback rejection retains the parsing
evidence. When recording this result, serialize the dataclass explicitly;
arbitrary Python objects are not automatically JSON envelopes.

## TypeScript: infer from runtime validation

The seven npm targets are Linux x64 and ARM64 with glibc or musl, macOS x64 and ARM64, and Windows ARM64.
**Windows x64 requires a source build**, including x64 Node on Windows ARM64.
Use `node -p "process.platform + ' ' + process.arch"` to check which Node executable you run.

On a supported platform with Node 24, keep optional dependencies enabled.
In a new directory, run

```bash
npm init -y
npm install --save-exact llmserde@0.1.0
```

Save `example.mts` in that directory. The example uses the package import.

For a source build, start with the [source checkouts](#install) and Rust.
On Windows x64, use the MSVC Rust toolchain with the Visual Studio C++ build tools.
From the directory containing the checkouts, run

```bash
cd llmserde-bindings/node
node ../scripts/node-tools.mjs install
node ../scripts/node-tools.mjs napi build --platform --release
```

For the source build, save `example.mts` alongside `report.js` and change the
example import from `llmserde/report.js` to `./report.js`.
Run `node example.mts`. Node strips the type annotations. The callback checks
the value at runtime.

```typescript
import { parseWithReport } from 'llmserde/report.js'

type ForecastArgs = { location: string; days: number }

function decodeForecast(value: unknown): ForecastArgs {
  if (typeof value !== 'object' || value === null
      || !('location' in value) || !('days' in value)
      || Object.keys(value).length !== 2
      || typeof value.location !== 'string' || typeof value.days !== 'number'
      || !Number.isInteger(value.days) || value.days < 0 || value.days > 255) {
    throw new Error('expected a string location and integer days in 0..255')
  }
  return { location: value.location, days: value.days }
}

const raw = '{"location":"Boston, MA","days":3}'
const result = parseWithReport(raw, decodeForecast)
if (result.status === 'accepted') {
  const args: ForecastArgs = result.value
  console.log(`${args.location}: ${args.days} days`)
  console.log(result.report.checks.application_type, result.report.checks.schema)
} else {
  throw new Error('expected acceptance')
}
const invalid = '{"location":"Boston, MA","days":"three"}'
const rejected = parseWithReport(invalid, decodeForecast)
if (rejected.status === 'rejected') {
  console.log(rejected.error.code)
} else {
  throw new Error('expected runtime decoder rejection')
}
const duplicate = '{"location":"Boston, MA","days":3,"days":30}'
const refused = parseWithReport(duplicate, decodeForecast)
if (refused.status === 'rejected') {
  console.log(refused.error.code, refused.report.checks.application_type)
} else {
  throw new Error('expected duplicate rejection')
}
```

Expected output: `Boston, MA: 3 days`, `passed not_run`,
`application_type_rejected`, then `duplicate_key not_run`.
A type assertion alone performs no runtime check. This callback accepts integer
JavaScript Numbers from 0 to 255; `3` and `3.0` are the same Number, unlike the
Python decoder's distinction between `int` and `float`. The schema's maximum of
14 is still a separate check. These examples keep each language's native type
semantics. Synchronous decoder effects remain opaque to the report.

In all three languages an accepted report is evidence, not the final decision.
The application still decides whether to act: for example, refusing a value whose
`disposition` is `recovered`, or one whose `transformations.operations` show
extraction from surrounding prose when it requires whole-input JSON. Keep that
decision next to the unchanged report rather than editing the report.

## Use your existing runtime validator

Already use Pydantic or Zod? The executable
[runtime-validator recipes](https://github.com/llmserde/llmserde-bindings/blob/main/recipes/README.md)
show the same callback boundary with strict validation and explicit application
refusal of recovery. Rust, Python and Node are the available language surfaces;
[RFC 0006](rfcs/0006-typed-admission-across-languages.md) proposes a C ABI for more
languages. That ABI has not shipped.

## Own your contract

The model proposes a forecast request; your type defines the object your code
uses. Your original schema restricts `days` to 1–14, and your application decides
whether to invoke the tool. Each part has a concrete owner:

| Your choice | Where it takes effect |
|---|---|
| Declared type or runtime decoder | Serde in Rust; your callback in Python/Node |
| Parsing policy | Candidate selection, bounded input and explicit recovery controls |
| Original JSON Schema and validator | A separate local check when your contract requires it |
| Application rules | Your decision after parsing, such as permission to invoke the tool |

The default normalized policy accepts the clean JSON above. It can also extract
JSON from surrounding prose and remove trailing commas, while rejecting competing
candidates, duplicate keys and unsafe integers. The MCP recipe adds a
`NativeStrict` host profile for native tool arguments because parser acceptance
alone does not require whole-input strict JSON. Recovery is a separate opt-in,
described [below](#recovery-requires-a-decision).

Keep an original schema when preparing a provider-facing projection. Validate
against that original, and revalidate a transformed value before dispatch when
the schema must hold there. The [schema guide](SCHEMA-GUARANTEES.md) connects
these checks; the [MCP recipe](rfcs/0005-mcp-acceptance-boundary.md) executes the
sequence with a real SDK exchange offline. Parser reports do not automatically
run schema or application-rule checks, and their `not_run` fields should stay
visible beside your separate results.

## Read the report

For `prefix {"a":1,} suffix`, the accepted value is `{"a":1}`. This excerpt
from the [complete reference envelope](https://github.com/llmserde/llmserde/blob/main/contract/expected-envelopes.json)
shows why acceptance and preservation are different claims (other fields omitted):

```json
{
  "status": "accepted",
  "value": {"a": 1},
  "report": {
    "disposition": "accepted",
    "outcome": {"was_repaired": false, "was_salvaged": false, "was_extracted": false},
    "checks": {"deserialization": "passed", "schema": "not_run"},
    "selection": {"input_span": [7, 15]},
    "transformations": {"coverage": "observed_pipeline", "operations": [
      {"code": "extract_candidate", "input_span": [7, 15]},
      {"code": "syntax_normalization", "input_span": [7, 15]}
    ]},
    "preservation": {"status": "unknown", "scope": null, "losses": null},
    "provider": {"status": "unavailable"}
  }
}
```

`was_repaired: false` only says truncation repair was not used. It does not say
that the comma or surrounding prose survived. `was_extracted` specifically
records fence origin, not all text extraction. Unknown coverage must not be
interpreted as verified preservation or successful provider completion.

To investigate a result later, retain the supplied text and identify the parser
configuration and decoder. [Replay a captured input](REPRODUCE.md#recheck-captured-output)
shows a local recheck without another model request; the
[portable fixtures](REPRODUCE.md#replay-the-acceptance-contract-envelopes) let you
compare the parser contract across Rust, Python and Node.

## Recovery requires a decision

Python uses independent `repair_truncation` and `salvage_nested` options;
TypeScript uses `repairTruncation` and `salvageNested`. Both default off on the
report API. Inspect `report.disposition == "recovered"` before accepting a repair.
CLI: `sanitize --report --repair-truncation`, with separate `--salvage-nested`.
Rejections emit an envelope and exit 1. The default normalized policy refuses
multiple candidates, duplicate keys, and unsafe integers before conversion. See [the contract](rfcs/0004-acceptance-report.md).

## Inspect a CLI result

On Debian or Ubuntu **amd64** with glibc 2.34 or newer, follow the
[signed APT repository instructions](https://llmserde.org/apt/) to verify
the archive key and add its source. Then install the package with
`sudo apt install llmserde-cli` or `sudo aptitude install llmserde-cli`.
The [CLI release guide](https://github.com/llmserde/llmserde-cli/blob/80ab6124ccfb808c340e41e7a02a631a286faf28/APT.md)
also covers the standalone .deb download and SHA-256 verification.

With Rust and Cargo, install [llmserde-cli 0.1.0](https://crates.io/crates/llmserde-cli/0.1.0)
from crates.io. The lockfile pins the dependencies used for the release.

```bash
cargo install --locked llmserde-cli --version 0.1.0
```

For a local build from [sibling checkouts](CONTRIBUTING-SETUP.md), run
`cargo install --locked --path llmserde-cli` from their parent directory.

With Cargo's binary directory on your `PATH`, try a trailing comma.

```bash
printf '%s' '{"ok": true,}' | llmserde-cli sanitize --report
```

Expected: an accepted envelope with `value: {"ok": true}`, recorded
normalization, `schema: not_run` and preservation `unknown`. No model call runs.

Core parsing removes prose fences, comments and trailing commas. Truncation
repair is explicit (`--repair-truncation`) and reported; inspect approximation
flags in the Rust API when exactness matters.

## Call a model

Export your own `OPENAI_API_KEY` or `ANTHROPIC_API_KEY` in the shell. Substitute
a model available to your account; llmserde forwards model IDs without aliases.

```bash
llmserde-cli chat --provider openai --model "$OPENAI_MODEL" 'Say hello.'
llmserde-cli stream --provider anthropic --model "$ANTHROPIC_MODEL" 'Say hello.'
```

`chat --request FILE` accepts a canonical ChatRequest. `--schema FILE` validates
the answer locally; it does not itself ask a provider for constrained output.
Configure the request's response format to request provider-side constraints.

## Use native Responses

Create `request.json` with a model available to your account:

```json
{
  "model": "YOUR_MODEL_ID",
  "input": "Return a short greeting.",
  "store": false
}
```

```bash
llmserde-cli responses --request request.json
llmserde-cli responses --request request.json --stream
```

The first prints the full response JSON; the second prints one native event per
line. Unknown tool items and events remain visible. The command selects the
stream mode even if the file says otherwise. `--base-url` includes `/v1`.
Credentials come from `LLMSERDE_OPENAI_API_KEY` then `OPENAI_API_KEY`, or a variable
named by `--api-key-env`. No API key is needed to run offline tests.

Provider failures, incomplete/cancelled responses and truncated streams exit 4;
request-file/configuration/output failures exit 3. A queued background response
is returned as queued; this CLI does not poll it to completion.

## Rust entry points

- `llmserde::parse_llm_json::<T>` parses into your own deserializable type.
- `llmserde-providers` converts canonical Chat types without networking.
- `llmserde-client::ProviderClient` provides `chat` and `chat_stream`.
- `llmserde-client::ResponsesClient` provides `respond` and `respond_stream` over
  `llmserde_client::responses::ResponseRequest` and native Responses types.

The client defaults to a 16 MiB success-body limit and a 64 KiB error-body limit,
configurable independently through `ResponseLimits`. Redirects are disabled.
Streaming uses the core parser/assembler limits and a bounded channel. Oversized
assembled events are errors, and dropping the receiver cancels the transfer.
Retries and conversation/tool loops belong to your application.

See [provider support](SUPPORT.md), [launch gates](LAUNCH.md) and
[architecture](ARCHITECTURE.md) before choosing an integration surface.

## Competing actions and numeric identities

`{"workspace":"x"} {"workspace":7}` is rejected as `ambiguous_candidates`.
Choosing `first` explicitly selects the first object even if a runtime decoder
rejects its workspace type. There is no fallback to the second action.

Duplicate names (including escaped equivalents) are rejected before map
conversion. Integral values beyond ±9,007,199,254,740,991 are rejected. Fractions
use binary64, not exact decimal arithmetic; preservation remains unknown.
See the [contract](rfcs/0004-acceptance-report.md) before relying on numeric IDs.

## More offline and existing-provider paths

The installed CLI now offers `batch` for JSONL records carrying model-output text,
and `preflight` for offline configuration inspection. Both commands exist in a
parsing-only build; preflight reports unavailable model features explicitly.
The model-enabled build includes named Qwen and Kimi Chat profiles alongside HF.
See the [CLI guide](https://github.com/llmserde/llmserde-cli/blob/main/README.md)
for exact record format, bounds, exit behavior and credential conventions.

Keep an existing Python/Node SDK and use the
[Pydantic/Zod callback recipes](https://github.com/llmserde/llmserde-bindings/blob/main/recipes/README.md)
for application-type validation. They preserve parsing evidence and put later
application refusal outside the upstream envelope. What the release has evidence
for, and what it does not, is in [public evidence](PUBLIC-EVIDENCE.md).
