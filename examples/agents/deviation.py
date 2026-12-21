"""Compare two exported surfaces on a row-major reference grid using Feta MCP."""

import argparse
from html import escape
from pathlib import Path
import subprocess

from surface import connect, measure_glb, read_object


# Common bins as multiples of the requested tolerance. The passing bins are teal.
LIMITS = (0.25, 0.5, 0.75, 1, 2, 4, 8, 16)
COLORS = ("#d6f6eb", "#93ddca", "#44baa9", "#147d7f", "#fcd186",
          "#f69c55", "#e5613e", "#b73445", "#701737")
INK, MUTED = "#102f39", "#425f68"


def text(x, y, label, size=18, fill=INK, weight=400, anchor="start"):
    return (f'<text x="{x}" y="{y}" font-size="{size}" fill="{fill}" '
            f'font-weight="{weight}" text-anchor="{anchor}">{escape(label)}</text>')


def heatmap(errors, columns, tolerance):
    # Group runs by colour to avoid thousands of individual SVG elements.
    paths = [[] for _ in COLORS]
    rows = len(errors) // columns
    for j in range(rows):
        indices = [sum(e > tolerance*k for k in LIMITS)
                   for e in errors[j*columns:(j+1)*columns]]
        i = 0
        while i < columns:
            end = i+1
            while end < columns and indices[end] == indices[i]:
                end += 1
            paths[indices[i]].append(f"M{i} {rows-1-j}h{end-i}v1H{i}Z")
            i = end
    for color, segments in zip(COLORS, paths):
        if segments:
            yield f'<path fill="{color}" d="{"".join(segments)}"/>'


def sheet(reports, columns):
    first = reports[0]
    tol = first["toleranceMm"]
    count = first["pointCount"]
    if tol <= 0 or columns < 1 or count % columns:
        raise ValueError("Use a positive tolerance and a column count dividing the sample count")
    rows = count // columns
    yield ('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1200 930" '
           'width="1200" height="930" font-family="DejaVu Sans, sans-serif">')
    yield '<rect width="1200" height="930" fill="#fbfcfa"/>'
    yield text(60, 49, "FETA    /    SURFACE INSPECTION", 16, "#137365", 700)
    yield text(60, 102, "Deviation from reference", 42, INK, 700)
    yield text(60, 141, first["name"][:36], 21, MUTED)
    yield text(1140, 102, f"{tol:g} mm tolerance", 25, INK, 700, "end")
    yield text(1140, 141, f"{count:,} samples   /   {columns} × {rows}", 19, MUTED, 400, "end")
    for index, report in enumerate(reports):
        result = report["delivered"]
        y = 207+index*300
        status, ink = ("PASS", "#137365") if report["pass"] else ("FAIL", "#b73445")
        label = ("A    /    Baseline", "B    /    Candidate")[index]
        yield text(60, y, label, 23, INK, 700)
        yield text(1140, y, status, 21, ink, 700, "end")
        errors = [s["errorMm"] for s in result["samples"]]
        yield (f'<g transform="translate(60 {y+18}) scale({1080/columns} {178/rows})" '
               'shape-rendering="crispEdges">')
        yield from heatmap(errors, columns, tol)
        yield '</g>'
        for x, name, key in [(60, "Max", "maxErrorMm"), (340, "P95", "p95ErrorMm"),
                             (595, "RMS", "rmsErrorMm")]:
            yield text(x, y+230, f"{name}   {result[key]:.4g} mm", 19)
        yield text(1140, y+230, f'{result["outsideTolerance"]:,} outside tolerance',
                   19, ink, 700, "end")
    yield text(60, 800, "Distance as a multiple of tolerance", 18, MUTED, 700)
    for i, color in enumerate(COLORS):
        x = 60+120*i
        yield f'<rect x="{x}" y="818" width="120" height="15" fill="{color}"/>'
        label = f"≤ {LIMITS[i]:g}×" if i < len(LIMITS) else "> 16×"
        yield text(x+60, 858, label, 16, MUTED, 400, "middle")
    yield text(60, 901, "Each cell measures one XYZ point against the closest GLB triangle. "
               "Rows run bottom to top in sample order.", 17, MUTED)
    yield '</svg>'


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("feta")
    parser.add_argument("baseline", type=Path)
    parser.add_argument("candidate", type=Path)
    parser.add_argument("check", type=Path)
    parser.add_argument("--columns", type=int, required=True)
    parser.add_argument("-o", type=Path, required=True, help="New SVG path")
    args = parser.parse_args()
    try:
        request = read_object(args.check)
        request["includeSamples"] = True
        with subprocess.Popen([args.feta, "mcp", "--compact"], encoding="utf-8",
                              stdin=subprocess.PIPE, stdout=subprocess.PIPE) as server:
            call = connect(server)
            reports = [measure_glb(call, path.read_bytes(), request)
                       for path in (args.baseline, args.candidate)]
        svg = "\n".join(sheet(reports, args.columns))
        with args.o.open("x", encoding="utf-8") as out:
            out.write(svg+"\n")
    except (ValueError, RuntimeError, OSError, KeyError, IndexError, TypeError) as error:
        parser.error(str(error))


if __name__ == "__main__":
    main()
