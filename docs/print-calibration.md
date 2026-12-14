# Check a print profile with four small models

Use the [calibration scenes](../examples/printing/calibration/) to check size, spacing, bridge quality and wall thickness. Each scene contains one closed solid with its base on the build plate. Keep the supplied orientation and scale. A different orientation changes what the bridge and wall tests measure.

## Prepare and slice

Run these commands from the repository root with Feta on your path. Use a new output directory for each run.

```sh
mkdir -p out
feta print prepare examples/printing/calibration/cube.json -o out/cube-plate
feta print slice examples/printing/calibration/cube.json -o out/cube-test
feta print slice examples/printing/calibration/pins.json -o out/pins-test
feta print slice examples/printing/calibration/bridge.json --supports none -o out/bridge-test
feta print slice examples/printing/calibration/single-wall.json \
  --walls 1 --infill 0 --solid-layers 3 -o out/wall-test
```

The [printing guide](printing.md) covers slicer setup and profile settings. The standard profile uses PLA, a 0.4 mm nozzle and 0.2 mm layers. Check the bed size, firmware, temperatures, start and end commands, and sliced paths against your printer before running any G-code. Leave supports off for the bridge test. The four bridge feet can lose adhesion, so watch the first layers. The wall test keeps three solid layers for its 0.6 mm floor.

To compare a finer layer height, keep the other settings fixed and use a fresh directory.

```sh
feta print slice examples/printing/calibration/cube.json --layer-mm 0.12 -o out/cube-012
```

## Measure the cooled prints

| Model | Target | What to check |
| --- | --- | --- |
| Cube | 20 mm on all three axes | Measure each horizontal direction halfway up, then measure height. Check the bottom edge separately. A wider foot alone suggests first-layer spread. |
| Pins | 4 and 6 mm diameters, 20 mm centre spacing | Measure halfway up each pin along the long axis of the base, then measure across the two outside edges. The nominal outside span is 25 mm. |
| Stepped bridge | 5, 10 and 20 mm spans at heights of 6, 10 and 14 mm | Inspect each underside for broken strands or sagging. Record the longest clean span. Check that all four feet remain attached during printing. |
| Single wall | 24 mm square, 12 mm high, 0.45 mm walls and a 0.6 mm floor | Check the layer preview for one continuous perimeter above the floor. Measure midway along each wall, away from the seam and corners. Compare with the sliced line width. |

For the pin test, subtract half the sum of the **measured** diameters from the outside span. For example, an outside span of 25.1 mm and diameters of 4.1 and 6.1 mm give 20 mm spacing. This separates a diameter error from a spacing error. The pins have 32 sides, so keep the calipers aligned with the base.

The default [manufacturing checks](manufacturing.md) flag the three horizontal undersides as `overhang` and the single wall as `thin_wall` because it is below the default 0.8 mm threshold. Both features are deliberate. Check for any additional issues before printing.

Record the profile and measurements. Change one setting at a time, then print the same model again. A single wall measurement alone cannot establish a flow correction because the slicer may vary the line width.
