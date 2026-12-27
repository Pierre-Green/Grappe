// Créer une pièce, en envoyer, en recevoir.

import type { PartKind } from "./rigging";

export interface PartKey {
  kind: PartKind;
  id: string;
}

/** Une pièce reçue, face à la bibliothèque. */
export interface IncomingPart extends PartKey {
  name: string;
  status: "new" | "same" | "different";
  /** Ce qui diffère. */
  parts: string[];
  /** Elle peut prendre la place de celle de la bibliothèque. */
  replaceable: boolean;
  toConfirm: boolean;
}

export type PartChoice = PartKey & ({ action: "skip" | "take" } | { action: "copy"; newId: string });

export type SpeakerKind = "lineSource" | "constantCurvature" | "subwoofer" | "pointSource";
export interface NewSpeaker {
  id: string;
  name: string;
  kind: SpeakerKind;
  width: number;
  height: number;
  depth: number;
  totalVerticalAngle: number;
  massKg: number;
}
export interface NewBumper {
  id: string;
  name: string;
  massKg: number;
  wllKg: number;
}
export type NewBar = NewBumper & { length: number };
