# Recover from a failed agent call

When a Feta operation fails, read `error.code`, `error.message` and any existing evidence in `error.report`. The optional `error.report.recovery` object offers a read-only next step. Feta never executes that suggestion on its own. For a successful call with `pass:false`, inspect the failed checks instead.

## Correct a misspelled part

Try these [JSON Lines](agent-interfaces.md#json-lines) requests on a new `feta serve` connection. The second line intentionally misspells `cover`.

```jsonl
{"op":"put","args":{"part":{"name":"cover","unit":"mm","shape":{"type":"box","center":[30,-28,9],"size":[12,16,2]}}}}
{"op":"edit","args":{"ifRevision":1,"name":"cvoer","changes":{"unit":"mm","shape":{"center":[41,-28,9]}}}}
```

The error keeps the original message. Its `report.recovery` contains the following suggestions.

```json
{
  "kind": "unknown_part",
  "guidance": "Review the loaded parts and confirm the intended name.",
  "suggestedPart": "cover",
  "nextCall": {
    "op": "scene_context",
    "args": {"ifRevision":1,"unit":"mm","parts":["cover"]}
  },
  "dryRun": {
    "op": "transaction",
    "args": {
      "ifRevision":1,
      "dryRun":true,
      "steps":[{"op":"edit","args":{"name":"cover","changes":{"unit":"mm","shape":{"center":[41,-28,9]}}}}]
    }
  }
}
```

1. Inspect and send `nextCall` to confirm the intended part and dimensions.
2. Review `dryRun`, add the project's acceptance checks and send the simulation. Confirm the proposed change. A successful simulation leaves the session at revision 1.
3. Only when authorized to apply the edit, send the same transaction with `dryRun:false`. Keep its revision guard and acceptance checks. Verify `committed` and the new revision.

## Interpret the suggestion

| Situation | Suggested action |
| --- | --- |
| Unknown operation | Inspect the matching tool with `discover_tools`, or see the available groups if there is no unique match. |
| Wrong argument | Look for `suggestedArgument`, `argument` or `expectedType`. Retrieve the registered schema before rebuilding the request. |
| Unknown part | Use [scene context](agent-context.md) to check the named candidate. A separate `dryRun` can accompany a revision-guarded colour edit or a single box or ellipsoid centre change. |
| Revision conflict | Refresh the scene or [project handoff](project-memory.md). Reconcile changes before retrying. A new read guard applies only to that read. |
| Failed transaction step | Check the zero-based `stepIndex`, correct the step and simulate the entire batch again. |
| Unsupported unit or scene limit | Check the accepted unit names or read the current limits. Confirm the intended scale before converting dimensions. |
| Simple visual settings error | Check the proposed [visual review](visual-review.md) with its corrected angle or size. Requests with selections, checks or reference alignment get schema guidance so their constraints stay intact. |

Spelling suggestions require a unique case-insensitive ASCII match within one insertion, deletion, substitution or adjacent transposition. For ambiguous part names use [semantic selection](select-parts.md). Inspect suggestions before calling them. Stop if the same fault repeats.

In [MCP](agent-interfaces.md#mcp), read the error inside `structuredContent` or the text block. Unknown operations retain JSON-RPC code `-32602` and place the suggestion under `error.data.recovery`. Protocol or envelope errors can lack suggestions. Translate `op` and `args` to the MCP tool name and arguments. In discovery mode send operations through `call_tool`, keeping `ifRevision` inside `arguments`.
