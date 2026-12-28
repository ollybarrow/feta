---
name: build-diagrams
description: Use when asked for illustrated assembly instructions, a parts inventory with step pictures, a printable assembly manual, or IKEA-style build diagrams from Feta, GLB or STEP geometry.
---

# Draw assembly instructions

Use the [guide command](../../../docs/assembly-guide.md) from the Feta checkout.
It draws a supplied sequence. It cannot decide a safe order, torque, fit or cure time.
For motion or a removal path see [disassembly](../../../docs/disassembly.md).

## Gather the evidence

1. Read the whole written procedure. Preserve every side, count, order and warning.
   If it conflicts with the geometry or CSV, flag the conflict and keep the source intact.
2. Match assembled model names to CSV rows. Keep the source files unchanged.
   Use the plan's column settings and member map for an existing inventory.
   Never invent measurements. Use actual fastener models. Give similar screws distinct
   colours and include thread, length and head width from the inventory when known.
3. Write a separate JSON plan like [Harbour light](../../../examples/guide/guide.json).
   Reference the written section and CSV. Use one action per panel and a plain caption
   of at most ten words on two lines. List any tools and cautions with the step.
   Use offsets in mm from the final pose. Check the direction from the reader's side.

## Proof a representative step

Run from the repo root with a built CLI. Use a fresh output directory each time.
Replace the example inputs and step number for a new project.

```sh
cargo build --release --locked
mkdir -p out
F=target/release/feta
E=examples/guide
"$F" guide "$E/scene.json" "$E/guide.json" --step 2 -o out/proof
```

Inspect the [example](../../../docs/images/guide-step.png) and the new proof.
Use muted colours to identify additions. Installed parts stay grey for context.
Use focus to show an installed part in colour again. No hands, cutaways or speculative symbols.
Check for hidden parts, reversed arrows, overlapping tags and coplanar faces.
Adjust the view or divide a complex panel. Show the proof for style review before
drawing a commissioned manual when the reader wants approval.

## Publish and verify

```sh
"$F" guide "$E/scene.json" "$E/guide.json" -o out/manual
"$F" guide check "$E/scene.json" "$E/guide.json" -o out/manual
python3 scripts/check-guide.py "$E/scene.json" "$E/guide.json" out/manual
cargo test --locked --test guide --test source_layout
cargo test --locked --bin feta guide::
```

With a release build on a four-core Linux host, the eight-piece lighthouse took
0.95 s for the draft, 2.68 s for all four pages and 0.008 s for the native check.
CAD imports and larger meshes can take longer.

Read every PNG at full size and 360 px wide alongside its source instructions.
Check the parts table, tools, continuing pages, warnings, PDF margins, search and HTML links.
Check for parts disappearing behind windows. Compare any changed text with the pictures
before regenerating because a fresh manifest only establishes file consistency.
Keep all manual files together. Return the PDF, pictures, offline page and plan.
Report what you checked, anything unverified and any conflicts in the source.

See the [renderer and checks](../../../src/guide/).
