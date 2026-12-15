# Exchange a board with KiCad

Start with the sample [electronics](electronics.md) plan, inspect the resulting board, then read it back as a KiCad input.

```sh
feta electronics build examples/electronics/board.json -o out/board
feta electronics check out/board/board.kicad_pcb
feta electronics build out/board/board.kicad_pcb -o out/board-review
```

You can also pass a saved KiCad 8 or 9 board to `check` or `build`. Keep the original KiCad project for editing and fabrication. Each build creates a new `board.kicad_pcb` with the geometry and connections Feta understands.

Open it in KiCad's PCB Editor to inspect the pads, tracks and outline. If KiCad is installed, check for errors from the terminal with

```sh
kicad-cli pcb drc --severity-error --exit-code-violations \
  --output drc.txt out/board/board.kicad_pcb
```

The file uses KiCad 8 syntax and embeds pad geometry. KiCad may warn that a generated footprint has no matching library entry. Feta never resolves library, model or project paths in an imported board.

## Supported geometry

- One axis-aligned rectangle on `Edge.Cuts`, drawn with a single `gr_rect` or four lines. The upper-left corner becomes `[0, 0]` in millimetres. X runs right, Y runs down and positive rotations turn counterclockwise.
- Front-side components with a reference, value and embedded pads. Pad shapes can be rectangular, circular or oval. Rectangles and ovals must follow the footprint axes, including quarter turns.
- Front surface pads and round-drilled plated through pads. Round non-plated drills become independent mounting holes, including holes inside a larger footprint.
- Named nets and straight segments on `F.Cu` and `B.Cu`. Consecutive segments with matching width, layer, net and endpoints may merge into one polyline. Export rounds coordinates to the nearest nanometre.

For imported parts, Feta estimates an envelope from the pad extents and assumes a height of 2 mm. It centres the envelope without moving the pads on the board. Replace these estimates with the part's measured dimensions before checking fit. Feta exports the body dimensions and colour in `FetaBodyMM` and `FetaColor` footprint properties. The board properties `FetaClearanceMM` and `FetaEdgeClearanceMM` preserve Feta's [clearance settings](pcb-checks.md) for reimport. KiCad uses its own design rules.

## Limits

Import rejects inner copper layers, zones, vias, curved tracks, cutouts, copper graphics, back-side footprints, slotted drills, rounded rectangles and custom pad stacks. It accepts UTF-8 board files up to 8 MiB, 600,000 syntax nodes and 64 levels of nesting. The usual Feta component, pad and track limits also apply.

The exchange omits schematic links, UUIDs, silkscreen, artwork, 3D models, fabrication settings and project rules. Mask and paste openings are regenerated from pad type. Check the original footprints, manufacturer constraints and schematic connectivity in KiCad before ordering boards.
