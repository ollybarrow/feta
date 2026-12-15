# Lighting and rendering

Use the exported GLB to check the same geometry, texture maps and colors that a viewer will receive. The CPU renderer runs locally without Blender, a graphics card, a service or a texture download. For interactive work, the optional [GPU build](gpu.md) includes the same CPU commands.

## Render a studio photograph

From a Feta checkout with Rust 1.88 or newer, run the following.

```sh
cargo build --release --locked
mkdir -p out
target/release/feta build examples/materials.json -o out/finishes.glb
target/release/feta render out/finishes.glb --studio --photoreal --4k \
  --camera examples/materials-camera.json -o out/finishes.png
```

For a quick test, use just `--studio`. The output is a single sRGB PNG. The command reports its path, byte size, renderer, exposure, resolution, sample settings and elapsed milliseconds as JSON. Without `-o`, Feta uses the input stem with a `.png` extension and refuses to replace an existing file. An explicit `-o FILE.png` replaces that image after a successful render. The parent directory must exist.

| Intent | Command after `feta` |
| --- | --- |
| Check a scene in progress | `preview scene.json -o preview.png` |
| Render a scene directly in 4K | `preview scene.json --4k -o scene.png` |
| Inspect geometry from four angles | `render model.glb -o views` |
| Check surfaces and reflections | `render model.glb --studio -o test.png` |
| Inspect interactively with a GPU build | `render model.glb --interactive` |
| Capture a GPU preview | `render model.glb --gpu --size 1280x720 -o gpu.png` |
| Render a final CPU frame | `render model.glb --studio --photoreal --4k -o hero.png` |

Plain directory rendering keeps the fixed inspection lighting, registration and focal sheets used by Studio reviews. The single-frame modes have their own lighting and camera controls. Run `feta render --help` for flags and compiled GPU availability.

## Render in 4K

Use `--4k` for a native 3840 × 2160 PNG (16:9). Choose either `--4k` or `--size`. Check the reported `width` and `height` to confirm the output dimensions.

```sh
mkdir -p out
target/release/feta preview examples/cart.json --4k --transparent -o out/cart-4k.png
target/release/feta build examples/cart.json -o out/cart.glb
target/release/feta render out/cart.glb --4k --photoreal -o out/cart-studio-4k.png
```

`preview --4k` renders the scene in memory on the CPU with four samples per pixel by default. Use `--samples` to choose 1–32. For custom cameras, HDR lighting or the `--photoreal` quality preset, use `render` on the GLB. The preset increases sampling and reflection depth independently of resolution.

## Transparent and solid backgrounds

Use `--transparent` for a cutout that you can place on a web page, slide or photograph. This writes an sRGB PNG with straight alpha. Uncovered pixels are clear, edges use fractional coverage, and material cutouts and translucency are preserved. The HDR environment still lights the model and appears in reflections.

Try it on the [tortoise observatory](../examples/tortoise-observatory.json).

```sh
mkdir -p out
target/release/feta build examples/tortoise-observatory.json -o out/observatory.glb
target/release/feta render out/observatory.glb --transparent --size 1152x960 --samples 24 -o out/cutout.png
target/release/feta render out/observatory.glb --transparent --keep-shadow --size 1152x960 --samples 24 -o out/shadow.png
target/release/feta render out/observatory.glb --background '#151F34' --size 1152x960 --samples 24 -o out/midnight.png
```

| Option | PNG output |
| --- | --- |
| `--background studio` | The usual opaque backdrop for the selected renderer. This is the default. |
| `--transparent` or `--background transparent` | RGBA with the background and ground plane removed. Choose one spelling. |
| `--transparent --keep-shadow` | RGBA with the CPU studio ground shadow as translucent black. Use an elevated view so the ground is visible. |
| `--background '#RRGGBB'` | Opaque RGB with a flat sRGB backdrop. Quote the hex value in a shell. Exposure changes the model and leaves the chosen backdrop color fixed. |

For a quick square image, render straight from a scene. For inspection views, apply the background to the individual PNGs in a directory.

```sh
target/release/feta preview examples/cart.json --transparent --view side --size 512 -o out/cart.png
target/release/feta preview examples/cart.json --studio --transparent --keep-shadow --samples 8 -o out/cart-shadow.png
target/release/feta render out/observatory.glb -o out/views --transparent
```

Scene previews support `iso`, `front`, `side` and `top` views. Use `--size` for square previews of 64–768 pixels. Add `--studio` for exposure control and 1–32 samples. The `--4k` option enables studio rendering automatically. Inspection exports apply your selection to hero, front, side, detail and individual focal frames. With a custom backdrop, `--registered` also writes `registered-view.png` for the model alone. Labeled comparison sheets remain opaque.

The [GPU renderer](gpu.md) accepts transparent and solid backgrounds for offscreen PNGs. The live window uses its usual backdrop. For a ground shadow on transparent pixels use the CPU studio renderer.

## Control the shot

| Flag | Meaning |
| --- | --- |
| `--size WxH`, `--4k` | Default 1280×720. 4K is 3840×2160. Up to 8192 per side and 16,777,216 pixels total. |
| `--view hero`, `side`, `front`, `top` | Orthographic by default. Hero is a front three-quarter view. |
| `--camera FILE` | Set model axes and optional shot framing. |
| `--fov 30` | CPU perspective, horizontal angle in degrees from 1 to 120. |
| `--hdri FILE.hdr` | Replace the built-in HDR softboxes with a Radiance latitude-longitude panorama. |
| `--rotate 45` | Rotate the lighting around the model's up axis in degrees. |
| `--exposure -0.5` | Exposure in stops from −20 to +20. A one-stop increase doubles linear radiance. |
| `--samples 64` | CPU samples per pixel, 1–1024. Studio uses 4. Photoreal uses 32. |
| `--bounces 2` | CPU reflection depth, 0–6. Studio uses 1, photoreal 2. Zero disables secondary rays while retaining direct shadows. |

The camera file accepts the existing `front` and `up` axes. Optional `toward_camera` points from the subject toward the camera and overrides the named direction. The renderer fits the object automatically. Use `target` and `width` together to frame a detail. Width is measured at the target plane in GLB units. The following shot works on the [material sampler](../examples/materials.json).

```json
{
  "front": [0, 0, 1],
  "up": [0, 1, 0],
  "toward_camera": [0.1, 0.29, 1],
  "target": [0, 1.11, -0.54],
  "width": 1.6
}
```

The HDR loader reads flat or scanline RLE RGBE in `-Y +X` order, up to 32 megapixels. It uses the map for illumination and reflections. The default background is a neutral studio sweep. The key direction follows the brightest weighted region of the upper hemisphere. The floor catches shadows at the lowest model vertex. Check for stray geometry if contacts look wrong.

## How the lighting works

Feta decodes sRGB base colors and emissive maps into linear light before interpolation. Normal maps and metallic-roughness maps stay linear. CPU studio and GPU preview use the same HDR environment, diffuse spherical harmonics, filtered reflections, clearcoat factors, exposure and PBR Neutral tone mapping. [Material recipes](materials.md) bake into UVs, vertex colors and PNG maps. Cameras, studio lighting and tone mapping belong to the renderer. External GLB viewers choose their own lights and display transform.

The CPU uses a triangle hierarchy for visibility, soft shadow rays, glossy reflections between parts and a sampled diffuse bounce for indirect light. Recursive glossy hits terminate at the filtered environment. It approximates global illumination with one diffuse bounce, a cached irradiance field and a shadow-catching floor. Coverage handles cutouts and alpha blending. Glass refraction, caustics and heterogeneous volumes are outside this model. Raise samples to reduce grain on spokes, rough metal, transparent panes and broad shadows. Renders are deterministic for the same binary, model, lights and settings.

## Agent workflow

For a live MCP or JSON Lines session, send `preview` with `{"view":"iso","size":512,"studio":true,"samples":8,"exposure":0.25}`. This encodes the current Packed GLB in memory, renders it and returns an image on the same revision. The studio preview accepts 1–32 samples and the standard 64–768 pixel square size. For a transparent image, add `"transparent":true`. For a flat backdrop, use `"background":"#151F34"`. To keep a ground shadow, use the following JSON Lines request with a scene already loaded.

```jsonl
{"op":"preview","args":{"studio":true,"transparent":true,"keepShadow":true,"size":512,"samples":8}}
```

For a 4K frame, omit `size` and set `resolution` to `"4k"`. This enables studio rendering with the same background and exposure options.

```jsonl
{"op":"preview","args":{"resolution":"4k","transparent":true,"samples":4}}
```

In MCP call `preview` with the contents of `args`. Save the original PNG bytes from the image block for full resolution. JSON Lines returns `pngBase64`, `width` and `height` for 4K. If the host limits image size or request time, export the GLB and run `feta render model.glb --4k -o frame.png` locally.
