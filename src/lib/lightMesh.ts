// Un modèle d'enceinte allégé pour une scène qui en montre des dizaines.
import * as THREE from "three";
import type { MeshPlacement } from "@/lib/types";
import type { MeshPart } from "@/lib/loadMesh";
import { placementMatrix } from "@/lib/three";

/** Maille de l'allègement, m : invisible dès qu'on voit la grappe entière. */
const CELL_M = 0.012;

/** Une seule forme colorée, en mètres dans le repère de l'enceinte. Les sommets d'une
 * même maille se confondent ; les triangles réduits à rien disparaissent. */
export function lightMesh(parts: MeshPart[], placement: MeshPlacement, cellM = CELL_M): THREE.BufferGeometry {
  const pose = placementMatrix(placement);
  const positions: number[] = [];
  const colors: number[] = [];
  const index: number[] = [];
  const p = new THREE.Vector3();
  for (const { geometry, color } of parts) {
    const from = geometry.attributes.position;
    // Chaque sommet devient le premier vu dans sa maille.
    const cells = new Map<string, number>();
    const merged = new Uint32Array(from.count);
    for (let i = 0; i < from.count; i++) {
      p.fromBufferAttribute(from, i).applyMatrix4(pose);
      const key = `${Math.round(p.x / cellM)},${Math.round(p.y / cellM)},${Math.round(p.z / cellM)}`;
      if (!cells.has(key)) cells.set(key, i);
      merged[i] = cells.get(key)!;
    }
    // Seuls les sommets d'un triangle gardé sont écrits.
    const written = new Map<number, number>();
    const write = (i: number) => {
      let at = written.get(i);
      if (at === undefined) {
        at = positions.length / 3;
        written.set(i, at);
        p.fromBufferAttribute(from, i).applyMatrix4(pose);
        positions.push(p.x, p.y, p.z);
        colors.push(color.r, color.g, color.b);
      }
      return at;
    };
    const seen = new Set<string>();
    const { start, count } = geometry.drawRange;
    const end = Math.min(start + count, geometry.index?.count ?? from.count);
    for (let i = start; i + 2 < end; i += 3) {
      const [a, b, c] = [i, i + 1, i + 2].map((k) => merged[geometry.index ? geometry.index.getX(k) : k]);
      if (a === b || b === c || a === c) continue;
      const key = [a, b, c].sort((x, y) => x - y).join();
      if (seen.has(key)) continue;
      seen.add(key);
      index.push(write(a), write(b), write(c));
    }
  }
  const out = new THREE.BufferGeometry();
  out.setAttribute("position", new THREE.Float32BufferAttribute(positions, 3));
  out.setAttribute("color", new THREE.Float32BufferAttribute(colors, 3));
  out.setIndex(index);
  return out;
}
