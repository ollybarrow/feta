# Pippin, a winged push toy

For the printable version with working linkages and a step-by-step guide, see [Mechanical Pippin](mechanical-pippin.md).

> When I push this wheel, make all four legs walk and both wings flap. Keep the running gear and body unchanged.

Pippin has an ivory body, a red mane, four black tyres and two layered wings. The toy starts with a short roll. Drag it forwards or backwards to drive the gait. Hold the toy still to stop it mid-stride. A tap gives it a short push. Use the arrow keys to roll in small increments or Space to start and pause playback. Drag the room to orbit, scroll or pinch to zoom, and use **Reset view** to return. **Restart** replays the push.

All the controls affect playback or the camera. Give modelling changes to an agent with the selected part, the scene revision and the source scene. The agent can use Feta's [MCP tools](agent-interfaces.md#mcp) without a browser.

## Reproduce the example

The [headless client](../examples/agents/push_toy.py) replays an agent's decisions for the request above. Use a fresh output directory. The engine and Python standard library suffice for the model, measurements and animation.

```sh
python3 -B examples/agents/push_toy.py target/debug/feta -o out/pippin
```

For the interactive simulation, the example bundles Three.js and the same verified animation into one HTML file. For example, on Linux or macOS with npm available, install the build dependencies in a separate directory and run the client with that directory's modules.

```sh
npm install --prefix out/player --no-audit --no-fund three@0.180.0 esbuild@0.25.12
python3 -B examples/agents/push_toy.py target/debug/feta -o out/ride --modules out/player/node_modules
```

Open `out/ride/Pippin.html` in a WebGL 2 browser. The page works offline. The room, rug and camera are playback scenery and stay out of both GLBs.

| File | Contents |
| --- | --- |
| `request.json` | Example request bound to the original rear tyre, picked point, source digest and revision |
| `scene.json`, `motion.json` | Editable Feta scene and [motion plan](motion.md) with the solved rocker keys |
| `model.glb` | Static Packed assembly in its modelling pose |
| `Pippin.glb` | Standard glTF animation, one repeating in-place cycle |
| `report.json` | Bounds comparison and independent measurements of the exported animation |

The [browser check](../tests/push_toy.py) uses Python Playwright with Chromium. Run `python3 -B tests/push_toy.py out/ride/Pippin.html` to exercise the embedded simulation offline. Set `CHROMIUM` to use a system Chromium.

## How rolling drives the toy

The [Claude 3D Builds example](https://claude.com/resources/articles/claude-3d-builds) from December 21, 2026 shows a wheeled unicorn that trots and flaps when pushed. Pippin uses original geometry and dimensions. Feta's [geared rocker](fit-geared-rocker.md) on its own drives one arm on a fixed frame. The client fits the mechanism beside the rear wheel and mirrors its plates across the carriage. It checks the proposed wheel selection, adds the legs and wings to the same revision and compares all six exported bounds of every pre-existing part.

A 40 mm rolling radius gives 502.65 mm of travel for two wheel turns. A 20-tooth driver turns a 40-tooth follower once in the opposite direction. Its eccentric stud pulls an 80 mm rod and rocks a 40 mm arm through 45°. The hips follow this angle with opposite signs on opposite diagonals. Each knee folds during the forward swing. The two wing hinges rotate in opposite directions about longitudinal axes. The player maps signed rolling distance into the cycle, so reversing retraces the same poses.

The [independent check](../examples/agents/pegasus/verify.py) reads the exported vertices and joint transforms at all 243 keyed poses. The example preserved 121 existing parts with 0 mm measured bounds drift. All 195 parts passed individual closed-solid checks. Hip travel was 40.5°, knee flex about 47° and wing travel 63°. Each wingtip rose 80.95 mm. The maximum sampled tyre height error was 0.024 mm rounded up against a 0.05 mm limit.

The wheels carry the toy. The hooves deliberately clear the floor. The gears and rod have modelled geometry, while the hip, knee and wing couplings are prescribed joint relationships. Pippin demonstrates motion. It has no torque, friction, load or child-safety analysis, and the layered decorations and joints have not been prepared for fabrication.
