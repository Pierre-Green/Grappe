// Les modèles 3D du décor : ce qu'on devine d'un fichier, et comment on le pose.
import * as THREE from "three";
import type { Point3, Scenery } from "@/lib/types";

export const FILE_UNITS = [
  { mm: 1, label: "Millimètre" }, { mm: 10, label: "Centimètre" }, { mm: 1000, label: "Mètre" },
  { mm: 25.4, label: "Pouce" }, { mm: 304.8, label: "Pied" },
];

/** L'unité et le haut d'un fichier. Un GLB est en mètres et un 3MF en millimètres ; un OBJ ou un STL
 * ne le dit pas : sa taille le laisse deviner, une scène fait quelques mètres. */
export function guessFrame(extension: string, geometry: THREE.BufferGeometry): Pick<Scenery, "unitMm" | "tiltDeg"> {
  geometry.computeBoundingBox();
  const size = Math.max(...geometry.boundingBox!.getSize(new THREE.Vector3()).toArray());
  const guessed = size >= 2000 ? 1 : size >= 200 ? 10 : 1000;
  return {
    unitMm: extension === "glb" ? 1000 : extension === "3mf" ? 1 : guessed,
    // Le haut d'un GLB est y, celui d'un OBJ presque toujours aussi.
    tiltDeg: extension === "glb" || extension === "obj" ? [90, 0] : [0, 0],
  };
}

const boxes = new WeakMap<THREE.BufferGeometry, { key: string; box: THREE.Box3 }>();
function uprightBox(geometry: THREE.BufferGeometry, tilt: THREE.Matrix4, key: string): THREE.Box3 {
  const known = boxes.get(geometry);
  if (known?.key === key) return known.box;
  const box = new THREE.Box3();
  const [p, from] = [new THREE.Vector3(), geometry.attributes.position];
  for (let i = 0; i < from.count; i++) box.expandByPoint(p.fromBufferAttribute(from, i).applyMatrix4(tilt));
  boxes.set(geometry, { key, box });
  return box;
}

/** Du fichier à la salle, et les dimensions une fois redressé : avant, gauche, haut, m. */
export function placeScenery(geometry: THREE.BufferGeometry, s: Scenery): { matrix: THREE.Matrix4; size: Point3 } {
  const [rx, ry] = s.tiltDeg.map(THREE.MathUtils.degToRad);
  // Un fichier met sa largeur sur x : sans orientation, sa face regarde le public.
  const tilt = new THREE.Matrix4().makeRotationZ(Math.PI / 2)
    .multiply(new THREE.Matrix4().makeRotationY(ry)).multiply(new THREE.Matrix4().makeRotationX(rx));
  const box = uprightBox(geometry, tilt, s.tiltDeg.join());
  const [unit, middle] = [s.unitMm / 1000, box.getCenter(new THREE.Vector3())];
  const matrix = new THREE.Matrix4()
    .makeTranslation(s.x, s.y, s.z)
    .multiply(new THREE.Matrix4().makeRotationZ(THREE.MathUtils.degToRad(s.azimuthDeg)))
    .multiply(new THREE.Matrix4().makeScale(unit, unit, unit))
    .multiply(new THREE.Matrix4().makeTranslation(-middle.x, -middle.y, -box.min.z))
    .multiply(tilt);
  return { matrix, size: box.getSize(new THREE.Vector3()).multiplyScalar(unit).toArray() as Point3 };
}
