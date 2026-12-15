# Choose a Studio generation mode

A mode sets how many designs Studio explores, how it judges changes and when it stops. These are upper limits, not speed or quality guarantees. Without `--mode`, Studio keeps its usual review loop. A [live viewport](live.md) is optional in all modes.

| Mode | How it works | Default call limit | Default time limit |
| --- | --- | ---: | ---: |
| `sketch` | One draft, checked and visually reviewed. No normal repair rounds. | 5 | 10 minutes |
| `studio` | Draft, finish, review and repair. Up to four candidate rounds. | 18 | 30 minutes |
| `professional` | Independent projects share a survey. Compare approved designs and keep the best. | 36 | 1 hour |
| `masterpiece` | Compare designs, refine the leader and try alternatives until progress stalls or the budget runs out. | 120 | 3 hours |

Sign in to your [chosen agent CLI](studio.md#choose-an-agent). Generation can consume significant provider usage. Each survey, artist, reviewer, judge or retry counts as an invocation. These limits count calls, not tokens or currency. A worker can use many tokens.

```sh
cargo build --release --locked
target/release/feta studio "A red enamel mushroom lamp with ivory spots and a brass pull chain" \
  --mode masterpiece --lanes 2 --max-calls 13 --max-seconds 650 -o out/lamp
```

## Set the budget

- `--max-calls N` caps worker invocations across the entire run. `--max-seconds N` sets a wall-clock budget, including pauses. Use positive whole numbers and specify a mode. Feta can stop a running agent, but a local mesh build, file copy or native render can finish after the deadline.
- `--lanes N` sets simultaneous designs. Professional defaults to three lanes, Masterpiece to four. One lane compares two sequential designs. Sketch and Studio use one lane.
- `--parallel N` assigns two to four modelers to each fresh design. Studio uses at most eight simultaneous modelers, so four modelers per team allow two lanes. A parallel assembly already includes its finishing work. Sketch adds N−1 calls to its default and Studio uses the larger of 18 and 13 + 3N.
- The limits are shared. A failed retry consumes budget too. If there is only enough budget for one approved candidate, the result may have no comparison. If nothing passes, the job reports the failure and preserves diagnostics.

## Understand the result

Native competitors use one frozen measurement plan and separate workspaces. Only approved exports enter the comparison. A read-only judge sees rendered views, the brief and any supplied references. It must cite visual evidence to replace the leader. Ties, identical exports and missing judgments leave the incumbent in place.

In Masterpiece mode one lane can start from a copy of the winner with suggested improvements. Other lanes can try independent designs. Two consecutive waves without improvement stop refinement. An accepted leader survives exhausted budgets. A new user direction invalidates approvals for the previous revision.

The root contains the winning `model.glb`, `preview.png` and editable `source/scene.json`. Inspect `status.json` for the call count, time, candidate IDs, winner and stop reason. `candidates/` preserves the individual projects. `comparisons/` holds the decisions. A budget or unavailable comparison can end the run without establishing a clear winner among all alternatives.

```sh
target/release/feta live out/lamp --json
target/release/feta live out/lamp --candidate 01 --json
target/release/feta live out/lamp --candidate 01 --export out/alternative.glb
```

For a reviewed alternative, check its own `status.json` and use its approved `model.glb`. The live export command can also export an unapproved frame for diagnostics.
