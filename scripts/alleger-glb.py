"""Allège un GLB pour le livrer avec le logiciel, qui en montre la forme et les couleurs.

    python3 scripts/alleger-glb.py modele.glb leger.glb [maille en mm, 1 par défaut]

Ne garde qu'une couleur unie par matière, retire textures et noms, regroupe les
sommets plus proches que la maille sans mélanger deux faces d'une arête vive ni deux
couleurs, et code positions et normales en entiers. La CAO écrit ses couleurs en sRGB
dans un champ que glTF veut linéaire : elles sont converties.
Demande numpy. Ne lit que des maillages indexés, sans animation ni compression.
"""
import json
import struct
import sys

import numpy as np

TYPES = {5120: "i1", 5121: "u1", 5122: "<i2", 5123: "<u2", 5125: "<u4", 5126: "<f4"}
SIZES = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4}


def read(path):
    raw = open(path, "rb").read()
    size = struct.unpack("<I", raw[12:16])[0]
    return json.loads(raw[20:20 + size]), raw[28 + size:]


def accessor(doc, blob, index):
    a = doc["accessors"][index]
    view = doc["bufferViews"][a["bufferView"]]
    kind, width = np.dtype(TYPES[a["componentType"]]), SIZES[a["type"]]
    assert view.get("byteStride", kind.itemsize * width) == kind.itemsize * width, "attributs entrelacés"
    start = view.get("byteOffset", 0) + a.get("byteOffset", 0)
    return np.frombuffer(blob, kind, a["count"] * width, start).reshape(-1, width)


def matrix(node):
    if "matrix" in node:
        return np.array(node["matrix"]).reshape(4, 4).T
    x, y, z, w = node.get("rotation", [0, 0, 0, 1])
    m = np.eye(4)
    m[:3, :3] = np.array([
        [1 - 2 * (y * y + z * z), 2 * (x * y - z * w), 2 * (x * z + y * w)],
        [2 * (x * y + z * w), 1 - 2 * (x * x + z * z), 2 * (y * z - x * w)],
        [2 * (x * z - y * w), 2 * (y * z + x * w), 1 - 2 * (x * x + y * y)],
    ]) * np.array(node.get("scale", [1, 1, 1]))
    m[:3, 3] = node.get("translation", [0, 0, 0])
    return m


def colour(doc, primitive):
    """Couleur sRGB, 0 à 255 ; gris sombre pour une matière qui n'est qu'une texture."""
    material = doc["materials"][primitive["material"]] if "material" in primitive else {}
    rgb = material.get("pbrMetallicRoughness", {}).get("baseColorFactor", [0.3, 0.3, 0.3, 1])[:3]
    return [round(255 * c) for c in rgb]


def linear(value):
    c = value / 255
    return c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4


def triangles(doc, blob):
    """Sommets, normales, couleurs et triangles de toute la scène, en mètres."""
    out, first = ([], [], [], []), 0
    todo = [(n, np.eye(4)) for n in doc["scenes"][doc.get("scene", 0)]["nodes"]]
    while todo:
        index, parent = todo.pop()
        node = doc["nodes"][index]
        world = parent @ matrix(node)
        todo += [(c, world) for c in node.get("children", [])]
        for p in doc["meshes"][node["mesh"]]["primitives"] if "mesh" in node else []:
            assert p.get("mode", 4) == 4, "autre chose que des triangles"
            position = accessor(doc, blob, p["attributes"]["POSITION"])
            normal = accessor(doc, blob, p["attributes"]["NORMAL"]) @ np.linalg.inv(world[:3, :3])
            faces = accessor(doc, blob, p["indices"]).reshape(-1, 3).astype(np.int64)
            if np.linalg.det(world[:3, :3]) < 0:
                faces = faces[:, ::-1]
            out[0].append(position @ world[:3, :3].T + world[:3, 3])
            out[1].append(normal / np.maximum(np.linalg.norm(normal, axis=1, keepdims=True), 1e-9))
            out[2].append(np.tile(colour(doc, p), (len(position), 1)))
            out[3].append(faces + first)
            first += len(position)
    return [np.concatenate(v) for v in out]


def main(source, target, cell_mm=1.0):
    position, normal, colours, faces = triangles(*read(source))
    low, high = position.min(0), position.max(0)
    before = len(faces)
    key = np.hstack([np.round(position / (cell_mm / 1000)), np.round(normal * 4), colours]).astype(np.int64)
    _, kept, group = np.unique(key, axis=0, return_index=True, return_inverse=True)
    faces = group.reshape(-1)[faces]
    # Deux sommets au même endroit : le triangle n'a plus de surface.
    cells = key[kept][:, :3][faces]
    flat = (cells[:, 0] == cells[:, 1]).all(1) | (cells[:, 1] == cells[:, 2]).all(1) | (cells[:, 0] == cells[:, 2]).all(1)
    faces = np.unique(faces[~flat], axis=0)
    used, faces = np.unique(faces, return_inverse=True)
    faces, position = faces.reshape(-1, 3).astype("<u4"), position[kept][used]
    normal, colours = normal[kept][used], colours[kept][used]
    # Les triangles d'une même couleur se suivent : une primitive par couleur.
    palette, of = np.unique(colours[faces[:, 0]], axis=0, return_inverse=True)
    of = of.reshape(-1)
    faces = faces[np.argsort(of, kind="stable")]
    counts = 3 * np.bincount(of)
    starts = np.concatenate([[0], np.cumsum(counts)[:-1]])

    scale = (high - low).max() / 65535
    grid = np.zeros((len(position), 4), "<u2")  # le 4e aligne sur 8 octets
    grid[:, :3] = np.round((position - low) / scale)
    shade = np.zeros((len(position), 4), "i1")
    shade[:, :3] = np.round(normal * 127)
    blob = grid.tobytes() + shade.tobytes() + faces.tobytes()
    doc = {
        "asset": {"version": "2.0", "generator": "alleger-glb.py"},
        "extensionsUsed": ["KHR_mesh_quantization"], "extensionsRequired": ["KHR_mesh_quantization"],
        "scene": 0, "scenes": [{"nodes": [0]}],
        "nodes": [{"mesh": 0, "scale": [scale] * 3, "translation": low.tolist()}],
        "meshes": [{"primitives": [
            {"attributes": {"POSITION": 0, "NORMAL": 1}, "indices": 2 + i, "material": i} for i in range(len(palette))
        ]}],
        "materials": [
            {"doubleSided": True, "pbrMetallicRoughness": {"baseColorFactor": [*map(linear, c), 1], "metallicFactor": 0}}
            for c in palette.tolist()
        ],
        "accessors": [
            {"bufferView": 0, "componentType": 5123, "count": len(grid), "type": "VEC3",
             "min": grid[:, :3].min(0).tolist(), "max": grid[:, :3].max(0).tolist()},
            {"bufferView": 1, "componentType": 5120, "normalized": True, "count": len(shade), "type": "VEC3"},
            *({"bufferView": 2, "byteOffset": 4 * int(s), "componentType": 5125, "count": int(n), "type": "SCALAR"}
              for s, n in zip(starts, counts)),
        ],
        "bufferViews": [
            {"buffer": 0, "byteLength": grid.nbytes, "byteStride": 8, "target": 34962},
            {"buffer": 0, "byteOffset": grid.nbytes, "byteLength": shade.nbytes, "byteStride": 4, "target": 34962},
            {"buffer": 0, "byteOffset": grid.nbytes + shade.nbytes, "byteLength": faces.nbytes, "target": 34963},
        ],
        "buffers": [{"byteLength": len(blob)}],
    }
    head = json.dumps(doc).encode()
    head += b" " * (-len(head) % 4)
    with open(target, "wb") as f:
        f.write(struct.pack("<4sII", b"glTF", 2, 28 + len(head) + len(blob)))
        f.write(struct.pack("<I4s", len(head), b"JSON") + head)
        f.write(struct.pack("<I4s", len(blob), b"BIN\0") + blob)
    print(f"{before} triangles, puis {len(faces)} en {len(palette)} couleurs ; {(28 + len(head) + len(blob)) / 1e6:.1f} Mo")


if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2], *map(float, sys.argv[3:]))
