// Le formulaire d'une grappe : une grappe neuve, et les deux conversions
// `Cluster` <-> formulaire. Aucune règle de compatibilité ici — voir
// `useSpeakerChain` et `useBumperChoice`.

import { acceptsBelow, bumperAccepts } from "@/lib/attachments";
import type { BumperModel, Cluster, Compartment, SpeakerModel } from "@/lib/types";
import type { FormState } from "../types";

/** Angles disponibles pour le cadre de calage de l'enceinte la plus basse d'un
 * stack — positions de calage physiques, pas un réglage continu. */
export const STACK_TILT_OPTIONS = [0, 5, 10, 15, 20, 30, 40];

const BOXES = 4;

/** Le trou percé le plus proche : toutes les enceintes n'en ont pas un à 0°. */
export const nearestSplay = (grid: number[], splay: number) =>
  grid.reduce((best, s) => (Math.abs(s - splay) < Math.abs(best - splay) ? s : best), grid[0] ?? splay);

/** Une grappe neuve et calculable : quatre enceintes identiques, avec un bumper
 * qui les accepte. Les identifiants restent vides si le catalogue n'en offre
 * pas ; le calcul le dit alors en clair. */
export function newCluster(
  speakers: SpeakerModel[],
  bumpers: BumperModel[],
  compartment: Compartment = "flown",
): Cluster {
  const bumperFor = (s: SpeakerModel) =>
    bumpers.find((b) => bumperAccepts(b, s, compartment));
  const chains = (s: SpeakerModel) => acceptsBelow(s, s, compartment);
  const usable = speakers.filter((s) => bumperFor(s) && chains(s));
  const speaker = usable.find((s) => !s.acoustics.direct) ?? usable[0] ?? speakers[0];
  return {
    id: crypto.randomUUID(),
    name: compartment === "flown" ? "Nouvelle grappe" : "Nouveau stack",
    speakerModelIds: Array.from({ length: BOXES }, () => speaker?.id ?? ""),
    compartment,
    joints: Array.from({ length: BOXES - 1 }, () => ({ splay: nearestSplay(speaker?.splayGrid ?? [], 0) })),
    bumperModelId: (speaker && bumperFor(speaker)?.id) ?? "",
    imposedTilt: compartment === "stacked" ? 0 : null,
    pullBackAngle: null,
    pullBackEnabled: false,
    manualPullBackTensionN: null,
    rigging: { support: "auto", points: 1, barMountIndex: null },
    bumperHeight: compartment === "flown" ? 6000 : 0,
  };
}

export function formFromCluster(c: Cluster): FormState {
  return {
    id: c.id,
    name: c.name,
    speakerModelIds: [...c.speakerModelIds],
    compartment: c.compartment,
    splays: c.joints.map((j) => j.splay),
    bumperModelId: c.bumperModelId || null,
    imposedTiltEnabled: c.imposedTilt != null,
    imposedTilt: c.imposedTilt ?? 0,
    pullBackAngle: c.pullBackAngle,
    pullBackEnabled: c.pullBackEnabled,
    pullBackTensionKn: c.manualPullBackTensionN != null ? c.manualPullBackTensionN / 1000 : null,
    rigging: { ...c.rigging },
    bumperHeight: c.bumperHeight,
  };
}

/** `pullBackForced` vient du dernier résultat : un pull-back obligatoire garde
 * sa tension réglable même sans avoir été coché. */
export function clusterFromForm(form: FormState, pullBackForced: boolean): Cluster {
  return {
    id: form.id,
    name: form.name,
    speakerModelIds: [...form.speakerModelIds],
    compartment: form.compartment,
    joints: form.splays.map((splay) => ({ splay })),
    // Bumper obligatoire (brief) : `form.bumperModelId` ne devrait jamais
    // être `null` ici (auto-sélectionné dès qu'un bumper compatible existe),
    // mais s'il l'est encore (aucun bumper compatible), on laisse le
    // backend le signaler explicitement plutôt que d'inventer une valeur.
    bumperModelId: form.bumperModelId ?? "",
    imposedTilt:
      form.compartment === "stacked"
        ? form.imposedTilt
        : form.imposedTiltEnabled
          ? form.imposedTilt
          : null,
    pullBackAngle: form.pullBackAngle,
    pullBackEnabled: form.compartment === "flown" && form.pullBackEnabled,
    manualPullBackTensionN:
      (form.pullBackEnabled || pullBackForced) && form.pullBackTensionKn !== null
        ? form.pullBackTensionKn * 1000
        : null,
    rigging: {
      ...form.rigging,
      // Un montage n'a de sens que sur la barre.
      barMountIndex: form.rigging.support === "bar" ? form.rigging.barMountIndex : null,
    },
    bumperHeight: form.bumperHeight,
  };
}
