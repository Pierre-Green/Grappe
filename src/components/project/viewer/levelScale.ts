// Échelle de niveau : écart à la moyenne du public, par paliers. Divergente
// (bleu en dessous, rouge au-dessus, gris à la target) parce que la question
// posée à la carte est « trop ou pas assez », pas « combien ».

/** Paliers de part et d'autre du palier central. */
const ARM = 4;
export const BAND_COUNT = 2 * ARM + 1;

const LIGHT = ["#0e3d7e", "#2370cd", "#6aabf1", "#b6d5f8", "#e6e6e6", "#f7c4c0", "#ec8a84", "#d03f40", "#861d22"];
const DARK = ["#9dc8f7", "#519ced", "#2370cd", "#174a8a", "#454545", "#7d2b2e", "#c23a3c", "#ec7a74", "#f9beb9"];

export const scaleColors = (dark: boolean) => (dark ? DARK : LIGHT);

/** Position dans l'échelle, 0 à 1 ; les extrêmes regroupent tout ce qui dépasse. */
export function scalePosition(relativeDb: number, stepDb: number): number {
  const t = (relativeDb / stepDb + BAND_COUNT / 2) / BAND_COUNT;
  const margin = 0.5 / BAND_COUNT;
  return Math.min(1 - margin, Math.max(margin, t));
}

/** Libellé de chaque palier, du plus faible au plus fort. */
export function scaleLabels(stepDb: number): string[] {
  return Array.from({ length: BAND_COUNT }, (_, i) => {
    const db = (i - ARM) * stepDb;
    if (i === 0) return `≤ −${-db}`;
    if (i === BAND_COUNT - 1) return `≥ +${db}`;
    return db === 0 ? "0" : db > 0 ? `+${db}` : `−${-db}`;
  });
}
