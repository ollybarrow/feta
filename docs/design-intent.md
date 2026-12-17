# Preserve design intent across edits

Use `review_intent` when a dimension, part or constraint has a reason that the next agent should understand. Each declaration pairs a stable ID and a short explanation with an optional measurement. A new review measures the current geometry. An earlier passing result never carries forward automatically.

## Find a regression

This guide needs a 100 mm rail to match the existing fixture. A candidate changes it to 95 mm. Send these lines in one `feta serve` session, or pass each `args` object to the named [MCP tool](agent-interfaces.md#mcp).

```jsonl
{"op":"load","args":{"scene":{"version":1,"name":"Guide","unit":"mm","parts":[{"name":"rail","shape":{"type":"box","size":[95,10,60]}}]}}}
{"op":"review_intent","args":{"ifRevision":1,"intents":[{"id":"envelope","why":"Match the stock fixture","parts":["rail"],"tool":"check_scale","args":{"part":"rail","unit":"mm","expectedSize":[100,10,60],"tolerance":0.05}}],"baseline":{"version":1,"name":"Guide","unit":"mm","parts":[{"name":"rail","shape":{"type":"box","size":[100,10,60]}}]}}}
```

The `envelope` status is `regressed`. Inspect `intents[0].baseline.result` and `intents[0].result` to see how the check changed. The current first-axis delta is about −5 mm. Pass an inline `scene` to test another candidate without loading it. For a check of the live session, `reviewedRevision` identifies the geometry tested. It is null for an inline candidate.

Supply the same declaration to a transaction to test a repair. This dry run leaves the session at revision 1.

```jsonl
{"op":"transaction","args":{"ifRevision":1,"dryRun":true,"steps":[{"op":"edit","args":{"name":"rail","changes":{"unit":"mm","shape":{"size":[100,10,60]}}}}],"intents":[{"id":"envelope","why":"Match the stock fixture","parts":["rail"],"tool":"check_scale","args":{"part":"rail","unit":"mm","expectedSize":[100,10,60],"tolerance":0.05}}]}}
```

Review the evidence. To adopt the change, send the transaction again with `dryRun:false` and the same `ifRevision`. The checks run again. A missing required part blocks adoption even if the measurement itself would pass.

## Declare and interpret requirements

- Provide 1–16 entries in `intents`. Give each a distinct `id` of up to 128 bytes and a nonblank `why` of up to 512 characters. Keep the same ID when the requirement stays the same.
- Optional `parts` names are required to exist, with exact case. Set the measured part, pair or region in the check's own `args`. For example, use `check_scale` with `expectedSize` for a fixed envelope, `verify_requirements` for [numeric bounds](variant-tools.md) or `visual_review` with `requiredParts` for [visibility](visual-review.md). Fix the camera when comparing visual evidence.
- Supply `tool` and `args` together. The transaction check list limits tool choices. Keep `ifRevision` and scene selection at the outer level. File output, repairs, embedded images in results and recursive checks are unavailable here.
- Leave both fields out for a human decision such as `{"id":"finish","why":"Confirm the handle feels smooth","parts":["handle"]}`. Manual declarations are ineligible as automatic transaction or repair guards. Keep them in the final review.
- `baseline` is an optional earlier scene. Feta applies the supplied rules to both scenes. If a rule changed, both measurements use the new rule.

| Status | Evidence |
| --- | --- |
| `passed` | Current check succeeds. |
| `failed` | Current check fails or a named part is missing. Inspect `missingParts`. |
| `regressed` | Baseline passed and current check fails. |
| `resolved` | Baseline failed and current check passes. |
| `unverified` | Human review is needed or the tool could not measure the requirement. Check `error` if present. |

`summary` counts each status separately. The overall `pass` requires every item to be `passed` or `resolved`. An invalid declaration rejects the request. None of these checks records human approval.

## Resume in another chat

When the user requests a handoff, pass the declarations to [project memory](project-memory.md). Keep the original input array for reuse. The output records contain evidence and are unsuitable as new input.

```jsonl
{"op":"save_project","args":{"project":"fixture","brief":"Fit the guide","includeScene":true,"intents":[{"id":"envelope","why":"Match the stock fixture","parts":["rail"],"tool":"check_scale","args":{"part":"rail","unit":"mm","expectedSize":[100,10,60],"tolerance":0.05}}]}}
{"op":"resume_project","args":{"project":"fixture","includeScene":true}}
```

These calls assume a fresh project name and a loaded scene. Saving and resuming only store or return data. Inspect saved declarations before reusing them. Use the returned `intents` with a new `review_intent` and pass the saved `scene` as `baseline` to compare with new geometry. Older projects without declarations resume with an empty list. Omitting `intents` on an update retains the prior list. Supply `[]` to clear it for that project revision. Earlier revisions remain available.
