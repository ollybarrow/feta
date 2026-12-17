# Select parts by description

Use `select_parts` to turn a short English phrase into candidate part names for [MCP or JSON Lines](agent-interfaces.md). The tool is local, deterministic and read-only. It searches the current scene unless you supply an inline `scene`.

## Find a control on the panel

Run these requests in one `feta serve` session from the repository root. The first request loads the [signal meter](../examples/vision/panel.json). The remaining requests only inspect it.

```sh
{
  jq -c '{op:"load",args:{scene:.}}' examples/vision/panel.json
  echo '{"op":"select_parts","args":{"query":"buttons below the screen","ifRevision":1}}'
  echo '{"op":"select_parts","args":{"query":"buttons below display.glass","ifRevision":1}}'
  echo '{"op":"select_parts","args":{"query":"slider in front of the LED","ifRevision":1}}'
} | feta serve
```

The panel has two parts matching “screen”. The first selection returns no matches and suggests `display.frame` and `display.glass` in `reference.candidates`. The second names the reference explicitly and finds `key.mode`, `key.pause` and `key.reset`. The final selection identifies `cover`. Use [visual review](visual-review.md) to check whether the cover hides the status light.

- Use `matches[].name` as the exact part name. Read the `reason` and check `ambiguous` before choosing. Several parts or several bore candidates make a selection ambiguous, even if only one match fits the requested page. A missing or ambiguous reference stops the search. The response gives its `count` and up to eight candidate names.
- Results rank exact names first, then weigh name, shape and feature evidence. Ties use name order. Set `limit` from 1 to 32 (default 8). While `truncated` is true, pass `nextOffset` as `offset` with the same query and revision. `total` counts matching parts across all pages.
- Reuse the active scene's `revision` as `ifRevision` on subsequent calls. An inline search leaves the session unchanged. Its reported revision still belongs to the active session.

## Supported language

Use up to 256 characters. Search terms match whole words from the name or native shape type. Include multiple terms to narrow a search. Matching ignores case, punctuation and common filler words. A small English vocabulary includes `key` and `button`, `display` and `screen`, `LED` and `status`, `bore` and `hole`, `cover` and `slider`. Unknown descriptive words must match too. Synonyms suggest potential roles and can be wrong.

Add one relation to an exact or uniquely described reference part. Try `parts above key.mode`, `boxes left of the dial.knob` or `ellipsoid behind the cover`. World directions are `left of` (−X), `right of` (+X), `above` (+Y), `below` or `under` (−Y), `behind` (−Z) and `in front of` (+Z). The tool compares axis-aligned bounding box centres along that axis, using feature centres for measured bores. Equal coordinates fail the directional test. Check [surface distances and interference](spatial-tools.md) separately.

## Find a bore in a named part

```jsonl
{"op":"select_parts","args":{"query":"mounting holes behind the display","scene":{"version":1,"name":"Meter","unit":"mm","parts":[{"name":"display","shape":{"type":"box","size":[40,20,2]}},{"name":"mount.rear","shape":{"type":"lathe","axis":[0,0,1],"origin":[0,0,-8],"closed":true,"profile":[[0,6],[3,6],[3,2],[0,2]]}}]}}}
```

The match is `mount.rear`. Its `features[0].diameterM` is 0.004 and the centre lies 6.5 mm behind the display centre. Feature coordinates and diameters use metres regardless of input units. `featureCount` counts the matching features and `features` contains up to eight. The editable name always refers to the owning part.

- A closed annular lathe reports twice the minimum profile radius. Check faceted clearance with [tolerances](tolerance.md).
- For meshes, mesh buffers and radial patterns, the search looks for inward cylindrical walls aligned to a world axis. It requires paired rims, at least eight sides and radial variation within 1% of the mean. The result is a geometric inference. A recess can also match. An inverted mesh, angled hole or irregular triangulation can mislead the search. The scan accepts a combined 300,000 triangles and reports `skippedMeshes` when a candidate would exceed the remaining budget.
- A hole suggested only by a part name lacks feature measurements. Confirm the intended mounting purpose and any clearance requirements before editing.
