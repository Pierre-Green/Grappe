// Un modèle 3D allégé, calculé en arrière-plan : lire un fichier de CAO prend plus
// d'une seconde.
import * as THREE from "three";
import type { MeshPlacement } from "@/lib/types";
import { toGlb } from "./glb";
import { lightMesh } from "./lightMesh";
import { loadMesh, SCENERY_COLOR, type MeshPart } from "./loadMesh";

export interface LightRequest {
  bytes: ArrayBuffer;
  /** Son fichier dit le format. */
  placement: MeshPlacement;
  /** Un décor : sa maille est une part de sa taille, puisque son unité peut être fausse.
   * `import` allège le fichier d'origine, `embedded` relit celui du projet tel quel. */
  scenery?: "import" | "embedded";
}
/** Maille d'un décor, en part de sa plus grande dimension. */
const SCENERY_CELL = { import: 1 / 4000, embedded: 1e-6 };
/** Au-delà, la maille double : la 3D doit rester fluide. */
const SCENERY_TRIANGLES = 300_000;

function lightScenery(parts: MeshPart[], placement: MeshPlacement, mode: "import" | "embedded") {
  const box = new THREE.Box3();
  for (const { geometry } of parts) box.union(new THREE.Box3().setFromBufferAttribute(geometry.attributes.position as THREE.BufferAttribute));
  const size = Math.max(...box.getSize(new THREE.Vector3()).toArray());
  if (!(size > 0 && Number.isFinite(size))) throw new Error("ce modèle n'a pas de dimensions");
  let cell = size * SCENERY_CELL[mode];
  let geometry = lightMesh(parts, placement, cell);
  while (mode === "import" && geometry.index!.count > 3 * SCENERY_TRIANGLES && cell < size / 100) {
    geometry.dispose();
    geometry = lightMesh(parts, placement, (cell *= 2));
  }
  return geometry;
}
export interface LightModel {
  position: Float32Array;
  color: Float32Array;
  index: Uint32Array;
  /** Le même, en fichier. */
  glb: Uint8Array<ArrayBuffer>;
}

export async function packLight({ bytes, placement, scenery }: LightRequest): Promise<LightModel> {
  const parts = await loadMesh(placement.file, bytes, scenery ? SCENERY_COLOR : undefined);
  const geometry = scenery ? lightScenery(parts, placement, scenery) : lightMesh(parts, placement);
  // Une unité fausse le réduit à un point : la caisse simplifiée vaut mieux.
  if (geometry.index!.count === 0) throw new Error("ce modèle est trop petit pour être montré, vérifie son unité");
  return {
    position: geometry.attributes.position.array as Float32Array,
    color: geometry.attributes.color.array as Float32Array,
    index: new Uint32Array(geometry.index!.array),
    glb: toGlb(geometry),
  };
}

export function lightGeometry({ position, color, index }: LightModel): THREE.BufferGeometry {
  const out = new THREE.BufferGeometry();
  out.setAttribute("position", new THREE.BufferAttribute(position, 3));
  out.setAttribute("color", new THREE.BufferAttribute(color, 3));
  return out.setIndex(new THREE.BufferAttribute(index, 1));
}

type Answer = { id: number; light: LightModel; error?: undefined } | { id: number; error: string };
let worker: Worker | null = null;
let last = 0;
const waiting = new Map<number, (answer: Answer | null) => void>();

function ask(request: LightRequest): Promise<Answer | null> {
  if (!worker) {
    worker = new Worker(new URL("./lightWorker.ts", import.meta.url), { type: "module" });
    worker.onmessage = ({ data }: MessageEvent<Answer>) => {
      waiting.get(data.id)?.(data);
      waiting.delete(data.id);
    };
    // Il n'a pas pu démarrer : tout ce qui attend se fera ici.
    worker.onerror = () => {
      waiting.forEach((answer) => answer(null));
      waiting.clear();
      worker = null;
    };
  }
  const id = ++last;
  return new Promise((resolve) => {
    waiting.set(id, resolve);
    worker!.postMessage({ ...request, id });
  });
}

export async function lightModel(request: LightRequest): Promise<LightModel> {
  // Lire un 3MF demande un analyseur XML, que seule la fenêtre possède.
  const answer = request.placement.file.endsWith(".3mf") ? null : await ask(request);
  // Le même travail ici, quitte à bloquer un instant : lui dira ce qui ne va pas.
  return answer && !answer.error ? (answer as { light: LightModel }).light : packLight(request);
}
