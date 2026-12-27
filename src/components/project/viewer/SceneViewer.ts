// Rendu 3D du projet. Classe sans Vue : elle reçoit des données calculées par
// Rust et les dessine, dans le même repère (mètres, z en haut). Aucune physique
// ici, seulement des triangles.

import * as THREE from "three";
import { TransformControls } from "three/addons/controls/TransformControls.js";
import type { ArrayView, BoxView, CabinetView, Hoist, Point3, PredictionResult, Scenery, Surface, SurfaceLevels } from "@/lib/types";
import { formatKg } from "@/lib/format";
import { cssColor, dispose, prism, textSprite } from "@/lib/three";
import { placeScenery } from "@/lib/scenery";
import { Viewport } from "@/lib/Viewport";
import { scaleColors, scalePosition } from "./levelScale";

export interface ViewerTarget {
  kind: "array" | "cabinet" | "surface" | "mic" | "scenery";
  id: string;
}

export interface MicView {
  id: string;
  name: string;
  point: Point3;
  /** Altitude où se pose son pied. */
  floor: number;
  /** C'est là qu'on lit et qu'on écoute. */
  active: boolean;
}

export interface HoverInfo {
  point: Point3;
  /** Écart à la moyenne du public, ou à la target, dB. */
  relativeDb: number | null;
  versusTarget: boolean;
  surfaceId: string;
  clientX: number;
  clientY: number;
}

export interface ViewerEvents {
  /** `add` : Maj ou Cmd enfoncée, pour en choisir plusieurs. */
  select: (target: ViewerTarget | null, add: boolean) => void;
  probe: (point: Point3, surfaceId: string) => void;
  hover: (info: HoverInfo | null) => void;
  /** Clic droit sans glisser : l'objet et le point visés. */
  menu: (target: ViewerTarget | null, point: Point3 | null, e: PointerEvent) => void;
  /** Déplacement cumulé depuis le début du glisser, m. */
  drag: (phase: "start" | "move" | "end", delta: Point3) => void;
}

export interface ViewerState {
  result: PredictionResult | null;
  /** Modèles 3D par enceinte ; sans lui, la caisse simplifiée. */
  models: Map<string, THREE.BufferGeometry>;
  surfaces: Surface[];
  mics: MicView[];
  scenery: Scenery[];
  /** Formes du décor, par fichier ; absente : pas encore lue. */
  sceneryModels: Map<string, THREE.BufferGeometry>;
  selected: ViewerTarget[];
  /** Ceux que la poignée déplace ; vide : pas de poignée. */
  movable: ViewerTarget[];
  /** Hors du calcul, par leur id. */
  disabled: string[];
  /** Ni dessinés ni cliquables. */
  hidden: string[];
  /** Un clic les traverse ; le clic droit les atteint, pour les déverrouiller. */
  locked: string[];
  stepDb: number;
  againstTarget: boolean;
  axes: boolean;
  hoists: boolean;
  point: Point3 | null;
  /** La surface où il a été pris. */
  pointSurface: string | null;
}

/** Face avant seule : les coins 0 et 3 sont à l'avant. */
const FRONT = [0, 3, 7, 0, 7, 4];
const AXIS_LENGTH_M = 60;
/** Bout de chaîne dessiné au-dessus d'un point de levage, m. */
const CHAIN_M = 1.6;
export class SceneViewer extends Viewport {
  private gizmo: TransformControls;
  /** Objet invisible que la poignée déplace. */
  private handle = new THREE.Object3D();
  private content = new THREE.Group();
  /** Enceintes et décors dessinés avec leur modèle : leurs formes appartiennent à d'autres. */
  private speakers = new THREE.Group();
  private ground = new THREE.Group();
  private pickable: THREE.Mesh[] = [];
  /** Se choisissent, mais ne cachent pas les niveaux au survol. */
  private decor: THREE.Mesh[] = [];
  private scaleTexture: THREE.DataTexture | null = null;
  private state: ViewerState | null = null;
  private dragStart: THREE.Vector3 | null = null;
  private dark = false;

  constructor(
    host: HTMLElement,
    private events: ViewerEvents,
  ) {
    super(host, {
      from: new THREE.Vector3(-0.6, -0.65, 0.5), near: 0.1, far: 3000, minDistance: 12, minHalf: 2,
      // Une salle est plate : sa sphère englobante laisserait trop de vide.
      margin: 0.95,
    });
    this.gizmo = new TransformControls(this.camera, this.renderer.domElement);
    this.gizmo.setSize(0.8);
    this.gizmo.setTranslationSnap(0.1);
    this.gizmo.addEventListener("change", this.invalidate);
    this.gizmo.addEventListener("mouseDown", () => {
      this.orbit.enabled = false;
      this.dragStart = this.handle.position.clone();
      this.events.drag("start", [0, 0, 0]);
    });
    this.gizmo.addEventListener("objectChange", () => {
      if (this.dragStart) this.events.drag("move", this.dragDelta());
    });
    this.gizmo.addEventListener("mouseUp", () => {
      this.orbit.enabled = true;
      if (this.dragStart) this.events.drag("end", this.dragDelta());
      this.dragStart = null;
      this.placeHandle();
    });

    // L'avant des grappes regarde le public, à contre-jour du soleil du socle.
    const lamp = new THREE.DirectionalLight(0xffffff, 1.5);
    lamp.position.set(40, 25, 30);
    this.scene.add(lamp, this.ground, this.content, this.speakers, this.handle, this.gizmo.getHelper());
    this.start();
  }

  destroy() {
    this.gizmo.detach();
    this.gizmo.dispose();
    dispose(this.content);
    this.clearSpeakers();
    dispose(this.ground);
    this.scaleTexture?.dispose();
    super.destroy();
  }

  update(state: ViewerState) {
    this.state = state;
    this.rebuild();
  }

  protected busy() {
    return !!this.dragStart;
  }

  protected bounds() {
    const box = new THREE.Box3();
    [...this.pickable, ...this.decor].forEach((m) => box.expandByObject(m));
    if (box.isEmpty()) box.set(new THREE.Vector3(-5, -15, 0), new THREE.Vector3(45, 15, 10));
    return box;
  }

  protected useCamera(camera: THREE.PerspectiveCamera | THREE.OrthographicCamera) {
    super.useCamera(camera);
    this.gizmo.camera = camera;
  }

  protected applyTheme() {
    this.dark = document.documentElement.classList.contains("dark");
    this.scene.background = cssColor("--background");
    dispose(this.ground);
    this.ground.add(this.grid(200, 40, -0.02));

    this.scaleTexture?.dispose();
    const colors = scaleColors(this.dark);
    const data = new Uint8Array(
      colors.flatMap((hex) => {
        const n = parseInt(hex.slice(1), 16);
        return [n >> 16, (n >> 8) & 255, n & 255, 255];
      }),
    );
    // Filtrage au plus proche : les paliers restent nets, donc lisibles comme
    // des isobares.
    this.scaleTexture = new THREE.DataTexture(data, colors.length, 1);
    this.scaleTexture.colorSpace = THREE.SRGBColorSpace;
    this.scaleTexture.needsUpdate = true;
    this.rebuild();
  }

  private rebuild() {
    dispose(this.content);
    this.clearSpeakers();
    this.pickable = [];
    this.decor = [];
    const s = this.state;
    if (s?.result) {
      for (const levels of [...s.result.surfaces, ...s.result.excluded]) {
        const surface = s.surfaces.find((x) => x.id === levels.id);
        if (surface && !s.hidden.includes(levels.id)) this.addSurface(levels, isSelected(s, "surface", levels.id), surface);
      }
      if (s.result.slice) this.addSurface(s.result.slice, false, null);
      for (const array of s.result.arrays) if (!s.hidden.includes(array.id)) this.addArray(array, s);
      for (const cabinet of s.result.cabinets) if (!s.hidden.includes(cabinet.id)) this.addCabinet(cabinet, s);
      this.addSpeakers(s);
    }
    for (const m of s?.mics ?? []) if (!s!.hidden.includes(m.id)) this.addMic(m, isSelected(s!, "mic", m.id));
    for (const m of s?.scenery ?? []) if (!s!.hidden.includes(m.id)) this.addScenery(m, s!);
    if (s?.point) this.addMarker(s.point, s.surfaces.find((x) => x.id === s.pointSurface)?.earHeight ?? 0);
    this.placeHandle();
    this.invalidate();
  }

  private clearSpeakers() {
    for (const m of this.speakers.children as THREE.InstancedMesh<THREE.BufferGeometry, THREE.Material>[]) {
      m.material.dispose();
      m.dispose();
    }
    this.speakers.clear();
  }

  /** Une forme par modèle et par état, posée autant de fois qu'il y a d'enceintes. */
  private addSpeakers(s: ViewerState) {
    const groups = new Map<string, { geometry: THREE.BufferGeometry; selected: boolean; faded: boolean; at: THREE.Matrix4[] }>();
    const add = (box: BoxView, target: ViewerTarget) => {
      const geometry = s.models.get(box.modelId);
      if (!geometry || s.hidden.includes(target.id)) return;
      const selected = isSelected(s, target.kind, target.id);
      const faded = s.disabled.includes(target.id);
      const key = JSON.stringify([box.modelId, selected, faded]);
      const group = groups.get(key) ?? { geometry, selected, faded, at: [] };
      groups.set(key, group);
      const [x, z] = [new THREE.Vector3(...box.axis), new THREE.Vector3(...box.up)];
      group.at.push(new THREE.Matrix4().makeBasis(x, z.clone().cross(x), z).setPosition(...box.center));
    };
    for (const a of s.result!.arrays) for (const box of a.boxes) add(box, { kind: "array", id: a.id });
    for (const c of s.result!.cabinets) for (const box of c.boxes) add(box, { kind: "cabinet", id: c.id });
    for (const { geometry, selected, faded, at } of groups.values()) {
      const material = new THREE.MeshLambertMaterial({
        vertexColors: true, flatShading: true, side: THREE.DoubleSide, transparent: faded, opacity: faded ? 0.3 : 1,
        // Choisie, elle garde ses couleurs et s'éclaire de celle de la sélection.
        emissive: cssColor("--primary"), emissiveIntensity: selected ? 0.35 : 0,
      });
      const mesh = new THREE.InstancedMesh(geometry, material, at.length);
      at.forEach((m, i) => mesh.setMatrixAt(i, m));
      this.speakers.add(mesh);
    }
  }

  private addScenery(m: Scenery, s: ViewerState) {
    const geometry = s.sceneryModels.get(m.file);
    if (!geometry) return;
    const clear = m.opacity < 1;
    const material = new THREE.MeshLambertMaterial({
      vertexColors: true, flatShading: true, side: THREE.DoubleSide, transparent: clear, opacity: m.opacity, depthWrite: !clear,
      emissive: cssColor("--primary"), emissiveIntensity: isSelected(s, "scenery", m.id) ? 0.35 : 0,
      // Un plancher au niveau du sol laisse la carte des niveaux devant.
      polygonOffset: true, polygonOffsetFactor: 1, polygonOffsetUnits: 2,
    });
    const mesh = new THREE.InstancedMesh(geometry, material, 1);
    mesh.setMatrixAt(0, placeScenery(geometry, m).matrix);
    mesh.userData = { target: { kind: "scenery", id: m.id } };
    this.decor.push(mesh);
    this.speakers.add(mesh);
  }

  /** Un micro sur son pied, et son nom. */
  private addMic({ id, name, point, floor, active }: MicView, selected: boolean) {
    const color = cssColor(selected || active ? "--primary" : "--foreground");
    const top = new THREE.Vector3(...point);
    this.addLine([top, top.clone().setZ(floor)], color);
    const ball = (radius: number, visible: boolean) => {
      const mesh = new THREE.Mesh(new THREE.SphereGeometry(radius, 20, 14), new THREE.MeshBasicMaterial({ color, depthTest: false }));
      mesh.position.copy(top);
      mesh.renderOrder = 3;
      mesh.visible = visible;
      this.content.add(mesh);
      return mesh;
    };
    ball(active ? 0.35 : 0.25, true);
    // Plus large que la boule : elle est petite, vue de loin.
    const target = ball(0.8, false);
    target.userData = { target: { kind: "mic", id } };
    this.pickable.push(target);
    this.content.add(textSprite(name, color, cssColor("--card"), top.clone().setZ(top.z + 0.4)));
  }

  private addSurface(levels: SurfaceLevels, selected: boolean, surface: Surface | null) {
    const { columns, rows, points } = levels;
    const reference = this.state?.result?.referenceDb ?? levels.stats?.meanDb ?? 0;
    // La target ne concerne que le public : murs et coupe restent lus par
    // rapport à sa moyenne.
    const relativeDb = this.state!.againstTarget && levels.target
      ? levels.target.errorsDb
      : levels.levelsDb.map((db) => db - reference);
    const geometry = new THREE.BufferGeometry();
    geometry.setAttribute("position", new THREE.Float32BufferAttribute(points, 3));
    const index: number[] = [];
    for (let r = 0; r < rows - 1; r++) {
      for (let c = 0; c < columns - 1; c++) {
        const a = r * columns + c;
        index.push(a, a + columns, a + 1, a + 1, a + columns, a + columns + 1);
      }
    }
    geometry.setIndex(index);

    const material = new THREE.MeshBasicMaterial({
      // Posée sur la grille du sol, sinon les deux se disputent les pixels.
      side: THREE.DoubleSide, polygonOffset: true, polygonOffsetFactor: -1, polygonOffsetUnits: -2,
    });
    if (relativeDb.length > 0 && levels.levelsDb.length > 0) {
      const uv = relativeDb.flatMap((db) => [scalePosition(db, this.state!.stepDb), 0.5]);
      geometry.setAttribute("uv", new THREE.Float32BufferAttribute(uv, 2));
      material.map = this.scaleTexture;
    } else {
      material.color = cssColor("--muted");
    }
    // Hors du calcul, elle reste là, grise ; murs et coupe laissent voir ce qu'il y a derrière.
    const excluded = !!surface && this.state!.disabled.includes(surface.id);
    if (excluded) material.color = cssColor("--muted-foreground");
    if (excluded || !surface || surface.inclineDeg > 60) {
      material.transparent = true;
      material.opacity = excluded ? 0.25 : 0.75;
      material.depthWrite = false;
    }
    const mesh = new THREE.Mesh(geometry, material);
    // Les points sont à hauteur d'oreille ; la surface se dessine là où elle est, sinon
    // les subs posés au sol passeraient dessous.
    const ear = surface?.earHeight ?? 0;
    mesh.position.z = -ear;
    // Rien à y lire : elle se choisit comme un objet.
    mesh.userData = excluded
      ? { target: { kind: "surface", id: levels.id }, ear }
      : { surfaceId: levels.id, levels, relativeDb, isSlice: !surface, ear };
    this.pickable.push(mesh);
    this.content.add(mesh);

    if (!surface) return;
    const corner = (i: number) => new THREE.Vector3(points[3 * i], points[3 * i + 1], points[3 * i + 2]);
    const last = columns * rows - 1;
    const outline = new THREE.BufferGeometry().setFromPoints(
      [0, columns - 1, last, last - columns + 1, 0].map(corner),
    );
    const color = selected ? "--primary" : surface.role === "avoid" ? "--status-warn" : "--muted-foreground";
    const line = new THREE.Line(outline, new THREE.LineBasicMaterial({ color: cssColor(color) }));
    line.position.z = 0.02 - ear;
    // Dessiné par-dessus quand elle est choisie : le bord reste lisible.
    if (selected) {
      line.material.depthTest = false;
      line.renderOrder = 2;
    }
    this.content.add(line);
  }

  private addPrism(corners: Point3[], color: THREE.Color, target: ViewerTarget, faded: boolean, hidden = false) {
    const mesh = new THREE.Mesh(
      prism(corners),
      new THREE.MeshLambertMaterial({ color, side: THREE.DoubleSide, transparent: faded, opacity: faded ? 0.3 : 1 }),
    );
    mesh.userData = { target };
    // Invisible, la caisse reste ce qu'on clique et ce qu'on cadre.
    mesh.visible = !hidden;
    this.pickable.push(mesh);
    this.content.add(mesh);
    if (hidden) return;
    this.content.add(
      new THREE.LineSegments(
        new THREE.EdgesGeometry(mesh.geometry),
        new THREE.LineBasicMaterial({ color: cssColor("--background") }),
      ),
    );
  }

  private addBox(box: BoxView, target: ViewerTarget, s: ViewerState) {
    const selected = isSelected(s, target.kind, target.id);
    const faded = s.disabled.includes(target.id);
    const modelled = s.models.has(box.modelId);
    this.addPrism(box.corners, cssColor(selected ? "--primary" : "--muted-foreground"), target, faded, modelled);
    if (!modelled) this.addFront(box, faded);
    if (s.axes && !faded && !box.sub) this.addAxis(box, selected);
  }

  private addFront(box: BoxView, faded: boolean) {
    const face = new THREE.BufferGeometry();
    face.setAttribute("position", new THREE.Float32BufferAttribute(box.corners.flat(), 3));
    face.setIndex(FRONT);
    const material = new THREE.MeshBasicMaterial({
      color: cssColor("--foreground"), side: THREE.DoubleSide, transparent: true, opacity: faded ? 0.2 : 0.75,
      // Décollée de la caisse, sinon les deux faces se disputent les pixels.
      polygonOffset: true, polygonOffsetFactor: -2, polygonOffsetUnits: -2,
    });
    this.content.add(new THREE.Mesh(face, material));
  }

  private addAxis(box: BoxView, selected: boolean) {
    const from = new THREE.Vector3(...box.origin);
    const axis = new THREE.Vector3(...box.axis);
    // Jusqu'au sol si l'axe y descend, sinon une longueur fixe.
    const toGround = axis.z < 0 ? -from.z / axis.z : Infinity;
    const to = from.clone().addScaledVector(axis, Math.min(toGround, AXIS_LENGTH_M));
    this.addLine([from, to], cssColor("--zone-lift"), selected ? 0.8 : 0.35);
  }

  private addLine(points: THREE.Vector3[], color: THREE.Color, opacity = 1) {
    const material = new THREE.LineBasicMaterial({ color, transparent: opacity < 1, opacity });
    this.content.add(new THREE.Line(new THREE.BufferGeometry().setFromPoints(points), material));
  }

  private addArray(array: ArrayView, s: ViewerState) {
    const target: ViewerTarget = { kind: "array", id: array.id };
    for (const box of array.boxes) this.addBox(box, target, s);
    if (array.bumper) {
      this.addPrism(array.bumper, cssColor("--zone-orientation"), target, s.disabled.includes(array.id));
    }
    if (s.hoists) array.loads?.hoists.forEach((h) => this.addHoist(h));
  }

  private addCabinet(cabinet: CabinetView, s: ViewerState) {
    for (const box of cabinet.boxes) this.addBox(box, { kind: "cabinet", id: cabinet.id }, s);
  }

  /** Un point de levage : sa chaîne et la charge qu'elle porte. */
  private addHoist(hoist: Hoist) {
    const color = cssColor(hoist.overloaded ? "--status-alarm" : "--foreground");
    const from = new THREE.Vector3(...hoist.point);
    const to = from.clone().setZ(from.z + CHAIN_M);
    this.addLine([from, to], color);
    this.content.add(textSprite(formatKg(hoist.loadKg), color, cssColor("--card"), to));
  }

  /** Un point d'écoute, à hauteur d'oreille, et la tige qui le relie à sa surface. */
  private addMarker(p: Point3, ear: number) {
    const top = new THREE.Vector3(...p);
    if (ear > 0) this.addLine([top, top.clone().setZ(p[2] - ear)], cssColor("--foreground"));
    const marker = new THREE.Mesh(
      new THREE.SphereGeometry(0.35, 20, 14),
      new THREE.MeshBasicMaterial({ color: cssColor("--foreground"), depthTest: false }),
    );
    marker.position.set(...p);
    marker.renderOrder = 3;
    this.content.add(marker);
  }

  private dragDelta(): Point3 {
    const d = this.handle.position.clone().sub(this.dragStart!);
    return [d.x, d.y, d.z];
  }

  /** Pose la poignée sur l'objet choisi — jamais pendant un glisser, où c'est
   * elle qui mène. */
  private placeHandle() {
    if (this.dragStart) return;
    // Au milieu de ce qu'elle déplace : une caisse, un montage de subs, ou plusieurs objets.
    const s = this.state;
    const mean = (points: Point3[]) =>
      points.length > 0 ? ([0, 1, 2].map((i) => points.reduce((sum, p) => sum + p[i], 0) / points.length) as Point3) : null;
    const middle = ({ kind, id }: ViewerTarget): Point3 | null => {
      if (kind === "array") return s!.result?.arrays.find((a) => a.id === id)?.boxes[0]?.origin ?? null;
      if (kind === "cabinet") return mean((s!.result?.cabinets.find((c) => c.id === id)?.boxes ?? []).map((b) => b.origin));
      if (kind === "mic") return s!.mics.find((m) => m.id === id)?.point ?? null;
      const surface = [...s!.surfaces, ...s!.scenery].find((x) => x.id === id);
      return surface ? [surface.x, surface.y, surface.z] : null;
    };
    const at = mean((s?.movable ?? []).flatMap((t) => { const m = middle(t); return m ? [m] : []; }));
    if (at) {
      this.handle.position.set(...at);
      this.gizmo.attach(this.handle);
    } else {
      this.gizmo.detach();
    }
  }

  protected onClick(e: PointerEvent, menu: boolean) {
    if (!menu && this.gizmo.axis) return;
    if (menu) return this.openMenu(this.pick(e, [...this.pickable, ...this.decor]), e);
    const add = e.shiftKey || e.metaKey;
    const hit = this.pick(e, [...this.pickable, ...this.decor].filter((m) => !this.state?.locked.includes(m.userData.target?.id)));
    if (!hit) return this.events.select(null, add);
    const { target, surfaceId, isSlice } = hit.object.userData;
    if (target) return this.events.select(target, add);
    // La coupe se lit, elle ne se choisit pas : elle n'existe pas dans la scène.
    if (!isSlice) this.events.select({ kind: "surface", id: surfaceId }, add);
    this.events.probe(heardAt(hit), surfaceId);
  }

  private openMenu(hit: THREE.Intersection | null, e: PointerEvent) {
    const { target, surfaceId, isSlice } = hit?.object.userData ?? {};
    const surface = surfaceId && !isSlice ? { kind: "surface" as const, id: surfaceId } : null;
    this.events.menu(target ?? surface, surface ? heardAt(hit!) : null, e);
  }

  protected onHover(e: PointerEvent | null) {
    if (!e) return this.events.hover(null);
    const hit = this.pick(e, this.pickable);
    const data = hit?.object.userData;
    if (!hit?.face || !data?.surfaceId) return this.events.hover(null);
    // Le sommet le plus proche : la valeur calculée, pas une interpolation.
    const { points } = data.levels as SurfaceLevels;
    const relativeDb = data.relativeDb as number[];
    const { a, b, c } = hit.face;
    const point = heardAt(hit);
    const at = new THREE.Vector3(...point);
    const distance = (i: number) =>
      at.distanceToSquared(new THREE.Vector3(points[3 * i], points[3 * i + 1], points[3 * i + 2]));
    const nearest = [a, b, c].reduce((best, i) => (distance(i) < distance(best) ? i : best));
    this.events.hover({
      point,
      relativeDb: data.levels.levelsDb.length > 0 ? (relativeDb[nearest] ?? null) : null,
      versusTarget: this.state!.againstTarget && !!data.levels.target,
      surfaceId: data.surfaceId,
      clientX: e.clientX,
      clientY: e.clientY,
    });
  }
}

/** Où l'on entend, au-dessus du point visé sur une surface. */
const heardAt = ({ point, object }: THREE.Intersection): Point3 => [point.x, point.y, point.z + (object.userData.ear ?? 0)];

const isSelected = (s: ViewerState, kind: ViewerTarget["kind"], id: string) =>
  s.selected.some((t) => t.kind === kind && t.id === id);
