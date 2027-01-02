// Pièces, grappes et résultats de la statique.

import type { Vec3 } from "./ansys";
import type { CabinetKind } from "./acoustics";
import type { Attachments } from "./equipment";

export type Compartment = "flown" | "stacked";
export type CrownRow = "ext" | "int";

export interface Vec2 {
  x: number;
  y: number;
}

export interface Hinge {
  x: number;
  y: number;
  /** Distance verticale centre à centre au splay 0 : `2*y + entraxe de bielle`. */
  jointSeparation: number;
  /** Recul du trou de charnière depuis la face avant (`e_perp`, EN 1993-1-8 t.3.9). */
  edgePerp: number;
}

/** Trou de la barre arrière, repère barre : `[abscisse depuis le petit bout
 * (côté verrou), déport latéral positif vers l'avant]`, mm. */
export type BarHole = [number, number];

export interface BarHoles {
  latch: BarHole;
  anchor: BarHole;
  /** Trou de couronne des splays impairs (couronne intérieure), déporté. */
  up660: BarHole;
  /** Trou de couronne des splays pairs (couronne extérieure), sur l'axe. */
  up680: BarHole;
}

export interface RearBar {
  thickness: number;
  length: number;
  /** Profil de largeur `[abscisse, largeur]`, interpolé linéairement. */
  widthProfile: [number, number][];
  /** Distance de l'axe des trous au bord arrière, rectiligne. */
  rearEdgeOffset: number;
  holeDiameter: number;
  holes: BarHoles;
  massKg: number;
  yieldStrength: number;
  ultimateStrength: number;
}

/** Trou coté en polaire depuis HT : rayon et angle, comme sur le plan. */
export interface PolarHole {
  radius: number;
  angleDeg: number;
}

export interface Crown {
  radius: number;
  delta: number;
  splay0Angle: number;
  /** Splays percés sur la rangée **intérieure**, en retrait de `delta`. Tout
   * splay absent de cette liste est sur la rangée extérieure.
   *
   * Déclaré, jamais déduit : la règle précédente lisait la parité du splay
   * arrondi, ce qui rangeait un 10,5° par un arrondi que personne n'avait
   * choisi. Le perçage est une donnée du plan de l'enceinte. */
  innerSplays: number[];
}

/**
 * Nature du front rayonné par le guide. C'est elle qui décide des critères WST
 * applicables : le critère 5 ne juge que des fronts plans anglés.
 */
export type WaveguideFront = "isophase" | "constantCurvature";

/**
 * Ce qu'on a réellement relevé du guide, par identification d'un modèle
 * d'ouverture sur des polaires simulées ou mesurées.
 *
 * Front **plan** : `acousticMouthHeightMm` est le `D` équivalent qui pilote le
 * critère 5. Front **courbé** : les deux premiers champs sont corrélés par
 * l'ajustement, seul leur rapport `D/R` — le secteur — est déterminé, et le `D`
 * identifié n'est alors PAS une hauteur de bouche.
 */
export interface GuideMeasurement {
  acousticMouthHeightMm: number;
  /** Rayon du front identifié, m. `null` = front strictement plan. */
  wavefrontRadiusM: number | null;
  /** `(Hz, dB)` au bord du secteur, relatifs à l'axe. */
  edgeLevelDb: [number, number][];
}

export interface SpeakerAcoustics {
  fs: number;
  directivityHorizontal: number;
  /** Ouverture verticale d'une caisse seule, degrés. Pour un guide à courbure
   * constante, c'est le secteur θ rayonné, donc le splay maximal exploitable.
   * 0 pour un front isophase. */
  directivityVertical: number;
  wgFront: WaveguideFront;
  /** Hauteur de bouche du guide, mm — le `D` des critères WST.
   * 0 = non renseignée. */
  wgOutputHeight: number;
  /** Niveau du guide à la moitié de son secteur (dB, négatif). −6 dB donne un
   * raccord plat entre deux caisses voisines. */
  wgLevelAtHalfCoverageDb: number;
  /** Secteur encore rayonné par un guide **isophase**, degrés. 0 = front
   * parfaitement plan. C'est lui qui décale l'angle de raccord vers une caisse
   * à guide courbé, par tangence des deux fronts. */
  wgIsophaseSectorDeg: number;
  /** Relevé d'identification du guide, quand il existe. */
  guideMeasurement: GuideMeasurement | null;
  /** Raccord sous lequel jouent les haut-parleurs de grave, tenus pour omnidirectionnels, Hz. */
  omniBelowHz: number | null;
  /** Enceinte sans guide qui se vole : sub ou point source. `null` : un guide. */
  direct: { kind: CabinetKind; bandHz: [number, number] } | null;
}

/** Plage de splay recommandée pour une jonction, en degrés. Hors plage, la
 * jonction reste mécaniquement valable : elle est seulement signalée comme non
 * optimale acoustiquement. */
export interface SplayRange {
  minDeg: number;
  maxDeg: number;
}

/** Ce qui peut être accroché directement SOUS une enceinte donnée. La relation
 * est déclarée dans un seul sens (vers le bas) : « ce qui peut aller
 * au-dessus » se déduit en balayant les modèles qui déclarent celui-ci. */
export interface BelowCompatibility {
  speakerModelId: string;
  flown: boolean;
  stacked: boolean;
  recommendedSplay: SplayRange | null;
}

// Mécanique aplatie au premier niveau (`#[serde(flatten)]` côté Rust). Chaque
// modèle est une enceinte à part entière (SA303-ISOPHASE, SA303-CCA, renfort
// de grave, ...) : ce qui les relie, c'est `compatibleBelow`.
export interface SpeakerModel {
  id: string;
  name: string;
  /** Marque, pour ranger la bibliothèque. */
  brand?: string;
  /** Largeur hors tout, mm : dessin 3D seulement. */
  width: number;
  depth: number;
  height: number;
  totalVerticalAngle: number;
  massKg: number;
  cg: [number, number];
  hinge: Hinge;
  crown: Crown;
  /** Verrou et ancrage, en polaire depuis HT : le verrou n'est plus sur le
   * cercle de couronne, chaque trou porte son rayon. */
  latch: PolarHole;
  anchor: PolarHole;
  /** Entraxe ancrage-verrou, mm. */
  latchOffset: number;
  splayGrid: number[];
  frameHoleSplay: number;
  /** Abscisse de la face arrière du caisson, repère enceinte. */
  rearFaceX: number;
  rearBar: RearBar;
  /** Absent tant que personne ne les a données : les charges restent non vérifiées. */
  hardware?: RiggingHardware;
  acoustics: SpeakerAcoustics;
  compatibleBelow: BelowCompatibility[];
  attachments?: Attachments;
  /** Étiquettes de rangement, comme une gamme. */
  tags?: string[];
  /** Cotes de départ, jamais relues : les charges sont provisoires. */
  toConfirm?: boolean;
}

export interface JointSetting {
  splay: number;
}

/** Identifiants des composants livrés avec le logiciel. Immuables dans
 * l'application : seule une mise à jour les modifie. */
/** Familles qui ont un éditeur. */
export type PartKind = "speakers" | "cabinets" | "bumpers" | "bumperBars";

/** Un fichier du dossier de données que le logiciel ne sait pas lire. */
export interface Unreadable {
  kind: PartKind | "scenes" | "targets" | "materials" | "sounds";
  path: string;
  reason: string;
}

/** Une famille que le logiciel ne livre pas est absente : les enceintes, par exemple. */
export interface BuiltinIds {
  speakers?: string[];
  bumpers?: string[];
  bumperBars?: string[];
  targets?: string[];
  materials?: string[];
  cabinets?: string[];
}

export interface Cluster {
  id: string;
  name: string;
  /** Une enceinte par position, du haut vers le bas : une grappe est
   * hétérogène. Compte exactement une entrée de plus que `joints`. */
  speakerModelIds: string[];
  compartment: Compartment;
  /** Du haut vers le bas : exactement `speakerModelIds.length - 1`. */
  joints: JointSetting[];
  imposedTilt: number | null;
  /** Direction du pull-back (degrés, convention §2 : **180° = vers le
   * haut**), dans 180° ± `Settings.pullBackToleranceDeg`. `null` : le solveur
   * suggère la verticale. */
  pullBackAngle: number | null;
  /** Pull-back activé à la main, pour répartir la charge. Demande une
   * assiette imposée. Sans effet quand il est de toute façon obligatoire, et
   * en stack. */
  pullBackEnabled: boolean;
  /** Tension voulue dans le pull-back, N (même base que les efforts
   * affichés, poids × k_dyn), qu'il soit choisi ou obligatoire. Ramenée dans
   * `BumperView.pullBackTensionRangeN`. `null` : celle qui tient exactement
   * l'assiette. */
  manualPullBackTensionN: number | null;
  /** Vol : famille d'accroche et nombre de points. Le trou est toujours
   * choisi par le solveur. */
  rigging: RiggingRequest;
  /** Bumper utilisé pour dériver le point d'accroche en vol ou comme support
   * en stack. Obligatoire : il n'existe pas de repli manuel. */
  bumperModelId: string;
  /** Altitude du **dessous** du bumper au-dessus du sol, mm. En stack, 0 = posé
   * au sol ; en vol, c'est la hauteur d'accroche. N'entre dans aucun calcul
   * d'effort : elle situe l'ensemble dans l'espace. */
  bumperHeight: number;
}

export interface BumperCompatibility {
  speakerModelId: string;
  flown: boolean;
  stacked: boolean;
}

/** Perçage des deux pions du bumper, coté depuis ses bords comme sur le plan.
 * C'est du perçage déclaré : ni déduit de la quincaillerie de l'enceinte, ni
 * reconstruit à l'écran. */
export interface BumperPins {
  /** Recul du pion avant depuis la face avant, mm. */
  frontFromFrontMm: number;
  /** Avancée du pion arrière depuis la face arrière, mm. */
  rearFromRearMm: number;
  /** Hauteur des deux pions au-dessus du dessous du bumper, mm. Cote de
   * dessin et de stack : en vol, c'est la bielle qui place le bumper. */
  heightFromBottomMm: number;
}

/** Barre arrière du bumper : elle descend de son trou haut et se boulonne au
 * caisson de référence par sa paire ancrage/verrou, comme la barre arrière
 * d'une jonction. C'est son bras qui fixe ce que la paire encaisse.
 *
 * Elle existe en plusieurs longueurs, une par inclinaison — c'est ainsi qu'on
 * penche la première tête en stack. Le vol monte toujours celle à 0°. */
export interface BumperRearBar {
  /** Inclinaison de la barre par rapport au bumper, degrés. 0° en vol. */
  tiltDeg: number;
  /** Abscisse du trou haut depuis l'ancrage, le long de l'axe de la paire, mm. */
  topHoleAlongMm: number;
  /** Déport du trou haut en travers de cet axe, mm, positif vers l'avant. */
  topHoleLateralMm: number;
}

export interface BumperModel {
  id: string;
  name: string;
  brand?: string;
  depth: number;
  /** Largeur, mm, pour le dessin. Absente : celle de l'enceinte. */
  width?: number;
  /** Recul de son milieu derrière celui de l'enceinte, mm. Pour un bumper de GLL. */
  offsetMm?: number;
  height: number;
  pins: BumperPins;
  /** Longueur utile de la bielle de pivot avant, mm : entraxe entre la
   * charnière haute du caisson et la goupille haute, dans le bumper. Avec le
   * trou haut de la barre, c'est elle qui place le bumper en vol — le perçage
   * coté depuis les bords ne sert plus qu'au dessin et au stack. */
  pivotBarUsableLengthMm: number;
  /** Barres arrière disponibles, une par inclinaison. */
  rearBars: BumperRearBar[];
  /** Trous de manille et trous de liaison de la barre, repère bumper
   * (origine au centre du dessous, x vers l'arrière, y vers le haut). */
  rigging: BumperRigging;
  compatibleSpeakers: BumperCompatibility[];
  attachments?: Attachments;
  tags?: string[];
  /** Jour entre le dessous du bumper et le dessus de l'enceinte du haut, mm. */
  speakerGapMm?: number;
  /** Sa barre de déport. Absent : celle qui le nomme, s'il y en a une. */
  bumperBarId?: string;
  /** Masse, CG et repère du modèle CAO / Ansys. */
  cad?: BumperCad | null;
  /** Cotes de départ, jamais relues : les charges sont provisoires. */
  toConfirm?: boolean;
}

/** Repère bumper → CAO : X = 0, Y = x + yOffsetMm, Z = y + zOffsetMm. */
export interface BumperCad {
  massKg: number;
  cgMm: Vec3;
  yOffsetMm: number;
  zOffsetMm: number;
  pinFlankXMm: number | null;
  verified: boolean;
}

export interface BumperRigging {
  shackleHoles: [number, number][];
  barLinkHoles: [number, number][];
  /** Absente : inconnue, donc jamais vérifiée. */
  wllKg?: number;
}

export interface BumperBarGeometry {
  /** Repère barre : origine au centre, x le long de la barre, sens normal. */
  pickupHoles: [number, number][];
  linkPins: [[number, number], [number, number]];
  wllKg: number;
}

export type RiggingSupport = "auto" | "bumper" | "bar";

export interface RiggingRequest {
  support: RiggingSupport;
  /** 1 ou 2 moteurs. */
  points: number;
  /** Montage imposé, indice dans `RiggingView.barMounts`. */
  barMountIndex: number | null;
}

export interface BumperBarCompatibility {
  bumperModelId: string;
}

export interface BumperBarModel {
  id: string;
  name: string;
  /** Vide ou absent : sans marque. */
  brand?: string;
  geometry: BumperBarGeometry;
  compatibleBumpers: BumperBarCompatibility[];
  /** Masse et CG (repère barre) de la barre seule. */
  mass?: { massKg: number; cgMm: [number, number] } | null;
  /** Cotes de départ, jamais relues : les charges sont provisoires. */
  toConfirm?: boolean;
}

export interface PinSpec {
  diameter: number;
  ultimate: number;
  netSection: number;
}

export interface PlateSpec {
  flankThickness: number;
  barThickness: number;
  ultimate: number;
}

/** Goupilles et tôles d'une enceinte : elles voyagent avec sa fiche. */
export interface RiggingHardware {
  pin: PinSpec;
  plate: PlateSpec;
}

export interface AxisMapping {
  toolX: string;
  toolY: string;
}

export interface Settings {
  safetyFactor: number;
  dynamicFactor: number;
  gravity: number;
  sharePerFlank: number;
  axisMapping: AxisMapping;
  /** Tolérance du pull-back autour de la verticale (degrés) : la direction
   * doit rester dans 180° ± cette valeur. 10° par défaut (Meyer Sound). */
  pullBackToleranceDeg: number;
}

export interface SpeakerInstance {
  o: Vec2;
  phi: number;
  /** CG global de cette enceinte — jamais à recalculer côté front. */
  cg: Vec2;
  /** Silhouette (trapèze) en repère enceinte : propre à CETTE position, deux
   * enceintes d'une même grappe pouvant être de modèles différents. */
  outline: [Vec2, Vec2, Vec2, Vec2];
}

export interface JointResult {
  jointIndex: number;
  compartment: Compartment;
  freeBodyCount: number;
  loadedFlank: number;
  inclinationDeg: number;
  splayDeg: number;
  row: CrownRow;
  crownRadius: number;
  /** Bras couronne-ancrage, recoupement de perçage : plus utilisé par la statique. */
  leverMm: number;
  /** Bras de la bielle avant autour de la goupille de couronne : celui qui
   * résout réellement la jonction. */
  bielleLeverMm: number;
  /** Rotation de la bielle avant : exactement la moitié du splay. */
  bielleRotationDeg: number;
  /** Écartement des coins avant. C'est `verticalMm` qu'on affiche comme
   * espacement entre caissons — `frontMm` reste sous 0.05 mm en line source. */
  offset: JointOffset;
  loadedOrientationHole: Vec2;
  loadedPivotHole: Vec2;
  constrainedHingeHole: Vec2;
  constrainedCrownSplay: number | null;
  constrainedCrownHole: Vec2 | null;
  constrainedCrownRow: CrownRow | null;
  constrainedCrownRadius: number | null;
  constrainedIsFrame: boolean;
  fOrientation: Vec2;
  fPivot: Vec2;
  gravityLocal: Vec2;
  /** Intensité (N) et direction (convention §2, degrés) pré-calculées : jamais
   * de Math.atan2 côté front. */
  fOrientationN: number;
  fOrientationAngleDeg: number;
  fPivotN: number;
  fPivotAngleDeg: number;
  /** Mêmes trous/efforts en repère global — à utiliser tels quels dans l'ArrayViewer. */
  loadedOrientationHoleGlobal: Vec2;
  loadedPivotHoleGlobal: Vec2;
  fOrientationGlobal: Vec2;
  fPivotGlobal: Vec2;
  traction: boolean;
  hingeReversed: boolean;
  /** Décomposition de l'effort de couronne dans le repère de la barre, par
   * flanc. Axial positif = barre comprimée. */
  barAxialN: number;
  barShearN: number;
  /** Moment réduit au barycentre de la paire ancrage/verrou, N·m par flanc. */
  barMomentAtPairNm: number;
  /** Moment de flexion maximal dans la barre, N·m par flanc. Nul à la couronne
   * (articulation), maximal au premier trou de la paire. */
  barMomentMaxNm: number;
  barMomentMaxAtMm: number;
  rearBar: RearBar;
  /** Efforts sur les deux goupilles de la paire, repère du flanc chargé, par
   * flanc. Répartition élastique à raideurs égales. */
  fAnchor: Vec2;
  fLatch: Vec2;
  fAnchorN: number;
  fAnchorAngleDeg: number;
  fLatchN: number;
  fLatchAngleDeg: number;
  /** Les trois trous de barre dans le repère du flanc chargé, cohérents entre
   * eux et avec les efforts — de quoi recouper un moment. */
  crownHoleLocal: Vec2;
  anchorHoleLocal: Vec2;
  latchHoleLocal: Vec2;
  anchorHoleGlobal: Vec2;
  latchHoleGlobal: Vec2;
  /** Efforts sur les deux goupilles de la paire, repère global — le viewer
   * dessine deux flèches à leur point d'application, il n'a pas à tourner un
   * vecteur pour ça. */
  fAnchorGlobal: Vec2;
  fLatchGlobal: Vec2;
  residualN: number;
  /** Résidu de l'équation de moment, pris ailleurs qu'à la goupille de
   * couronne. Contrairement à `residualN`, il n'est pas nul par construction. */
  momentResidualNmm: number;
  /** Splay recommandé entre les deux modèles de cette jonction, s'il y en a un
   * déclaré, en degrés `[min, max]`. */
  recommendedSplayRangeDeg: [number, number] | null;
  /** `false` uniquement si une recommandation existe et que le splay en sort.
   * Jamais une erreur : la jonction reste mécaniquement valable. */
  acousticallyOptimal: boolean;
  /** Vrai sur la jonction 0 d'une grappe suspendue, et là seulement : la
   * liaison bumper ↔ premier caisson suit encore le schéma antérieur (bras à
   * deux forces + pivot fixe), pas le modèle bielle + barre encastrée. Les
   * grandeurs de barre ne la décrivent donc pas. */
  bumperModelLegacy: boolean;
}

/** Altitudes au-dessus du sol, mm. Purement descriptif : aucun effort n'en
 * dépend. */
export interface Elevation {
  /** À ajouter à un `y` du repère global pour obtenir une altitude — de quoi
   * situer n'importe quel point, par exemple sous le curseur. */
  offsetMm: number;
  /** Dessous du bumper : exactement la valeur saisie sur la grappe. */
  bumperBottomMm: number;
  /** Point le plus bas de l'ensemble, bumper compris. */
  lowestPointMm: number;
  highestPointMm: number;
  /** Vol uniquement : altitude du point de levage. */
  pickupMm: number | null;
  /** Altitude du dessous de chaque enceinte, même ordre que `speakers` : la
   * cote qu'un rigger lit au mètre. Calculée côté Rust — c'est le coin le plus
   * bas de la silhouette une fois tournée. */
  speakerBottomMm: number[];
}

export interface ClusterResult {
  /** Pièces aux cotes de départ, jamais relues. */
  toConfirm?: string[];
  /** Enceintes sans goupilles ni tôles déclarées. */
  withoutHardware?: string[];
  speakers: SpeakerInstance[];
  phiInitial: number;
  /** Angle qu'adopterait la grappe en pendaison libre (accroche centrée sur
   * le bumper), toujours calculé en vol, indépendamment d'une éventuelle
   * assiette imposée — référence de comparaison, jamais remplacée par
   * `phiInitial`. `null` en stack. */
  phiFreeHang: number | null;
  pullBackTensionN: number;
  joints: JointResult[];
  /** CG de l'ensemble, repère global : barycentre pondéré par la masse de
   * chaque enceinte. */
  cg: Vec2;
  /** Masse totale réellement montée, kg — jamais une masse unitaire à
   * multiplier côté front. */
  totalMassKg: number;
  /** Masse du bumper comptée dans l'équilibre (vol), kg ; hors `totalMassKg`. */
  bumperMassKg: number;
  /** Masse de la barre de déport comptée (vol, accroche par la barre), kg. */
  barMassKg: number;
  /** Nom du modèle monté à chaque position, même ordre que `speakers`. */
  speakerNames: string[];
  /** Point de levage, repère global. Vol uniquement. */
  pickupGlobal: Vec2 | null;
  /** Point d'accroche du pull-back sur l'enceinte du bas, repère global. */
  pullBackPointGlobal: Vec2 | null;
  /** Direction de traction du pull-back, repère global. */
  pullBackDirectionGlobal: Vec2 | null;
  /** Même direction, en degrés (convention §2 : 0° bas, 90° avant, 180° haut,
   * 270° arrière) : angle réel auquel ancrer le pull-back, dans 180° ±
   * tolérance (choisi par
   * l'utilisateur, ou suggéré par le solveur tant qu'il n'a pas encore
   * choisi — voir `BumperView.pullBackAngleRangeDeg`). */
  pullBackDirectionAngleDeg: number | null;
  /** Position de l'ensemble dans l'espace, dérivée de `Cluster.bumperHeight`. */
  elevation: Elevation;
  /** Bumper attaché à l'enceinte de référence. Toujours présent : un bumper
   * est obligatoire. */
  bumperView: BumperView;
}

export interface BumperView {
  /** Largeur du bumper. `null` : inconnue, il prend celle de l'enceinte. */
  widthMm: number | null;
  outlineGlobal: [Vec2, Vec2, Vec2, Vec2];
  /** Vol uniquement : point de levage principal — le seul à un point, le
   * plus chargé à deux. Le détail est dans `rigging`. */
  pickupGlobal: Vec2 | null;
  /** Aucun trou n'approche seul l'assiette visée : le pull-back est
   * obligatoire. Sa tension et sa direction restent réglables. */
  pullBackForced: boolean;
  /** Fenêtre de directions du pull-back (degrés, convention §2), présente dès
   * qu'un pull-back est en place. */
  pullBackAngleRangeDeg: [number, number] | null;
  /** Tensions de pull-back saisissables, N : de zéro jusqu'à décharger
   * entièrement la manille du haut. */
  pullBackTensionRangeN: [number, number] | null;
  /** Part du poids dynamisé reprise par le pull-back, 0 sans pull-back. */
  pullBackLoadShare: number;
  /** Efforts transmis par le bumper à l'enceinte de référence, repère de
   * cette enceinte, par flanc. Vol uniquement. */
  orientationForceN: number | null;
  orientationAngleDeg: number | null;
  pivotForceN: number | null;
  pivotAngleDeg: number | null;
  /** Les deux mêmes en repère global, avec leur point d'application sur
   * l'enceinte de référence : le viewer les dessine tels quels. */
  /** Les deux pions à leur perçage déclaré (`BumperModel.pins`). Point
   * d'application des deux efforts ci-dessus : la statique se résout là où la
   * barre est boulonnée, et ces positions ne sortent que de là. */
  orientationPointGlobal: Vec2 | null;
  pivotPointGlobal: Vec2 | null;
  /** Alésage bas de la bielle avant (charnière haute du caisson). Vol seulement. */
  pivotLowPointGlobal: Vec2 | null;
  /** La paire ancrage/verrou par laquelle la barre du bumper est boulonnée sur
   * l'enceinte de référence. Vol uniquement : en stack le bumper est goupillé
   * sans barre, il n'y a pas de paire à encastrer. */
  pairAnchorHoleGlobal: Vec2 | null;
  pairLatchHoleGlobal: Vec2 | null;
  fPairAnchorGlobal: Vec2 | null;
  fPairLatchGlobal: Vec2 | null;
  fPairAnchorN: number | null;
  fPairAnchorAngleDeg: number | null;
  fPairLatchN: number | null;
  fPairLatchAngleDeg: number | null;
  /** Moment de la barre du bumper au barycentre de la paire, N·m par flanc. */
  pairMomentNm: number | null;
  orientationForceGlobal: Vec2 | null;
  pivotForceGlobal: Vec2 | null;
  /** Charge que le bumper reprend en entier : la manille en vol, la réaction du
   * sol en stack. **Pas** par flanc — une manille n'est pas doublée. */
  supportForceN: number;
  supportForceGlobal: Vec2;
  supportPointGlobal: Vec2;
  supportAngleDeg: number;
  /** Moment que la structure du bumper transfère entre ses deux pions, réduit à
   * leur milieu (N·m, par flanc). L'équivalent, pour le bumper, du moment de
   * barre d'une jonction. */
  pinPairMomentNm: number;
  /** Entraxe des deux pions, le bras de ce couple. */
  pinSpanMm: number;
  /** Vol, bumper aux trous déclarés : trous retenus et charge de chacun. */
  rigging: RiggingView | null;
  /** Silhouettes schématiques de la bielle avant et de la barre arrière du
   * bumper, repère global. Vol uniquement : en stack il n'y a pas de barre. */
  frontBarOutlineGlobal: Vec2[] | null;
  rearBarOutlineGlobal: Vec2[] | null;
}

export interface RiggingPointView {
  label: string;
  /** Numéro du trou, à partir de 1, dans l'ordre déclaré par la pièce. */
  holeNumber: number;
  bumperXMm: number;
  pointGlobal: Vec2;
  tensionN: number;
  loadKg: number;
  wllKg: number | null;
  overloaded: boolean;
}

export interface BarMountView {
  label: string;
  flipped: boolean;
  centerXMm: number;
}

export interface RiggingView {
  /** Famille retenue, jamais "auto". */
  support: RiggingSupport;
  barMounts: BarMountView[];
  barMountIndex: number | null;
  points: RiggingPointView[];
  targetTiltDeg: number | null;
  achievedTiltDeg: number;
  tiltErrorDeg: number | null;
  bumperHolesGlobal: Vec2[];
  /** Les 4 trous de liaison de la barre sur le bumper, montés ou non. */
  bumperLinkHolesGlobal: Vec2[];
  barHolesGlobal: Vec2[];
  barPinsGlobal: Vec2[];
  /** Silhouette schématique de la barre montée, polygone fermé. */
  barOutlineGlobal: Vec2[];
  /** Effort de chaque patte sur son trou de liaison du bumper, même ordre
   * que `barPinsGlobal`. Charge entière, pas par flanc. */
  barLinkForces: LinkForceView[];
}

export interface LinkForceView {
  pointGlobal: Vec2;
  forceGlobal: Vec2;
  forceN: number;
  /** Repère de l'enceinte du haut (convention §2). */
  angleDeg: number;
}

export interface JointOffset {
  frontMm: number;
  verticalMm: number;
}

export interface CrownHoleReport {
  splayDeg: number;
  row: CrownRow;
  radius: number;
  position: Vec2;
  /** Goupille basse de bielle à ce splay : le centre depuis lequel ce trou est
   * percé. Il bouge d'un cran à l'autre — les trous ne sont pas sur un arc. */
  pv: Vec2;
  offset: JointOffset;
  leverMm: number;
  leverCheckMm: number;
  discrepancyMm: number;
}

export interface SpeakerGeometryReport {
  ha: number;
  ht: Vec2;
  hb: Vec2;
  /** Goupille basse de bielle au splay 0. Ce n'est pas un pivot fixe. */
  pv0: Vec2;
  anchorLocal: Vec2;
  latchLocal: Vec2;
  frontEdge: Vec2;
  bielleEntraxe: number;
  /** Ce qui se monte mais mérite d'être revu. */
  barWarnings: { what: string; expectedMm: number; declaredMm: number; deltaMm: number }[];
  holes: CrownHoleReport[];
  /** Silhouette de l'enceinte (trapèze), repère enceinte — pour l'ArrayViewer. */
  outline: [Vec2, Vec2, Vec2, Vec2];
}

/** Une enceinte qui se monte contre celle qu'on édite. */
export interface Neighbour {
  speakerId: string;
  name: string;
  /** Dessous ; sinon, dessus. */
  below: boolean;
  flown: boolean;
  stacked: boolean;
  problem: string | null;
}

/** Un bumper sur une enceinte qu'il accepte. */
export interface BumperFit {
  bumperId: string;
  bumperName: string;
  speakerId: string;
  speakerName: string;
  flown: boolean;
  stacked: boolean;
  /** Écart de goupillage en vol. */
  gapMm: number | null;
  problem: string | null;
}

/** Une barre de déport sur un bumper. */
export interface BarFit {
  bumperId: string;
  barId: string;
  used: boolean;
  mounts: { flipped: boolean; centerXMm: number }[];
}

/** Ce que donne une pièce telle qu'éditée. */
export interface SpeakerSheet {
  report: SpeakerGeometryReport | null;
  problem: string | null;
  neighbours: Neighbour[];
  bumpers: BumperFit[];
}
export interface BumperSheet {
  fits: BumperFit[];
  bars: BarFit[];
}
export interface BarSheet {
  outline: [number, number][];
  fits: BarFit[];
}

export interface LoadCaseReport {
  clusterName: string;
  jointNumber: number;
  labels: string[];
  duplicate: boolean;
  result: JointResult;
  /** Sandwich à la goupille de couronne. */
  utilizationOrientation: number | null;
  /** Sandwich aux goupilles de bielle. */
  utilizationPivot: number | null;
  /** Sandwich aux deux goupilles de la paire. Elles ne culminent pas au même
   * endroit : chacune porte la part directe plus ou moins le couple. */
  utilizationAnchor: number | null;
  utilizationLatch: number | null;
  /** Flexion composée de la barre arrière. */
  utilizationBar: number;
  barCheck: BarCheck;
  /** Le pire des chemins vérifiés ; un chemin `null` ne l'est pas, faute de goupilles et de
   * tôles déclarées. C'est lui qui dit si la jonction passe :
   * `utilizationOrientation` seul sous-estime la paire d'un facteur 3 et ignore
   * complètement la flexion. */
  utilizationWorst: number;
}

export interface CompartmentReport {
  blockA: LoadCaseReport[];
  blockB: LoadCaseReport[];
  /** Trous percés qu'aucune grappe de ce compartiment n'exploite : l'enveloppe
   * ne dimensionne rien pour ces angles. Signalés plutôt que tus. */
  uncoveredSplaysDeg: number[];
}

export interface ImpossibleClusterReport {
  clusterName: string;
  reason: string;
}

export interface AggregateReport {
  flown: CompartmentReport;
  stacked: CompartmentReport;
  /** Grappes exclues des blocs car leur configuration est physiquement impossible. */
  impossibleClusters: ImpossibleClusterReport[];
  toConfirm?: string[];
  /** Enceintes sans goupilles ni tôles déclarées. */
  withoutHardware?: string[];
}

/** Une section vérifiée de la barre arrière. */
export interface BarSectionCheck {
  location: string;
  atMm: number;
  widthMm: number;
  drilled: boolean;
  momentNmm: number;
  axialN: number;
  stressMpa: number;
  /** Rapport à R_m/sf — le critère. */
  utilization: number;
  /** Rapport à f_y, indicatif : ce n'est pas le critère retenu. */
  yieldRatio: number;
}

export interface BarCheck {
  sections: BarSectionCheck[];
  /** Index de la section la plus sollicitée dans `sections`. */
  worst: number;
}
