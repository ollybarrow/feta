"""Build an offline HTML reference from a local Feta executable. Python 3.9+."""
import argparse
from base64 import b64encode
import json
import os
from pathlib import Path
import subprocess


def fetch(feta):
    messages = [
        {"id": 1, "method": "initialize", "params": {
            "protocolVersion": "2025-11-25", "capabilities": {},
            "clientInfo": {"name": "offline-reference", "version": "1"},
        }},
        {"method": "notifications/initialized"},
        {"id": 2, "method": "tools/list"},
        {"id": 3, "method": "tools/call", "params": {
            "name": "discover_tools", "arguments": {},
        }},
    ]
    data = "".join(json.dumps(dict(m, jsonrpc="2.0")) + "\n" for m in messages)
    replies = subprocess.check_output(
        [feta.resolve(), "mcp"], input=data, text=True,
        env=dict(os.environ, FETA_UPDATE_CHECK="0"),
    )
    _, listing, discovery = [json.loads(line)["result"] for line in replies.splitlines()]
    groups = discovery["structuredContent"]["groups"]
    index = {name: group for group, names in groups.items() for name in names}
    return sorted((dict(t, group=index[t["name"]]) for t in listing["tools"]),
                  key=lambda t: t["name"])


def render(tools, thumbnails=None):
    if thumbnails:
        for image in thumbnails.glob("*.png"):
            tool = next((t for t in tools if t["name"] == image.stem), None)
            if tool:
                tool["thumbnail"] = b64encode(image.read_bytes()).decode("ascii")
    # Keep input text inside the JSON literal, including a possible closing script tag.
    data = json.dumps(tools, separators=(",", ":")).replace("<", "\\u003c")
    template = Path(__file__).with_name("catalogue.html.in").read_text(encoding="utf-8")
    return template.replace("__TOOLS__", data)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("feta", type=Path)
    parser.add_argument("output", type=Path, help="New HTML file")
    parser.add_argument("--thumbnails", type=Path, help="Optional folder of TOOL_NAME.png files")
    args = parser.parse_args()
    items = fetch(args.feta)
    html = render(items, args.thumbnails)
    with args.output.open("x", encoding="utf-8") as dest:
        dest.write(html)
    print(f"Wrote {len(items)} tools to {args.output}")
