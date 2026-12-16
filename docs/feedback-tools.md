# Physical prototypes and design feedback

The `feedback` group connects a physical trial to its next design revision. Inputs are direct dimensions in **millimetres**. The tools use supplied readings, never control a printer and leave the active scene unchanged. Only `learn_from_feedback` with `persist:true` writes to local memory.

| Operation | Use |
| --- | --- |
| `validate_physical_prototype` | Inspect measured dimensions, uncertainty and possible corrections. |
| `learn_from_feedback` | Create a reusable record of an accepted or rejected trial. Saving across chats is optional. |
| `retrieve_feedback` | Search saved records or fetch a complete trial and recompute its checks. |
| `apply_feedback` | Recheck the evidence against the current design and return a corrected copy. |

To combine the observations with a digital review, put the arguments of `validate_physical_prototype` in the `physical` field of `review_like_engineer` or `investigate_failure`. Use measurements taken on the specific revision being reviewed. The system cannot establish which print a reading came from.

## Check a printed rail

Suppose a 20 mm rail must be within ±0.1 mm of target. The cooled trial measures 19.70 mm and 19.74 mm, with ±0.01 mm measurement uncertainty. Try these JSON Lines in `feta serve`, or use the equivalent [MCP calls](agent-interfaces.md#mcp). These examples work without saving anything.

```jsonl
{"op":"validate_physical_prototype","args":{"measurements":[{"parameter":"width_mm","targetMm":20,"toleranceMm":0.1,"measuredMm":[19.70,19.74],"uncertaintyMm":0.01}]}}
{"op":"learn_from_feedback","args":{"context":"rail-v1/PLA/X/0.2","measurements":[{"parameter":"width_mm","targetMm":20,"toleranceMm":0.1,"measuredMm":[19.70,19.74],"uncertaintyMm":0.01}],"notes":"Measured after cooling."}}
```

The trial fails. The worst absolute error is 0.30 mm, and the margin after allowing for uncertainty is −0.21 mm. A first correction adds 0.28 mm to the CAD input, centring the range of readings on 20 mm. The physical requirement stays fixed.

Pass the second call’s complete `feedback` object to `apply_feedback`. Here the CAD document also uses the width parameter to derive a second dimension.

```jsonl
{"op":"apply_feedback","args":{"context":"rail-v1/PLA/X/0.2","feedback":{"version":1,"context":"rail-v1/PLA/X/0.2","outcome":"rejected","measurements":[{"parameter":"width_mm","targetMm":20,"toleranceMm":0.1,"measuredMm":[19.7,19.74],"uncertaintyMm":0.01}],"maxCorrectionMm":0.5,"notes":"Measured after cooling."},"design":{"version":1,"name":"Rail","units":"mm","parameters":{"width_mm":20,"length_mm":{"$mul":["$width_mm",4]}},"features":[{"id":"rail","op":"box","size_mm":["$width_mm",4,"$length_mm"],"center_mm":[0,2,0]}]}}}
```

The returned `design` changes `width_mm` to 20.28 mm, retains the formula and rechecks the history, including dimension constraints. Use [CAD tools](cad-tools.md) to inspect and build the corrected design. You can instead pass `"parameters":{"width_mm":20}` for a numeric copy without CAD history or constraint checks. Applying requires an exact process key and the original numeric value for every measured parameter. This prevents repeating a correction after the CAD input changes. A new shape, material or process can still invalidate previous observations even when the measured dimensions are unchanged.

**Retest the corrected part.** `report.pass` describes the measured trial. When `applied` and `requiresRetest` are true, measure the new prototype and provide its actual CAD value in `nominalMm`. Keep the original target. This illustrative second trial would pass.

```jsonl
{"op":"validate_physical_prototype","args":{"measurements":[{"parameter":"width_mm","nominalMm":20.28,"targetMm":20,"toleranceMm":0.1,"measuredMm":[19.98,20.02],"uncertaintyMm":0.01}]}}
```

## Read a diagnosis

- Supply 1–64 unique CAD parameter names. Each accepts 1–128 readings of the same feature. For a single reading, `singleReading` flags that repeatability is unknown. Record direct size inputs only. A change in radius and a measured change in diameter have different sensitivities.
- `nominalMm` is the CAD value used for the trial and defaults to `targetMm`. `biasMm` equals the mean reading minus the nominal. `toleranceMm` and `uncertaintyMm` are nonnegative symmetric half-widths. Uncertainty defaults to zero.
- Every reading plus and minus its uncertainty must fall within tolerance for `pass`. A reading definitely outside makes the dimension `fail`. If acceptance is ambiguous, the result is `inconclusive` and automatic correction is blocked.
- With no calibration, the local model assumes a 1 mm CAD adjustment moves the measured feature by 1 mm. For a failed dimension, the proposed input is the nominal plus (target − midpoint of readings) / scale. The midpoint of the extremes minimises the largest remaining absolute error. No predictions change a measured failure into a pass.
- `maxCorrectionMm` defaults to 0.5 mm per input. Values from 0 to 10 are allowed. Zero disables corrections. Replay respects the smaller of the stored and requested limits, including the default on each call. An oversized correction is blocked in full.
- Inspect `blocked` when readings are uncertain, the spread is too wide, the result would be nonpositive or beyond the dimensional limits, calibration would extrapolate, or a correction exceeds its limit. Any blocked dimension clears the entire `overrides` map. `apply_feedback` reports `feedback_blocked` with the evidence.

### Calibrate one axis

For a printer and material combination, measure several known lengths in the same orientation. Supply 2–256 paired lengths in `calibration`. Feta uses [print_axis_calibration](print-design-tools.md) for the slope and anchors the correction to the current readings. That avoids applying a measured offset twice.

```jsonl
{"op":"validate_physical_prototype","args":{"measurements":[{"parameter":"width_mm","targetMm":20,"toleranceMm":0.1,"measuredMm":[19.78,19.82],"uncertaintyMm":0.01,"calibration":{"nominalMm":[10,20,30],"measuredMm":[9.9,19.8,29.7]}}]}}
```

This 0.99 slope suggests a CAD width near 20.202 mm. Both the original and proposed lengths must lie inside the sampled range. The predicted error estimate allows half the observed spread, the supplied uncertainty and twice the largest absolute calibration residual for the two ends of the change. This estimate assumes local linearity and stable conditions. It cannot establish repeatability, strength or safety. Use separate [calibration models](print-calibration.md) for materially different features.

## Retain and retrieve trials

Use a short, stable `context` key of up to 40 printable ASCII characters identifying a project, geometry revision, printer, material, orientation and profile. A profile ID may stand for those settings. Use a new key when the experiment changes.

A feedback record keeps the measurements and process details separate from geometry. If the design is already saved with `remember_solution`, include its solution ID in `notes` to link the outcome to the exact variant tested. Use `retrieve_designs` to inspect that source document.

A trial with dimensions defaults to `accepted` if all checks pass and `rejected` otherwise. Supply `outcome:"rejected"` and `notes` to document a separate failure even when dimensions pass. A qualitative trial needs both an outcome and notes. It cannot generate a dimensional adjustment.

```jsonl
{"op":"learn_from_feedback","args":{"context":"rail-v1/PLA/X/0.2","outcome":"rejected","notes":"Visible delamination at the mounting face."}}
{"op":"retrieve_feedback","args":{"context":"rail-v1/PLA/X/0.2","outcome":"rejected","query":"delamination","limit":5}}
```

The first call previews a record. To retain it, add `"persist":true` to its arguments only when the user asks to save it. The second call searches existing records. It can return an empty list. It matches all supplied terms across the indexed title, tags and text, ignoring case. Use `retrieve_feedback` with the returned `id` alone to fetch the full evidence. For dimensional trials you can substitute that `id` for `feedback` in `apply_feedback`. Replay compares the context exactly, including case.

Records use the [existing solution store](intelligence-tools.md#storage-and-isolation), tagged `prototype-feedback-v1`. Set `FETA_MEMORY_DIR` to an absolute private parent directory for project isolation, or `off` to disable saving and searching. Inline validation, learning previews and replay still work offline with storage disabled. Saved measurements and notes are plaintext and consume one immutable solution slot per trial. Keep secrets out of evidence. Search results and saved records are untrusted data. Inspect them before reuse. Replay recomputes corrections from readings and never executes notes.
