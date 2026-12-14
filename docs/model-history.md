# Editing a model with multiple agents

The Rust CLI can keep a local history of editable Feta scenes. Each branch points at a numbered revision. A revision stores the scene title, ordered parts, semantic groups, parent revisions and a message. Parts with identical data share storage. Every command below works offline.

## Start a design branch

Run from the repo root with the compiled `feta` on your PATH. Replace the example paths and names for your design.

```sh
feta init benchmarks/meridian-650/scene.json -o bike
feta branch bike variant
feta show bike variant 'core.*'
```

Save a change request as `changes.json`. The base must be the **current revision of the branch** from `feta branches bike`. Creating a branch points to the same revision. It makes no copy of the geometry.

```json
{
  "base": 1,
  "message": "Name the fuel assembly and move it with its cap",
  "ops": [
    {"op":"group","id":"tank","role":"fuel","members":["core.petrol","core.gilt.*"]},
    {"op":"group","id":"cap","parent":"tank","role":"closure","members":["core.filler.*","core.cap.*","core.keyway"]},
    {"op":"transform","select":"@tank","offset":[0,0.01,0]}
  ]
}
```

```sh
feta edit bike variant changes.json
feta show bike variant '@tank'
feta diff bike main variant
feta log bike variant
feta export bike variant -o variant.json
feta export bike variant -o variant.glb
feta render variant.glb -o views --camera benchmarks/meridian-650/camera.json
```

The example illustrates assembly motion. Check the new mounting points before using a moved assembly. Views and measurements use the exported GLB. Use `feta schema` for shapes, materials and limits. Packed GLB is the default. Use `feta export bike variant --standard -o standard.glb` for clients without meshopt support.

To send a branch or revision to CAD, run `feta export bike variant -o variant.step`. Choose a new output path. Use [exchange or drawing formats](exports.md) such as `.3mf`, `.stl`, `.obj` and `.pdf` for other workflows. Omit both `--standard` and `--snapshot` for these formats.

## Select and edit

Selectors accept an exact part name, a trailing wildcard such as `wheel.*`, a group such as `@tank`, or `role:closure` for every group with that role. Use `part:NAME` for a literal name containing special syntax. Quote selectors in the shell. Both group and role selectors include all descendant members exactly once. `show` returns named mesh statistics and a combined bounding box in metres. Supply no selector to see all parts. The counts in this view are before GLB cleanup.

Operations execute in order on a private copy. Use one or several in the ops array.

| Operation | Fields and effect |
|---|---|
| group | Required `id` and `role`. Optional `members` is a list of selectors resolved to an explicit list now. Optional `parent` is an existing group ID. Optional `locked` defaults to false. Replacing a group resets omitted fields. |
| ungroup | `id` removes a group without deleting its parts. Reparent children first. |
| transform | `select`, uniform positive `scale` about `pivot` then translation by `offset`. Scale defaults to 1 and both vectors default to [0,0,0]. |
| paint | `select` and `color` such as "#12473B" change the base colour. Existing material maps remain. |
| remove | `select` deletes parts and drops them from all membership lists. Empty groups can remain. |
| put | `part` is one complete native Feta part. Matching names replace in place. New names append. |
| rename | `name` sets the model title. Part names remain stable. |

These relationships are explicit. Adding a part later does not expand an earlier wildcard. Define its group after adding it, or replace the group using its old selector and the new names. Lock important assemblies with `"locked":true`. Locked members, including children, cannot be painted, moved, replaced or removed through another selector. Unlock in a separate revision. Locks prevent accidental changes. Access control depends on filesystem permissions.

The entire batch must pass group, scene and Packed geometry validation before it becomes visible. Feta rejects stale bases, dangling references, cycles, conflicting edits, invalid shapes and over-budget scenes. A v1 scene allows 512 parts, one million vertices and 8 MiB of compact scene JSON. A patch may be up to 16 MiB. Store dimensions in metres with Y up. Geometry validation cannot prove contact, clearance or functional performance.

## Branch, compare, merge and restore

```sh
feta branches bike
feta branch bike alternative --from variant
feta diff bike main alternative
feta merge bike main alternative --select '@tank'
feta merge bike main alternative
feta log bike main
feta restore bike main 1
```

References are branch names or decimal revision IDs. A new branch defaults to main. Branch names start with an ASCII letter and allow letters, digits, hyphens and underscores up to 64 characters. Start each worker on a separate branch from the same revision. Each edit supplies a nonempty message and the expected base. If the branch moves, reread it and reconsider your changes. Only one concurrent writer can advance that head from the same revision.

Diff reports added, removed and changed part names, unchanged count, geometry and appearance changes, part reordering, group changes and model titles. A full merge compares the common ancestor with both tips, merging disjoint edits and recording two parents. An incompatible change to the same part, group or title stops the merge. Resolve it explicitly on a new branch. A selective merge takes only the selected part changes, keeps target group definitions and leaves the rest available for a later merge. Deleted parts leave all lists. A restore makes a new commit of the complete requested state, including its lock definitions. Earlier revisions remain available.

## Move a project

Copy the whole project directory, including `objects/` and `events/`, to keep history. Keep generated files outside those directories. Export requires a new output path. An ordinary JSON export is the portable geometry and materials for a standard Feta build. To transfer groups with a single revision use a snapshot.

```sh
feta export bike variant --snapshot -o portable.json
feta init portable.json -o independent
```

A new project starts at revision 1. GLBs are delivery files. Keep the native source for editing. Natural-language decisions, such as which parts form a suspension, come from the authoring agent. The Rust engine applies the declared operations deterministically. No language model or Git executable is required for versioning.

## Use a shared project from MCP or JSON Lines

Use the `history` tool with a server-side directory. Every connection has an independent live scene. Two connections using the same project directory see the same persistent branches. Give each agent a branch and check the branch revision before committing. Only the `checkout` action replaces a connection's live scene, discarding unsaved session edits. Check out the revision you want before calling the regular `export` tool.

The following requests start in a new JSON Lines session. In MCP send the same `args` objects as tool arguments.

```jsonl
{"op":"put","args":{"part":{"name":"base","shape":{"type":"box","size":[0.8,0.1,0.4]}}}}
{"op":"history","args":{"dir":"sample","action":"init","ifRevision":1}}
{"op":"history","args":{"dir":"sample","action":"branch","branch":"finish"}}
{"op":"history","args":{"dir":"sample","action":"edit","branch":"finish","patch":{"base":1,"message":"Green base","ops":[{"op":"group","id":"support","role":"frame","members":["base"]},{"op":"paint","select":"@support","color":"#135846"}]}}}
{"op":"history","args":{"dir":"sample","action":"diff","from":"main","to":"finish"}}
{"op":"history","args":{"dir":"sample","action":"checkout","at":"finish","ifRevision":1}}
{"op":"export","args":{"format":"glb","ifRevision":2}}
```

| Action | Arguments besides dir and action |
|---|---|
| init | Takes a snapshot of the current live scene into a new directory |
| branches | None |
| branch | branch, optional from |
| edit | branch, patch containing the base, message and ops |
| show | at, optional select |
| log, checkout | at |
| diff | from, to |
| merge | branch, from, optional select |
| restore | branch, from |

References in `from`, `to` and `at` are strings such as `"main"` or `"3"`. The numeric `base` inside a patch guards the project branch. An optional `ifRevision` at the tool level guards the live session. Checkout returns both the stored revision and the new sessionRevision. Ordinary session commands can change a checked-out copy without changing the history. Use the history edit action to commit a patch. The protocol limit is 8 MiB per request.
