# Repair a hidden feature

Use `repair_visual` to find a translation that makes a required feature visible. Feta measures the original scene with [visual review](visual-review.md), identifies the blocking parts, then tests a movable part within the travel you allow. It runs locally and leaves the scene, revision and undo stack unchanged.

## Open the signal meter cover

Load the [panel example](../examples/vision/panel.json) into an [MCP or JSON Lines session](agent-interfaces.md). With a fresh session at revision 1, ask for a diagnosis before allowing any movement.

```jsonl
{"op":"repair_visual","args":{"ifRevision":1,"visual":{"view":"front","target":[0,0,0],"frameWidthM":0.128,"requiredParts":["status"],"minVisibleFraction":1}}}
```

The `needs_permission` result identifies `cover` over all 208 projected pixels of `status`. Check how the cover is mounted. Its right edge can travel 11 mm along the rails. Let the search move only that part in positive X, with 1 mm increments.

```jsonl
{"op":"repair_visual","args":{"ifRevision":1,"visual":{"view":"front","target":[0,0,0],"frameWidthM":0.128,"requiredParts":["status"],"minVisibleFraction":1},"move":{"part":"cover","axis":"x","minMm":0,"maxMm":11,"stepMm":1},"budget":4}}
```

The first trial proposes 11 mm. Check `before.parts`, `after.parts` and `trials`. All 208 pixels are now visible in the proposal. The original model still has the closed cover.

| Original | Proposed |
| --- | --- |
| ![Covered indicator](images/visual-review/before.png) | ![Fully visible indicator](images/visual-review/after.png) |

## Review and apply a proposal

On `status: "proposed"` from an active scene, inspect the returned `transaction`. It contains the edit, original revision, locked camera and every required check. To test again, set `dryRun` on a copy of the transaction arguments. This example assumes `call` returns the result object of a tool call on the same connection.

```python
tx = result["transaction"]
args = tx["args"]
trial = call(tx["op"], {**args, "dryRun": True})
if trial["pass"] and approved:
    committed = call(tx["op"], args)
    assert committed["committed"]
```

Only apply the transaction after reviewing the permitted motion and the checks. A changed session revision rejects the proposal. Inspect the new model and ask for a new repair in that case. For an inline `scene`, the result contains an illustrative `proposal` step only. Load the matching model and repeat the request without `scene` to bind the transaction to a session revision.

## Scope and limits

- `visual` needs 1–16 names in `requiredParts`. Supply a [camera, visibility thresholds, contrast threshold or aligned reference](visual-review.md) as needed. If omitted, the camera is fitted once to the original model. Review uses opaque geometry.
- `move` authorises one named part, either a required part failing visibility or one of its reported blockers. Use a world `axis` of `x`, `y` or `z`. The inclusive limits `minMm` and `maxMm` are signed offsets from the initial position. `stepMm` must be positive. Zero is the baseline. Trials use nonzero multiples of the step inside the permitted range.
- `budget` limits trials after the baseline to 1–32, default 12. The search prioritises moving clear of projected bounding boxes by one pixel where possible. It then samples travel limits and intermediate positions. The first passing trial may be larger than the minimum passing displacement.
- Optional `checks` and executable `intents` use the same fields as a [guarded transaction](agent-toolkit.md). At most 15 extra checks and intents combined are allowed. Reserve ID `visibility` for the primary check. Specify clearance or manufacturing checks when those matter. The visual result alone cannot determine mechanical fit or collision-free motion along the path.
- `already_valid` means all checks already pass. `no_occlusion` means a failed check lacks a visible blocker to address. `unrelated_part` means the permitted part was not identified in the blocked pair. For `search_exhausted`, inspect the failed check IDs in `trials`. No sampled move passed every check. These outcomes contain no transaction.
