# Make your first model from a prompt

Use this brief with an agent that can run shell commands or connect to [Feta over MCP](agent-interfaces.md#mcp).

> Use Feta to make a two-color desk lamp from scratch. Give it a teal base, a brass gooseneck and a flared teal shade. Check a preview, then give me the editable scene JSON, the PNG and the GLB.

## Build the current CLI

Use Git and Rust 1.88 or newer. These commands use a POSIX shell. On Windows the executable is `target\release\feta.exe`.

```sh
git clone https://github.com/ollybarrow/feta.git
cd feta
cargo build --release --locked
FETA="$PWD/target/release/feta"
```

The [v0.1.0 binaries](https://github.com/ollybarrow/feta/releases/tag/v0.1.0) predate Studio, Packed GLBs and model history. The examples in these guides use a build from the current source.

## Try the lamp locally

Here is a complete scene an agent can write for that brief. Run this block to make the files yourself, or use the same workflow with an original design. Coordinates are in meters, with Y pointing up.

```sh
mkdir -p out/first-model
cat > out/first-model/lamp.json <<'JSON'
{
  "version": 1, "name": "Gooseneck lamp", "parts": [
    {"name":"base","color":"#146B6C","shape":{"type":"ellipsoid","center":[0,0.02,0],"radii":[0.11,0.02,0.085]}},
    {"name":"switch","color":"#E4B76D","shape":{"type":"ellipsoid","center":[0.04,0.037,0.035],"radii":[0.012,0.006,0.012]}},
    {"name":"neck","color":"#E4B76D","shape":{"type":"loft","rings":[
      {"center":[-0.04,0.03,0],"radius":[0.009,0.009]},
      {"center":[-0.04,0.26,0],"radius":[0.009,0.009]},
      {"center":[-0.02,0.31,0],"radius":[0.009,0.009]},
      {"center":[0.025,0.33,0],"radius":[0.009,0.009]},
      {"center":[0.075,0.31,0],"radius":[0.009,0.009]},
      {"center":[0.09,0.27,0],"radius":[0.009,0.009]}
    ]}},
    {"name":"shade","color":"#146B6C","shape":{"type":"loft","segments":32,"rings":[
      {"center":[0.09,0.275,0],"radius":[0.018,0.018]},
      {"center":[0.09,0.25,0],"radius":[0.027,0.027]},
      {"center":[0.09,0.19,0],"radius":[0.065,0.065]}
    ]}}
  ]
}
JSON
"$FETA" inspect out/first-model/lamp.json
"$FETA" preview out/first-model/lamp.json -o out/first-model/lamp.png
"$FETA" build out/first-model/lamp.json -o out/first-model/lamp.glb
```

Open `out/first-model/lamp.png` to see the shape. To widen the shade, increase the two radii on its last ring, then rerun the preview and build commands. Give the user `lamp.glb` for a 3D viewer, `lamp.json` for further edits, and `lamp.png` for a quick look.

To see a reference-driven workflow with automated checks, try [Studio](studio.md). For a variation on the same design, keep the JSON and [start a branch](model-history.md).
