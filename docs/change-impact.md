# Trace the impact of a change

Use `change_impact` with [MCP or JSON Lines](agent-interfaces.md) before editing a part or regenerating files. It follows references in the plans you supply. The tool does not execute plans, read files, modify geometry or verify safety.

## Find the outputs affected by a new base

Run this from the repository root with `jq` and a current build of Feta.

```sh
jq -cn --slurpfile scene examples/assembly/source.json \
       --slurpfile mates examples/assembly/mates.json '
  {op:"change_impact",args:{
    scene:$scene[0], parts:["base"], plans:{assembly:$mates[0]},
    artifacts:[{name:"arm.step",parts:["arm"]},{name:"stand.glb"}]
  }}' | feta serve | jq '.result | {affectedParts,staleArtifacts,reasons}'
```

The [gauge stand](../examples/assembly/source.json) has a post mounted to the base and a slider composed of a collar and arm. Changing the base could move the post, slider and top. The report marks both the arm file and the whole assembly for regeneration. Change the input to `parts:["top"]` to see how the directed mates keep the base and slider out of that list.

## Review an edit on a copy

Send each line to the same fresh `feta serve` session. The transaction calculates the changed names from the candidate. Its `impact` object accepts only `plans`, `links` and `artifacts`. Put any executable [design intents](design-intent.md) on the transaction itself.

```jsonl
{"op":"load","args":{"scene":{"version":1,"name":"Lamp","unit":"mm","parts":[{"name":"base","shape":{"type":"box","size":[60,10,60]}},{"name":"stem","shape":{"type":"box","size":[10,80,10],"center":[0,45,0]}}]}}}
{"op":"transaction","args":{"ifRevision":1,"dryRun":true,"steps":[{"op":"edit","args":{"name":"base","changes":{"unit":"mm","shape":{"size":[60,14,60]}}}}],"impact":{"links":[{"from":"base","to":"stem","reason":"stem mount"}],"artifacts":[{"name":"stem.step","parts":["stem"]}]}}}
```

Inspect `impact.affectedParts` for `base` and `stem`. The link explains the dependency. It never moves the stem. Use the geometry and clearance checks in `impact.recheck` to test the new placement before committing. The impact report alone does not block an edit. An unchanged set of part definitions returns `impact.skipped`.

## Declare the dependencies

For a standalone call, supply `parts` with 1–1024 distinct changed part names. Include deleted names to trace their remaining dependants. The tool uses the current scene unless you pass an inline `scene`. Use `ifRevision` to detect a stale session.

| Optional argument | How dependencies are traced |
| --- | --- |
| `plans.assembly` | [Directed mates](assembly.md) propagate from the reference body to the target body, including rigid group members. Both sides trigger a mate review. |
| `plans.parametric` | [Align and match-size constraints](parameters.md) propagate from reference to target. Dimensions on changed parts flag bindings for review. |
| `plans.wiring` | A [host part](wiring.md) affects its mounted connectors, their wires and the ties holding those wires. A free-standing connector has no host. |
| `plans.tolerance` | [Part dimensions](tolerance.md) trigger reviews of dependent fits and stacks. Process adjustments also trigger tolerance review. |
| `links` | Up to 2048 directed part links with `from`, `to` and optional short `reason`. Include any dependency missing from native plans. |
| `artifacts` | Up to 512 unique named outputs. Supply `parts`, `wires` or both. Omit both for a whole-scene output. A single match marks the output as potentially stale. Names are labels only. |
| `intents` | Up to 16 items as in [review_intent](design-intent.md). Explicit part scopes and named measurements trigger review. Unscoped intents, visual checks, motion simulations and full design reviews use the whole scene. |

Pass native documents directly, such as `plans: {assembly: mates, wiring: harness}`. The scan reads reference fields only. It does not interpret free text, parameter expressions, semantic edit selectors, pin validity or geometry. A new obstacle can affect an unrelated route, so `recheck` always includes `wiring` when a harness is supplied. Declare a route-dependent output as whole-scene if new obstacles could invalidate it.

## Read the report

- `affectedParts` includes the changed names. Review `affectedWires`, `affectedIntents`, `staleArtifacts` and the other affected lists. Mates, bindings and constraints use zero-based index strings in their original arrays.
- `reasons` gives one shortest path per reached item through its `from` predecessor, `via` relationship and `depth`. A direct dependency is one hop. Labels such as `part:J1` and `connector:J1` keep namespaces separate.
- `missingReferences` identifies unresolved part, connector, wire and dimension names across the supplied plans and declarations. Check `missingParts` for deleted parts or misspellings. Check `cycles` for edges closing reachable loops. Resolve incomplete or cyclic plans before relying on the results.
- The scan accepts up to 8192 declarations and 16384 links after expansion. It shows the first 128 reasons and 32 cycle edges. Check `truncated`, `reasonCount` and `cycleCount` for omitted evidence. The affected names remain complete within the supplied graph.
