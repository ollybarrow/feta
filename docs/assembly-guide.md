# Draw an illustrated assembly guide

`feta guide` turns a named model in its **assembled pose**, a CSV inventory and an ordered plan into printable instructions. The [build-diagrams skill](../.agents/skills/build-diagrams/SKILL.md) helps an agent author the plan from your written procedure. You can also write the JSON directly.

## Make the Harbour light guide

Run from the checkout with an empty destination for each build.

```sh
cargo build --release --locked
mkdir -p out
F=target/release/feta
E=examples/guide
"$F" guide "$E/scene.json" "$E/guide.json" --step 2 -o out/proof
"$F" guide "$E/scene.json" "$E/guide.json" -o out/manual
"$F" guide check "$E/scene.json" "$E/guide.json" -o out/manual
```

Open `out/proof/step-02.png` for a single-step draft. A full build writes the illustrated inventory first, then numbered steps to `guide.pdf`. Open `index.html` offline to see the same page images, selectable captions, linked step numbers and a link to the complete selected procedure in `instructions.txt`. Keep the folder together. A build stages its files before publishing and leaves existing destinations alone.

[![Cream and red rings slide down the spindle before the balcony.](images/guide-step.png)](../examples/guide/guide.json)

## Prepare a new guide

Start with the [model](../examples/guide/scene.json), [inventory](../examples/guide/parts.csv), [instructions](../examples/guide/steps.md) and [plan](../examples/guide/guide.json) from the example. Replace these with your own files. The CLI draws exactly the panels you specify. It does not infer a procedure from prose or validate physical assembly.

Use a Feta scene or snapshot, a named static GLB, or a STEP or IGES file. Precision CAD import uses the [optional Open CASCADE bridge](cad.md) with 0.05 mm tolerance. Inspect imported names before authoring. Use one named mesh per physical piece. If you iterate often on expensive imports, save a scene once with `feta cad import MODEL.step -o NEW.json` and use that scene as the guide input. The check tracks the file you actually supplied.

### Parts and tools

The two required CSV columns default to `item` and `quantity`. Set `itemColumn` and `quantityColumn` in the plan to match existing headings. Extra columns are allowed. Rows get letters in file order, A through Z, then AA, AB and so on. Append new rows to keep old letters stable. Names must be unique. Quote descriptions that contain commas.

```csv
item,quantity,detail,kind,members
Seat,1,Birch,part,seat
Leg,2,280 mm long,part,left|right
Mallet,1,Rubber,tool,
```

- `detail` supplies size or material text directly from the inventory. Include only supported values.
- `kind` defaults to `part`. Use `screw` for axis-aligned screws with the length along their longest dimension. Their inventory pictures share a scale, carry a length line and require different colours. Use real models and include verified thread, length and head width in the row. Other thumbnails fit individually.
- `members` lists exact model names separated by a vertical bar. It defaults to the item name for a single piece. To reuse an unmodified CSV, supply a top-level plan map such as `"members":{"Leg":["left","right"]}` instead of filling that cell. Every physical part needs exactly one model name and one installation. Each row's member count must match the quantity.
- A `tool` can have a single sample mesh for its picture or a blank member cell for a text label. Tools appear in the strip and table and stay out of the assembly. List them by CSV item name in each step that needs them.

### Panels in written order

```json
{
  "title": "Fit the legs",
  "parts": "parts.csv",
  "source": "steps.md",
  "heading": "Assembly",
  "colors": {"Leg": "#D77461"},
  "steps": [{
    "title": "Seat the legs",
    "tools": ["Mallet"],
    "panels": [
      {"install":["seat"], "caption":"Rest the seat upside down."},
      {"install":["left","right"], "offsetMm":[0,90,0], "caption":"Tap both legs into their sockets."},
      {"focus":["left","right"], "wide":true, "caption":"Check that both legs sit level."}
    ]
  }]
}
```

| Field | Meaning |
| --- | --- |
| `parts`, `source` | CSV and UTF-8 written instructions. Paths resolve relative to the plan. Review both paths before sharing the result. |
| `heading` | Optional unique Markdown heading text, without the leading hashes. Includes subsections up to the next heading of equal or higher rank. Omit to include the whole file. Use ordinary hash headings at the start of a line. |
| `colors` | Optional map from CSV item names to six-digit hex colours. A stable palette in inventory order supplies defaults. |
| `steps` | Each step has a short title, optional `tools` and one-line `warning`, and ordered `panels`. Copy warnings faithfully. |
| `install` | New model names. A panel places these in their final poses for all following panels. Previously installed geometry stays visible wherever the camera can see it. |
| `offsetMm` | Optional XYZ displacement in millimetres for all new parts in this panel. Arrows point **from the offset back to the model**. Use separate panels for different directions. |
| `focus` | Recolour installed names, for example to check the completed assembly. Supply `install`, `focus` or both. |
| `view` | Optional direction from object to camera. Default `[1,0.86,1.5]`, Y up. Change it if motion is end-on or a new part is hidden. |
| `caption`, `wide` | At most ten words and two measured lines. Adjacent narrow panels share a row. Use `wide:true` for a full row. |

A page holds two rows. Extra rows get a continuation page and a numbered PNG suffix. The renderer uses orthographic projection, flat colours, visible edges and fourfold supersampling on the CPU. It shares meshes across up to four steps at a time. The screen edition is 1200 pixels wide. The A4 PDF uses a 327 dpi canvas, white margins, page numbers and searchable text.

Keep guides within 32 steps, 64 pages, 64 panels per step, 12 inventory rows per step strip and 256 inventory rows overall. A row can represent up to 999 pieces. Text must fit the bundled font and available space. Use simple, short names. Inspection is still needed for small features, curved surfaces, overlapping hardware, tools, visibility and arrows. Arrows show straight placement only. Check turning operations, clearances and safety separately.

## Check after an edit

`guide check` reads `manifest.json` and compares SHA-256 hashes of the model, plan, parts list, written section, compiled guide sources and output files. It also compares the ordered parts, quantities, steps and captions. It needs no CAD installation or rendering. Rebuild the binary first when checking changes to the generator. A mismatch exits nonzero. If the instructions changed, **compare the pictures with the text before drawing again**. Regenerating refreshes the hashes and cannot catch a misinterpreted instruction.

The example and tests follow the [illustrated assembly guide idea from TechSquidTV](https://x.com/TechSquidTV/status/2137300568351580360). See the [native implementation](../src/guide/) and [CLI tests](../tests/guide.rs).

From a checkout with Python 3, you can also run a [standard-library check](../scripts/check-guide.py) against the generator source files on disk. This works before compiling Feta and reports changed inventory rows by name.

```sh
python3 scripts/check-guide.py examples/guide/scene.json examples/guide/guide.json out/manual
```
