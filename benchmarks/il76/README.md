# Boreal Air Cargo Il-76 benchmark

This is a fresh modeling task. The team receives the [original brief](brief.txt), [nose reference](reference.png) and [finish example](style-example.jpg). There is no starting scene, prior survey or model in the inputs. The nose crop guides the silhouette and glazing. The four-panel render sets the level of finish. These project reference images retain their original rights.

## Run from a clean clone

Use a POSIX shell with Git, Rust 1.88 or newer, Python 3 and a current Codex CLI signed in with access to agent calls and web search. Run `codex login` first if needed. The script builds this checkout. The older v0.1.0 release binary predates native Studio.

```sh
git clone https://github.com/ollybarrow/feta.git
cd feta
sh benchmarks/il76/run.sh
```

The [script](run.sh) calls native `feta studio` once. It uses multiple agent calls and can take many minutes. The surveyor gets `--research` to look up public specifications. The artists use Feta's Rust geometry, rendering and export tools. No Blender installation or human modeling pass is needed. To repeat the experiment, supply a new output path relative to the checkout, for example `sh benchmarks/il76/run.sh out/second-flight`.

## Check the result

- Look for `"status": "accepted"` in `out/il76/status.json` and open `preview.png` and `model.glb` in that folder. Give the recipient the GLB and the editable `source/` folder.
- Inspect the assumptions in `measurements.json`. Compare the silhouettes and windows with the nose crop. Check the wheel layout and attachments in the accepted round's `views/supports.png`. Each round keeps its own audit, views and reviewer feedback when available.
- After Studio succeeds, the script repeats the geometry audit, checks for external assets and rebuilds the GLB from `source/scene.json` for byte comparison. A new team can make different geometry and measurements. Identical bytes are expected only when rebuilding the same saved scene with the same executable.
- If the run stops, keep the output directory and inspect its status and round reports. Record the failure before trying again. For an unattended test, leave all inputs, plans and generated files untouched.

To rerun the final checks offline after compilation, use these commands from the repository root.

```sh
target/release/feta audit out/il76/model.glb out/il76/measurements.json
python3 .agents/skills/feta-glb-delivery/scripts/check_delivery.py out/il76/model.glb
target/release/feta build out/il76/source/scene.json -o out/rebuilt.glb
cmp out/il76/model.glb out/rebuilt.glb
```
