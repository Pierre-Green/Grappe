// Le socle des vues 3D : rendu à la demande, caméra, vues prédéfinies, thème et
// clics. Mètres, z en haut. Une vue y ajoute son contenu, puis appelle `start`.

import * as THREE from "three";
import { OrbitControls } from "three/addons/controls/OrbitControls.js";
import { cssColor } from "@/lib/three";

export type ViewPreset = "perspective" | "top" | "side" | "front";

export const VIEW_PRESETS: { preset: ViewPreset; label: string }[] = [
  { preset: "perspective", label: "3D" },
  { preset: "top", label: "Dessus" },
  { preset: "side", label: "Côté" },
  { preset: "front", label: "Face" },
];

/** D'où l'on regarde, depuis le contenu. */
export type Direction = [number, number, number];
/** Le long d'un axe, la vue est plane. */
export type View = ViewPreset | Direction;

const PLANES: Record<Exclude<ViewPreset, "perspective">, Direction> = {
  top: [0, 0, 1],
  side: [0, -1, 0],
  front: [1, 0, 0],
};

/** Caméra autour du point visé, angles en rad. */
interface Pose {
  azimuth: number;
  elevation: number;
  target: THREE.Vector3;
  distance: number;
}

/** Un point de vue gardé tel quel. `flat` : une vue plane. */
export interface SavedView {
  azimuth: number;
  elevation: number;
  target: Direction;
  distance: number;
  flat: boolean;
}

const MOVE_MS = 350;
/** Juste sous la verticale, où la caméra 3D perd son haut. */
const MAX_ELEVATION = Math.PI / 2 - 0.001;

/** `back` : du point visé vers la caméra. À la verticale, `up` donne l'azimut. */
function anglesOf(back: THREE.Vector3, up: THREE.Vector3) {
  const elevation = Math.asin(THREE.MathUtils.clamp(back.z, -1, 1));
  const vertical = Math.abs(back.z) > 0.9999;
  const side = -Math.sign(back.z);
  return { elevation, azimuth: vertical ? Math.atan2(side * up.y, side * up.x) : Math.atan2(back.y, back.x) };
}

interface ViewportOptions {
  /** D'où regarde la vue 3D. */
  from: THREE.Vector3;
  /** Plans de coupe de la caméra, m. */
  near: number;
  far: number;
  /** Au plus près, m : distance en 3D, demi-hauteur en vue plane. */
  minDistance: number;
  minHalf: number;
  /** Espace autour du contenu en 3D. */
  margin: number;
}

/** Au-delà de cette course, un appui est une rotation de caméra, pas un clic. */
const CLICK_TOLERANCE_PX = 4;

export abstract class Viewport {
  protected renderer = new THREE.WebGLRenderer({ antialias: true });
  protected scene = new THREE.Scene();
  protected orbit: OrbitControls;
  protected listeners = new AbortController();
  protected raycaster = new THREE.Raycaster();
  private perspective: THREE.PerspectiveCamera;
  private ortho: THREE.OrthographicCamera;
  protected camera: THREE.PerspectiveCamera | THREE.OrthographicCamera;
  private frame = 0;
  private resizer: ResizeObserver;
  private pressed: { x: number; y: number } | null = null;
  /** Vue cadrée d'office, jusqu'à ce que l'utilisateur bouge la caméra. */
  private framing: View | null = null;
  /** Image suivante d'un `goTo` en cours. */
  private moving = 0;
  /** Reçoit la rotation du monde vers la caméra, par colonnes, à chaque image. */
  onOrient: ((rotation: number[]) => void) | null = null;

  constructor(
    protected host: HTMLElement,
    private options: ViewportOptions,
  ) {
    const { near, far, from, minDistance } = options;
    this.renderer.setPixelRatio(window.devicePixelRatio);
    const canvas = this.renderer.domElement;
    canvas.style.display = "block";
    host.appendChild(canvas);

    this.perspective = new THREE.PerspectiveCamera(45, 1, near, far);
    this.perspective.up.set(0, 0, 1);
    this.perspective.position.copy(from).multiplyScalar(4 * minDistance);
    this.ortho = new THREE.OrthographicCamera(-1, 1, 1, -1, -far, far);
    this.camera = this.perspective;
    this.orbit = new OrbitControls(this.camera, canvas);
    this.orbit.addEventListener("change", this.invalidate);
    this.orbit.addEventListener("start", () => {
      this.stopMoving();
      this.framing = null;
    });

    const sun = new THREE.DirectionalLight(0xffffff, 1.6);
    sun.position.set(-30, -40, 60);
    this.scene.add(new THREE.AmbientLight(0xffffff, 1.6), sun);
    this.resizer = new ResizeObserver(() => {
      this.resize();
      this.reframe();
    });
  }

  /** Ce que doit cadrer une vue. */
  protected abstract bounds(): THREE.Box3;
  protected abstract applyTheme(): void;
  protected abstract onClick(e: PointerEvent, menu: boolean): void;
  protected abstract onHover(e: PointerEvent | null): void;
  /** Un geste sur autre chose que la caméra est en cours. */
  protected busy() {
    return false;
  }

  /** À appeler quand la vue est construite. */
  protected start() {
    const canvas = this.renderer.domElement;
    const { signal } = this.listeners;
    canvas.addEventListener("pointerdown", (e) => (this.pressed = { x: e.clientX, y: e.clientY }), { signal });
    canvas.addEventListener("pointerup", this.onRelease, { signal });
    canvas.addEventListener("pointermove", (e) => this.onHover(e.buttons === 0 ? e : null), { signal });
    canvas.addEventListener("pointerleave", () => this.onHover(null), { signal });
    window
      .matchMedia("(prefers-color-scheme: dark)")
      .addEventListener("change", () => this.applyTheme(), { signal });
    this.resizer.observe(this.host);
    this.resize();
    this.applyTheme();
  }

  destroy() {
    cancelAnimationFrame(this.frame);
    this.stopMoving();
    this.listeners.abort();
    this.resizer.disconnect();
    this.orbit.dispose();
    this.renderer.dispose();
    this.renderer.domElement.remove();
  }

  /** Recadre après un changement de contenu ou de taille, sauf si
   * l'utilisateur a choisi son point de vue. */
  reframe() {
    if (this.framing && !this.busy()) this.setView(this.framing);
  }

  /** Comment cadrer tout le contenu depuis une vue. `half` : demi-hauteur d'une
   * vue plane, `null` en 3D. */
  private shot(view: View) {
    const { from, margin, minDistance, minHalf } = this.options;
    const box = this.bounds();
    const center = box.getCenter(new THREE.Vector3());
    const size = box.getSize(new THREE.Vector3());
    const aspect = this.host.clientWidth / Math.max(1, this.host.clientHeight);
    const direction = view === "perspective" ? from.clone() : new THREE.Vector3(...(typeof view === "string" ? PLANES[view] : view));
    direction.normalize();
    const vertical = THREE.MathUtils.degToRad(this.perspective.fov) / 2;

    // Droit sur un axe, la vue est plane.
    const axis = direction.toArray().findIndex((v) => Math.abs(v) === 1);
    if (axis < 0) {
      const narrowest = Math.min(vertical, Math.atan(Math.tan(vertical) * aspect));
      const distance = Math.max(minDistance, (margin * size.length()) / 2 / Math.sin(narrowest));
      return { center, direction, distance, up: new THREE.Vector3(0, 0, 1), half: null };
    }
    // Largeur et hauteur à l'écran de chaque vue.
    const [w, h] = [[size.y, size.z], [size.x, size.z], [size.x, size.y]][axis];
    const half = Math.max(h / 2, w / aspect / 2, minHalf) * 1.2;
    const up = axis === 2 ? new THREE.Vector3(0, direction.z, 0) : new THREE.Vector3(0, 0, 1);
    return { center, direction, distance: half / Math.tan(vertical), up, half };
  }

  /** Cadre tout le contenu depuis la vue demandée. */
  setView(view: View) {
    this.stopMoving();
    this.framing = view;
    const { center, direction, distance, up, half } = this.shot(view);
    if (half === null) {
      this.useCamera(this.perspective);
      this.camera.position.copy(center).addScaledVector(direction, distance);
    } else {
      this.useCamera(this.ortho);
      this.ortho.userData.half = half;
      this.ortho.zoom = 1;
      this.ortho.up.copy(up);
      this.ortho.position.copy(center).addScaledVector(direction, this.options.far / 4);
      this.resize();
    }
    this.camera.lookAt(center);
    this.orbit.target.copy(center);
    this.orbit.update();
    this.invalidate();
  }

  /** Comme `setView`, en y tournant depuis la vue actuelle. */
  goTo(view: View) {
    if (window.matchMedia("(prefers-reduced-motion: reduce)").matches) return this.setView(view);
    const { center, direction, distance, up } = this.shot(view);
    this.moveTo({ ...anglesOf(direction, up), target: center, distance }, () => this.setView(view));
  }

  /** Le point de vue actuel, à rendre à `restore`. */
  save(): SavedView {
    const { target, ...pose } = this.pose();
    return { ...pose, target: target.toArray(), flat: this.camera === this.ortho };
  }

  /** Reprend un point de vue gardé. Il ne suit pas le contenu : c'est un choix de l'utilisateur. */
  restore({ flat, ...saved }: SavedView, animated = false) {
    const pose: Pose = { ...saved, target: new THREE.Vector3(...saved.target) };
    const arrive = () => {
      this.stopMoving();
      this.framing = null;
      this.place(pose);
      if (flat) this.flatten(pose);
    };
    if (!animated || window.matchMedia("(prefers-reduced-motion: reduce)").matches) return arrive();
    this.moveTo(pose, arrive);
  }

  /** La vue plane qui montre la même chose que la caméra 3D, à la même échelle. */
  private flatten({ azimuth, elevation, target, distance }: Pose) {
    const back = this.perspective.position.clone().sub(target).normalize();
    this.useCamera(this.ortho);
    this.ortho.userData.half = distance * Math.tan(THREE.MathUtils.degToRad(this.perspective.fov) / 2);
    this.ortho.zoom = 1;
    if (Math.abs(back.z) > 0.9999) {
      const side = -Math.sign(elevation);
      this.ortho.up.set(side * Math.cos(azimuth), side * Math.sin(azimuth), 0);
    } else this.ortho.up.set(0, 0, 1);
    this.ortho.position.copy(target).addScaledVector(back, this.options.far / 4);
    this.ortho.lookAt(target);
    this.resize();
    this.orbit.update();
    this.invalidate();
  }

  /** Y tourne depuis la vue actuelle, puis `arrive`. */
  private moveTo(to: Pose, arrive: () => void) {
    this.stopMoving();
    this.framing = null;
    const from = this.pose();
    // Par le plus court.
    const turn = Math.atan2(Math.sin(to.azimuth - from.azimuth), Math.cos(to.azimuth - from.azimuth));
    const { lerp } = THREE.MathUtils;
    const began = performance.now();
    const step = () => {
      const t = Math.min(1, (performance.now() - began) / MOVE_MS);
      if (t === 1) return arrive();
      const k = THREE.MathUtils.smoothstep(t, 0, 1);
      this.place({
        azimuth: from.azimuth + k * turn,
        elevation: lerp(from.elevation, to.elevation, k),
        target: from.target.clone().lerp(to.target, k),
        distance: from.distance * (to.distance / from.distance) ** k,
      });
      this.moving = requestAnimationFrame(step);
    };
    step();
  }

  /** Tourne autour du point visé, rad. Une vue plane passe en 3D, à la même échelle. */
  turn(azimuth: number, elevation: number) {
    this.stopMoving();
    this.framing = null;
    const pose = this.pose();
    this.place({
      ...pose,
      azimuth: pose.azimuth + azimuth,
      elevation: THREE.MathUtils.clamp(pose.elevation + elevation, -MAX_ELEVATION, MAX_ELEVATION),
    });
  }

  private stopMoving() {
    cancelAnimationFrame(this.moving);
  }

  /** D'où regarde la caméra. La distance d'une vue plane est celle qui, en 3D,
   * montre le point visé à la même échelle. */
  private pose(): Pose {
    this.camera.updateMatrixWorld();
    const [up, back] = [new THREE.Vector3(), new THREE.Vector3()];
    this.camera.matrixWorld.extractBasis(new THREE.Vector3(), up, back);
    const target = this.orbit.target.clone();
    const distance =
      this.camera === this.ortho
        ? this.ortho.top / this.ortho.zoom / Math.tan(THREE.MathUtils.degToRad(this.perspective.fov) / 2)
        : this.camera.position.distanceTo(target);
    return { ...anglesOf(back, up), target, distance };
  }

  private place({ azimuth, elevation, target, distance }: Pose) {
    this.useCamera(this.perspective);
    const [ca, sa, ce, se] = [Math.cos(azimuth), Math.sin(azimuth), Math.cos(elevation), Math.sin(elevation)];
    const camera = this.perspective;
    camera.position.set(ce * ca, ce * sa, se).multiplyScalar(distance).add(target);
    // À la verticale, z ne dit plus où est le haut de l'image.
    camera.up.set(-se * ca, -se * sa, ce);
    camera.lookAt(target);
    camera.up.set(0, 0, 1);
    this.orbit.target.copy(target);
    this.invalidate();
  }

  protected useCamera(camera: THREE.PerspectiveCamera | THREE.OrthographicCamera) {
    this.camera = camera;
    this.orbit.object = camera;
    // Une vue plane qui pivote n'en est plus une : on y garde glisser et zoom.
    const turns = camera === this.perspective;
    this.orbit.enableRotate = turns;
    this.orbit.mouseButtons.LEFT = turns ? THREE.MOUSE.ROTATE : THREE.MOUSE.PAN;
  }

  protected invalidate = () => {
    if (this.frame) return;
    this.frame = requestAnimationFrame(() => {
      this.frame = 0;
      this.renderer.render(this.scene, this.camera);
      this.onOrient?.(new THREE.Matrix3().setFromMatrix4(this.camera.matrixWorldInverse).toArray());
    });
  };

  private resize() {
    const [w, h] = [this.host.clientWidth, this.host.clientHeight];
    if (!w || !h) return;
    this.renderer.setSize(w, h);
    this.perspective.aspect = w / h;
    this.perspective.updateProjectionMatrix();
    const half = (this.ortho.userData.half as number | undefined) ?? 5 * this.options.minHalf;
    Object.assign(this.ortho, { left: (-half * w) / h, right: (half * w) / h, top: half, bottom: -half });
    this.ortho.updateProjectionMatrix();
    this.invalidate();
  }

  /** Grille au sol, `z` un peu sous le contenu pour ne pas scintiller avec lui. */
  protected grid(size: number, divisions: number, z: number) {
    const line = cssColor("--muted-foreground");
    const grid = new THREE.GridHelper(size, divisions, line, line);
    grid.rotation.x = Math.PI / 2;
    grid.position.z = z;
    grid.material.transparent = true;
    grid.material.opacity = 0.16;
    return grid;
  }

  protected pick(e: PointerEvent, objects: THREE.Object3D[]): THREE.Intersection | null {
    const rect = this.renderer.domElement.getBoundingClientRect();
    const at = new THREE.Vector2(
      ((e.clientX - rect.left) / rect.width) * 2 - 1,
      -((e.clientY - rect.top) / rect.height) * 2 + 1,
    );
    this.raycaster.setFromCamera(at, this.camera);
    return this.raycaster.intersectObjects(objects, false)[0] ?? null;
  }

  private onRelease = (e: PointerEvent) => {
    const start = this.pressed;
    this.pressed = null;
    const menu = e.button === 2 || (e.button === 0 && e.ctrlKey);
    if (!start || this.busy() || (!menu && e.button !== 0)) return;
    if (Math.hypot(e.clientX - start.x, e.clientY - start.y) > CLICK_TOLERANCE_PX) return;
    this.onClick(e, menu);
  };
}
