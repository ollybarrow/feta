# Compare product finishes

Give a client one GLB with several coordinated finishes, or send an offline HTML gallery they can open in a browser. Feta stores alternate materials on the same geometry. Keep the editable scene and finish plan together to revise the design.

## Try the Orbit radio

Build with `cargo build --release --locked` and run from the repository root. Choose new filenames in an existing directory.

```sh
export PATH="$PWD/target/release:$PATH"
mkdir -p out
radio=examples/looks
feta build "$radio/scene.json" --looks "$radio/looks.json" --standard -o out/Orbit.glb
feta looks out/Orbit.glb
feta looks out/Orbit.glb --gallery --camera "$radio/camera.json" -o out/Orbit.html
```

Open **out/Orbit.html** locally. Choose Lagoon, Poppy or Midnight, click **Compare with base** and drag the divider across the original cream radio. Save a PNG of the selected finish. The page embeds studio stills rendered from the same [camera](../examples/looks/camera.json) and needs no server. Use the GLB to rotate the model in a compatible viewer.

The gallery renders every finish on the CPU. For a quick draft add `--width 352 --samples 1` before `-o`. Width ranges from 44 to 1320 pixels at an 11∶8 aspect ratio. Samples range from 1 to 64. Defaults are 704 × 512 and four samples per pixel.

## Author a plan

Inspect [the scene](../examples/looks/scene.json) with `feta inspect examples/looks/scene.json` and copy exact part names. The [full plan](../examples/looks/looks.json) coordinates 14 parts per finish. A smaller plan can change only the cabinet and two dials.

```json
{
  "variants": [
    {
      "name": "Coral",
      "changes": [
        {"parts": ["cabinet"], "color": "#DB4634", "roughness": 0.25},
        {"parts": ["tuning dial", "volume dial"], "metallic": 0.9}
      ]
    }
  ]
}
```

- Supply 1–32 variants with unique, case-sensitive names. Use 1–128 UTF-8 bytes per name, with no control characters or leading or trailing whitespace.
- Give each variant 1–512 changes. A change targets 1–512 parts. Each part may occur only once per variant.
- Specify at least one of `color` (sRGB `#RRGGBB`), `metallic` or `roughness` (0–1 inclusive). Unspecified factors, opacity, texture references and clearcoat carry over. Vertex colours and textures still multiply the base colour.
- Each finish starts from the original materials. Unmentioned parts retain their original appearance even if they share a material with an edited part.

## Use a finish in a still or film

```sh
feta looks out/Orbit.glb --select Lagoon -o out/Lagoon.glb
feta render out/Lagoon.glb --studio --size 880x640 --camera examples/looks/camera.json -o out/Lagoon.png
feta video out/Lagoon.glb --preset orbit --frame 0 -o out/first-frame.png
```

Selection sets the default materials of a separate GLB and removes the variant switch. It preserves the binary geometry and textures and can leave unused materials in the file. The original GLB still contains every option. See [film presets](video.md) for MP4 export.

## Agent export

With the scene loaded, pass the same plan object as `looks` in the MCP `export` arguments or use JSON Lines.

```json
{"op":"export","args":{"format":"glb","standard":true,"looks":{"variants":[{"name":"Coral","changes":[{"parts":["cabinet"],"color":"#DB4634"}]}]}}}
```

The result reports `variants` in plan order. For server-side output replace `"format":"glb"` with `"path":"new.glb"`. Exports with looks require a new path. They leave the session and its revision unchanged.

## Viewer compatibility

Feta uses the optional [Khronos KHR_materials_variants extension](https://github.com/KhronosGroup/glTF/blob/main/extensions/2.0/Khronos/KHR_materials_variants/README.md). Viewers without a variant selector show the base finish. Both [GLB profiles](exports.md#choose-a-glb-profile) support looks. Packed still requires meshopt support. The CLI reads self-contained GLBs up to 256 MiB with embedded buffer views.

Two viewer fixes illustrate the switching rules. [Khronos updated its sample renderer on December 2, 2026](https://github.com/KhronosGroup/glTF-Sample-Renderer/commit/317a1fbdee5002f13e2ae72af3c1b09ce29a6689) to allow a variant literally named `default`. [Google fixed missing mappings in model-viewer on December 18, 2026](https://github.com/google/model-viewer/commit/512383f81d9274c67bbf50aa3c9d488c2fc865ad) so an unmapped primitive returns to its original material.
