# The Chaos Corpus

Inputs that broke a JSON parser, and what a correct parser must do with them.

Each vector carries a **tier** recording where it came from, because provenance
is what makes a corpus evidence rather than decoration:

| Tier | Meaning |
|---|---|
| `production` | A real model output that broke a real parser. The most credible tier. |
| `regression` | A defect found by audit or review, kept so it cannot return. Records the version that fixed it. |
| `fuzz` | A crash or hang found by the fuzz targets, promoted automatically. |
| `synthetic` | Hand-written to probe a boundary. |

## Vector format

```jsonc
{
  "name": "unique_name",
  "tier": "regression",
  "input": "…",                   // raw model output
  "expected_output": "…",         // canonical JSON, or omitted if it must fail
  "expect_error": true,           // set instead of expected_output
  "repair_truncation": true,      // opt into repair for this vector
  "salvage_nested": true,         // opt into nested salvage for this vector
  "fixed_in": "0.1.0",    // for regression vectors
  "note": "why this vector exists"
}
```

`expected_output` is compared as parsed JSON, not as text, so key order and
whitespace do not matter.

## Contributing

When a model output breaks your parser, do **not** fix the prompt. Add the raw
output here with `tier: "production"` and the value it should produce.

Vectors are never derived from what this implementation currently emits. A
fixture written to match the code cannot detect that the code is wrong — which
is precisely how an earlier audit found the suite green while real provider
payloads were being rejected.
