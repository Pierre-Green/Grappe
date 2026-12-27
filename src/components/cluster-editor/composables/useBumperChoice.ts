// Bumpers compatibles avec l'enceinte de référence et le compartiment choisis, et
// ceux d'entre eux qui s'y goupillent vraiment.

import { computed, ref, watch, type ComputedRef } from "vue";
import type { Catalog } from "@/composables/useCatalog";
import { api } from "@/lib/api";
import { bumperAccepts } from "@/lib/attachments";
import type { SpeakerModel } from "@/lib/types";
import type { FormState } from "../types";

export function useBumperChoice(form: FormState, referenceModel: ComputedRef<SpeakerModel | null>, { bumpers }: Catalog) {
  const compatible = computed(() => {
    const speaker = referenceModel.value;
    return speaker ? bumpers.value.filter((b) => bumperAccepts(b, speaker, form.compartment)) : [];
  });

  /** Bumpers acceptés dont les trous tombent à côté, d'après le solveur. En vol
   * seulement : au sol, l'enceinte est posée dessus. */
  const misfits = ref(new Set<string>());
  /** La configuration à laquelle ils répondent. */
  const checked = ref("");
  const asked = computed(() => JSON.stringify([form.compartment, referenceModel.value, compatible.value]));
  let token = 0;
  watch(
    asked,
    async (key) => {
      const [mine, speaker] = [++token, referenceModel.value];
      let found: string[] = [];
      if (speaker && form.compartment === "flown" && compatible.value.length > 0) {
        try {
          found = (await api.checkBumpers(speaker, compatible.value)).filter((f) => f.problem).map((f) => f.bumperId);
        } catch (e) {
          // Le calcul de la grappe dira de toute façon ce qui ne va pas.
          console.warn("bumpers :", e);
        }
      }
      if (mine === token) [misfits.value, checked.value] = [new Set(found), key];
    },
    { immediate: true },
  );
  const pinned = (id: string | null) => compatible.value.some((b) => b.id === id) && !misfits.value.has(id!);
  /** Un bumper à proposer quand celui de la grappe ne se goupille pas. */
  const better = computed(() =>
    checked.value === asked.value && form.bumperModelId && misfits.value.has(form.bumperModelId)
      ? (compatible.value.find((b) => pinned(b.id)) ?? null)
      : null,
  );

  // Un bumper est obligatoire, en vol comme en stack : l'accroche manuelle n'existe
  // pas. Quand l'enceinte de référence ou le compartiment change et que le bumper
  // ne va plus, on prend le premier qui se goupille. Ouvrir une grappe n'y touche pas.
  const state = () => JSON.stringify([referenceModel.value?.id, form.compartment]);
  let opened = state();
  const settle = () => (opened = state());
  watch([checked, () => form.bumperModelId], () => {
    if (checked.value !== asked.value || !referenceModel.value) return;
    if (form.bumperModelId && (state() === opened || pinned(form.bumperModelId))) return;
    const accepted = compatible.value.some((b) => b.id === form.bumperModelId);
    const next = compatible.value.find((b) => pinned(b.id)) ?? (accepted ? null : compatible.value[0]);
    if (next) form.bumperModelId = next.id;
    else if (!accepted) form.bumperModelId = null;
    opened = state();
  });

  return { compatible, misfits, better, settle };
}
