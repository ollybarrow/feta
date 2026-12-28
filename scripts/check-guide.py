"""Check an exported manual against the source tree without building Feta."""
import argparse
import csv
import hashlib
import json
from pathlib import Path
import re
import sys


def digest(path):
    with path.open("rb") as stream:
        result = hashlib.sha256()
        for block in iter(lambda: stream.read(1024 * 1024), b""):
            result.update(block)
    return result.hexdigest()


def section(source, heading):
    if heading is None:
        return source
    headers = list(re.finditer(rb"^(#{1,6}) (.*)$", source, re.M))
    matches = [h for h in headers if h[2].decode().strip() == heading]
    if len(matches) != 1:
        raise ValueError(f"Expected exactly one written section {heading!r}")
    target = matches[0]
    for h in headers:
        if h.start() > target.start() and len(h[1]) <= len(target[1]):
            return source[target.start():h.start()]
    return source[target.start():]


def compare(expected, current, label):
    for name in sorted(set(expected) | set(current)):
        if name not in expected:
            yield f"New {label} {name}"
        elif name not in current:
            yield f"Missing {label} {name}"
        elif expected[name] != current[name]:
            yield f"Changed {label} {name}"


def inventory(path, plan, saved):
    with path.open(encoding="utf-8-sig", newline="") as stream:
        rows = csv.DictReader(stream)
        item = plan.get("itemColumn") or "item"
        qty = plan.get("quantityColumn") or "quantity"
        current = {}
        for row in rows:
            row = {k.strip(): v.strip() for k, v in row.items() if k and v}
            name = row[item]
            if name in current:
                yield f"Duplicate part {name}"
            current[name] = (int(row[qty]), row.get("detail", ""), row.get("kind") or "part")
    expected = {r["item"]: (r["quantity"], r["detail"], r["kind"]) for r in saved}
    yield from compare(expected, current, "part")


def check(model, spec, folder):
    data = json.loads((folder / "manifest.json").read_bytes())
    if data["version"] != 1:
        raise ValueError("Unsupported guide manifest")
    plan = json.loads(spec.read_bytes())
    parts = spec.parent / plan["parts"]
    source = spec.parent / plan["source"]
    inputs = {"plan": digest(spec), "model": digest(model), "parts": digest(parts)}
    try:
        written = section(source.read_bytes(), plan.get("heading"))
        inputs["instructions"] = hashlib.sha256(written).hexdigest()
    except (OSError, ValueError) as exc:
        yield str(exc)
    if inputs.get("instructions") != data["inputs"]["instructions"]:
        yield ("Compare the pictures with the text before drawing again. "
               "Drawing again only renews the hash.")
    yield from compare(data["inputs"], inputs, "input")
    yield from inventory(parts, plan, data["parts"])
    src = Path(__file__).resolve().parents[1] / "src" / "guide"
    files = {p.relative_to(src).as_posix(): digest(p) for p in src.rglob("*")
             if p.is_file() and p.name != "tests.rs" and p.suffix in {".rs", ".css"}}
    yield from compare(data["generator"], files, "source")
    outputs = {}
    for path in folder.iterdir():
        if path.is_symlink() or not path.is_file():
            yield f"Unexpected output {path.name}"
        elif path.name != "manifest.json":
            outputs[path.name] = digest(path)
    yield from compare(data["outputs"], outputs, "output")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for key in ("model", "plan", "folder"):
        parser.add_argument(key, type=Path)
    args = parser.parse_args()
    try:
        errors = list(check(args.model, args.plan, args.folder))
    except (OSError, ValueError, TypeError, KeyError, csv.Error) as e:
        sys.exit(f"Could not check guide: {e}")
    if errors:
        sys.exit("\n".join(errors))
    print("Guide is current.")
