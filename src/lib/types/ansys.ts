// ---------------------------------------------------------------------------
// Export Ansys (`grappe_rigging::ansys`) : repère CAO du bumper, mm, N, mm/s².
// ---------------------------------------------------------------------------

import type { RiggingSupport } from "./rigging";

export type Vec3 = [number, number, number];

/** Charge d'une barre de liaison, par flanc : avant = 1 alésage, sans
 * moment ; arrière = 2 alésages, effort et moment au milieu. */
export interface AnsysBarLoad {
  name: string;
  scoping: string;
  refPoint: Vec3;
  bores: Vec3[];
  forceN: Vec3;
  momentNmm: Vec3;
}

export interface AnsysHole {
  number: number;
  label: string;
  scoping: string;
  posMm: Vec3;
  /** Effort de la manille sur le bumper, N. */
  forceN: Vec3;
  staticLoadKg: number;
  wllKg: number | null;
}

export interface AnsysExpectedReaction {
  cluster: Vec3;
  bumper: Vec3;
  /** Part de la barre de déport, quand on accroche par elle. */
  bar: Vec3 | null;
  secondShackle: Vec3 | null;
  total: Vec3;
  totalN: number;
  moment: Vec3;
  momentToleranceNmm: number;
}

export interface AnsysObjectRow {
  object: string;
  ansysType: string;
  scoping: string;
  positionMm: Vec3 | null;
  components: Vec3 | null;
  unit: string | null;
  /** N·mm, barres arrière seulement. */
  momentNmm: Vec3 | null;
  note: string | null;
}

export interface AnsysTiltOption {
  label: string;
  holeNumber: number;
  tiltDeg: number;
  errorDeg: number;
  withinTolerance: boolean;
}

export interface AnsysLoadCase {
  config: string;
  kDyn: number;
  thetaDeg: number;
  /** Sens de θ en clair. */
  thetaConvention: string;
  support: RiggingSupport;
  barMountLabel: string | null;
  fixedHole: AnsysHole;
  forcedHole: AnsysHole | null;
  barLoads: AnsysBarLoad[];
  bumperMassKg: number;
  bumperCgMm: Vec3;
  barMassKg: number;
  barCgMm: Vec3 | null;
  acceleration: Vec3;
  expectedReaction: AnsysExpectedReaction;
  comparison: { kDyn: number; reactionTotal: Vec3; reactionTotalN: number; acceleration: Vec3 };
  residuals: { sumF: Vec3; sumM: Vec3 };
  objects: AnsysObjectRow[];
  checklist: string[];
  tiltOptions: AnsysTiltOption[];
  warnings: string[];
}
