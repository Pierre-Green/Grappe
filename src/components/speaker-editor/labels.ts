import { decimal, formatHz } from "@/lib/format";
import type { AcousticOrigin, MeasurementSet, MicAngles, NewSetFields, Point3, RiggingRole, SpeakerData, Symmetry } from "@/lib/types";

export const SYMMETRIES: { value: Symmetry; label: string }[] = [
  { value: "none", label: "Aucune" },
  { value: "leftRight", label: "Gauche / droite" },
  { value: "topBottom", label: "Haut / bas" },
  { value: "quarter", label: "Quart de sphère" },
];

export const RIGGING_ROLES: { role: RiggingRole; label: string; color: string }[] = [
  { role: "hinge", label: "Charnières", color: "--zone-pivot" },
  { role: "crown", label: "Couronne", color: "--zone-orientation" },
  { role: "anchor", label: "Ancrage", color: "--zone-anchor" },
  { role: "latch", label: "Verrou", color: "--zone-latch" },
];

export const count = (n: number) => n.toLocaleString("fr-FR");
export const plural = (n: number, word: string) => `${count(n)} ${word}${n > 1 ? "s" : ""}`;
export const deg = (v: number) => `${decimal(v, Number.isInteger(v) ? 0 : 1).replace("-", "−")}°`;
export const mm = (p: Point3) => p.map((v) => decimal(v).replace("-", "−")).join(" · ");
/** Trois chiffres suffisent à l'œil. */
export const roundHz = (f: number) => formatHz(Number(f.toPrecision(3)));
export const band = ([low, high]: [number, number]) => `${roundHz(low)} – ${roundHz(high)}`;

/** Voies déjà nommées, puis les usuelles. */
export const wayNames = (sets: MeasurementSet[]) =>
  [...new Set([...sets.map((s) => s.way), "Complet", "Aigu", "Médium", "Grave"])].filter(Boolean);

/** Les haut-parleurs de grave seuls. Même règle que `MeasurementSet::is_low` côté Rust. */
export const isLow = (way: string) => way.trim().toLowerCase() === "grave";
const isWhole = (way: string) => way.trim().toLowerCase() === "complet";
/** Sur une enceinte à guide, le grave et le reste se relèvent à part et servent ensemble. */
export const replaces = (added: string, old: string) => isWhole(added) || isLow(added) === isLow(old);

export const originName = (origins: AcousticOrigin[], id: string) => origins.find((o) => o.id === id)?.name ?? id;

/** « 30° à gauche, 10° en haut ». */
export function placeText({ horizontalDeg: h, verticalDeg: v }: Pick<MicAngles, "horizontalDeg" | "verticalDeg">) {
  const tidy = (x: number) => deg(Math.round(Math.abs(x) * 10) / 10);
  const side = Math.abs(h) < 0.05 ? "" : Math.abs(h) > 179.95 ? "derrière" : `${tidy(h)} à ${h > 0 ? "gauche" : "droite"}`;
  const height = Math.abs(v) < 0.05 ? "" : `${tidy(v)} en ${v > 0 ? "haut" : "bas"}`;
  const text = [side, height].filter(Boolean).join(", ") || "dans l'axe";
  return text[0].toUpperCase() + text.slice(1);
}

/** Vue de l'origine : avant, gauche, haut, longueur 1. */
export function micDirection({ horizontalDeg, verticalDeg }: MicAngles): Point3 {
  const [h, v] = [(horizontalDeg * Math.PI) / 180, (verticalDeg * Math.PI) / 180];
  return [Math.cos(v) * Math.cos(h), Math.cos(v) * Math.sin(h), Math.sin(v)];
}
export function micAngles([x, y, z]: Point3): MicAngles {
  const angle = (a: number, b: number) => (Math.atan2(a, b) * 180) / Math.PI;
  return { horizontalDeg: angle(y, x), verticalDeg: angle(z, Math.hypot(x, y)), distanceM: Math.hypot(x, y, z) };
}

/** Tout le relevé, en nombres ronds. */
export const wholeBand = ([low, high]: [number, number]): [number, number] => [Math.floor(low), Math.ceil(high)];

/** Un nouveau relevé, avant que l'utilisateur ne le précise. */
export function newSetFields(data: SpeakerData, given: Pick<NewSetFields, "name" | "source" | "level"> & Partial<NewSetFields>): NewSetFields {
  return {
    id: crypto.randomUUID(), way: "Complet", symmetry: "none", originId: data.origins[0].id, predictionHz: null, farField: false, axis: false,
    ...given,
  };
}
