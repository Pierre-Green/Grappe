// Le classement des sources audio, le même dans la fenêtre d'ajout, le projet et
// la bibliothèque.

import type { CabinetModel, SpeakerModel } from "@/lib/types";

export type SourceKind = "lineSource" | "cca" | "pointSource" | "subwoofer";

export const SOURCE_KINDS: { kind: SourceKind; label: string; plural: string }[] = [
  { kind: "lineSource", label: "line source", plural: "Line sources" },
  { kind: "cca", label: "CCA", plural: "CCA" },
  { kind: "pointSource", label: "point source", plural: "Point sources" },
  { kind: "subwoofer", label: "sub", plural: "Subs" },
];

export const kindLabel = (kind: SourceKind) => SOURCE_KINDS.find((k) => k.kind === kind)!.label;

/** Une enceinte qu'on peut poser seule, avec ou sans perçage de grappe. */
export type SingleSource = { id: string; name: string; kind: SourceKind; width: number } & (
  | { speaker: SpeakerModel; cabinet?: undefined }
  | { cabinet: CabinetModel; speaker?: undefined }
);

export function speakerKind({ acoustics }: SpeakerModel): SourceKind {
  if (acoustics.direct) return acoustics.direct.kind;
  return acoustics.wgFront === "constantCurvature" ? "cca" : "lineSource";
}

/** Change le type d'une enceinte, en gardant sa bande si elle en a une. */
export function setSpeakerKind({ acoustics }: SpeakerModel, kind: SourceKind) {
  if (kind === "lineSource" || kind === "cca") {
    acoustics.direct = null;
    acoustics.wgFront = kind === "cca" ? "constantCurvature" : "isophase";
  } else acoustics.direct = { kind, bandHz: acoustics.direct?.bandHz ?? (kind === "subwoofer" ? [30, 100] : [60, 18000]) };
}

export const fromSpeaker = (speaker: SpeakerModel): SingleSource => ({
  id: speaker.id, name: speaker.name, kind: speakerKind(speaker), width: speaker.width, speaker,
});

export const fromCabinet = (cabinet: CabinetModel): SingleSource => ({
  id: cabinet.id, name: cabinet.name, kind: cabinet.kind, width: cabinet.width, cabinet,
});

/** Le type d'une enceinte posée seule ; `null` si son modèle a été supprimé. */
export function kindOf(modelId: string, models: { speakers: SpeakerModel[]; cabinets: CabinetModel[] }): SourceKind | null {
  const speaker = models.speakers.find((s) => s.id === modelId);
  return speaker ? speakerKind(speaker) : (models.cabinets.find((c) => c.id === modelId)?.kind ?? null);
}
