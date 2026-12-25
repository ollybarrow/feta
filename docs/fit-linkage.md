# Fit a rocker to a requested swing

> Make this rocker swing 60 degrees per turn. Keep the frame and both pins fixed.

On the example toy the pins are 60 mm apart. The output arm stays 30 mm long and the connecting rod stays 60 mm long. Moving the crank stud from 11.164 to 14.633 mm from its pivot increases the rocker travel from 45° to 60°. The agent can make that change without asking the user to choose an axis or calculate a crank length.

## From a selected part to an animated GLB

1. Resolve the picked part, source digest and revision against the approved scene. Recover the two pins and the names and dimensions of the linkage from the saved recipe. If the pick or revision is stale, refresh the proposal first.
2. Discover `crank rocker` via [MCP](agent-interfaces.md#mcp). Inspect `scene_fit_linkage` for the schema and a runnable example. By itself the tool proposes an editable scene and a `linkage` report without changing the session.
3. For a guarded revision, pass the following [recipe](model-recipes.md) as the arguments of a single `model_recipe` step in a [transaction](guarded-edits.md). Set `ifRevision` on the transaction. Preview with `dryRun:true` and check the changed names before committing the reviewed edit. For the first build, omit `replace` and use the initial swing.

```json
{
  "lockParts": ["Base", "Input pin", "Output pin"],
  "steps": [{
    "op": "scene_fit_linkage",
    "args": {
      "parts": ["Input pin", "Output pin"],
      "names": ["Crank", "Rocker", "Rod", "Crank stud", "Rocker stud"],
      "swingDeg": 60, "rockerMm": 30, "couplerMm": 60,
      "widthMm": 10, "thicknessMm": 3, "studRadiusMm": 2,
      "boreClearanceMm": 0.2, "axialGapMm": 0.5,
      "replace": true
    }
  }]
}
```

4. Read `recipes[0].steps[0].linkage`. Check all six `bores` on the native and reopened Packed meshes. Pass `motion` from that report as `plan` to `simulate_motion` with `includeModel:true` and the resulting revision. Check attachment, travel, loop and any surrounding obstacles before delivery. Reopen the animated GLB with `pose` at both reversals and [measure the delivered walls](surface-checks.md). Keep the editable scene, recipe and motion together. Refit after changing the pins or moving the assembly.

## What the fit guarantees

- The inputs must be two solid circular profile extrusions on parallel axes. The ordered pins define the baseline. Positive rotation follows the sketch coordinates in XY, XZ or YZ. The crank starts along the baseline. The rocker follows the `jointB` branch of [`mech_four_bar`](mechanical-tools.md).
- Feta solves the crank radius by bisection. At the reversals, the distance from the input pin to the far end of the rod is the rod length plus or minus the crank radius. These two triangles give the total output swing. Feta requires strict triangle inequalities over the whole turn to avoid a [change point](https://www.cs.cmu.edu/~rapidproto/mechanisms/chpt5.html). It rejects infeasible requests, including overlapping swept arm envelopes, instead of shortening the requested travel.
- The arms sit in the middle of the common pin span. The rod sits beyond both pins on the positive coordinate side with the specified axial gap. The studs span both layers. Each hole allows 0.01 mm extra radius for tessellation and packing. At rest the measured radial gap must fall between the requested clearance and 0.05 mm above it.
- Three rigid hinges drive the two-second loop. The rod turns relative to the crank. Feta samples both reversals and refines the angle keys where needed. For each interval, the rod end and rocker stud agree at both ends. The intervening position error is bounded by the sum of each moving link's length times its squared change in world angle in radians, divided by eight. This is the linear interpolation error bound applied to the three rotating vectors. `maxClosureMm` gives the largest such bound for the ideal plan, capped at 0.05 mm and half the requested radial clearance. Check exported mesh precision separately.

This is a kinematic design. The studs move with their arms. The model omits retainers, fastener preload, friction, loads and collisions with other parts of the scene. The conservative envelope check can reject some otherwise workable layouts.

## Reproduce the comparison

The [Claude 3D Builds demonstration](https://claude.com/resources/articles/claude-3d-builds) of December 21, 2026 shows a push toy with moving legs and wings. The challenge here isolates one output and adds a specified travel, fixed mounting points and a checked export. The mechanism is original. The demonstration gives no measured linkage accuracy.

The [headless MCP replay](../examples/agents/fit_linkage.py) supplies the selected surface point, instruction, digest and revision. It replays the agent's planning choices for these known briefs. No model service is required. Run the same client with a Feta executable built from commit `31a00f1` and with the new build, using fresh output directories.

```sh
python3 -B examples/agents/fit_linkage.py /path/to/previous/feta --control -o out/control
python3 -B examples/agents/fit_linkage.py target/release/feta -o out/linkage
```

The control solves the crank length on the client, requests 241 individual `mech_four_bar` poses, assembles five `extrude_profile` steps and constructs the joint tracks. A separate diagnostic keeps every tenth pose and relaxes the attachment limit to record the miss. All three 25-key plans miss the 0.05 mm target. The full control and fitted plans both pass.

| Case | Pin spacing | Crank length | Measured swing, control → fitted | 25-key miss | Dense control miss | Fitted miss |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Toy | 60 mm | 11.164 mm | 44.9982° → 45.0000° | 0.1361 mm | 0.00137 mm | 0.00137 mm |
| Revised toy | 60 mm | 14.633 mm | 59.9989° → 60.0000° | 0.1985 mm | 0.00200 mm | 0.00200 mm |
| Diagonal winch | 50 mm | 10.284 mm | 49.9996° → 50.0000° | 0.1301 mm | 0.00130 mm | 0.00130 mm |

Each job took **263 → 22 MCP calls** after load, including discovery, preview, commit, exports and verification. This excludes the extra coarse diagnostic. The native recipe uses one step instead of five. The call count compares these two implementations. A client that implemented its own kinematics could also avoid scalar requests.

Miss is the largest sampled separation between the rod eye and the output stud. The coarse diagnostic uses 241 samples. For the dense comparison the client stretches the timeline by four and checks at 120 Hz, giving 961 samples plus the two extra reversal keys in the fitted plan. Each job also checks 480 wall points across the reopened static GLB and the animated GLB at both reversals. The worst surface error was below 0.0077 mm, with zero drift in locked bounds. These measurements cover the example assemblies only.
