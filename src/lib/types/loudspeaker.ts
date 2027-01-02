// Miroir de `grappe_loudspeaker`. Repère de l'enceinte : x avant, y gauche,
// z haut, mm. Azimut positif vers la gauche, élévation vers le haut.

import type { SourceKind } from "@/lib/sources";
import type { Point3 } from "./acoustics";
import type { PartKind } from "./rigging";

export interface MeshPlacement {
  file: string;
  /** Taille d'une unité du fichier, mm. */
  unitMm: number;
  /** Autour de x, y puis z. */
  rotationDeg: Point3;
  offsetMm: Point3;
}
export interface AcousticOrigin {
  id: string;
  name: string;
  positionMm: Point3;
  azimuthDeg: number;
  elevationDeg: number;
}
export type MeasurementLevel = { kind: "spl"; inputVolts: number } | { kind: "relative" };
/** Ce qu'on peut déduire d'un relevé partiel. */
export type Symmetry = "none" | "leftRight" | "topBottom" | "quarter";
/** La réponse dans l'axe, trajet retiré de la phase. */
export interface AxisCurve {
  frequenciesHz: number[];
  levelsDb: number[];
  phasesDeg: number[] | null;
  distanceM: number;
}
/** Un relevé : une voie, une origine, des milliers de positions s'il le faut. */
export interface MeasurementSet {
  id: string;
  name: string;
  originId: string;
  level: MeasurementLevel;
  /** Ce qui jouait. */
  way: string;
  symmetry: Symmetry;
  /** Fréquences où la prédiction s'en sert ; `null` : seulement consulté. */
  predictionHz: [number, number] | null;
  /** Polaires ramenées à l'infini : la distance des micros ne compte pas. */
  farField: boolean;
  /** Présente : le ballon fabriqué reprend cette réponse. */
  axis?: AxisCurve;
  /** Sorti de l'enceinte simulée de l'assistant. */
  simulated?: boolean;
  source: string;
  positions: number;
  bandHz: [number, number];
  hasPhase: boolean;
}
export interface SpeakerData {
  formatVersion: number;
  speakerId: string;
  mesh: MeshPlacement | null;
  origins: AcousticOrigin[];
  measurements: MeasurementSet[];
  /** Importés ou fabriqués : la prédiction ne lit qu'eux. */
  balloons?: BalloonFile;
}
/** Un `.grain` à ballons complexes, gardé tel quel dans le dossier. */
export interface BalloonFile {
  file: string;
  source: string;
  /** Version qui joue ; `null` : il n'en a qu'une. */
  variant: string | null;
  variants: string[];
  bandHz: [number, number];
  synthetic: boolean;
  /** Fabriqué par l'application ; absent s'il est importé. */
  madeFrom?: string;
}
/** Ce que contient un GLL d'EASE : une même enceinte y est souvent décrite plusieurs fois. */
export interface GllContent {
  ticket: number;
  file: string;
  company: string;
  boxes: GllBox[];
  frames: GllFrame[];
  /** Les pièces déjà prises dans ce GLL en ligne, à mettre à jour. */
  imported: string[];
}
/** D'où vient un fichier en ligne : le GLL d'un constructeur, ou une graine, des pièces entières. */
export type OnlineSource = "gll" | "grain";
/** Ce que propose une marque, en ligne. */
export interface OnlineBrand {
  id: string;
  name: string;
  files: OnlineFile[];
}
export interface OnlineFile {
  source: OnlineSource;
  /** Celle de la marque, pour cette provenance. */
  version: string;
  id: string;
  name: string;
  /** Le nom que lui donne le constructeur. */
  file: string;
  bytes: number;
  sha256: string;
  /** `outdated` : importé dans une version précédente. */
  status: "new" | "imported" | "outdated";
  /** Rangés par type. Vide : son contenu n'est pas décrit. */
  models: GllModel[];
  bumpers: number;
  /** Barres de déport : une graine seulement. */
  bars: number;
}
/** Une graine téléchargée, à ouvrir comme un fichier reçu. */
export interface ReceivedGrain {
  path: string;
  /** Les pièces déjà prises dans cette graine, à mettre à jour. */
  imported: string[];
}
/** Une enceinte d'un GLL, toutes ses versions réunies : « K2 » pour K2 70 et K2 110. */
export interface GllModel {
  name: string;
  kind: SourceKind;
  versions: number;
  /** Largeur, hauteur, profondeur. */
  sizeMm: [number, number, number] | null;
  massKg: number | null;
  bandHz: [number, number];
  /** De la version la plus serrée à la plus large. */
  horizontalDeg: [number, number] | null;
  /** Absente pour une boîte de grappe : c'est la grappe qui la fait. */
  verticalDeg: [number, number] | null;
}
/** Un cadre d'accroche, dont on peut faire un bumper. */
export interface GllFrame {
  name: string;
  massKg: number | null;
  /** Trous de levage donnés par le fichier. 0 : ils seront proposés. */
  pickups: number;
  /** Rang des boîtes de grappe qui s'y suspendent. */
  boxes: number[];
}
/** `keep` : celle de la bibliothèque reste telle quelle. */
export type GllAction = "add" | "replace" | "copy" | "keep";
/** Ce qu'on prend dans un GLL, et l'identifiant de la nouvelle pièce ou de celle qui existe. */
export interface GllWanted {
  index: number;
  id: string;
  action: GllAction;
}
/** La pièce de la bibliothèque qui porte déjà ce nom. */
export interface GllExisting {
  kind: PartKind;
  id: string;
  brand: string;
  /** Le nom que prendrait une copie. */
  copyName: string;
  replaceable: boolean;
}
export interface GllBox {
  name: string;
  detail: string;
  /** Largeur, hauteur, profondeur. */
  sizeMm: [number, number, number] | null;
  massKg: number | null;
  sources: number;
  /** Pourquoi elle ne s'importe pas. */
  refusal: string | null;
}
export interface MeasuredResponse {
  frequenciesHz: number[];
  levelsDb: number[];
  phasesDeg: number[] | null;
}

export type RiggingRole = "hinge" | "crown" | "anchor" | "latch";
export interface RiggingPoint {
  name: string;
  role: RiggingRole;
  /** Flanc gauche, puis droit. */
  positionsMm: [Point3, Point3];
}
export interface SpeakerView {
  id: string;
  name: string;
  kind: "lineSource" | "cca" | "pointSource" | "subwoofer";
  /** Largeur, hauteur, profondeur. */
  sizeMm: Point3;
  massKg: number;
  centreOfGravityMm: Point3 | null;
  cornersMm: Point3[];
  /** Centre de la face avant : l'origine qu'utilise la prédiction. */
  frontMm: Point3;
  rigging: RiggingPoint[];
  splaysDeg: number[];
  origins: { id: string; positionMm: Point3; axes: [Point3, Point3, Point3] }[];
  /** Bouche d'un guide : une ligne verticale. `null` : source ponctuelle. */
  mouth: { centreMm: Point3; heightMm: number; radiusMm: number | null; halfCoverageDeg: number; omniBelowHz: number | null } | null;
}

export type AngleSource = { kind: "column"; index: number } | { kind: "fixed"; deg: number };
/** Où est le micro, vu de l'origine : positif à gauche et en haut. */
export interface MicAngles {
  horizontalDeg: number;
  verticalDeg: number;
  distanceM: number;
}
/** Deux angles d'un nom : horizontal et vertical, ou hors axe et rotation. */
export type AngleSystem = "horizontalVertical" | "offAxisRotation";
export interface NamedPlacement {
  kind: "names";
  system: AngleSystem;
  angles: [AngleSource, AngleSource];
  distanceM: number;
}
export type MicPlacement = NamedPlacement | { kind: "list"; mics: MicAngles[] };
export interface ImportPreview {
  curves: number;
  firstName: string;
  /** La place que dit chaque nom, sinon dans l'axe ; vide s'il y a trop de courbes. */
  guessed: { name: string; mic: MicAngles; found: boolean }[];
  /** Nombres trouvés dans les noms. */
  columns: { label: string; min: number; max: number }[];
  placement: NamedPlacement;
  bandHz: [number, number];
  hasPhase: boolean;
  relative: boolean;
  errors: { file: string; reason: string }[];
  source: string;
}
export interface AngleAxis {
  count: number;
  min: number;
  max: number;
  step: number | null;
}
export interface Arrangement {
  positions: number;
  /** Dans le système du placement. */
  axes: [AngleAxis, AngleAxis];
  duplicates: number;
  symmetry: Symmetry;
}
/** Ce que l'utilisateur dit d'un relevé, importé ou mesuré. */
export interface NewSetFields {
  id: string;
  name: string;
  originId: string;
  way: string;
  level: MeasurementLevel;
  symmetry: Symmetry;
  predictionHz: [number, number] | null;
  farField: boolean;
  /** Le ballon reprend aussi la réponse dans l'axe, s'il y en a une. */
  axis: boolean;
  source: string;
}
export interface NewMeasurementSet extends NewSetFields {
  placement: MicPlacement;
}

export interface DirectivityCut {
  plane: "horizontal" | "vertical";
  points: { angleDeg: number; index: number }[];
  coverageDeg: (number | null)[];
}
/** Ne dépend pas de la fréquence, sauf `peakDb` et `coverageDeg` : un par bande. */
export interface Directivity {
  angles: MicAngles[];
  /** Vue de l'origine : avant, gauche, haut. */
  directions: Point3[];
  triangles: number[];
  onAxis: number;
  /** `null` : aucune position mesurée. */
  peakDb: (number | null)[];
  cuts: DirectivityCut[];
  /** Ballon de la prédiction : ce qui est mesuré, et ce qui est supposé. */
  notes?: string[];
}
/** `db[bande * positions + position]` ; NaN : pas mesurée. */
export interface Levels {
  frequenciesHz: Float32Array;
  positions: number;
  db: Float32Array;
}
