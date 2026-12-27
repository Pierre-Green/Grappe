// L'aperçu 3D d'une pièce, qu'on fait tourner. Sans Vue.
import * as THREE from "three";
import type { LightModel } from "@/lib/lightModel";
import { cssColor, dispose } from "@/lib/three";
import { Viewport } from "@/lib/Viewport";
import { FROM, frontLamp, solidGroup } from "./solidMesh";
import type { SolidBox } from "./solids";

export class SourceViewer extends Viewport {
  private content = new THREE.Group();
  private shown: [SolidBox[], Map<string, LightModel>] = [[], new Map()];

  constructor(host: HTMLElement) {
    super(host, { from: FROM, near: 0.01, far: 400, minDistance: 0.3, minHalf: 0.1, margin: 1 });
    this.scene.add(this.content, frontLamp());
    this.start();
  }

  destroy() {
    dispose(this.content);
    super.destroy();
  }

  /** `reset` : une autre pièce, à cadrer de nouveau. */
  update(boxes: SolidBox[], models: Map<string, LightModel>, reset: boolean) {
    this.shown = [boxes, models];
    this.rebuild();
    if (reset) this.setView("perspective");
    else this.reframe();
  }

  private rebuild() {
    dispose(this.content);
    this.content.add(solidGroup(...this.shown));
    this.invalidate();
  }

  protected bounds() {
    const box = new THREE.Box3().setFromObject(this.content);
    return box.isEmpty() ? box.setFromCenterAndSize(new THREE.Vector3(), new THREE.Vector3(1, 1, 1)) : box;
  }
  protected applyTheme() {
    this.scene.background = cssColor("--background");
    this.rebuild();
  }
  protected onClick() {}
  protected onHover() {}
}
