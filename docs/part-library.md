# Sourced component envelopes

Use the `part_library` group over [MCP or JSON Lines](agent-interfaces.md) for layout, fit checks and editable CAD. Search, modelling and importing are read-only operations. The catalogue works offline. Feta returns reference links without opening them.

## Find a matching part

```jsonl
{"op":"search_parts","args":{"kind":"bearing","boreMm":8,"maxWidthMm":22}}
{"op":"model_part","args":{"id":"timken:608"}}
{"op":"search_parts","args":{"kind":"motor","query":"NEMA17","shaftMm":5,"maxHeightMm":65}}
{"op":"model_part","args":{"id":"pololu:2267"}}
```

The first pair locates a 608 bearing with an 8 mm bore, 22 mm outside diameter and 7 mm axial width. The motor query selects the 38 mm long frame with 24 mm shaft projection. Overall height includes both. In all groups, `widthMm` is the X extent, `depthMm` the Z extent and `heightMm` the extent along +Y. In a bearing's `dimensionsMm`, `width` follows bearing terminology and measures axial width.

Search terms must all match. The search index covers IDs, part numbers, source brands, KiCad symbol libraries and footprint names. Use `brand` for an exact case-insensitive source match. Use `limit` from 1 to 50 and pass `nextOffset` as the next `offset` with identical filters. The `total` and `counts` fields cover all matches. Use the returned case-sensitive `id` for `model_part`. For solids, pass the returned `design` to [cad_build](cad-tools.md) to generate STEP or IGES. Verify fits, tolerances and sourcing before purchase or fabrication.

## Locate a PCB component

```jsonl
{"op":"search_parts","args":{"kind":"connector","brand":"JST","padCount":2,"query":"B2B-PH-K"}}
{"op":"model_part","args":{"id":"kicad:B2B-PH-K"}}
{"op":"model_part","args":{"id":"kicad:RP2040","heightMm":1.2}}
```

A KiCad record returns the **axis-aligned bounds of the front courtyard**. This placement clearance can include leads, overhang and additional spacing. The unextruded sketch preserves the original footprint origin. The `pads` array contains one row per labelled pad in the form `[label, x, z]`, with X and Z mapped from KiCad's local X and Y. Labels can repeat. These are pad centres, and they do not imply a drill pattern or an electrical pinout.

Feta omits unknown heights. A `maxHeightMm` filter therefore excludes KiCad entries. Pass `heightMm` to `model_part` only after checking the package drawing and required clearance. The RP2040 example uses a hypothetical 1.2 mm keep-out height. Without that field the result has `solid: false` and contains a sketch for further editing.

## Bring your own datasheet values

Transcribe dimensions in millimetres. Use an HTTP(S) source URL with a domain name, without credentials or port. Keep brand and part number within 60 UTF-8 bytes each and omit colons. Feta validates the entire batch of 1–512 rows, including dimension names, positive values, fit relationships and duplicate brand/part-number pairs. A valid batch returns `stored: false`. Save `specs` in your project and pass it on every subsequent lookup or model request. Imported IDs have the prefix `user:` to prevent replacement of built-in records.

```jsonl
{"op":"import_part_specs","args":{"specs":[{"brand":"Timken","partNumber":"608","kind":"bearing","sourceUrl":"https://www.timken.com/resources/deep-groove-ball-bearing-catalog/","dimensionsMm":{"bore":8,"outside":22,"width":7}}]}}
{"op":"model_part","args":{"id":"user:Timken:608","specs":[{"brand":"Timken","partNumber":"608","kind":"bearing","sourceUrl":"https://www.timken.com/resources/deep-groove-ball-bearing-catalog/","dimensionsMm":{"bore":8,"outside":22,"width":7}}]}}
```

| `kind` | Required keys in `dimensionsMm` | Geometric scope |
| --- | --- | --- |
| `bearing` | `bore`, `outside`, `width` | Bore and outside diameters, axial width. A ring without races, rolling elements or seals. |
| `motor` | `side`, `length`, `shaft`, `projection`, `mountPitch` | Square frame, body length, shaft diameter and projection from front face. Mounting centres use the square pitch. Omits holes, boss, shaft flat, wires and corner relief. |
| `connector`, `electronics` | `width`, `depth`, `height` | Rectangular user-specified body. Set the size to include any desired projection of pins or latches. |

The accepted dimension range is 0.001 to 10,000 mm. Import validates structured values. It does not retrieve PDFs, check product availability or certify the source. An edited CAD design can diverge from the original catalogue and pad or mounting coordinates. Check these separately after editing.

## Sources and reuse

The library contains **9,378 records**. It provides boundary geometry, with each record traceable to its source.

- **27 bearings** use the nominal dimensions of the listed base numbers in [Timken Deep Groove Ball Bearing Catalog](https://www.timken.com/resources/deep-groove-ball-bearing-catalog/), order 10857, May 2022, printed pages 21 and 29.
- **4 stepper motors** use Pololu product drawings and specifications for [1200](https://www.pololu.com/product/1200), [1204](https://www.pololu.com/product/1204), [1205](https://www.pololu.com/product/1205) and [2267](https://www.pololu.com/product/2267). Frame sides use the maximum square dimension on the drawings, lengths and projections are nominal.
- **7,919 electronics and 1,428 connectors** share 2,274 KiCad footprints. The board index associates KiCad symbol values or connector identifiers with source URLs, package names, pad centres and courtyard bounds. The `brand` field identifies the source publisher, supplier or catalogue brand. Some symbols identify a family or package variant. The links, identifiers and package assignments reflect the library snapshot. Check current orderable codes with the manufacturer.

The board-placement index is adapted from [KiCad symbols](https://gitlab.com/kicad/libraries/kicad-symbols/-/tree/9.0.2) and [KiCad footprints](https://gitlab.com/kicad/libraries/kicad-footprints/-/tree/9.0.2), © 2025 KiCad Community. The adapted data remains CC BY-SA 4.0 with the KiCad design exception. Retain the [library licence and exception](../src/operations/part_library/data/LICENSE.md) when redistributing the collection.

To reproduce the bundled index, extract the Debian [kicad-symbols 9.0.2-1](https://deb.debian.org/debian/pool/main/k/kicad-symbols/kicad-symbols_9.0.2-1_all.deb) and [kicad-footprints 9.0.2-1](https://deb.debian.org/debian/pool/main/k/kicad-footprints/kicad-footprints_9.0.2-1_all.deb) archives to the same working directory. Run `python3 src/operations/part_library/data/generate.py PATH/usr/share/kicad` from the repository root. This replaces the generated index. The script selects publisher hosts and direct package assignments, skips ambiguous variants and curved courtyards, and retains labelled pad centres. It needs only Python's standard library.

| Input archive | SHA-256 |
| --- | --- |
| Symbols | `5d6e29aa05d55cb968916ec03ac5fd596eac1e4a9bed9abd86ea3bada5ae3592` |
| Footprints | `d1429685d0f9675e8e5739311d7b479844c305d3925732cff2513d2850555bb4` |
