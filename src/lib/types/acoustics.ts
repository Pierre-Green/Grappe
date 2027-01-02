// --- Prédiction acoustique 3D (`grappe_acoustics`) ----------------------
// Repère de la scène, en mètres : x vers le public, y vers la gauche, z en haut.

import type { Cluster, Compartment } from "./rigging";

/** `DVec3` de glam : sérialisé en tableau. */
export type Point3 = [number, number, number];

export interface Atmosphere {
  temperatureC: number;
  humidityPct: number;
  pressureKpa: number;
}

/** Canal du programme. */
export type Channel = "L" | "R";
/** Ce qu'une source reçoit du programme ; un canal absent vaut −∞ dB. */
export type Matrix = { channel: Channel; gainDb: number }[];

export interface PlacedArray {
  id: string;
  name: string;
  clusterId: string;
  x: number;
  y: number;
  /** m ; `null` = la hauteur enregistrée sur la grappe. */
  bumperHeight: number | null;
  azimuthDeg: number;
  gainDb: number;
  matrix: Matrix;
  delayMs: number;
  inverted: boolean;
  enabled: boolean;
}

export type CabinetKind = "pointSource" | "subwoofer";

/** Enceinte posée seule : pas de rigging, une fiche suffit. */
export interface CabinetModel {
  id: string;
  name: string;
  /** Marque, pour ranger la bibliothèque. */
  brand?: string;
  kind: CabinetKind;
  /** mm */
  width: number;
  height: number;
  depth: number;
  massKg: number;
  /** Bande utile, −6 dB aux deux bornes. */
  bandHz: [number, number];
  coverageHorizontalDeg: number;
  coverageVerticalDeg: number;
}

export type SubModule = "single" | "endfire" | "gradient" | "flipped";
export type SubRowShape = "line" | "arc" | "virtualArc";

/** Un module directif, répété en rangée ; une cote inutile au montage est gardée sans effet. */
export interface SubSetup {
  module: SubModule;
  depthCount: number;
  depthSpacingM: number;
  balanced: boolean;
  shape: SubRowShape;
  count: number;
  spacingM: number;
  angleDeg: number;
}

export interface PlacedCabinet {
  id: string;
  name: string;
  modelId: string;
  x: number;
  y: number;
  /** Altitude du dessous, m. */
  z: number;
  azimuthDeg: number;
  /** Positif : nez vers le bas. */
  tiltDeg: number;
  gainDb: number;
  matrix: Matrix;
  delayMs: number;
  inverted: boolean;
  enabled: boolean;
  /** Subs : plusieurs caisses réglées ensemble ; `null` : une seule. */
  setup: SubSetup | null;
}

export type SurfaceRole = "audience" | "wall" | "avoid";

export interface Surface {
  id: string;
  name: string;
  role: SurfaceRole;
  x: number;
  y: number;
  z: number;
  azimuthDeg: number;
  inclineDeg: number;
  length: number;
  frontWidth: number;
  rearWidth: number;
  earHeight: number;
  enabled: boolean;
  /** Plafond, dB par rapport à la moyenne du public ; `null` : aucun. */
  maxRelativeDb: number | null;
  /** Niveaux voulus aux bords avant et arrière, dB(A) ; `null` : selon les subs. */
  targetLevelsDba: [number, number] | null;
}

/** Une place d'écoute fixe : on y lit la réponse, on y écoute la salle. */
export interface Mic {
  id: string;
  name: string;
  /** Position de la capsule, m. */
  x: number;
  y: number;
  z: number;
}

/** Un modèle 3D posé dans la salle : décor, mur, bâtiment. Avec un matériau, il renvoie le son. */
export interface Scenery {
  id: string;
  name: string;
  /** Empreinte du GLB allégé, dans l'unité et les axes du fichier d'origine. */
  file: string;
  unitMm: number;
  /** Bascule autour de x puis de y : redresse un fichier dont le haut n'est pas z. */
  tiltDeg: [number, number];
  /** Milieu de l'emprise au sol et altitude du dessous, m. */
  x: number;
  y: number;
  z: number;
  azimuthDeg: number;
  /** De 0 à 1. */
  opacity: number;
  /** `null` : un simple décor. */
  materialId: string | null;
  /** Épaisseur des parois d'un objet creux, mm ; `null` : plein. */
  wallMm: number | null;
  enabled: boolean;
}

/** La matière d'un obstacle, sans son épaisseur : c'est l'objet qui la donne. */
export type Matter = {
  densityKgM3: number;
  /** Proposée pour les parois d'un objet creux, mm. */
  thicknessMm: number;
} & (
  | { kind: "solid"; soundSpeedMS: number; lossFactor: number }
  /** Pa·s/m² */
  | { kind: "porous"; flowResistivity: number }
);

export interface Material {
  id: string;
  name: string;
  family: "masonry" | "wood" | "metal" | "glass" | "membrane" | "absorber" | "ground" | "audience" | "other";
  /** `null` : inconnue. */
  matter: Matter | null;
  /** De 0 à 1, par octave de 125 Hz à 4 kHz. */
  absorption: number[];
  scattering: number[];
  /** D'où viennent les chiffres de la surface. */
  basis: "measured" | "usual" | "estimated";
  note: string;
}

/** Une paroi d'une épaisseur donnée. */
export interface Wall {
  massKgM2: number;
  bandsHz: number[];
  /** Ce que le son perd en la traversant, dB. */
  throughDb: number[];
}

export interface TargetCurve {
  levelDba: number;
  points: { frequencyHz: number; gainDb: number }[];
}

/** Une target par niveau d'écoute, pour un même style. */
export interface TargetGroup {
  id: string;
  name: string;
  curves: TargetCurve[];
}

export interface SceneTarget {
  groupId: string;
  levelDba: number;
  referenceM: number;
  dropPerDoublingDb: number;
}

export interface AutofilterSettings {
  enabled: boolean;
  /** Les FIR restent à plat en dessous, Hz. */
  firMinHz: number;
  sampleRateHz: number;
  /** Coefficients de chaque FIR. */
  taps: number;
  maxAttenuationDb: number;
  boxesPerChannel: number;
}

/** Comment les sources se calent entre elles : pour de vrai, idéalement de chaque côté sans
 *  toucher à l'écart gauche/droite, ou idéalement partout. */
export type Phase = "real" | "sides" | "ideal";

export interface Scene {
  id: string;
  name: string;
  atmosphere: Atmosphere;
  /** Le matériau du sol, plat à l'altitude 0 ; `null` : il ne renvoie rien. */
  groundMaterialId: string | null;
  /** Le grave se calcule comme une onde. */
  waves: boolean;
  phase: Phase;
  /** Les montages du projet, posés dans la salle ou non. */
  clusters: Cluster[];
  arrays: PlacedArray[];
  cabinets: PlacedCabinet[];
  surfaces: Surface[];
  mics: Mic[];
  scenery: Scenery[];
  autofilter: AutofilterSettings;
  target: SceneTarget | null;
  /** Ordre, groupes, masqués et verrouillés (voir `useLayers`). */
  layers: Layer[];
}

/** Un objet de la scène, désigné par son id, ou un groupe. */
export interface Layer {
  id: string;
  /** Affichage seulement : il compte toujours dans le calcul. */
  hidden: boolean;
  locked: boolean;
  group: LayerGroup | null;
}
export interface LayerGroup {
  name: string;
  /** `false` : son contenu ne compte plus dans l'acoustique. */
  enabled: boolean;
  collapsed: boolean;
  layers: Layer[];
}

interface ListedProject {
  id: string;
  name: string;
}
/** Ce que montre le menu Fichier. */
export interface ProjectList {
  /** Fichiers, par leur chemin. */
  recent: ListedProject[];
  opened: boolean;
}

/** Projets que l'application gardait sans fichier. */
export interface MovedDrafts {
  files: { id: string; path: string }[];
  problems: string[];
}

/** Un projet d'exemple, à télécharger. */
export interface ExampleProject {
  id: string;
  name: string;
  description: string;
  bytes: number;
  /** Les enceintes qu'il utilise. */
  speakers: string[];
}

/** Gain qui amène une source à la target dans sa zone. */
export interface GainProposal {
  /** Grappe ou enceinte posée. */
  id: string;
  status: "reference" | "proposed" | "covered" | "noZone";
  gainDb: number | null;
}

export type BandSelection = { kind: "wide" } | { kind: "thirdOctave"; frequencyHz: number };

export interface BoxView {
  name: string;
  modelId: string;
  /** Origine du repère de l'enceinte, au centre de la caisse. */
  center: Point3;
  up: Point3;
  /** Flanc gauche (0-3) puis flanc droit (4-7), même ordre que `outline`. */
  corners: Point3[];
  origin: Point3;
  axis: Point3;
  /** Un sub ne vise rien : son axe ne se dessine pas. */
  sub: boolean;
}

export interface ArrayView {
  id: string;
  boxes: BoxView[];
  bumper: Point3[] | null;
  bumperHeight: number | null;
  loads: ArrayLoads | null;
  error: string | null;
}

/** Ce que porte la structure : résumé du même calcul que la vue des charges. */
export interface ArrayLoads {
  compartment: Compartment;
  massKg: number;
  /** Points de levage ; vide pour un stack. */
  hoists: Hoist[];
  /** 1 = limite. */
  utilizationWorst: number;
  /** La pièce qui atteint ce taux. */
  governing: string;
  toConfirm?: string[];
  /** Enceintes sans goupilles ni tôles déclarées : la grappe n'est pas vérifiée. */
  withoutHardware?: string[];
}

export interface Hoist {
  label: string;
  point: Point3;
  tensionN: number;
  loadKg: number;
  /** `null` : pull-back, sans charge maximale déclarée. */
  wllKg: number | null;
  overloaded: boolean;
}

/** Ce qu'on règle sur le processeur pour une caisse, tout compris. */
export interface SubDrive {
  delayMs: number;
  gainDb: number;
  inverted: boolean;
  reversed: boolean;
}

export interface CabinetView {
  id: string;
  boxes: BoxView[];
  /** Une par caisse d'un montage de subs ; vide pour une enceinte seule. */
  drives: SubDrive[];
  warning: string | null;
  error: string | null;
}

export interface LevelStats {
  minDb: number;
  maxDb: number;
  meanDb: number;
  stdDb: number;
}

export interface SurfaceLevels {
  id: string;
  columns: number;
  rows: number;
  /** x, y, z à plat, par lignes de `columns` points. */
  points: number[];
  levelsDb: number[];
  stats: LevelStats | null;
  target: SurfaceTarget | null;
}

export interface SurfaceTarget {
  /** Écart de chaque point à ce que la target admet, dB. */
  errorsDb: number[];
  edgesDba: [number, number];
  errorDb: number | null;
}

export interface PredictionResult {
  arrays: ArrayView[];
  cabinets: CabinetView[];
  surfaces: SurfaceLevels[];
  /** Hors du calcul : leur forme seule, sans niveau. */
  excluded: SurfaceLevels[];
  slice: SurfaceLevels | null;
  referenceDb: number | null;
  speedOfSound: number;
  assumptions: string[];
}

export interface FilterSet {
  bandsHz: number[];
  /** Grappes et enceintes posées seules, par leur id. `gainsDb[boîte][bande]`, du haut vers le bas. */
  arrays: { arrayId: string; gainsDb: number[][] }[];
  /** Correction de timbre commune, que l'export met dans les FIR ; vide sans target. */
  commonDb: number[];
  lowEq: Peq[];
}

/** Dépassement le plus fort, dB ; négatif : marge restante. */
export interface Overshoot {
  db: number;
  frequencyHz: number;
}

export interface CapReport {
  surfaceId: string;
  limitDb: number;
  controlled: Overshoot;
  below: Overshoot;
}

export interface TargetReport {
  errorBeforeDb: number;
  errorAfterDb: number;
  nearErrorDb: number;
  farErrorDb: number;
  levelOffsetDb: number;
  boostLimitedFromHz: number | null;
}

/** Filtre du second ordre (RBJ). */
export interface Peq {
  kind: "bell" | "lowShelf";
  /** Centre d'une cloche, mi-gain d'un shelf. */
  frequencyHz: number;
  gainDb: number;
  q: number;
}
export interface LowFilter extends Peq {
  /** Largeur d'une cloche à la moitié de son gain ; `null` pour un shelf. */
  octaves: number | null;
}
export interface AutofilterResult {
  filters: FilterSet;
  /** Où va la correction commune ; `null` sans target. */
  timbre: {
    /** Baisse des FIR à reporter sur les voies qui n'en ont pas, dB. */
    headroomDb: number;
    /** Filtres IIR de la voie grave. */
    low: LowFilter[];
  } | null;
  startHz: number;
  fullHz: number;
  stdBeforeDb: number;
  stdAfterDb: number;
  levelChangeDb: number;
  target: TargetReport | null;
  caps: CapReport[];
}

/** Un calcul d'ondes fini. */
export interface WavesView {
  /** À donner aux cartes et à la réponse de la même scène. */
  id: number;
  engine: string;
  topHz: number;
  tookS: number;
  cutShort: boolean;
}

export interface PointResponse {
  frequenciesHz: number[];
  levelsDb: number[];
  targetDb: number[] | null;
  targetLevelDba: number | null;
}
