// Lecture des cinq chemins de charge d'un cas. Aucun calcul : le pire taux
// (`utilizationWorst`) vient déjà de Rust, on ne fait que nommer le chemin
// qui le porte. Un chemin `null` n'est pas vérifié, faute de goupilles et de tôles.

import type { LoadCaseReport } from "@/lib/types";

export type LoadPath = "couronne" | "ancrage" | "verrou" | "bielle" | "flexion de barre";

/// L'ordre n'a pas d'importance : c'est le maximum qui gouverne.
function paths(c: LoadCaseReport): [LoadPath, number | null][] {
  return [
    ["couronne", c.utilizationOrientation],
    ["ancrage", c.utilizationAnchor],
    ["verrou", c.utilizationLatch],
    ["bielle", c.utilizationPivot],
    ["flexion de barre", c.utilizationBar],
  ];
}

export function governingPath(c: LoadCaseReport): LoadPath {
  return paths(c).reduce((a, b) => ((b[1] ?? 0) > (a[1] ?? 0) ? b : a))[0];
}

/// Un dépassement déjà trouvé se montre, même si tout n'est pas vérifié.
export function unverified(c: LoadCaseReport): boolean {
  return c.utilizationWorst <= 1 && paths(c).some(([, u]) => u === null);
}

export function utilizationVariant(u: number): "default" | "secondary" | "destructive" {
  if (u > 1) return "destructive";
  if (u > 0.8) return "secondary";
  return "default";
}
