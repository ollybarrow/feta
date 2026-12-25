# Prepare, slice and inspect a 3D print

For a multi-part job, an agent can [pack several beds](print-plates.md) and return the checked 3MF files in one request. Use the single-bed workflow below for settings, layer previews and slicing.

Run these examples at the repository root after `cargo build --release --locked`. Use a new output directory for each job. Feta leaves the source unchanged and keeps the files on your computer.

```sh
export PATH="$PWD/target/release:$PATH"
mkdir -p out
feta print profiles
feta print estimate examples/printing/calibration/cube.json --price-kg 24
feta print prepare examples/printing/calibration/pins.json --copies 4 --gap-mm 8 -o out/pins
```

Open **`out/pins/layers.html`** in a browser. Scrub through the layers, play them in sequence or hide individual parts. Each section passes through the midpoint of a layer. It shows the model before the slicer adds walls, infill or supports. On devices with WebGL 2, choose **3D** to orbit the plate. Toggle overhangs and tilt underneath the model to see steep downward faces in red. All three print viewers run offline.

Check **`report.json`** for placements, geometry checks, warnings and cost. Open **`plate.3mf`** or **`plate.stl`** in your preferred slicer and choose the printer's own profile. The 3MF preserves object names and colours. Each placement gets a build item, so copies can be moved separately and related parts stay together. The STL contains all the triangles in one file. Both use millimetres and Z up, with the origin at the lower left of the bed. Some slicers centre imported files automatically.

## Choose a profile

`feta print profiles` lists complete settings. `standard` uses a 220 × 220 × 250 mm rectangular bed, 0.4 mm nozzle, 1.75 mm PLA, 0.2 mm layers, two walls and 15% gyroid infill. `draft` uses 0.28 mm layers, `fine` uses 0.12 mm and `strong` uses four walls and 40% infill. `resin` uses a 120 × 67.5 × 150 mm volume, 1920 × 1080 pixels and 0.05 mm layers.

The supplied profiles are generic starting points. **Verify the actual machine, material and sliced job before printing.** Check the usable volume and origin, nozzle, firmware, temperatures, retraction, speeds, homing and start/end commands. For resin, verify the archive format, display dimensions, resolution, orientation, exposure, lifting settings, supports and drainage. Inspect the result in the printer manufacturer's slicer. Feta does not connect to a printer or control hardware.

Pass a JSON file to `--profile` and override individual fields on the command line. The [PETG](../examples/printing/profiles/petg.json) and [resin](../examples/printing/profiles/resin.json) examples use partial profiles. Put all options before `-o`.

```sh
feta print prepare examples/printing/calibration/cube.json \
  --profile examples/printing/profiles/petg.json --infill 30 --brim-mm 2 -o out/petg
feta print estimate examples/printing/calibration/cube.json --profile out/petg/profile.json
```

A preset supplies defaults, then explicit profile fields and CLI overrides take precedence. Switching material on the command line resets density, temperatures and speed to the new material's defaults unless you set them on the command line too. Use lowercase names. Save settings with underscores in JSON, for example `{"preset":"strong","bed_mm":[180,180,180],"infill_percent":35,"orientation":"auto"}`. Use `parts` for a list of names. The generated `profile.json` includes placement choices such as copies and scale. Replay it on the original model to avoid applying them twice.

| Option | Purpose |
| --- | --- |
| `--bed-mm XxYxZ`, `--margin-mm`, `--gap-mm` | Usable size, edge margin and gap between groups. Both clearances default to 5 mm. |
| `--part NAME`, `--separate`, `--copies N`, `--scale N` | Repeat `--part` to select multiple parts. Keep their arrangement together by default. Use `--separate` to place each one on the bed independently. Scale is a multiplier. |
| `--orientation keep\|auto\|+x\|-x\|+y\|-y\|+z\|-z` | Choose which Feta axis faces up. `--auto-orient` tries six directions and prefers less projected overhang, greater contact and lower height. |
| `--repair`, `--wall-mm`, `--overhang-deg` | Try limited repairs and set check thresholds. Defaults are 0.8 mm and 45° from vertical. |
| `--layer-mm`, `--supports none\|bed\|everywhere` | Set layer height and ask the slicer for supports. `bed` restricts supports to the build plate. Default is `none`. |
| `--density`, `--price-kg` | Density in g/cm³ and cost per kilogram in your currency. |

The packer reserves extra space for adhesion features. It can turn a group 90° in the bed plane, including when keeping the up axis. It uses rectangular footprints and a greedy search on one plate. If a job does not fit, try fewer copies, another orientation or a different selection. Check the space around supports in the final slice.

### Filament

Choose `--material pla|petg|abs|asa|tpu|nylon` and `--firmware marlin|marlin2|klipper|reprapfirmware`. The slicer uses a single extruder. The default dialect is Marlin 2.

- Set dimensions and motion with `--nozzle-mm`, `--filament-mm`, `--speed-mm-s` and `--retract-mm`. Set heat with `--temperature-c` and `--bed-temperature-c`.
- Set perimeters with `--walls` and top and bottom layers with `--solid-layers`. Set `--infill` from 0 to 100. Choose `--pattern gyroid|grid|rectilinear|cubic|honeycomb|concentric|triangles|lightning`. Solid infill uses rectilinear paths.
- Choose `--brim-mm` or `--raft-layers`. Add `--skirt-loops` if needed.

### Resin

Select `--preset resin`. Use `--pixels WIDTHxHEIGHT`, `--exposure-s` and `--initial-exposure-s` to set the landscape display resolution and exposure in seconds. Use `--pad` for a base. The slicer produces an SL1 archive for compatible masked resin printers. It does not convert to proprietary printer formats.

## Slice locally

Preparation, estimates and job inspection work without PrusaSlicer. For `print slice`, install [PrusaSlicer](https://www.prusa3d.com/page/prusaslicer_424/) separately. This workflow was tested with version 2.9.2 on Linux. Feta looks for `~/.local/share/feta/slicer/prusa-slicer`, the default macOS application or `prusa-slicer` on PATH (`prusa-slicer-console.exe` on Windows). Set `FETA_PRUSA_SLICER` to a trusted executable's full path to override discovery.

```sh
feta print slice examples/printing/calibration/cube.json --brim-mm 2 -o out/cube
feta print slice examples/printing/calibration/pins.json \
  --profile examples/printing/profiles/resin.json -o out/resin
```

The slicer receives Feta's generated `settings.ini` and a geometry-only STL in a temporary directory. It never loads an imported project's scripts or printer settings. Review `slicer.log` and the `slice` section in `report.json`.

| Job | Output | Offline viewer |
| --- | --- | --- |
| FDM | `plate.gcode` | `toolpaths.html` shows extrusion paths, travel and layer heights. |
| Resin | `plate.sl1` | `masks.html` displays the numbered grayscale exposure masks. |

## Inspect an existing job

```sh
feta print inspect out/cube/plate.gcode --profile out/cube/profile.json -o out/review.html
feta print inspect out/resin/plate.sl1 --profile out/resin/profile.json
```

Omit `-o` for JSON only. The G-code inspector reads plain UTF-8 `.gcode`, `.gco` or `.g` files. Use the correct bed, filament diameter, density and price for the job. Check `complete`, `warnings`, `in_bed` and `out_of_bed_moves`. Bounds cover modelled linear extrusions. They exclude machine travel limits, nozzle clearance and bead width. Arcs, macros, tool offsets and volumetric extrusion can make the result incomplete. The viewer samples large jobs above 160,000 segments. The analysis still reads every line.

Match `--firmware` to the printer or load its profile. The default is `marlin2`. The inspector and viewer use the same rules for absolute (`G90`) and relative (`G91`) positioning and for absolute (`M82`) and relative (`M83`) extrusion.

| Firmware | How Feta interprets the extruder coordinate `E` |
| --- | --- |
| [Marlin](https://github.com/MarlinFirmware/Marlin/blob/2.1.3/Marlin/src/gcode/gcode.h#L411-L437) (`marlin`, `marlin2`) | `G90` and `G91` set the mode for all axes, including E. A later `M82` or `M83` overrides E until the next positioning command. |
| [Klipper](https://github.com/Klipper3d/klipper/blob/v0.14.0/klippy/extras/gcode_move.py#L141-L180) (`klipper`) | `G91` always makes E relative. `G90` restores the mode selected by `M82` or `M83`. |
| [RepRapFirmware](https://github.com/Duet3D/RepRapFirmware/blob/3.7.1/src/GCodes/GCodes2.cpp#L597-L605) (`reprapfirmware`) | `G90` and `G91` affect XYZ only. [`M82` and `M83`](https://github.com/Duet3D/RepRapFirmware/blob/3.7.1/src/GCodes/GCodes2.cpp#L1664-L1672) control E independently. |

PrusaSlicer can use `G10 P0 S210` and `M116` to set and wait for a tool temperature on RepRapFirmware. Feta does not interpret these temperature commands. For such jobs, expect `complete: false` even when no extrusion leaves the bed. Check temperatures and toolpaths in the slicer.

The resin inspector reads SL1-style `.sl1` and `.sl1s` archives with `config.ini` and sequential, equally sized 8-bit grayscale PNGs. It checks mask headers and reports available slicer metadata. Review individual masks for disconnected regions and trapped volumes.

## Interpret the checks and estimates

- `print estimate` returns the full report without creating files. `prepare` and `slice` return a summary and save the full report. A successful command can still report warnings.
- `geometry_ok` requires closed, consistently oriented shells with nonzero volume. Failed geometry checks prevent slicing and suppress volume-based estimates. Preparation still allows diagnosis and may omit 3MF if the mesh cannot be encoded. `--repair` operates on copies. Check `repairs` for changes to winding, seams and simple holes.
- `checks.pass` also considers sampled thin walls and overhangs. See [manufacturing checks](manufacturing.md) and [calibration models](print-calibration.md). Bounding boxes can overlap even when parts do not touch. The checks cannot prove the absence of intersections or resin islands.
- The rough estimate adds part volumes independently. It approximates FDM shells from surface projections and fills the remaining volume at the chosen percentage. Resin uses the solid volume. Time covers deposition or exposure only. Supports, adhesion, purge, travel, heating, lift and other overhead can change the result. Prefer the sliced job's figures when available.

## File conventions and limits

Feta scenes and snapshots, static GLB and OBJ use metres and Y up. Ordinary print STL input uses millimetres and Z up. Feta recognises its own Y-up binary STL exchange header. Use `--scale 0.001` for an OBJ authored in millimetres. [3MF Core](printing-formats.md) uses the model's declared units and build transforms. [STEP and IGES](cad-import.md) use the optional CAD importer with a 0.05 mm tolerance.

A plate including copies supports 512 parts, one million vertices and two million triangles. Profile JSON is limited to 64 KiB. Local slicing is limited to ten minutes, 20,000 nominal layers, 24 billion nominal resin pixels and a 128 MiB job. G-code inspection allows 65,536 layers and 16 KiB per line. Resin inspection allows 20,000 masks, 16 MiB per entry and 128 MiB expanded.

The [JSON Lines and MCP interfaces](agent-interfaces.md) can estimate and prepare the active scene. Slicing and job inspection are local CLI actions.
