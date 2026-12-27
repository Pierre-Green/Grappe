// Les vignettes 3D : un seul rendu hors écran les dessine l'une après l'autre, et n'en
// garde que l'image. Un navigateur n'accepte qu'une quinzaine de vues 3D à la fois.
import * as THREE from "three";
import type { LightModel } from "@/lib/lightModel";
import { speakerModel } from "@/lib/speakerModel";
import { dispose } from "@/lib/three";
import { FROM, frontLamp, solidGroup } from "./solidMesh";
import type { Pieces, SolidBox } from "./solids";

/** Deux fois la taille affichée : nette sur un écran fin. */
export const SIZE = { width: 56, height: 44 };
const FOV = 30;

let stage: { renderer: THREE.WebGLRenderer; scene: THREE.Scene; camera: THREE.PerspectiveCamera } | null = null;
function open() {
  const renderer = new THREE.WebGLRenderer({ antialias: true, alpha: true });
  renderer.setPixelRatio(2);
  renderer.setSize(SIZE.width, SIZE.height);
  const scene = new THREE.Scene();
  const sun = new THREE.DirectionalLight(0xffffff, 1.6);
  sun.position.set(-30, -40, 60);
  scene.add(new THREE.AmbientLight(0xffffff, 1.6), sun, frontLamp());
  const camera = new THREE.PerspectiveCamera(FOV, SIZE.width / SIZE.height, 0.01, 400);
  camera.up.set(0, 0, 1);
  return { renderer, scene, camera };
}

function draw(boxes: SolidBox[], models: Map<string, LightModel>): string {
  const { renderer, scene, camera } = (stage ??= open());
  const group = solidGroup(boxes, models);
  scene.add(group);
  const sphere = new THREE.Box3().setFromObject(group).getBoundingSphere(new THREE.Sphere());
  // La sphère déborde toujours un peu la pièce : on s'en approche.
  const distance = (0.9 * sphere.radius) / Math.sin(THREE.MathUtils.degToRad(FOV / 2));
  camera.position.copy(FROM).normalize().multiplyScalar(distance).add(sphere.center);
  camera.lookAt(sphere.center);
  renderer.render(scene, camera);
  const image = renderer.domElement.toDataURL();
  scene.remove(group);
  dispose(group);
  return image;
}

const done = new Map<string, string>();
/** Les modèles se lisent l'un après l'autre. */
let queue: Promise<unknown> = Promise.resolve();

/** Rend d'abord les caisses, puis les modèles 3D une fois lus. `key` : tout ce qui change
 * l'image. `wanted` : elle est encore à l'écran ; sinon rien n'est lu, un modèle pèse
 * plusieurs mégaoctets. */
export async function thumbnail(
  key: string, solid: () => Promise<SolidBox[]>, { equipment }: Pieces, wanted: () => boolean, show: (image: string) => void,
): Promise<void> {
  const known = done.get(key);
  if (known) return show(known);
  const boxes = await solid();
  if (boxes.length === 0) return;
  show(draw(boxes, new Map()));
  const ids = new Set(boxes.flatMap((b) => (b.speaker ? [b.speaker.id] : [])));
  const job = queue.then(async () => {
    if (!wanted()) return;
    const models = new Map<string, LightModel>();
    for (const id of ids) {
      const model = await speakerModel(id, equipment);
      if (model) models.set(id, model);
    }
    const image = draw(boxes, models);
    done.set(key, image);
    show(image);
  });
  queue = job.catch(() => {});
  return job;
}
