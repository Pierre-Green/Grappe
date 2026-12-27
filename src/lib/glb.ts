// Écrit une forme colorée par sommet en GLB : une matière unie par couleur, sans
// textures. C'est le modèle allégé qu'un projet embarque.
import type * as THREE from "three";

const FLOAT = 5126;
const UINT = 5125;

export function toGlb(geometry: THREE.BufferGeometry): Uint8Array<ArrayBuffer> {
  const position = geometry.attributes.position.array as Float32Array;
  const color = geometry.attributes.color.array as Float32Array;
  const index = geometry.index!.array;

  // Les trois sommets d'un triangle ont la même couleur.
  const groups = new Map<string, number[]>();
  for (let i = 0; i < index.length; i += 3) {
    const key = [0, 1, 2].map((k) => color[index[i] * 3 + k]).join();
    const group = groups.get(key) ?? groups.set(key, []).get(key)!;
    group.push(index[i], index[i + 1], index[i + 2]);
  }
  const faces = new Uint32Array([...groups.values()].flatMap((g) => g));

  const min = [Infinity, Infinity, Infinity];
  const max = [-Infinity, -Infinity, -Infinity];
  position.forEach((v, i) => {
    min[i % 3] = Math.min(min[i % 3], v);
    max[i % 3] = Math.max(max[i % 3], v);
  });
  let start = 0;
  const parts = [...groups].map(([key, group]) => {
    const part = { color: key.split(",").map(Number), byteOffset: start * 4, count: group.length };
    start += group.length;
    return part;
  });
  const json = JSON.stringify({
    asset: { version: "2.0" },
    scene: 0,
    scenes: [{ nodes: [0] }],
    nodes: [{ mesh: 0 }],
    meshes: [{ primitives: parts.map((_, i) => ({ attributes: { POSITION: 0 }, indices: i + 1, material: i })) }],
    materials: parts.map((p) => ({
      doubleSided: true, pbrMetallicRoughness: { baseColorFactor: [...p.color, 1], metallicFactor: 0 },
    })),
    accessors: [
      { bufferView: 0, componentType: FLOAT, count: position.length / 3, type: "VEC3", min, max },
      ...parts.map((p) => ({
        bufferView: 1, byteOffset: p.byteOffset, componentType: UINT, count: p.count, type: "SCALAR",
      })),
    ],
    bufferViews: [
      { buffer: 0, byteOffset: 0, byteLength: position.byteLength, target: 34962 },
      { buffer: 0, byteOffset: position.byteLength, byteLength: faces.byteLength, target: 34963 },
    ],
    buffers: [{ byteLength: position.byteLength + faces.byteLength }],
  });
  const head = new TextEncoder().encode(json.padEnd(Math.ceil(json.length / 4) * 4));
  const body = position.byteLength + faces.byteLength;

  const out = new Uint8Array(28 + head.length + body);
  const view = new DataView(out.buffer);
  [0x46546c67, 2, out.length, head.length, 0x4e4f534a].forEach((v, i) => view.setUint32(i * 4, v, true));
  out.set(head, 20);
  view.setUint32(20 + head.length, body, true);
  view.setUint32(24 + head.length, 0x004e4942, true);
  out.set(new Uint8Array(position.buffer, position.byteOffset, position.byteLength), 28 + head.length);
  out.set(new Uint8Array(faces.buffer), 28 + head.length + position.byteLength);
  return out;
}
