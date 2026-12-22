# Test an edit before changing a model

A `transaction` can stage a change, test the candidate and commit it as one undoable revision. Use `dryRun:true` to inspect results without committing. In both modes a failed requirement leaves the scene, revision, undo history and redo history unchanged.

Try the [Python example](../examples/agents/guarded_edit.py) with a current build. It uses the standard library and a temporary [JSON Lines](agent-interfaces.md#json-lines) session. No model files change.

```sh
python3 examples/agents/guarded_edit.py target/release/feta
```

| Cover closed | Passing candidate |
| --- | --- |
| ![Selected cover concealing the indicator](images/visual-review/before.png) | ![Green indicator visible beside the open cover](images/visual-review/after.png) |

## Follow the agent's decisions

1. **Locate the part.** [Select parts](select-parts.md) with “slider in front of the LED”. Confirm the returned name and stop on ambiguity. Use [scene context](agent-context.md) to check the part's measured dimensions.
2. **Set acceptance criteria.** The operator must see the entire status light. Keep the same cover dimensions, require the rails to exist and leave more than 0.5 mm between the cover and light. Use [design intents](design-intent.md) to preserve the reasons.
3. **Test the idea.** Moving the cover 1 mm produces valid geometry but still hides the light. The visibility check rejects that transaction and names the blocker.
4. **Search within explicit limits.** [Visual repair](visual-repair.md) tests X offsets up to 11 mm on this panel, keeping the camera and requirements fixed. The passing proposal exposes all 208 sampled pixels. Inspect the proposal's actual edit and the assumptions behind its limits.
5. **Review the consequences.** Run the proposed transaction with `dryRun:true` and optional [impact](change-impact.md) inputs. Feta derives the list of changed part definitions and finds which named outputs need rebuilding. Only the complete panel export is stale in this example.
6. **Apply and verify.** Send the same steps, checks, intents and `ifRevision` with `dryRun:false`. Require `committed:true`. Use the returned revision for subsequent calls. Compare with the original scene to see what changed and which requirements were resolved.
7. **Recover safely.** The example tries replaying the old proposal. Feta rejects the stale write and suggests a read-only call to refresh the model. [Recovery hints](error-recovery.md) never authorize an edit.

## Minimal protocol example

Send these lines in order on a fresh `feta serve` connection. In [MCP](agent-interfaces.md#mcp), use each operation name and its arguments. The scenario uses a 12 mm cover cut from stock. It must retain that width, height and thickness.

```jsonl
{"op":"put","args":{"ifRevision":0,"part":{"name":"cover","unit":"mm","shape":{"type":"box","size":[12,16,2]}}}}
{"op":"transaction","args":{"ifRevision":1,"steps":[{"op":"edit","args":{"name":"cover","changes":{"unit":"mm","shape":{"size":[14,16,2]}}}}],"checks":[{"id":"stock","tool":"check_scale","args":{"part":"cover","expectedSize":[12,16,2],"unit":"mm"}}]}}
{"op":"transaction","args":{"ifRevision":1,"dryRun":true,"steps":[{"op":"edit","args":{"name":"cover","changes":{"unit":"mm","shape":{"center":[11,0,0]}}}}],"checks":[{"id":"stock","tool":"check_scale","args":{"part":"cover","expectedSize":[12,16,2],"unit":"mm"}}]}}
{"op":"transaction","args":{"ifRevision":1,"dryRun":false,"steps":[{"op":"edit","args":{"name":"cover","changes":{"unit":"mm","shape":{"center":[11,0,0]}}}}],"checks":[{"id":"stock","tool":"check_scale","args":{"part":"cover","expectedSize":[12,16,2],"unit":"mm"}}]}}
```

| Attempt | `pass` | `committed` | Live revision |
| --- | --- | --- | --- |
| Widen to 14 mm | false | false | 1 |
| Rehearse the 11 mm translation | true | false | 1 |
| Apply the same translation | true | true | 2 |

## Transaction contract

- Use the live revision from `inspect` or `scene_context` as `ifRevision`. Steps accept `put`, `load`, `edit`, `remove` and [`model_recipe`](model-recipes.md). Supply 1–64 edits, counting every step inside recipes. `preview:true` requests an image of the candidate. A preview alone still commits a passing change.
- Supply `checks` as an array of `{id,tool,args}`. An `intents` entry adds `why` and optional required part names. Use up to 16 distinct IDs across both arrays. A manual intent can be reviewed separately but cannot authorize a commit. Omit either array when unused.
- Transaction checks run on the final candidate. A recipe’s checks run at the end of that recipe. Both must pass and share the 16-check budget with executable intents. The checks are independent. Supply the tool's normal arguments without a replacement scene, nested revision, output paths, image generation, automatic corrections or repair options. An empty check list, unsupported tool or invalid edit fails the request. A failed measurement blocks the commit and its row contains a result or error.
- `impact` accepts `plans`, `links` and `artifacts` from `change_impact`. It reports dependencies of changed, added and removed named part definitions. Supply plans and output labels explicitly. The report is advisory and writes no files.
- The top-level summary always describes the live state after the call. When an edit stays private, `candidate` summarizes the staged scene and `applied` is zero. `checks`, `changedParts`, `impact` and the optional image concern the candidate. Even when the request succeeds, inspect both `pass` and `committed`.
- Guards apply to this transaction only. Reuse the same declarations for later edits. Direct edit calls do not enforce stored project intents. A dry run does not reserve the model or cache an approval. On a revision conflict, review the intervening changes before proposing another edit.

## Supported checks

| Tool | Acceptance rule |
| --- | --- |
| [check_scale](check-scale.md) | Measured XYZ spans match `expectedSize` within tolerance. |
| [verify_requirements or review_design](variant-tools.md) | All supplied metrics and applicable screens pass. Review also checks contact and manufacturing. |
| [detect_interference](spatial-tools.md) | No contacts or gaps at or below `clearance` in metres, and all tested surfaces support solid checks. Select pairs carefully around intentional mates. |
| [manufacture](manufacturing.md) | Mesh, wall and overhang checks pass under the chosen settings. |
| [validate_tolerances](tolerance.md) | The supplied tolerance plan passes. |
| [simulate_load](structural-tools.md) | The specified beam load case passes within the solver's assumptions. |
| [simulate_motion](motion.md) | The supplied motion plan's report passes. |
| [visual_review](visual-review.md) | One diagnostic view passes framing and configured visibility, contrast and reference tests. Compact evidence is the default in transactions. |
| [inspect_views](vision-tools.md) | Framing, visibility and configured references pass across the requested views. |

Only submitted constraints are verified. A visible indicator alone cannot establish that a cover slides freely or that the assembly is safe.
