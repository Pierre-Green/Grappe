// Dessine une forme 3D : le modèle de chaque enceinte, ou sa caisse simplifiée.
import * as THREE from "three";
import { lightGeometry, type LightModel } from "@/lib/lightModel";
import { cssColor, prism } from "@/lib/three";
import type { SolidBox, Tone } from "./solids";

const COLOR: Record<Tone, string> = { box: "--muted-foreground", sub: "--zone-lift", bumper: "--zone-orientation" };
/** D'où l'on regarde une pièce : sa face avant, un peu de côté. */
export const FROM = new THREE.Vector3(0.72, 0.6, 0.4);

/** Un noir s'éclaircit : en petit et sur fond sombre, on n'en verrait pas la forme. */
const DARKEST = 0.065;
const lifted = (model: LightModel): LightModel => ({ ...model, color: model.color.map((c) => DARKEST + (1 - DARKEST) * c) });

/** Tout ce qu'il contient lui appartient : `dispose` le libère. */
export function solidGroup(boxes: SolidBox[], models: Map<string, LightModel>): THREE.Group {
  const group = new THREE.Group();
  for (const { corners, tone, speaker } of boxes) {
    const model = speaker && models.get(speaker.id);
    if (model) {
      const material = new THREE.MeshLambertMaterial({ vertexColors: true, flatShading: true, side: THREE.DoubleSide });
      const mesh = new THREE.Mesh(lightGeometry(lifted(model)), material);
      mesh.position.set(...speaker.at);
      // Vers l'arrière et le haut dans la statique : autour de y, dans le même sens.
      mesh.rotation.y = speaker.tiltRad;
      group.add(mesh);
      continue;
    }
    const geometry = prism(corners);
    const material = new THREE.MeshLambertMaterial({ color: cssColor(COLOR[tone]), side: THREE.DoubleSide });
    const edges = new THREE.LineBasicMaterial({ color: cssColor("--background") });
    group.add(new THREE.Mesh(geometry, material), new THREE.LineSegments(new THREE.EdgesGeometry(geometry), edges));
  }
  return group;
}

/** Une enceinte noire vue de face : le soleil des vues 3D l'éclaire de dos. */
export function frontLamp() {
  const lamp = new THREE.DirectionalLight(0xffffff, 3);
  lamp.position.set(40, 25, 30);
  return lamp;
}
