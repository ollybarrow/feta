# Engineering teams and repeatable agent benchmarks

These three `coordination` tools share the [MCP and JSON Lines](agent-interfaces.md) interface. They leave the active scene and undo history unchanged. The default backends work offline. Only `backend: "worker"` launches an operator-configured executable. Supply `ifRevision` on the outer call to require a specific session revision.

## Review one design with four specialists

Run the following JSON Lines in the same `feta serve` session, or pass the `op` and `args` pairs through MCP.

```jsonl
{"op":"load","args":{"scene":{"name":"Display kit","version":1,"parts":[{"name":"housing","shape":{"type":"box","size":[0.06,0.012,0.04],"center":[0,0.006,0]}},{"name":"controller","shape":{"type":"box","size":[0.02,0.01,0.03],"center":[0.046,0.005,0]}}]}}}
{"op":"run_engineering_team","args":{"brief":"Check the display kit before printing.","clearanceMm":2,"maxSizeMm":[90,15,44],"wire":{"awg":20,"current_a":1.5,"max_drop_mv":200,"one_way_mm":1500,"temperature_c":40},"ifRevision":1}}
```

The two parts have a 6 mm gap. The 86 × 12 × 40 mm overall envelope fits, and AWG 20 meets the voltage-drop budget. Try AWG 22 to see the electrical check fail. To review a proposed variant without loading it, supply `scene` directly. Feta runs four checks in parallel against the same model, then assembles the evidence and the actions needed for another pass.

| Discipline | Local evidence | Acceptance rule |
| --- | --- | --- |
| Mechanical | [detect_interference](spatial-tools.md) | No contact, containment, open surface ambiguity or gap at or below `clearanceMm`. Default 0 includes deliberate contacts. Check intentional mates separately. |
| Electrical | [electrical_wire_drop](electrical-tools.md) | Voltage drop on the specified copper pair must stay within `max_drop_mv`. Supply the wire data explicitly. Ampacity, connector resistance and insulation need separate checks. |
| Industrial design | Mesh bounds from `inspect` | Outer XYZ spans in mm must fit `maxSizeMm`, with 0.0001 mm allowance for mesh rounding. This evaluates packaging dimensions. Aesthetic quality needs separate review. |
| Manufacturing | [manufacture](fabrication-tools.md) | The mesh screen must pass. Default wall threshold is 0.8 mm and default overhang limit is 45 degrees. Set `wallMm` and `overhangDeg` for the selected process. |

Use the `reports` entries in this order, each with a discipline, tool, status and evidence. An absent `wire` or `maxSizeMm` produces `missing_input` and leaves `complete` false. `evidencePass` requires every native check to pass. `pass` also requires all requested workers to accept the design. `nextActions` identifies outstanding checks. The brief conveys intent to workers. The native checks evaluate the explicit numbers, so no extra claim in the brief is automatically certified.

### Optional model review

Set up a [trusted specialist worker](intelligence-tools.md#connect-a-model-backed-specialist) and set `backend` to `worker` in the team call. Feta runs the numerical checks first, then four worker calls concurrently. Each worker sees the brief, mesh inspection, its own evidence and the four statuses. Existing specialist protocol roles are `assembly`, `review`, `geometry` and `manufacturing` respectively. Use `input.kind == "engineering_review"` and `input.discipline` to route them. Worker output must contain a nonempty `summary` and should contain a `decision` of `accept`, `revise` or `abstain`. An omitted decision counts as abstention. A failed worker invocation fails the operation. Worker text is untrusted and cannot change the model or waive failed numerical checks.

## Run an engineering benchmark

Use one fixed seed to compare two model versions on exactly the same inputs. Rotate seeds in separate experiments to reduce memorisation. Each `feta-engineering-v1` trial includes eight tasks. The scorer rebuilds the expected values using isolated Feta calls. No operation or executable name comes from a submitted answer.

| Case | Goal | Scorer |
| --- | --- | --- |
| `rail` | Counterbored rail length and remaining floor | `make_mounting_rail` |
| `tube` | Hollow section area and both contour lengths | `profile_box_tube` |
| `wire` | Thinnest qualifying gauge and its round-trip drop | `electrical_wire_drop` |
| `gears` | Integer tooth counts for a target ratio and centre distance | `mech_spur_pair` |
| `bed` | Capacity and preferred orientation for uniform rectangular packing | `print_bed_layout` |
| `fit` | Bore and worst-case gap with dimensional biases | `print_fit_allowance` |
| `clearance` | Surface gap of two offset boxes | `measure_between` |
| `beam` | Lightest feasible integer beam depth and tip deflection | `simulate_load` across candidates |

```jsonl
{"op":"benchmark_agent","args":{"backend":"challenges","seed":1}}
{"op":"benchmark_agent","args":{"backend":"submitted","seed":1,"model":"demo","answers":{"rail":{"lengthMm":190,"floorMm":15}}}}
{"op":"benchmark_agent","args":{"backend":"reference","seed":1}}
```

- `challenges` returns the prompts and numeric field names without the answers. Supply this to the agent under test.
- `submitted` recomputes the expected values and scores the submitted numbers. In the example the rail earns one point, the seven missing cases earn zero, and `scorePercent` is 12.5. Missing or nonnumeric values cannot earn a point. Extra fields are ignored. All required numeric fields must match within 0.001 absolute error, with discrete choices scored exactly.
- `reference` is the default. It runs the local scoring pipeline on Feta's own computed answers. Its 100% control score checks the harness and conveys no evidence about another model.
- `worker` sends a single problem set to the configured adapter with `input.kind == "benchmark"`, `input.model` and `input.challenges`. It uses an empty session to keep the active model out of the request. The reply needs a short `summary` and an `answers` object. Feta ignores self-reported scores. `workerElapsedMs` includes process startup and any provider latency.

Save the scored response's `record` for replay. `compare_benchmarks` accepts two to 64 records, all with the same suite and seed, in chronological order. It recomputes each score, lists gains and losses relative to the preceding row, and groups means and case pass counts by supplied label. Labels and provenance need independent verification. This is a numerical design benchmark. It does not establish model quality for free-form modelling, photorealism or product certification.

```jsonl
{"op":"compare_benchmarks","args":{"records":[{"suite":"feta-engineering-v1","seed":1,"model":"demo-a","answers":{}},{"suite":"feta-engineering-v1","seed":1,"model":"demo-b","answers":{"rail":{"lengthMm":190,"floorMm":15}}}]}}
```

### Keep a history from the command line

The [Python runner](../examples/agents/benchmark.py) uses the standard library. These commands are offline. Choose new filenames for each run.

```sh
python3 examples/agents/benchmark.py target/release/feta first.json --seed 17
python3 examples/agents/benchmark.py target/release/feta second.json --seed 17 --previous first.json
```

To track changes over time, use a scheduler you control to run the same command against a new executable or model version. Pass the last report with `--previous`, give each snapshot a distinct label and output path, and archive the input seed, model configuration and Feta revision. Each report includes the accumulated `records`, timestamped `newTrials` and a `comparison` once at least two records exist. The runner checkpoints completed trials before starting the next one. Split histories after 64 records. A failed provider call stops the runner and cannot earn a score.

### Connect a model adapter

The example [worker](../examples/agents/benchmark_worker.py) supports an OpenAI-compatible loopback endpoint and hosted OpenAI Chat Completions, Anthropic Messages and Gemini GenerateContent. Provider support depends on the chosen model and account. The adapter expects a single JSON reply. It sends no generation requests until explicitly invoked. A benchmark costs one provider request per alias per repeat. A worker-backed team review can send four requests and share model inspection details. Protect credentials and expose the worker only to trusted clients. Its temporary directory does not sandbox network access or operating system permissions.

For a local model supporting JSON output, use the following configuration in a trusted Unix checkout. Replace the model ID and port to match the local server. The local route uses `127.0.0.1` and sends no cloud keys.

```sh
export FETA_SPECIALIST_WORKER="$PWD/examples/agents/benchmark_worker.py"
export FETA_AGENT_MODELS='{"lab":{"provider":"local","model":"LOCAL_MODEL_ID","port":11434}}'
export FETA_REVIEW_MODEL=lab
python3 examples/agents/benchmark.py target/release/feta local.json --seed 17 --worker lab --repeat 2
```

For hosted tests, the operator defines permitted aliases in `FETA_AGENT_MODELS` and supplies keys in the process environment. The following is a configuration template. Replace the placeholder model IDs with exact provider-supported versions. Credentials stay out of tool arguments and reports.

```json
{
  "gpt-test": {"provider":"openai","model":"OPENAI_MODEL_ID"},
  "claude-test": {"provider":"anthropic","model":"ANTHROPIC_MODEL_ID"},
  "gemini-test": {"provider":"gemini","model":"GEMINI_MODEL_ID"}
}
```

Use `OPENAI_API_KEY`, `ANTHROPIC_API_KEY` or `GEMINI_API_KEY` for the relevant route. Pass one `--worker ALIAS` per selected model to the runner. To review a design, set `FETA_REVIEW_MODEL` to a configured alias. Only operator-defined aliases route to a provider. The parent worker transport accepts up to 64 KiB on stdout and enforces a 60-second timeout. Provider failures and malformed replies may require an adapter tuned to that model. Test the four routes without credentials or network calls using `python3 -B benchmarks/agents/test_adapter.py`.
