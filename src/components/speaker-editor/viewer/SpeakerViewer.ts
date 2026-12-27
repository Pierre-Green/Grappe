// Rendu 3D d'une enceinte, sans Vue : la géométrie vient de Rust, en mm ; elle est
// dessinée en mètres, dans le même repère.

import * as THREE from "three";
import { cssColor, dispose, placementMatrix, prism, textSprite } from "@/lib/three";
import type { Directivity, MeshPlacement, MicAngles, Point3, SpeakerView, Symmetry } from "@/lib/types";
import { Viewport } from "@/lib/Viewport";
import { micAngles, micDirection, placeText, RIGGING_ROLES } from "../labels";
import type { Loaded } from "../useAcoustics";
import type { Selection } from "../useSpeakerDocument";
import type { MeshPart } from "@/lib/loadMesh";

export type Pick = Exclude<Selection, { kind: "sheet" }> | { kind: "position"; index: number };

export interface ViewerState {
  view: SpeakerView;
  mesh: MeshPlacement | null;
  parts: MeshPart[];
  layers: {
    body: boolean; mesh: boolean; centreOfGravity: boolean; rigging: boolean;
    origins: boolean; wavefront: boolean; microphones: boolean; balloon: boolean;
  };
  selection: Selection;
  /** `originId` nul : le ballon de la prédiction, au centre de la face avant. */
  measured: { loaded: Loaded; originId: string | null; symmetry: Symmetry; position: number } | null;
  /** Les positions de l'assistant de mesure ; elles remplacent celles du relevé. */
  placing: Placing | null;
}
export interface Placing {
  originId: string;
  mics: MicAngles[];
  done: boolean[];
  selected: number;
  /** On peut les attraper et les tourner autour de l'origine. */
  movable: boolean;
}
export interface Hover {
  text: string;
  clientX: number;
  clientY: number;
}

/** Repère cliquable : la cible n'est pas sa taille à l'écran mais 10 px autour. */
interface Marker {
  at: THREE.Vector3;
  text: string;
  pick: Pick | null;
}
const PICK_PX = 10;
/** Fronts d'onde dessinés devant la bouche d'un guide, m. */
const WAVEFRONTS_M = [0.12, 0.27, 0.42];
/** Du plus fort au centre du ballon, dB. */
export const BALLOON_RANGE_DB = 36;
export const BALLOON_STEP_DB = 6;

const vector = (p: Point3) => new THREE.Vector3(...p).divideScalar(1000);
/** Ce que chaque symétrie recopie : gauche/droite, haut/bas. */
const COPIES: Record<Symmetry, [number, number][]> = {
  none: [[1, 1]],
  leftRight: [[1, 1], [-1, 1]],
  topBottom: [[1, 1], [1, -1]],
  quarter: [[1, 1], [-1, 1], [1, -1], [-1, -1]],
};

export class SpeakerViewer extends Viewport {
  private ground = new THREE.Group();
  private content = new THREE.Group();
  private model = new THREE.Group();
  private balloon = new THREE.Group();
  private surface: THREE.BufferGeometry | null = null;
  private balloonOf: { loaded: Loaded; key: string } | null = null;
  /** Le guide d'où part le ballon de la prédiction. Nul : il part d'un point. */
  private front: Front | null = null;
  private markers: Marker[] = [];
  private state: ViewerState | null = null;
  private band = 0;
  /** Micro en train d'être tourné. */
  private grabbed: number | null = null;

  constructor(
    host: HTMLElement,
    private events: { pick: (p: Pick | null) => void; hover: (h: Hover | null) => void; place: (index: number, mic: MicAngles) => void },
  ) {
    super(host, {
      from: new THREE.Vector3(0.72, 0.6, 0.4), near: 0.01, far: 400, minDistance: 0.5, minHalf: 0.2, margin: 1.15,
    });
    this.scene.add(this.ground, this.content, this.model, this.balloon);
    // Une enceinte noire dont on regarde la face : le soleil du socle l'éclaire de dos.
    const lamp = new THREE.DirectionalLight(0xffffff, 3);
    lamp.position.set(40, 25, 30);
    this.scene.add(lamp);
    // En capture : il faut arrêter la caméra avant qu'elle ne prenne le geste.
    const { signal } = this.listeners;
    host.addEventListener("pointerdown", this.onGrab, { signal, capture: true });
    window.addEventListener("pointermove", this.onDrag, { signal });
    window.addEventListener("pointerup", this.onDrop, { signal });
    window.addEventListener("pointercancel", this.onDrop, { signal });
    this.start();
  }

  destroy() {
    // Les formes du modèle appartiennent à qui les a chargées.
    [this.ground, this.content, this.balloon].forEach(dispose);
    super.destroy();
  }

  update(state: ViewerState) {
    this.state = state;
    this.rebuild();
  }

  protected busy() {
    return this.grabbed !== null;
  }

  private onGrab = (e: PointerEvent) => {
    if (e.button !== 0 || e.ctrlKey || !this.state?.placing?.movable) return;
    const under = this.under(e)?.pick;
    if (under?.kind !== "position") return;
    this.grabbed = under.index;
    this.orbit.enabled = false;
    this.events.hover(null);
    this.events.pick(under);
  };

  /** Le micro reste à sa distance : il glisse sur une sphère, au degré près. */
  private onDrag = (e: PointerEvent) => {
    const placing = this.state?.placing;
    const origin = placing && this.frameOf(placing.originId);
    if (this.grabbed === null || !origin || !placing.mics[this.grabbed]) return;
    const { distanceM } = placing.mics[this.grabbed];
    this.pick(e, []);
    const { ray } = this.raycaster;
    const sphere = new THREE.Sphere(origin.at, distanceM);
    // À côté de la sphère, le micro suit son bord.
    const hit = ray.intersectSphere(sphere, new THREE.Vector3()) ?? ray.closestPointToPoint(origin.at, new THREE.Vector3());
    const local = hit.sub(origin.at).applyMatrix4(origin.basis.clone().transpose());
    const { horizontalDeg, verticalDeg } = micAngles(local.toArray() as Point3);
    // Sans le +0, −0 s'écrirait dans le champ.
    const round = (v: number) => Math.round(v) + 0;
    this.events.place(this.grabbed, { horizontalDeg: round(horizontalDeg), verticalDeg: round(verticalDeg), distanceM });
  };

  private onDrop = () => {
    if (this.grabbed === null) return;
    this.orbit.enabled = true;
    // Le relâcher du socle passe après : il ne doit pas y voir un clic.
    setTimeout(() => (this.grabbed = null));
  };

  /** Change de fréquence : seuls rayons et couleurs du ballon bougent. */
  setBand(band: number) {
    this.band = band;
    this.shapeBalloon();
    this.invalidate();
  }

  /** Encombrement du modèle importé dans le repère de l'enceinte, mm. */
  modelBox(): { size: Point3; center: Point3 } | null {
    const box = new THREE.Box3().setFromObject(this.model);
    if (box.isEmpty()) return null;
    const [size, center] = [box.getSize(new THREE.Vector3()), box.getCenter(new THREE.Vector3())];
    return {
      size: size.multiplyScalar(1000).toArray() as Point3,
      center: center.multiplyScalar(1000).toArray() as Point3,
    };
  }

  protected bounds() {
    const box = new THREE.Box3();
    this.state?.view.cornersMm.forEach((c) => box.expandByPoint(vector(c)));
    if (this.model.children.length > 0) box.expandByObject(this.model);
    if (this.state?.placing) this.placedAt(this.state.placing).forEach((p) => box.expandByPoint(p));
    if (this.balloon.children.length > 0) {
      const radius = this.balloonRadius();
      box.union(new THREE.Box3().setFromCenterAndSize(this.balloon.position, new THREE.Vector3().setScalar(1.4 * radius)));
    }
    if (box.isEmpty()) box.setFromCenterAndSize(new THREE.Vector3(), new THREE.Vector3(1, 1, 1));
    return box;
  }

  protected applyTheme() {
    this.scene.background = cssColor("--background");
    dispose(this.balloon);
    this.balloonOf = null;
    this.rebuild();
  }

  private rebuild() {
    [this.ground, this.content].forEach(dispose);
    this.model.children.forEach((m) => ((m as THREE.Mesh).material as THREE.Material).dispose());
    this.model.clear();
    this.markers = [];
    const s = this.state;
    if (s) {
      const low = Math.min(...s.view.cornersMm.map((c) => c[2])) / 1000;
      this.ground.add(this.grid(8, 16, low - 0.002));
      this.addFrame();
      this.addModel(s);
      if (s.layers.body) this.addBody(s);
      if (s.layers.rigging) this.addRigging(s);
      if (s.layers.wavefront) this.addWavefront(s);
      if (s.layers.origins) this.addOrigins(s);
      if (s.layers.centreOfGravity && s.view.centreOfGravityMm) {
        const at = vector(s.view.centreOfGravityMm);
        this.addDots([at], "--status-alarm", 13);
        this.content.add(textSprite("CG", cssColor("--foreground"), cssColor("--card"), at));
        this.markers.push({ at, text: "Centre de gravité", pick: null });
      }
      if (s.placing) this.addPlaced(s.placing);
      else if (s.layers.microphones) this.addMicrophones(s);
      this.updateBalloon(s);
    }
    this.invalidate();
  }

  /** Repère de l'enceinte, posé à côté, au ras du sol. */
  private addFrame() {
    const at = vector(this.state!.view.cornersMm[7]).add(new THREE.Vector3(0, -0.5, 0));
    const axes: [string, THREE.Vector3][] = [
      ["x", new THREE.Vector3(1, 0, 0)],
      ["y", new THREE.Vector3(0, 1, 0)],
      ["z", new THREE.Vector3(0, 0, 1)],
    ];
    for (const [name, axis] of axes) {
      const color = cssColor("--muted-foreground");
      this.content.add(new THREE.ArrowHelper(axis, at, 0.2, color, 0.035, 0.018));
      this.content.add(textSprite(name, color, cssColor("--background"), at.clone().addScaledVector(axis, 0.22)));
    }
  }

  private addModel({ mesh, parts, layers, selection }: ViewerState) {
    if (!mesh || !layers.mesh) return;
    // Choisi, il garde ses couleurs et s'éclaire de celle de la sélection.
    const emissive = cssColor("--primary");
    const emissiveIntensity = selection.kind === "mesh" ? 0.25 : 0;
    for (const { geometry, color } of parts) {
      const material = new THREE.MeshLambertMaterial({ color, emissive, emissiveIntensity, side: THREE.DoubleSide });
      this.model.add(new THREE.Mesh(geometry, material));
    }
    placementMatrix(mesh).decompose(this.model.position, this.model.quaternion, this.model.scale);
    this.model.updateMatrixWorld(true);
  }

  private addBody({ view, mesh, layers }: ViewerState) {
    const geometry = prism(view.cornersMm.map((c) => vector(c).toArray() as Point3));
    const edges = new THREE.LineBasicMaterial({ color: cssColor("--foreground"), transparent: true, opacity: 0.6 });
    this.content.add(new THREE.LineSegments(new THREE.EdgesGeometry(geometry), edges));
    // Avec un modèle 3D, la caisse simplifiée se réduit à ses arêtes : ses faces sont
    // dans le même plan que les siennes, et l'affichage clignoterait entre les deux.
    if (mesh && layers.mesh) return geometry.dispose();
    this.content.add(new THREE.Mesh(geometry, new THREE.MeshLambertMaterial({
      color: cssColor("--muted-foreground"), side: THREE.DoubleSide, transparent: true, opacity: 0.28, depthWrite: false,
    })));
  }

  private addRigging({ view, selection }: ViewerState) {
    for (const { role, color } of RIGGING_ROLES) {
      const points = view.rigging.filter((r) => r.role === role);
      this.addDots(points.flatMap((r) => r.positionsMm.map(vector)), color, 8);
    }
    for (const r of view.rigging) {
      const selected = selection.kind === "rigging" && selection.name === r.name;
      r.positionsMm.map(vector).forEach((at, i) => {
        this.markers.push({ at, text: `${r.name}, flanc ${i === 0 ? "gauche" : "droit"}`, pick: { kind: "rigging", name: r.name } });
        if (selected) {
          this.addDots([at], "--primary", 15);
          this.content.add(textSprite(r.name, cssColor("--foreground"), cssColor("--card"), at));
        }
      });
    }
  }

  /** Un guide rayonne par une ligne, en fronts cylindriques : c'est ce que calcule
   * la prédiction. Hauteur, courbure et ouverture viennent de la fiche. */
  private addWavefront({ view, measured, layers }: ViewerState) {
    if (!view.mouth) return;
    const { heightMm, radiusMm, halfCoverageDeg } = view.mouth;
    const centre = vector(view.mouth.centreMm);
    const [height, radius] = [heightMm / 1000, radiusMm === null ? Infinity : radiusMm / 1000];
    const half = THREE.MathUtils.degToRad(halfCoverageDeg);
    /** Point du front à `d` mètres de la bouche ; `v` de −0,5 (bas) à 0,5. */
    const at = (d: number, azimuth: number, v: number) => {
      const s = v * height;
      const tilt = s / radius;
      const [up, back] = tilt === 0 ? [s, 0] : [radius * Math.sin(tilt), radius * (1 - Math.cos(tilt))];
      const flat = d * Math.cos(tilt);
      return new THREE.Vector3(flat * Math.cos(azimuth) - back, flat * Math.sin(azimuth), up + d * Math.sin(tilt)).add(centre);
    };
    const color = cssColor("--zone-lift");
    const steps = (n: number) => Array.from({ length: n + 1 }, (_, i) => i / n);
    const mouth = new THREE.CatmullRomCurve3(steps(12).map((t) => at(0, 0, t - 0.5)));
    this.content.add(new THREE.Mesh(new THREE.TubeGeometry(mouth, 24, 0.006, 8), new THREE.MeshBasicMaterial({ color })));
    for (const t of steps(4)) {
      const text = `Bouche du guide : ${Math.round(heightMm)} mm, ${radiusMm === null || radius > 10 ? "front cylindrique" : `front courbé, rayon ${radius.toFixed(2).replace(".", ",")} m`}`;
      this.markers.push({ at: at(0, 0, t - 0.5), text, pick: { kind: "origin", id: view.origins[0].id } });
    }
    // Le ballon mesuré occupe la même place : la bouche seule suffit alors.
    if (measured && layers.balloon) return;
    const [columns, rows] = [24, 8];
    WAVEFRONTS_M.forEach((d, i) => {
      const fade = 1 - i / WAVEFRONTS_M.length;
      const points = steps(rows).flatMap((v) => steps(columns).map((u) => at(d, (2 * u - 1) * half, v - 0.5)));
      const index: number[] = [];
      for (let r = 0; r < rows; r++) {
        for (let c = 0; c < columns; c++) {
          const a = r * (columns + 1) + c;
          index.push(a, a + 1, a + columns + 1, a + 1, a + columns + 2, a + columns + 1);
        }
      }
      const sheet = new THREE.BufferGeometry().setFromPoints(points).setIndex(index);
      this.content.add(new THREE.Mesh(sheet, new THREE.MeshBasicMaterial({
        color, side: THREE.DoubleSide, transparent: true, opacity: 0.16 * fade, depthWrite: false,
      })));
      const rim = [
        ...steps(columns).map((u) => at(d, (2 * u - 1) * half, -0.5)),
        ...steps(rows).map((v) => at(d, half, v - 0.5)),
        ...steps(columns).map((u) => at(d, (1 - 2 * u) * half, 0.5)),
        ...steps(rows).map((v) => at(d, -half, 0.5 - v)),
      ];
      const line = new THREE.LineBasicMaterial({ color, transparent: true, opacity: 0.3 + 0.6 * fade });
      this.content.add(new THREE.Line(new THREE.BufferGeometry().setFromPoints(rim), line));
    });
  }

  /** Les origines sont des pivots de mesure, pas des sources : au milieu d'une
   * bouche de guide, on ne les montre que lorsqu'elles servent. */
  private addOrigins({ view, selection, measured, placing, layers }: ViewerState) {
    for (const o of view.origins) {
      const used = (placing ?? measured)?.originId === o.id || (selection.kind === "origin" && selection.id === o.id);
      const onMouth = view.mouth && vector(o.positionMm).distanceTo(vector(view.mouth.centreMm)) < 0.001;
      if (onMouth && layers.wavefront && !used) continue;
      const selected = selection.kind === "origin" ? selection.id === o.id : (placing ?? measured)?.originId === o.id;
      const color = cssColor(selected ? "--primary" : "--zone-lift");
      const at = vector(o.positionMm);
      this.content.add(new THREE.ArrowHelper(new THREE.Vector3(...o.axes[0]), at, 0.45, color, 0.06, 0.03));
      this.addDots([at], selected ? "--primary" : "--zone-lift", 11);
      this.markers.push({ at, text: `Origine ${view.origins.indexOf(o) + 1}`, pick: { kind: "origin", id: o.id } });
    }
  }

  private originOf({ measured }: ViewerState) {
    return measured && this.frameOf(measured.originId);
  }

  private frameOf(originId: string | null) {
    if (originId === null) return { at: vector(this.state!.view.frontMm), basis: new THREE.Matrix4() };
    const o = this.state!.view.origins.find((x) => x.id === originId);
    if (!o) return null;
    const basis = new THREE.Matrix4().makeBasis(
      ...(o.axes.map((a) => new THREE.Vector3(...a)) as [THREE.Vector3, THREE.Vector3, THREE.Vector3]),
    );
    return { at: vector(o.positionMm), basis };
  }

  private addMicrophones(s: ViewerState) {
    const origin = this.originOf(s);
    // Le ballon de la prédiction est calculé : il n'a pas de micro.
    if (!origin || !s.measured?.originId) return;
    const { angles, directions } = s.measured.loaded.shape;
    const at = directions.map((d, i) =>
      new THREE.Vector3(...d).applyMatrix4(origin.basis).multiplyScalar(angles[i].distanceM).add(origin.at),
    );
    this.addDots(at, "--muted-foreground", at.length > 200 ? 2.5 : 6, true);
    at.forEach((p, index) => {
      this.markers.push({ at: p, text: placeText(angles[index]), pick: { kind: "position", index } });
    });
    const chosen = at[s.measured.position];
    if (!chosen) return;
    this.addDots([chosen], "--primary", 13);
    const line = new THREE.LineBasicMaterial({ color: cssColor("--primary") });
    this.content.add(new THREE.Line(new THREE.BufferGeometry().setFromPoints([origin.at, chosen]), line));
  }

  private placedAt({ originId, mics }: Placing) {
    const origin = this.frameOf(originId);
    if (!origin) return [];
    return mics.map((m) => new THREE.Vector3(...micDirection(m)).applyMatrix4(origin.basis).multiplyScalar(m.distanceM).add(origin.at));
  }

  private addPlaced(placing: Placing) {
    const at = this.placedAt(placing);
    const size = at.length > 200 ? 3 : 9;
    this.addDots(at.filter((_, i) => !placing.done[i]), "--muted-foreground", size, true);
    this.addDots(at.filter((_, i) => placing.done[i]), "--status-ok", size, true);
    at.forEach((p, index) => {
      this.markers.push({ at: p, text: placeText(placing.mics[index]), pick: { kind: "position", index } });
    });
    const chosen = at[placing.selected];
    if (!chosen) return;
    this.addDots([chosen], "--primary", 15);
    const line = new THREE.LineBasicMaterial({ color: cssColor("--primary") });
    this.content.add(new THREE.Line(new THREE.BufferGeometry().setFromPoints([this.frameOf(placing.originId)!.at, chosen]), line));
    if (at.length <= 200) {
      this.content.add(textSprite(String(placing.selected + 1), cssColor("--foreground"), cssColor("--card"), chosen));
    }
  }

  private balloonRadius() {
    return (1.1 * Math.max(...this.state!.view.sizeMm)) / 1000;
  }

  private updateBalloon(s: ViewerState) {
    const origin = s.layers.balloon ? this.originOf(s) : null;
    if (!origin || !s.measured) {
      dispose(this.balloon);
      this.balloonOf = null;
      return;
    }
    const { loaded, symmetry } = s.measured;
    this.balloon.position.copy(origin.at);
    this.balloon.rotation.setFromRotationMatrix(origin.basis);
    // Un relevé tourne autour de son pivot ; le ballon de la prédiction, lui, sort du guide.
    const mouth = s.measured.originId === null ? s.view.mouth : null;
    const key = JSON.stringify([symmetry, mouth]);
    if (this.balloonOf?.loaded === loaded && this.balloonOf.key === key) return;
    dispose(this.balloon);
    this.balloonOf = { loaded, key };
    this.front = mouth && frontOf(mouth, loaded.shape);
    const geometry = new THREE.BufferGeometry();
    this.surface = geometry;
    const n = loaded.shape.directions.length + (this.front?.seam.length ?? 0);
    geometry.setAttribute("position", new THREE.BufferAttribute(new Float32Array(3 * n), 3));
    geometry.setAttribute("color", new THREE.BufferAttribute(new Float32Array(3 * n), 3));
    if (loaded.shape.triangles.length > 0) {
      geometry.setIndex(this.front?.triangles ?? loaded.shape.triangles);
      const material = new THREE.MeshLambertMaterial({
        vertexColors: true, side: THREE.DoubleSide, transparent: true, opacity: 0.88,
      });
      for (const [y, z] of COPIES[symmetry]) {
        const copy = new THREE.Mesh(geometry, material);
        copy.scale.set(1, y, z);
        this.balloon.add(copy);
      }
    } else {
      // Une ou deux coupes seulement : un trait par plan.
      for (const { plane } of loaded.shape.cuts) {
        const material = new THREE.LineBasicMaterial({ color: cssColor(plane === "horizontal" ? "--chart-1" : "--chart-3") });
        this.balloon.add(new THREE.Line(new THREE.BufferGeometry(), material));
      }
    }
    this.shapeBalloon();
  }

  private shapeBalloon() {
    const loaded = this.balloonOf?.loaded;
    if (!loaded || !this.surface) return;
    const { shape, levels } = loaded;
    const { directions, cuts, peakDb } = shape;
    const band = Math.min(this.band, levels.frequenciesHz.length - 1);
    const peak = peakDb[band] ?? 0;
    const size = this.balloonRadius();
    /** 1 au plus fort, 0 au centre ; une position absente retombe au centre. `peak` est passé par
     * du texte : le plus fort peut le dépasser d'un arrondi. */
    const strength = (i: number) => {
      const db = levels.db[band * levels.positions + i];
      return Number.isNaN(db) ? 0 : THREE.MathUtils.clamp(1 + (db - peak) / BALLOON_RANGE_DB, 0, 1);
    };
    if (shape.triangles.length === 0) {
      cuts.forEach((cut, k) => {
        const points = cut.points.map(({ angleDeg, index }) => {
          const a = THREE.MathUtils.degToRad(angleDeg);
          const side = Math.sin(a) * size * strength(index);
          const [y, z] = cut.plane === "horizontal" ? [side, 0] : [0, side];
          return new THREE.Vector3(Math.cos(a) * size * strength(index), y, z);
        });
        const line = this.balloon.children[k] as THREE.Line;
        line.geometry.dispose();
        line.geometry = new THREE.BufferGeometry().setFromPoints(points);
      });
      return;
    }
    const position = this.surface.getAttribute("position") as THREE.BufferAttribute;
    const colors = this.surface.getAttribute("color") as THREE.BufferAttribute;
    const steps = balloonColors();
    const { front } = this;
    const height = front ? front.height * guideShare(front.omniBelowHz, levels.frequenciesHz[band]) : 0;
    /** `side` : le bout du front d'où part cette direction, quand la paroi est droite. */
    const place = (vertex: number, i: number, side: number) => {
      const t = strength(i);
      const [at, d] = front ? leaving(front, height, directions[i], shape.angles[i].distanceM, side) : [[0, 0, 0], directions[i]];
      position.setXYZ(vertex, at[0] + d[0] * t * size, at[1] + d[1] * t * size, at[2] + d[2] * t * size);
      const c = steps[Math.min(steps.length - 1, Math.floor((1 - t) * steps.length))];
      colors.setXYZ(vertex, c.r, c.g, c.b);
    };
    const walled = !!front && front.seam.length > 0;
    directions.forEach((d, i) => place(i, i, !walled ? 0 : d[2] < -FLAT ? -1 : 1));
    front?.seam.forEach((i, k) => place(directions.length + k, i, -1));
    position.needsUpdate = colors.needsUpdate = true;
    this.surface.computeVertexNormals();
    this.surface.computeBoundingSphere();
  }

  private addDots(at: THREE.Vector3[], color: string, size: number, hideable = false) {
    const material = new THREE.PointsMaterial({
      color: cssColor(color), size, sizeAttenuation: false, map: disc(), alphaTest: 0.5,
      // Un perçage caché par la caisse doit rester visible.
      depthTest: hideable, transparent: true,
    });
    const points = new THREE.Points(new THREE.BufferGeometry().setFromPoints(at), material);
    points.renderOrder = 3;
    this.content.add(points);
  }

  /** Le repère le plus proche du curseur, puis le ballon, puis le modèle. */
  private under(e: PointerEvent): Marker | null {
    const rect = this.renderer.domElement.getBoundingClientRect();
    const [x, y] = [e.clientX - rect.left, e.clientY - rect.top];
    const p = new THREE.Vector3();
    let best: Marker | null = null;
    let nearest = PICK_PX;
    for (const m of this.markers) {
      p.copy(m.at).project(this.camera);
      if (Math.abs(p.z) > 1) continue;
      const d = Math.hypot(((p.x + 1) / 2) * rect.width - x, ((1 - p.y) / 2) * rect.height - y);
      // Un repère de la caisse passe devant une position de mesure.
      const handicap = m.pick?.kind === "position" ? 3 : 0;
      if (d + handicap < nearest) [best, nearest] = [m, d + handicap];
    }
    if (best) return best;
    const loaded = this.state?.measured?.loaded;
    if (loaded && loaded.shape.triangles.length > 0) {
      const hit = this.pick(e, this.balloon.children);
      if (hit?.face) {
        const local = this.surface!.getAttribute("position");
        const at = hit.object.worldToLocal(hit.point.clone());
        const far = (i: number) => at.distanceToSquared(new THREE.Vector3().fromBufferAttribute(local, i));
        const vertex = [hit.face.a, hit.face.b, hit.face.c].reduce((a, b) => (far(b) < far(a) ? b : a));
        const drawn = loaded.shape.directions.length;
        const index = vertex < drawn ? vertex : this.front!.seam[vertex - drawn];
        const { peakDb, angles } = loaded.shape;
        const db = loaded.levels.db[this.band * loaded.levels.positions + index] - (peakDb[this.band] ?? 0);
        return { at: hit.point, text: `${placeText(angles[index])} : ${db.toFixed(1).replace(".", ",").replace("-", "−")} dB`, pick: { kind: "position", index } };
      }
    }
    return this.pick(e, this.model.children) ? { at: p, text: "Modèle 3D", pick: { kind: "mesh" } } : null;
  }

  protected onClick(e: PointerEvent, menu: boolean) {
    if (!menu) this.events.pick(this.under(e)?.pick ?? null);
  }

  protected onHover(e: PointerEvent | null) {
    const found = e && this.under(e);
    this.events.hover(found ? { text: found.text, clientX: e.clientX, clientY: e.clientY } : null);
  }
}

/** La bouche d'un guide, m, et la surface du ballon qui en part. */
interface Front {
  height: number;
  radius: number;
  omniBelowHz: number | null;
  /** Les directions horizontales, dans l'ordre du tour, dessinées deux fois : en haut du front
   * et en bas, une paroi droite entre les deux. Vide quand la grille montre déjà la paroi. */
  seam: number[];
  triangles: number[];
}
/** Pas vertical de la grille du ballon, rad : une paroi plus mince tomberait entre deux lignes. */
const GRID_STEP = THREE.MathUtils.degToRad(2);

/** Une direction est horizontale à cet arrondi près. */
const FLAT = 1e-6;

function frontOf(mouth: NonNullable<SpeakerView["mouth"]>, { directions, angles, triangles }: Directivity): Front {
  const [height, radius] = [mouth.heightMm / 1000, mouth.radiusMm === null ? Infinity : mouth.radiusMm / 1000];
  const front = { height, radius, omniBelowHz: mouth.omniBelowHz, seam: [] as number[], triangles };
  // Les directions qui sortent d'aplomb du front, de part et d'autre de l'horizontale.
  const covered = height / 2 / radius + height / 2 / (angles[0]?.distanceM ?? Infinity);
  if (triangles.length === 0 || covered >= GRID_STEP) return front;
  const flat = (i: number) => Math.abs(directions[i][2]) <= FLAT;
  const around = (i: number) => Math.atan2(directions[i][1], directions[i][0]);
  const seam = directions.map((_, i) => i).filter(flat).sort((a, b) => around(a) - around(b));
  const low = new Map(seam.map((i, k) => [i, directions.length + k]));
  const split: number[] = [];
  for (let t = 0; t < triangles.length; t += 3) {
    const corners = triangles.slice(t, t + 3);
    const below = corners.reduce((sum, i) => sum + directions[i][2], 0) < 0;
    split.push(...corners.map((i) => (below ? (low.get(i) ?? i) : i)));
  }
  seam.forEach((a, k) => {
    const b = seam[(k + 1) % seam.length];
    split.push(low.get(a)!, low.get(b)!, b, low.get(a)!, b, a);
  });
  return { ...front, seam, triangles: split };
}

/** Part du guide à cette fréquence : le raccord Linkwitz-Riley que calcule la prédiction. Dessous,
 * les haut-parleurs de grave jouent depuis le centre de la face avant. */
function guideShare(omniBelowHz: number | null, hz: number) {
  if (omniBelowHz === null) return 1;
  const x = (hz / omniBelowHz) ** 4;
  return x / (1 + x);
}

/** D'où sort, sur un front haut de `height`, le son reçu dans cette direction à `distance` du centre
 * de la face avant, et vers où il part : d'aplomb s'il le peut, sinon du bout le plus proche. */
function leaving({ radius }: Front, height: number, [x, y, z]: Point3, distance: number, side: number): [Point3, Point3] {
  const flat = Math.hypot(x, y);
  const [cos, sin] = flat < 1e-9 ? [1, 0] : [x / flat, y / flat];
  const [out, up] = [flat * distance, z * distance];
  const foot = radius === Infinity ? up : radius * Math.atan2(up, out + radius);
  const s = side ? (side * height) / 2 : THREE.MathUtils.clamp(foot, -height / 2, height / 2);
  const tilt = s / radius;
  const [rise, back] = tilt === 0 ? [s, 0] : [radius * Math.sin(tilt), radius * (1 - Math.cos(tilt))];
  const at: Point3 = [-back, 0, rise];
  if (side) return [at, [x, y, z]];
  const [run, climb] = [out + back, up - rise];
  const length = Math.hypot(run, climb);
  return [at, [(run / length) * cos, (run / length) * sin, climb / length]];
}

/** Une seule teinte, du plus fort au plus faible, un palier tous les 6 dB. */
export function balloonColors(): THREE.Color[] {
  const [strong, weak] = [cssColor("--primary"), cssColor("--muted")];
  const steps = BALLOON_RANGE_DB / BALLOON_STEP_DB;
  return Array.from({ length: steps }, (_, i) => strong.clone().lerp(weak, i / steps));
}

/** Un rond : sans texture, three dessine des carrés. Partagé par tous les repères. */
let shared: THREE.CanvasTexture | null = null;
function disc() {
  if (shared) return shared;
  const canvas = document.createElement("canvas");
  canvas.width = canvas.height = 32;
  const ctx = canvas.getContext("2d")!;
  ctx.fillStyle = "white";
  ctx.arc(16, 16, 15, 0, 2 * Math.PI);
  ctx.fill();
  return (shared = new THREE.CanvasTexture(canvas));
}
