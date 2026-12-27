// --- Critères WST (Urban, Heil & Bauman, AES 5488) --------------------------
// Tout est calculé côté Rust : ces types ne servent qu'à mettre en page.

/**
 * Nature du front rayonné par un élément. C'est elle qui décide des critères
 * applicables : angler deux fronts **plans** ouvre entre eux une zone sans
 * énergie (critère 5 du papier), alors qu'un guide rayonnant déjà un secteur
 * juxtapose le sien à celui de son voisin — il n'y a rien à refermer.
 */
export type WstGuideKind =
  | { kind: "isophase" }
  | { kind: "curved"; coverageDeg: number; levelAtHalfSplayDb: number };

export interface WstInputs {
  speedOfSound: number;
  boxHeightMm: number;
  gapMm: number;
  /** Hauteur de bouche **physique** D, mm : l'ARF du verdict, le profil de
   * retard, la géométrie. */
  radiatingHeightMm: number;
  /** Hauteur de bouche **acoustique** équivalente, mm — celle que voit le
   * rayonnement. Sert au critère 5 et à lui seul. `null` : on retombe sur la
   * bouche physique. Sans objet pour un guide à front courbé. */
  acousticMouthHeightMm?: number | null;
  /** Secteur encore rayonné par un guide isophase, degrés. 0 = front plan. */
  isophaseSectorDeg?: number;
  speakerCount: number;
  splaysDeg: number[];
  distancesM: number[];
  fMaxHz: number;
  guide: WstGuideKind;
}

export interface WstDerived {
  stepMm: number;
  gapMm: number;
  /** ARF du verdict : celui de la bouche physique. */
  arf: number;
  lineHeightM: number;
  /** Bouche réellement utilisée : celle de l'enceinte si elle en déclare une. */
  radiatingHeightMm: number;
  /** Bouche acoustique retenue, mm. Égale à la physique quand rien ne la
   * renseigne, ou pour un guide à front courbé où elle n'a pas de sens. */
  acousticMouthHeightMm: number;
  /** La bouche acoustique vient-elle d'un relevé, ou d'un repli sur la
   * physique ? L'écran doit pouvoir dire d'où sort le chiffre. */
  acousticMouthIsMeasured: boolean;
  /** Secteur du guide isophase en jeu, degrés. */
  isophaseSectorDeg: number;
  /** Guide réellement utilisé — l'enceinte l'emporte sur la saisie. */
  guide: WstGuideKind;
  /** Pas dérivé de la géométrie d'une enceinte (il varie alors avec l'angle). */
  stepFromSpeaker: boolean;
}

export interface WstCriterion1 {
  /** ARF de la bouche physique. **C'est lui qui fait le verdict** : le plus bas
   * des deux, donc le plus prudent. */
  arfGeometric: number;
  /** ARF de la bouche acoustique. Affiché à côté, jamais à la place. L'écart
   * entre les deux est la contribution de la diffraction de bride. */
  arfAcoustic: number;
  arfMin: number;
  /** Verdict, établi sur `arfGeometric` seul. */
  satisfied: boolean;
  /** `null` à ARF ≥ 1 : ligne continue, pas de lobe de réseau. */
  sideLobeAttenuationDb: number | null;
  /** Le même lobe lu sur l'ARF acoustique — la borne optimiste. */
  sideLobeAttenuationAcousticDb: number | null;
  axialLossDb: number;
  /** Les deux ARF diffèrent-ils ? Sinon la mention n'a pas d'objet. */
  arfsDiffer: boolean;
}

export interface WstCriterion2Sample {
  frequencyHz: number;
  satisfied: boolean;
  gratingLobeDeg: number | null;
  firstDipDeg: number | null;
}

export interface WstCriterion2 {
  frequencyLimitHz: number;
  samples: WstCriterion2Sample[];
}

export interface WstCriterion3 {
  fMaxHz: number;
  maxDeviationMm: number;
  /** Rayon du front relevé, m. `null` = front déclaré strictement plan. */
  wavefrontRadiusM: number | null;
  /** Écart au plan réel de ce front sur la bouche : `s = (D/2)² / (2R)`. */
  wavefrontDeviationMm: number | null;
  /** Fréquence jusqu'à laquelle cet écart tient dans λ/4. */
  isophaseFrequencyLimitHz: number | null;
}

export interface WstNearFieldSample {
  frequencyHz: number;
  boundaryM: number | null;
  boundaryFresnelM: number;
  firstDipDeg: number | null;
}

export interface WstNearField {
  noNearFieldBelowHz: number;
  samples: WstNearFieldSample[];
}

export interface WstCriterion5Row {
  splayDeg: number;
  stepMm: number;
  /** Jour en façade à cet angle. Variable d'une ligne à l'autre dès qu'une
   * enceinte est sélectionnée : la charnière est en retrait de la face, donc
   * incliner fait bâiller la façade, et le pas s'ouvre d'autant. */
  gapMm: number;
  arf: number;
  /** Même ordre que `WstInputs.distancesM`. */
  fMaxByDistanceHz: (number | null)[];
}

export interface WstCriterion5AngleLimit {
  frequencyHz: number;
  /** `null` : aucun angle admissible à cette fréquence pour cette distance. */
  maxSplayDegByDistance: (number | null)[];
}

export interface WstCriterion5 {
  rows: WstCriterion5Row[];
  angleLimits: WstCriterion5AngleLimit[];
  maxStepMm: number | null;
  closestDistanceM: number | null;
}

export interface WstCurvatureRow {
  splayDeg: number;
  radiusM: number | null;
  angleDistanceProduct: number | null;
  relativeLevelDb: number | null;
  curvedModelMinSplayDeg: number;
}

export interface WstCcaRow {
  splayDeg: number;
  radiusM: number | null;
  sagittaMm: number | null;
  /**
   * Au-dessus de cette fréquence, la flèche d'une corde plate sur l'arc dépasse
   * λ/4 : la courbure du front doit être juste. En dessous, elle est
   * indifférente.
   */
  curvatureMattersAboveHz: number | null;
}

export interface WstGuideDelaySample {
  yMm: number;
  delayMm: number;
}

export interface WstCca {
  rows: WstCcaRow[];
}

/** Ce que le rayon réel du guide fait à un splay donné, face au rayon visé. */
export type WstRadiusVerdict = "tooCurved" | "tooFlat" | "matched";

export interface WstCurvedGuideRow {
  splayDeg: number;
  /** `θ_guide ≥ α` : les secteurs voisins se juxtaposent sans laisser de trou. */
  covered: boolean;
  /** `θ_guide − α`, **signé**. Positif = recouvrement, un réglage acceptable.
   * Négatif = trou angulaire, et ça c'est une faute. */
  overlapDeg: number;
  /** Premier creux dans la zone de recouvrement. `null` en trou angulaire :
   * sans zone commune, rien n'interfère. */
  overlapNotchHz: number | null;
  targetRadiusM: number | null;
  /** `R_réel − R_visé`, m. */
  radiusErrorM: number | null;
  radiusVerdict: WstRadiusVerdict | null;
  /** Fréquence au-dessus de laquelle la courbure doit être juste. Ce n'est PAS
   * une limite de fonctionnement : en dessous, des cordes plates approximent
   * l'arc à mieux que λ/4 et un guide isophase ferait pareil. */
  curvatureMattersAboveHz: number | null;
}

/** Le niveau au bord du secteur à une fréquence, et sa bosse au raccord. */
export interface WstEdgeLevelSample {
  frequencyHz: number;
  levelDb: number;
  /** Après médiane glissante : c'est lui qui entre dans le verdict. */
  smoothedLevelDb: number;
  spliceLevelDb: number;
  /** Accident étroit du guide : signalé, mais pas laissé juger la bande. */
  isNarrowArtifact: boolean;
}

export interface WstCurvedGuide {
  coverageDeg: number;
  maxSplayDeg: number;
  /** Plage recommandée : `[θ_guide − 3° ; θ_guide]`, jamais au-dessus. */
  recommendedSplayMinDeg: number;
  recommendedSplayMaxDeg: number;
  /** Médiane de bande du relevé quand il existe — pas son minimum. */
  levelAtHalfSplayDb: number;
  /** Bosse au raccord : deux secteurs voisins s'y somment en phase, soit
   * +6 dB. Cible 0 dB. */
  spliceLevelDb: number;
  edgeLevels: WstEdgeLevelSample[];
  hasNarrowArtifact: boolean;
  rows: WstCurvedGuideRow[];
  isophaseSectorDeg: number;
  /** Tangence des deux fronts : `(θ_iso + θ_courbe) / 2`. */
  transitionSplayDeg: number;
  /** Rayon réel du front, m, quand il a été identifié. */
  actualRadiusM: number | null;
  guideDelayProfile: WstGuideDelaySample[];
  actualDelayProfile: WstGuideDelaySample[];
}

export interface WstReport {
  derived: WstDerived;
  criterion1: WstCriterion1;
  criterion2: WstCriterion2;
  criterion3: WstCriterion3;
  nearField: WstNearField;
  /** Renseigné uniquement en front plan : c'est le seul cas que juge le papier. */
  criterion5: WstCriterion5 | null;
  curvature: WstCurvatureRow[];
  cca: WstCca;
  /** Renseigné uniquement pour un guide à front courbé. */
  curvedGuide: WstCurvedGuide | null;
}
