# Check a model and resume it in another chat

These commands use the same tools as [MCP and JSON Lines](agent-interfaces.md). Each invocation starts a fresh session. The example uses `jq` to select fields from JSON. Run it in a new directory with an unused project name.

## Check dimensions

Save this as `plate.json`. The [scene unit](units.md) makes the plate 100 mm wide.

```json
{"version":1,"name":"Plate","unit":"mm","parts":[
  {"name":"base","shape":{"type":"box","size":[100,10,60]}}
]}
```

Measure it in centimetres and compare each span with a target. The [scale check](check-scale.md) accepts an absolute tolerance in the same units as the target.

```sh
feta units plate.json --part base --unit cm --expected 10 1 6 --tolerance 0.01
```

## Plan and run checks

```sh
feta plan "Check this plate" --scene plate.json > plan.json
jq '.workflow.steps, .missingInputs' plan.json
printf '%s\n' '{"scale":{"unit":"mm","expectedSize":[100,10,60]}}' > inputs.json
feta workflow plan.json --scene plate.json --inputs inputs.json > report.json
jq '.status, .steps' report.json
```

Use `feta plan "BRIEF" --args options.json` for additional `plan_design` arguments such as `domains` or `requirements`. Supply the brief once on the command line. Omit `--scene` to plan before modelling.

`feta workflow` accepts the full plan or its `workflow` object. The keys of `inputs.json` are workflow step IDs. Inspect the report before adopting generated geometry. Source files stay unchanged.

| Result | Exit status | Where to look |
| --- | --- | --- |
| Completed workflow or successful scale check | 0 | JSON report on stdout |
| Measurement without a target | 0 | `pass` is `null` |
| Workflow `failed` or `needs_input`, or scale mismatch | 1 | Full report on stdout and diagnostic on stderr |
| Invalid command or unreadable file | 1 | JSON error on stderr |

## Save a project on request

Save the plan and geometry with the decisions and next task. Only include information suitable for [local project memory](project-memory.md).

```sh
jq '{project:"plate",brief,workflow,decisions:["Keep the footprint fixed"],
     dimensions:[{name:"width",value:100,unit:"mm"}],tasks:["Check thickness"]}' plan.json > save.json
feta memory save save.json --scene plate.json
```

In a later chat, inspect the saved record before using it. `--include-scene` retrieves the snapshot in the response. Loading it for a workflow takes a separate command.

```sh
feta memory list --limit 10 --offset 0
feta memory resume plate --include-scene > project.json
jq '.projectRevision, .decisions, .tasks, .workflow' project.json
jq -e '.scene' project.json > restored.json
feta workflow project.json --scene restored.json --inputs inputs.json
```

To update the task list, pass the revision you reviewed. Omitted fields, including the saved scene, carry forward. Use `--revision N` on resume to inspect an earlier version.

```sh
jq '{project,ifProjectRevision:.projectRevision,tasks:["Verify corners"]}' project.json > update.json
feta memory save update.json
feta memory resume plate --revision 1
```
