import type { OnlineSource } from "@/lib/types";

/** D'où vient un fichier en ligne, et ce que ça change pour qui l'importe. */
export const SOURCES: Record<OnlineSource, { label: string; plural: string; detail: string }> = {
  gll: { label: "GLL", plural: "GLL", detail: "Le fichier EASE du constructeur : son mesuré, accroche à confirmer." },
  grain: { label: "Graine", plural: "Graines", detail: "Des pièces Grappe entières : son, accroche et modèle 3D." },
};
