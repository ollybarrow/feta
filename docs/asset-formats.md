# Export a model for AR or a game engine

```sh
feta build examples/cart.json -o cart.usdz
feta build examples/cart.json -o cart.fbx
```

Both files keep the named parts at their world positions, with Y up, triangle winding, vertex normals, base colours and opacity. They include any vertex colours and convert UVs to a bottom-left origin with `1 - v`. These `build` commands export static geometry and omit texture images. Use [GLB](exports.md) for baked texture maps and keep the editable scene for revisions.

## USDZ

The package contains a single uncompressed `model.usda` layer in metres. Each mesh has a unique path and retains the original part name in `displayName`. Its USD Preview Surface material includes metallic, roughness, clearcoat and alpha cutoff. Check the result on the intended Quick Look device. Viewers requiring a binary USDC root layer need a conversion.

## FBX

The ASCII FBX 7.4 file uses centimetres. In a static file each part is a separate child of the scene root with one geometry and one Lambert material. Choose centimetres if the importer ignores unit metadata. Some importers show embedded quotation marks in names as `&quot;`. Some tools accept only binary FBX. For those tools, convert the file with an ASCII-capable importer or use GLB where available.

### Include motion

For a native scene or snapshot, use the [motion command](motion.md) with `--fbx`. The following example writes `slide/model.fbx`, the accepted plan, a snapshot and the motion report to a new directory.

```sh
feta animate examples/motion/scene.json examples/motion/plan.json --repair --fbx -o slide
```

Each joint has an animated transform and a fixed child transform that returns to the original model coordinates. The file includes sampled translation, XYZ Euler rotation and scale curves in one animation stack. Parts move as a whole. This export supports hinges, sliders and stretching links. It omits skeletal skinning, morph targets and texture images. Inspect rotations in the receiving application because linear Euler interpolation between samples can differ from glTF quaternion interpolation. Increase the plan's frame rate for faster motion.
