# Material presets and wear

Give a part a `material` object in a Feta scene, a session edit or an MCP call. The same Rust generator creates the UV coordinates, surface maps and glTF factors for preview and export. This part uses the green enamel preset with a few scratches and worn corners.

```json
{
  "name": "Enamel casing",
  "material": {
    "preset": "british_racing_green",
    "clearcoat_roughness": 0.12,
    "detail": {"scratches": 0.25, "edge_wear": 0.4, "seed": 17}
  },
  "shape": {"type": "box", "size": [0.32, 0.18, 0.24]}
}
```

## Compare all six finishes

Build the [material sampler](../examples/materials.json) and use its [camera](../examples/materials-camera.json) to see each surface under the same light.

```sh
cargo build --release --locked
mkdir -p out
target/release/feta preview examples/materials.json -o out/swatches-preview.png
target/release/feta build examples/materials.json -o out/swatches.glb
target/release/feta render out/swatches.glb --studio --photoreal --size 1600x1000 \
  --camera examples/materials-camera.json -o out/swatches.png
```

| Preset | Base sRGB | Metallic | Roughness | Clearcoat | Coat roughness | Texture defaults |
| --- | --- | ---: | ---: | ---: | ---: | --- |
| `brushed_aluminium` | `#DBDFE2` | 0.99 | 0.46 | 0 | 0 | Machining 0.85, scratches 0.18 |
| `british_racing_green` | `#064636` | 0.17 | 0.34 | 1 | 0.09 | Paint 0.035 |
| `worn_brown_leather` | `#844628` | 0 | 0.71 | 0 | 0 | Leather pores, scratches 0.38, dirt 0.24 |
| `carbon_fibre` | `#575B62` | 0.32 | 0.45 | 0.8 | 0.14 | Fabric 0.95 |
| `polished_copper` | `#F1AA81` | 1 | 0.2 | 0 | 0 | Scratches 0.11, fingerprints 0.12 |
| `tyre_rubber` | `#333234` | 0 | 0.92 | 0 | 0 | Paint 0.22, dirt 0.09 |

The part's `color` overrides its preset's sRGB base color. Use `metallic`, `roughness`, `clearcoat` and `clearcoat_roughness` in `material` to override individual factors. Without a preset these default to 0, 1, 0 and 0. Set `clearcoat` to zero to disable the top layer. The values are artistic starting points. The final pixel color depends on textures, surroundings, light and camera exposure.

## Direct the surface detail

Every strength in `material.detail` ranges from 0 to 1. Omitted values inherit the preset. Explicit zero disables that effect. A detail object works on ordinary materials too. Use the integer `seed` (0 to 4294967295, default 0) to vary the pattern. Repeating the same settings lets multiple parts share their texture data.

| Key | Effect |
| --- | --- |
| `scratches` | Tapered, shallow cuts across the grain |
| `edge_wear` | A narrow band along open boundaries and creases sharper than 30 degrees |
| `fingerprints` | Localized whorls that change reflectivity |
| `paint` | Fine orange peel or stipple |
| `fabric` | Diagonal twill with alternating strands |
| `machining` | Directional tool marks following the U axis |
| `dirt` | Mottled deposits, stronger near each part's lower edge and on upward-facing surfaces |

These effects alter shading while leaving the silhouette and triangle count intact. Feta estimates edge wear from face adjacency and dirt from local height and normals. It does not simulate abrasion or particle transport. Splitting UV seams can increase the vertex count.

## Maps and portability

- Presets and procedural details use 256 × 256 PNGs for sRGB pigment, linear metallic-roughness and tangent-space normals. The metallic-roughness map stores roughness in green and metalness in blue. Supplied `base_color_png`, `metallic_roughness_png` or `normal_png` fields replace the corresponding generated channels. Dirt can also tint vertex colors.
- Feta retains existing UVs. Ellipsoids wrap at the meridian. Other shapes without coordinates use box projection with separate directional islands for generated wear. Repeated or overlapping UVs can repeat an edge mask or fingerprint. Provide explicit mesh UVs for precise labels, complex recesses and unique wear patterns.
- The scene stores the recipe. Packed and Standard GLBs contain the baked maps and optional `KHR_materials_clearcoat` factors. Viewers without clearcoat support still get the base PBR finish. Reverse engineering recovers the maps and scalar factors. Keep the original scene for editing procedural controls.
- In Rust, `let mut finish = feta::model::material("brushed_aluminium")?;` creates an editable `Surface` with optional numeric overrides. Assign it to `part.material = Some(finish);` before building the part. Use `surface.factors()` for the effective metallic, roughness, clearcoat and coat roughness values. After `model::generate`, `mesh.surface.textures()` returns the effective base, metallic-roughness and normal PNGs as base64 strings.
