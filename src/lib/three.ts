// Ce que partagent les vues 3D.

import * as THREE from "three";
import type { MeshPlacement, Point3 } from "@/lib/types";

/** three ne lit pas `oklch()` : on laisse le navigateur convertir. */
export function cssColor(name: string): THREE.Color {
  const value = getComputedStyle(document.documentElement).getPropertyValue(name).trim();
  const canvas = document.createElement("canvas");
  canvas.width = canvas.height = 1;
  const ctx = canvas.getContext("2d", { willReadFrequently: true })!;
  ctx.fillStyle = value;
  ctx.fillRect(0, 0, 1, 1);
  const [r, g, b] = ctx.getImageData(0, 0, 1, 1).data;
  return new THREE.Color().setRGB(r / 255, g / 255, b / 255, THREE.SRGBColorSpace);
}

export function dispose(root: THREE.Object3D) {
  root.traverse((o) => {
    const mesh = o as THREE.Mesh;
    mesh.geometry?.dispose();
    const materials = Array.isArray(mesh.material) ? mesh.material : [mesh.material];
    materials.forEach((m) => {
      // L'échelle de couleurs est partagée : elle se libère à part.
      if (o instanceof THREE.Sprite) o.material.map?.dispose();
      m?.dispose();
    });
  });
  root.clear();
}

/** Du fichier 3D au repère de l'enceinte, en mètres. */
export function placementMatrix({ unitMm, rotationDeg, offsetMm }: MeshPlacement): THREE.Matrix4 {
  // Autour de x, puis y, puis z, axes fixes.
  const [x, y, z] = rotationDeg.map(THREE.MathUtils.degToRad);
  return new THREE.Matrix4().compose(
    new THREE.Vector3(...offsetMm).divideScalar(1000),
    new THREE.Quaternion().setFromEuler(new THREE.Euler(x, y, z, "ZYX")),
    new THREE.Vector3().setScalar(unitMm / 1000),
  );
}

/** Un prisme dont les coins 0-3 et 4-7 sont les deux flancs, à arêtes vives. */
export function prism(corners: Point3[]): THREE.BufferGeometry {
  const indexed = new THREE.BufferGeometry();
  indexed.setAttribute("position", new THREE.Float32BufferAttribute(corners.flat(), 3));
  indexed.setIndex([
    0, 1, 2, 0, 2, 3, 4, 6, 5, 4, 7, 6, 0, 4, 5, 0, 5, 1, 1, 5, 6, 1, 6, 2, 2, 6, 7, 2, 7, 3, 3, 7, 4, 3, 4, 0,
  ]);
  const geometry = indexed.toNonIndexed();
  geometry.computeVertexNormals();
  indexed.dispose();
  return geometry;
}

/** Une étiquette de taille constante à l'écran, posée au-dessus de `at`. */
export function textSprite(text: string, color: THREE.Color, background: THREE.Color, at: THREE.Vector3) {
  const [height, pad] = [44, 14];
  const canvas = document.createElement("canvas");
  const ctx = canvas.getContext("2d")!;
  const font = `600 28px ${getComputedStyle(document.body).fontFamily}`;
  ctx.font = font;
  canvas.width = Math.ceil(ctx.measureText(text).width) + 2 * pad;
  canvas.height = height;
  ctx.fillStyle = background.getStyle();
  ctx.beginPath();
  ctx.roundRect(0, 0, canvas.width, height, 10);
  ctx.fill();
  // Redimensionner un canvas remet son contexte à zéro.
  ctx.font = font;
  ctx.fillStyle = color.getStyle();
  ctx.textBaseline = "middle";
  ctx.fillText(text, pad, height / 2 + 1);
  const map = new THREE.CanvasTexture(canvas);
  map.colorSpace = THREE.SRGBColorSpace;
  const sprite = new THREE.Sprite(
    new THREE.SpriteMaterial({ map, sizeAttenuation: false, depthTest: false }),
  );
  const scale = 0.026;
  sprite.scale.set((scale * canvas.width) / height, scale, 1);
  sprite.center.set(0.5, -0.15);
  sprite.position.copy(at);
  sprite.renderOrder = 4;
  return sprite;
}
