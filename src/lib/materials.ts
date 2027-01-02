// Les mots des matériaux. Aucun calcul : ce qui traverse une paroi vient de Rust.
import type { Material } from "@/lib/types";

/** Octaves de l'absorption et de la diffusion, comme `SURFACE_BANDS_HZ` en Rust. */
export const SURFACE_BANDS_HZ = [125, 250, 500, 1000, 2000, 4000];

export const FAMILIES: { value: Material["family"]; label: string }[] = [
  { value: "masonry", label: "Maçonnerie" }, { value: "wood", label: "Bois" }, { value: "metal", label: "Métal" },
  { value: "glass", label: "Verre" }, { value: "membrane", label: "Toile" }, { value: "absorber", label: "Absorbant" },
  { value: "ground", label: "Sol extérieur" }, { value: "audience", label: "Public" }, { value: "other", label: "Autre" },
];
export const familyLabel = (family: Material["family"]) => FAMILIES.find((f) => f.value === family)?.label ?? "";

export const BASES: { value: Material["basis"]; label: string }[] = [
  { value: "measured", label: "Mesurés" }, { value: "usual", label: "Usuels" }, { value: "estimated", label: "Estimés" },
];
