#!/usr/bin/env python3
"""Pack Quaternius' Fox.gltf into the catcursor model.glb.

Usage: python3 convert_fox.py path/to/Fox.gltf

The source colours its five materials with flat factors and has no UVs, while the
loader draws one base colour texture. This bakes the factors into a palette PNG and
gives each primitive UVs into it. A root node scales and centres the fox.
Geometry, skin and animations are copied unchanged.
"""

import base64
import json
import struct
import sys
import zlib
from pathlib import Path

SCALE = 0.1  # keeps every pose of every clip inside the canvas, including spins
CENTRE_Z = 0.26  # source units; moves the middle of the body over the origin
LIFT = 0.08  # metres; moves the low body towards the spin pivot


def srgb(linear):
    if linear <= 0.0031308:
        return round(linear * 12.92 * 255)
    return round((1.055 * linear ** (1 / 2.4) - 0.055) * 255)


def png(colours):
    def chunk(kind, data):
        body = kind + data
        return struct.pack(">I", len(data)) + body + struct.pack(">I", zlib.crc32(body))

    header = struct.pack(">IIBBBBB", len(colours), 1, 8, 2, 0, 0, 0)
    row = b"\0" + bytes(channel for colour in colours for channel in colour)
    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", header)
        + chunk(b"IDAT", zlib.compress(row, 9))
        + chunk(b"IEND", b"")
    )


def main():
    source = Path(sys.argv[1])
    document = json.loads(source.read_text())
    [buffer] = document["buffers"]
    blob = bytearray(base64.b64decode(buffer.pop("uri").split(",", 1)[1]))

    def add_view(data, **extra):
        blob.extend(b"\0" * (-len(blob) % 4))
        document["bufferViews"].append(
            {"buffer": 0, "byteOffset": len(blob), "byteLength": len(data), **extra}
        )
        blob.extend(data)
        return len(document["bufferViews"]) - 1

    materials = document["materials"]
    colours = []
    for material in materials:
        pbr = material["pbrMetallicRoughness"]
        colours.append([srgb(value) for value in pbr["baseColorFactor"][:3]])
        pbr["baseColorFactor"] = [1, 1, 1, 1]
        pbr["baseColorTexture"] = {"index": 0}

    for mesh in document["meshes"]:
        for primitive in mesh["primitives"]:
            count = document["accessors"][primitive["attributes"]["POSITION"]]["count"]
            u = (primitive["material"] + 0.5) / len(materials)
            view = add_view(struct.pack("<2f", u, 0.5) * count, target=34962)
            document["accessors"].append(
                {"bufferView": view, "componentType": 5126, "count": count, "type": "VEC2"}
            )
            primitive["attributes"]["TEXCOORD_0"] = len(document["accessors"]) - 1

    document["images"] = [{"bufferView": add_view(png(colours)), "mimeType": "image/png"}]
    document["textures"] = [{"source": 0}]

    scene = document["scenes"][document.get("scene", 0)]
    document["nodes"].append(
        {
            "name": "FoxRoot",
            "children": scene["nodes"],
            "scale": [SCALE] * 3,
            "translation": [0, LIFT, CENTRE_Z * SCALE],
        }
    )
    scene["nodes"] = [len(document["nodes"]) - 1]

    blob.extend(b"\0" * (-len(blob) % 4))
    buffer["byteLength"] = len(blob)
    text = json.dumps(document, separators=(",", ":")).encode()
    text += b" " * (-len(text) % 4)
    total = 12 + 8 + len(text) + 8 + len(blob)
    Path(__file__).with_name("model.glb").write_bytes(
        struct.pack("<4sII", b"glTF", 2, total)
        + struct.pack("<I4s", len(text), b"JSON")
        + text
        + struct.pack("<I4s", len(blob), b"BIN\0")
        + blob
    )


if __name__ == "__main__":
    main()
