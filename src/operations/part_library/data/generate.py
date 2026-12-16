"""Build the bundled board-placement index from KiCad 9.0.2 libraries, offline.

Run with the extracted usr/share/kicad directory as the sole argument.
This parser only targets the exact release and formatting documented in
docs/part-library.md. It does not interpret untrusted user input.
"""
import gzip
import json
from pathlib import Path
import re
import sys
from urllib.parse import urlsplit

ROOT = Path(sys.argv[1])
OUTPUT = Path(__file__).with_name("kicad.json.gz")

# Identify datasheet publishers from source hosts. A catalog publisher can
# differ from the current manufacturer, e.g. after a merger.
PUBLISHERS = {
    "analog.com": "Analog Devices",
    "bourns.com": "Bourns",
    "diodes.com": "Diodes Incorporated",
    "infineon.com": "Infineon",
    "maximintegrated.com": "Maxim Integrated",
    "microchip.com": "Microchip",
    "murata.com": "Murata",
    "neutrik.com": "Neutrik",
    "nexperia.com": "Nexperia",
    "nxp.com": "NXP",
    "onsemi.com": "onsemi",
    "raspberrypi.com": "Raspberry Pi",
    "renesas.com": "Renesas",
    "rohm.com": "ROHM",
    "silabs.com": "Silicon Labs",
    "st.com": "STMicroelectronics",
    "ti.com": "Texas Instruments",
    "tracopower.com": "Traco Power",
    "vishay.com": "Vishay",
    "xppower.com": "XP Power",
}


def records():
    for source in sorted((ROOT / "symbols").glob("*.kicad_sym")):
        for entry in source.read_text(encoding="utf8").split('\n\t(symbol "')[1:]:
            name = entry.split('"')[0]
            props = dict(re.findall(r'^\t\t\(property "(\w+)" "([^"]*)"', entry, re.M))
            footprint = props.get("Footprint", "")
            url = props.get("Datasheet", "")
            if not (props.get("Value") == name and ":" in footprint and
                    re.fullmatch(r"[A-Za-z0-9.-]+", name) and "x" not in name and
                    re.search(r"\d", name) and re.fullmatch(r"https?://[^\s<>]+", url)):
                continue
            domain = ".".join(urlsplit(url).netloc.lower().split(".")[-2:])
            if domain in PUBLISHERS:
                yield (source.stem, name, PUBLISHERS[domain], url, footprint)

    # Populate exact JST and Molex references from their footprint descriptions
    # where both the filename and the description carry the identifier.
    for brand in ["JST", "Molex"]:
        folder = ROOT / "footprints" / f"Connector_{brand}.pretty"
        for f in sorted(folder.glob("*.kicad_mod")):
            if f.stem.endswith(("_ThermalVias", "_PnP")):
                continue
            descr = re.search(r'^\t\(descr "([^"]+)"', f.read_text(encoding="utf8"), re.M)
            if not descr:
                continue
            words = f.stem.split("_")
            for word in words[1:]:
                if (not re.fullmatch(r"[A-Z0-9.-]{5,}", word) or word not in descr[1] or
                        word == "KK-254" or
                        "-" not in word or not re.search(r"\d", word) or "XX" in word):
                    continue
                url = re.search(r'https?://[^\s()<>]+', descr[1])
                if url and urlsplit(url[0]).netloc in (
                        "www.molex.com", "www.jst-mfg.com", "www.jst.com"):
                    yield ("", word, brand, url[0].rstrip(",."), f"{folder.stem}:{f.stem}")
                    break


def geometry(footprint):
    lib, name = footprint.split(":")
    path = ROOT / "footprints" / f"{lib}.pretty" / f"{name}.kicad_mod"
    if not path.is_file():
        return None
    text = path.read_text(encoding="utf8")
    # Exclude courtyards with curved edges or other primitives instead of
    # guessing bounds from arc endpoints. Keep coordinates relative to origin.
    points = []
    pads = []
    for block in text.split("\n\t(")[1:]:
        if '(layer "F.CrtYd")' in block:
            if not block.startswith(("fp_line", "fp_rect")):
                return None
            for key in ("start", "end"):
                point = re.search(r"\(" + key + r" ([-.0-9]+) ([-.0-9]+)\)", block)
                if not point:
                    return None
                points.append(tuple(map(float, point.groups())))
        if block.startswith("pad "):
            label = re.match(r'pad "([^"]+)"', block)
            if label:
                position = re.search(r"\(at ([-.0-9]+) ([-.0-9]+)", block)
                if not position:
                    return None
                pads.append([label[1], float(position[1]), float(position[2])])
    if not points or not 1 <= len(pads) <= 512:
        return None
    x, z = zip(*points)
    if not all(0.01 <= max(a) - min(a) <= 500 for a in (x, z)):
        return None
    return [[min(x), min(z), max(x), max(z)], pads]


if __name__ == "__main__":
    entries = sorted(records())
    layouts = {k: geometry(k) for k in sorted({r[-1] for r in entries})}
    layouts = {k: v for k, v in layouts.items() if v}
    entries = [r for r in entries if r[-1] in layouts]
    assert len({r[1].upper() for r in entries}) == len(entries)
    text = json.dumps([entries, layouts], separators=(",", ":"))
    OUTPUT.write_bytes(gzip.compress(text.encode(), compresslevel=9, mtime=0))
    print(len(entries), "records and", len(layouts), "footprints")
