import type { Scene, TargetGroup, CabinetModel } from "./acoustics";
import type { SpeakerData } from "./loudspeaker";
import type { Sound } from "./sounds";
import type { BumperBarModel, BumperModel, SpeakerModel } from "./rigging";

/** Ce qu'une pièce présente en haut et en bas : deux pièces se montent si l'attache
 * du bas de l'une est celle du haut de l'autre. */
export interface Attachments {
  top: string | null;
  bottom: string | null;
  flown: boolean;
  stacked: boolean;
  maxSpeakersBelow?: number;
}

/** Relie deux attaches différentes. Prévue par le format, pas encore calculée. */
export interface AdapterModel {
  id: string;
  name: string;
  massKg: number;
  attachments: Attachments;
  tags?: string[];
}

/** Mesures et modèle 3D d'une enceinte, tels que le projet les emporte. Les fichiers
 * sont désignés par leur empreinte. */
export interface Folder {
  data: SpeakerData;
  sets: Record<string, string>;
  mesh: { source: string; light: string | null } | null;
  balloons?: string;
}

/** Les pièces d'un projet : ses propres copies, pas celles de la bibliothèque. */
export interface Equipment {
  speakers: SpeakerModel[];
  bumpers: BumperModel[];
  bumperBars: BumperBarModel[];
  adapters: AdapterModel[];
  cabinets: CabinetModel[];
  targets: TargetGroup[];
  folders: Folder[];
  sounds: Sound[];
}

/** La scène telle qu'elle se calcule et s'enregistre. */
export type EquippedScene = Scene & { equipment: Equipment };

/** Une pièce dont la bibliothèque a une autre version que le projet. */
export interface Difference {
  id: string;
  name: string;
  parts: string[];
  affectsLoads: boolean;
}
