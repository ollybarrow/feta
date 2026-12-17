"""Build named boundary representations from Feta scenes or feature histories."""

import json
import math
from pathlib import Path
import runpy
import sys

from OCP.BRepAlgoAPI import BRepAlgoAPI_Check
from OCP.BRepBuilderAPI import BRepBuilderAPI_Copy
from OCP.IFSelect import IFSelect_RetDone
from OCP.IGESControl import IGESControl_Writer
from OCP.STEPCAFControl import STEPCAFControl_Writer
from OCP.TCollection import TCollection_ExtendedString
from OCP.TDataStd import TDataStd_Name
from OCP.TDocStd import TDocStd_Document
from OCP.TopAbs import TopAbs_FACE, TopAbs_SOLID
from OCP.XCAFDoc import XCAFDoc_DocumentTool

# Python -I excludes the script directory. Only the private, bundled helper
# package is needed here. Restore the caller's path for direct runpy users.
sys.path.insert(0, str(Path(__file__).resolve().parent))
try:
    from feta_occt.modifiers import apply, boolean, modify
    from feta_occt.solids import box, cylinder, items, measurements, primitive, validate
finally:
    del sys.path[0]


def section_body(solids):
    body, *holes = solids
    for solid in [body, *holes]:
        validate(solid, True)
        if not BRepAlgoAPI_Check(solid).IsValid():
            raise ValueError("section surface intersects itself, check bends and profiles")
    if not holes:
        return body
    result = boolean("subtract", body, *holes)
    # Two bores can cross between otherwise valid sections. A plain topology
    # check can accept their intersecting interior walls after a multi-cut.
    if not BRepAlgoAPI_Check(result).IsValid():
        raise ValueError("invalid bore surfaces, check hole order and clearance")
    return result


def build_features(job):
    """Resolve an ordered history without consuming any earlier shape or tool."""
    profiles = runpy.run_path(str(Path(__file__).with_name("profiles.py")))
    sketches, bodies, stats = {}, {}, {}
    history = []
    seen = set()
    for feature in job["features"]:
        name, kind = feature["id"], feature["op"]
        if name in seen:
            raise ValueError(f"duplicate feature {name!r}")
        seen.add(name)
        row = {"id": name, "op": kind, "status": "built"}
        history.append(row)
        try:
            if feature.get("suppressed"):
                row["status"] = "suppressed"
                if "target" in feature:
                    target = feature["target"]
                    bodies[name], stats[name] = bodies[target], stats[target]
                    row.update(stats[name])
                continue
            if kind == "sketch":
                sketches[name] = (profiles["make_sketch"](feature), feature)
                row["status"] = "sketched"
                continue
            if kind in ("extrude", "revolve"):
                face, sketch = sketches[feature["sketch"]]
                shape = profiles[kind](face, sketch, feature)
            elif kind == "sweep":
                sketch = sketches[feature["sketch"]][1]
                shape = section_body(profiles["sweep"](sketch, feature))
            elif kind == "loft":
                sections = [sketches[key][1] for key in feature["sketches"]]
                shape = section_body(profiles["loft"](sections, feature))
            elif kind == "box":
                shape = box(feature["center_mm"], feature["size_mm"])
            elif kind == "cylinder":
                shape = cylinder(feature["origin_mm"], feature["axis"],
                                 feature["radius_mm"], feature["height_mm"])
            else:
                shape = modify(bodies, feature)
            result = measurements(shape)
            if kind in ("subtract", "hole"):
                before = stats[feature["target"]]["volume_mm3"]
                after = result["volume_mm3"]
                if after >= before or math.isclose(after, before, rel_tol=1e-12):
                    raise ValueError("cut did not remove any material")
            bodies[name], stats[name] = shape, result
            row.update(result)
        except KeyError as exc:
            raise ValueError(f"feature {name!r} ({kind}) references missing {exc}") from exc
        except Exception as exc:
            raise ValueError(f"feature {name!r} ({kind}): {exc}") from exc

    parts = {}
    for name in job["outputs"]:
        if name not in bodies:
            raise ValueError(f"output {name!r} is not an available solid")
        if name in parts:
            raise ValueError(f"duplicate output {name!r}")
        shape = bodies[name]
        # XCAF merges two labels for the very same shape. Preserve both names
        # if the caller outputs a feature alongside its suppressed successor.
        parts[name] = BRepBuilderAPI_Copy(shape).Shape() if shape in parts.values() else shape
    if not parts:
        raise ValueError("feature history needs at least one output")
    return parts, {"features": history, "parts": [{"name": n, **stats[n]} for n in parts]}


def export(parts, path):
    if path.suffix == ".iges":
        writer = IGESControl_Writer("MM", 0)
        for name, shape in parts.items():
            if not writer.AddShape(shape):
                raise ValueError(f"IGES transfer failed for {name!r}")
        if not writer.Write(str(path)):
            raise ValueError("IGES write failed")
        return
    doc = TDocStd_Document(TCollection_ExtendedString("MDTV-XCAF"))
    tool = XCAFDoc_DocumentTool.ShapeTool_s(doc.Main())
    for name, shape in parts.items():
        label = tool.AddShape(shape, False)
        TDataStd_Name.Set_s(label, TCollection_ExtendedString(name, True))
    writer = STEPCAFControl_Writer()
    writer.SetNameMode(True)
    if not writer.Transfer(doc) or writer.Write(str(path)) != IFSelect_RetDone:
        raise ValueError("STEP transfer failed")


def build_scene(job):
    parts = {}
    for part in job["parts"]:
        name = part["name"]
        try:
            parts[name] = validate(primitive(part["shape"]))
        except Exception as exc:
            raise ValueError(f"part {name!r}: {exc}") from exc
    for i, op in enumerate(job["operations"]):
        try:
            apply(parts, op)
        except KeyError as exc:
            raise ValueError(f"operation {i+1} references missing part {exc}") from exc
        except Exception as exc:
            raise ValueError(f"operation {i+1} ({op['op']}): {exc}") from exc
    stats = []
    for name, shape in parts.items():
        stats.append({"name": name, "solids": len(list(items(shape, TopAbs_SOLID))),
                      "faces": len(list(items(shape, TopAbs_FACE)))})
    return parts, stats


def build(source, output):
    job = json.loads(Path(source).read_text(encoding="utf-8"))
    parts, report = build_features(job) if "features" in job else build_scene(job)
    export(parts, Path(output))
    Path("report.json").write_text(json.dumps(report, allow_nan=False), encoding="ascii")


if __name__ == "__main__":
    try:
        build(sys.argv[1], sys.argv[2])
    except Exception as exc:
        sys.exit(f"CAD build failed: {exc}")
