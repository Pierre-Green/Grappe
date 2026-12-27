// Miroir de `grappe_measure` et des commandes de l'assistant de mesure.

import type { MeasuredResponse, MicAngles, Symmetry } from "./loudspeaker";

export interface AudioDevice {
  id: string;
  name: string;
  inputs: number;
  outputs: number;
  sampleRatesHz: number[];
  defaultInput: boolean;
  defaultOutput: boolean;
}
/** Voies comptées à partir de 0. */
export interface Wiring {
  inputId: string;
  micChannel: number;
  /** Sortie ramenée sur une entrée ; `null` : pas câblée. */
  referenceChannel: number | null;
  outputId: string;
  outputChannel: number;
}
export interface Sweep {
  fromHz: number;
  toHz: number;
  durationS: number;
  levelDbfs: number;
}
export type Coverage = "axis" | "horizontal" | "vertical" | "cuts" | "balloon";
export interface CapturePlan {
  coverage: Coverage;
  symmetry: Symmetry;
  stepDeg: number;
  widestDeg: number;
  distanceM: number;
}
export interface NewCapture {
  id: string;
  originId: string;
  /** Enceinte calculée : rien n'est joué. */
  simulated: boolean;
  sampleRateHz: number;
  sweep: Sweep;
  windowS: number;
  positions:
    | { kind: "list"; list: { mic: MicAngles; from: number | null }[] }
    | { kind: "plan"; plan: CapturePlan };
}
export interface CaptureState {
  id: string;
  mode: "points" | "bench";
  originId: string;
  simulated: boolean;
  sampleRateHz: number;
  sweep: Sweep;
  positions: MicAngles[];
  done: boolean[];
  bandHz: [number, number];
  calibrated: boolean;
}
export interface CaptureSummary {
  id: string;
  mode: "points" | "bench";
  simulated: boolean;
  positions: number;
  done: number;
  changedMs: number;
  bytes: number;
}
export interface CaptureRun {
  id: string;
  positions: number[];
  wiring: Wiring | null;
  splAtFullScaleDb: number | null;
}
/** Événement « capture ». */
export interface CaptureProgress {
  id: string;
  position: number | null;
  next: number | null;
  running: boolean;
  error: string | null;
}
export interface CaptureTake {
  response: MeasuredResponse;
  /** Temps depuis le départ du son (ms), valeur ; crête à 1. */
  impulse: [number, number][];
  quality: { heardAtM: number | null; dynamicDb: number; recordedDbfs: number };
}
