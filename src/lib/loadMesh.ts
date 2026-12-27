// Lit un modèle 3D : ses formes et leur couleur unie, sans textures ni reflets.
import * as THREE from "three";

export interface MeshPart {
  geometry: THREE.BufferGeometry;
  color: THREE.Color;
}

/** Un fichier sans couleur : une enceinte est noire dans le doute. */
const PLAIN = 0x262626;
/** Un décor, lui, doit se détacher du fond sans attirer l'œil. */
export const SCENERY_COLOR = 0x8a8f98;
/** Un noir absolu ne renvoie aucune lumière : on n'y lirait plus la forme. */
const DARKEST = 0.018;

function colorOf(material: THREE.Material | undefined, plain: number): THREE.Color {
  const own = (material as THREE.MeshStandardMaterial | undefined)?.color;
  const color = own?.isColor ? own.clone() : new THREE.Color(plain);
  return color.setRGB(...(color.toArray().map((c) => Math.max(c, DARKEST)) as [number, number, number]));
}

/** La forme seule, en décimaux : un GLB compact code ses positions en entiers, que
 * la mise à l'échelle arrondirait. */
function floating(from: THREE.BufferGeometry): THREE.BufferGeometry {
  const out = new THREE.BufferGeometry().setIndex(from.index);
  for (const name of ["position", "normal"]) {
    const a = from.attributes[name];
    if (!a) continue;
    const values = new Float32Array(a.count * 3);
    for (let i = 0; i < a.count; i++) values.set([a.getX(i), a.getY(i), a.getZ(i)], i * 3);
    out.setAttribute(name, new THREE.BufferAttribute(values, 3));
  }
  return out;
}

const isMesh = (o: THREE.Object3D): o is THREE.Mesh => (o as THREE.Mesh).isMesh === true;

export async function loadMesh(file: string, bytes: ArrayBuffer, plain = PLAIN): Promise<MeshPart[]> {
  if (file.endsWith(".stl")) {
    const { STLLoader } = await import("three/addons/loaders/STLLoader.js");
    return [{ geometry: new STLLoader().parse(bytes), color: colorOf(undefined, plain) }];
  }
  // Les couleurs d'un OBJ sont dans un autre fichier : il reste uni.
  const bare = file.endsWith(".obj");
  let root: THREE.Object3D;
  if (bare) {
    const { OBJLoader } = await import("three/addons/loaders/OBJLoader.js");
    root = new OBJLoader().parse(new TextDecoder().decode(bytes));
  } else if (file.endsWith(".3mf")) {
    const { ThreeMFLoader } = await import("three/addons/loaders/3MFLoader.js");
    root = new ThreeMFLoader().parse(bytes);
  } else {
    const { GLTFLoader } = await import("three/addons/loaders/GLTFLoader.js");
    root = (await new GLTFLoader().parseAsync(bytes, "")).scene;
  }
  root.updateMatrixWorld(true);
  const parts: MeshPart[] = [];
  root.traverse((o) => {
    if (!isMesh(o)) return;
    const materials = [o.material].flat();
    const whole = floating(o.geometry).applyMatrix4(o.matrixWorld);
    if (!whole.attributes.normal) whole.computeVertexNormals();
    if (materials.length < 2) return void parts.push({ geometry: whole, color: colorOf(bare ? undefined : materials[0], plain) });
    // Un 3MF peut colorer plusieurs groupes d'une même forme.
    for (const { start, count, materialIndex } of o.geometry.groups) {
      const geometry = whole.clone();
      geometry.setDrawRange(start, count);
      parts.push({ geometry, color: colorOf(bare ? undefined : materials[materialIndex ?? 0], plain) });
    }
    whole.dispose();
  });
  if (parts.length === 0) throw new Error("ce fichier ne contient aucune forme");
  return parts;
}
