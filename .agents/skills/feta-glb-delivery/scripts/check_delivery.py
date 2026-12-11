#!/usr/bin/env python3
"""Inspect a portable GLB and optionally compare it with a standalone viewer."""
import argparse
import base64
import binascii
import hashlib
import json
import struct
import sys
from html.parser import HTMLParser
from pathlib import Path


def glb_document(data):
    if len(data) < 20:
        raise ValueError('Missing GLB header or first chunk')
    magic, version, length = struct.unpack_from('<4sII', data)
    if magic != b'glTF' or version != 2 or length != len(data):
        raise ValueError('Invalid GLB v2 signature, version or declared length')
    chunks = []
    offset = 12
    while offset < length:
        if length - offset < 8:
            raise ValueError('Incomplete chunk header')
        size, kind = struct.unpack_from('<I4s', data, offset)
        start = offset + 8
        offset = start + size
        if size % 4 or offset > length:
            raise ValueError('Misaligned or truncated GLB chunk')
        chunks.append((kind, start, offset))
    kind, start, end = chunks[0]
    if kind != b'JSON' or sum(tag == b'JSON' for tag, _, _ in chunks) != 1:
        raise ValueError('Expected one leading JSON chunk')
    doc = json.loads(data[start:end].decode('utf-8'))
    if not isinstance(doc, dict) or doc.get('asset', {}).get('version') != '2.0':
        raise ValueError('Missing glTF 2.0 asset metadata')
    return doc


class EmbeddedScript(HTMLParser):
    def __init__(self, element_id):
        super().__init__()
        self.element_id = element_id
        self.matches = 0
        self.reading = False
        self.parts = []

    def handle_starttag(self, tag, attrs):
        if tag == 'script' and dict(attrs).get('id') == self.element_id:
            self.reading = True
            self.matches += 1

    def handle_data(self, text):
        if self.reading:
            self.parts.append(text)

    def handle_endtag(self, tag):
        if tag == 'script':
            self.reading = False

    def decode(self, html):
        self.feed(html)
        self.close()
        if self.matches != 1 or not self.parts:
            raise ValueError(f'Expected one populated script with ID {self.element_id!r}')
        return base64.b64decode(''.join(''.join(self.parts).split()), validate=True)


def inspect(model, viewer, script_id):
    data = model.read_bytes()
    doc = glb_document(data)
    external = []
    for group in ('buffers', 'images'):
        for index, resource in enumerate(doc.get(group, [])):
            uri = resource.get('uri')
            if uri is not None and not uri.lower().startswith('data:'):
                external.append({'resource': f'{group}[{index}]', 'uri': uri})
    meshes = doc.get('meshes', [])
    materials = doc.get('materials', [])
    uv_sets = sorted({key for mesh in meshes for primitive in mesh['primitives']
                      for key in primitive['attributes'] if key.startswith('TEXCOORD_')})
    report = {
        'sha256': hashlib.sha256(data).hexdigest(), 'bytes': len(data),
        'meshes': len(meshes), 'materials': len(materials),
        'alpha_modes': sorted({mat.get('alphaMode', 'OPAQUE') for mat in materials}),
        'uv_sets': uv_sets, 'images': len(doc.get('images', [])),
        'required_extensions': doc.get('extensionsRequired', []), 'external_resources': external,
    }
    matches = True
    if viewer:
        embedded = EmbeddedScript(script_id).decode(viewer.read_text(encoding='utf-8'))
        matches = embedded == data
        report['viewer_sha256'] = hashlib.sha256(embedded).hexdigest()
        report['viewer_matches_glb'] = matches
    print(json.dumps(report, indent=2))
    return 0 if not external and matches else 1


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('model', type=Path)
    parser.add_argument('--viewer', type=Path, help='HTML with an embedded base64 GLB')
    parser.add_argument('--script-id', default='model-data', help='embedding element ID')
    args = parser.parse_args()
    try:
        return inspect(args.model, args.viewer, args.script_id)
    except (OSError, ValueError, binascii.Error, TypeError, AttributeError, KeyError) as error:
        print(f'Could not inspect delivery: {error}', file=sys.stderr)
        return 2


if __name__ == '__main__':
    sys.exit(main())
