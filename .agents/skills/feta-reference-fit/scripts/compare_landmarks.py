#!/usr/bin/env python3
"""Compare calibrated image-space landmark coordinates from two model revisions."""

import argparse
import csv
import json
import math
from collections import defaultdict
from pathlib import Path
from statistics import fmean

FIELDS = ("view", "landmark", "axis", "reference_px", "before_px", "after_px", "px_per_m")


def measure(path):
    rows = []
    groups = defaultdict(list)
    used = set()
    with path.open(encoding="utf-8-sig", newline="") as source:
        reader = csv.DictReader(source)
        missing = set(FIELDS) - set(reader.fieldnames or [])
        if missing:
            raise ValueError("missing columns: " + ", ".join(sorted(missing)))
        for row in reader:
            view, name, axis = (str(row[key] or "").strip() for key in FIELDS[:3])
            label = f"line {reader.line_num}"
            if not view or not name or axis not in ("u", "v"):
                raise ValueError(f"{label}: supply a view, landmark and axis u or v")
            key = (view, name, axis)
            if key in used:
                raise ValueError(f"{label}: duplicate landmark coordinate {key}")
            used.add(key)
            try:
                ref, before, after, scale = (float(row[k]) for k in FIELDS[3:])
            except (TypeError, ValueError) as error:
                raise ValueError(f"{label}: invalid numeric coordinate or scale") from error
            if not all(map(math.isfinite, (ref, before, after, scale))) or scale <= 0:
                raise ValueError(f"{label}: use finite coordinates and a positive px_per_m")
            entry = {"view": view, "landmark": name, "axis": axis}
            for version, value in (("before", before), ("after", after)):
                error = value - ref
                entry[f"{version}_px"] = error
                entry[f"{version}_m"] = error / scale
            rows.append(entry)
            groups[(view, axis)].append(entry)
    if not rows:
        raise ValueError("provide at least one landmark coordinate")
    summaries = []
    for (view, axis), group in groups.items():
        worst = max(group, key=lambda item: abs(item["after_px"]))
        summary = {"view": view, "axis": axis, "count": len(group),
                   "worst_after_landmark": worst["landmark"], "worst_after_px": worst["after_px"]}
        for version in ("before", "after"):
            for unit in ("px", "m"):
                column = f"{version}_{unit}"
                summary[f"mean_abs_{column}"] = fmean(abs(item[column]) for item in group)
        summaries.append(summary)
    return {"landmarks": rows, "summary": summaries}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("csv", type=Path, help="calibrated landmark coordinate measurements")
    args = parser.parse_args()
    try:
        print(json.dumps(measure(args.csv), indent=2, allow_nan=False))
    except (OSError, ValueError) as exc:
        parser.exit(2, f"{exc}\n")
