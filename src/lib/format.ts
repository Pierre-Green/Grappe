// Mise en forme des nombres et des noms : aucun calcul.

/** Virgule décimale, une décimale par défaut. */
export const decimal = (v: number, digits = 1) => v.toFixed(digits).replace(".", ",");

/** Toujours signé, avec un vrai signe moins ; zéro n'en a pas. */
export function formatDb(value: number): string {
  const sign = value > 0.05 ? "+" : value < -0.05 ? "−" : "";
  return `${sign}${decimal(Math.abs(value))} dB`;
}

export const formatHz = (f: number) =>
  f < 1000 ? `${String(f).replace(".", ",")} Hz` : `${String(f / 1000).replace(".", ",")} kHz`;

/** Étiquette d'axe : « 63 », « 2k ». */
export const shortHz = (f: number) => (f < 1000 ? `${f}` : `${String(f / 1000).replace(".", ",")}k`);

export const formatKg = (v: number) => `${Math.round(v).toLocaleString("fr-FR")} kg`;

/** Taille d'un fichier : « 0,7 Mo », « 11 Mo ». */
export const formatMegabytes = (bytes: number) =>
  `${Math.max(0.1, bytes / 1e6).toLocaleString("fr", { maximumFractionDigits: bytes < 1e7 ? 1 : 0 })} Mo`;

export const formatPercent = (ratio: number) => `${Math.round(ratio * 100)} %`;

/** Minutes et secondes : « 3:07 ». */
export const formatDuration = (s: number) => `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, "0")}`;

/** Nom de fichier lisible, daté : « prefixe-ma-grappe-2026-01-31.json ». */
export function exportFileName(prefix: string, name: string): string {
  const slug = (name || "grappe").replace(/[^\p{L}\p{N}]+/gu, "-").toLowerCase();
  return `${prefix}-${slug}-${new Date().toISOString().slice(0, 10)}.json`;
}
