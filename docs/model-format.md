# Model format

Coordinates are right-handed, Y up, in meters. Each part has a stable name, an optional sRGB hex color and one shape. Box sizes are full lengths. Ellipsoid radii are measured along X, Y and Z. A loft sweeps elliptical rings along a 3D path and closes both ends. Its two radii follow the moving cross-section frame. The first width axis is projected from world X, falling back to world Z when parallel to the tangent. The frame travels along the path and each ring can add twist in degrees. Circular sampling defaults to 16 segments.

```json
{"version":1,"name":"Marker","parts":[
  {"name":"body","color":"#007F89","shape":{"type":"loft","segments":12,"rings":[
    {"center":[0,0,0],"radius":[0.3,0.3]},
    {"center":[0,1,0],"radius":[0.3,0.3]},
    {"center":[0.15,1.4,0],"radius":[0.08,0.08]}
  ]}}
]}
```

Models may contain 512 named parts and one million vertices in total. Lofts accept 2–1,024 rings with positive radii. Normals, closed ends, sRGB-to-linear conversion, indices and GLB materials are generated automatically. Parts are separate mesh nodes and can intersect. Fabrication tolerances, mesh booleans and rigging are outside the current scope.

## Detailed native parts

- `section_loft` joins corresponding perimeter vertices at successive stations. Use real cross-sections for airfoils and asymmetric shells. `cap_start` and `cap_end` default to true.
- `lathe` revolves `[axial_station, radius]` pairs around an arbitrary axis. Run the profile along the exterior in the axis direction, then back along the inside for a hollow shell. Use `closed:true` to close that profile.
- `radial_pattern` repeats a child shape around an axis. Use `origin`, `axis` and `count` to place spokes, turbine blades or bolt rings.
- `mesh` accepts indexed triangles and optional normals, linear RGBA vertex colors and UV coordinates. Feta calculates normals when the input omits them.
- An optional part `material` controls `metallic`, `roughness`, `opacity` and `double_sided`. Base-color, normal and metallic-roughness textures are self-contained base64 PNGs. Textured meshes use UVs, and Feta exports tangents for normal maps. Use `alpha_mode:"mask"` with optional `alpha_cutoff` for cutout artwork or `alpha_mode:"blend"` for translucent artwork.

For surface details, `feta project SCENE.json PLAN.json -o POINTS.json` projects planar `points` onto a named `part`. In the plan provide perpendicular world-space `right` and `up` directions, with their cross product pointing toward the visible side. The optional `origin` sets the projection origin and `offset` pushes hits toward the camera. The output preserves the input order and uses `null` for a ray that misses. Use the projected points in a native mesh to fit glazing, seams or livery to the built surface.

```sh
mkdir -p out
target/release/feta build examples/nacelle.json -o out/nacelle.glb
target/release/feta render out/nacelle.glb -o out/nacelle-views --camera examples/nacelle-camera.json
```

`feta render` reopens the exported GLB for material-aware views. Pass `--camera CAMERA.json` to declare front and up directions and a close-up. Use the lightweight `feta preview` to check basic form straight from the scene. For transparency and embedded textures, use `feta render` on the exported GLB. The lightweight scene preview accepts opaque materials only.

Existing Formtwig scene JSON works with Feta. The GLB generator identifier is `Feta`. See [export formats](exports.md) for viewer requirements.
