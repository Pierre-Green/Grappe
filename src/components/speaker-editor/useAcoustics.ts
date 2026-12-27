// Ce qu'on regarde : un relevé, ou le ballon que lit la prédiction. Sa forme et tous ses
// niveaux sont gardés en mémoire : changer de fréquence ne redemande rien à Rust.

import { computed, reactive, ref, shallowRef, watch, type Ref } from "vue";
import { api } from "@/lib/api";
import { plain } from "@/lib/objects";
import type { Directivity, Levels, MeasuredResponse } from "@/lib/types";
import type { SpeakerDocument } from "./useSpeakerDocument";

export interface Loaded {
  /** `null` : le ballon de la prédiction. */
  setId: string | null;
  shape: Directivity;
  levels: Levels;
}

/** La bande affichée : la plus proche de la fréquence voulue, qui survit donc à
 * un changement de relevé ou de finesse. */
export function useBand(loaded: Readonly<Ref<Loaded | null>>, frequency: Ref<number>) {
  return computed({
    get: () => {
      const hz = loaded.value?.levels.frequenciesHz;
      if (!hz) return 0;
      const far = (f: number) => Math.abs(Math.log(f / frequency.value));
      return hz.reduce((best, f, i) => (far(f) < far(hz[best]) ? i : best), 0);
    },
    set: (i) => (frequency.value = loaded.value?.levels.frequenciesHz[i] ?? frequency.value),
  });
}

/** D'où l'on regarde le ballon, m. De très loin, la forme ne change plus. */
export const DISTANCES = [
  { value: "3", label: "3 m" },
  { value: "10", label: "10 m" },
  { value: "1000", label: "De loin" },
];
/** Une cote qui bouge : attendre qu'elle se pose avant de refaire le ballon, ms. */
const SETTLE_MS = 250;

export function useAcoustics({ speakerId, data, speaker, cabinet, chosen, tab, set, attempt }: SpeakerDocument) {
  const loaded = shallowRef<Loaded | null>(null);
  const response = shallowRef<MeasuredResponse | null>(null);
  const frequency = ref(1000);
  const position = ref(0);
  const options = reactive({ perOctave: 3, removeDelay: false });
  const distance = ref("1000");
  const computing = ref(false);

  let asked = 0;
  watch(
    [() => set.value?.id, () => set.value?.symmetry, () => options.perOctave] as const,
    async ([id, symmetry, perOctave]) => {
      if (!id || !symmetry) {
        // Le ballon de la prédiction, lui, suit sa propre demande.
        if (loaded.value?.setId !== null) drop();
        return;
      }
      const mine = ++asked;
      computing.value = false;
      const both = await attempt(() =>
        Promise.all([api.computeDirectivity(speakerId, id, symmetry, perOctave), api.readLevels(speakerId, id, perOctave)]),
      );
      // Une demande plus récente est partie entre-temps.
      if (mine !== asked) return;
      show(id, both);
    },
    { immediate: true },
  );
  function show(setId: string | null, both: [Directivity, Levels] | null) {
    if (both && loaded.value?.setId !== setId) position.value = both[0].onAxis;
    loaded.value = both && { setId, shape: both[0], levels: both[1] };
  }
  function drop() {
    asked++;
    computing.value = false;
    loaded.value = null;
  }

  // Le ballon suit la fiche et les relevés tels qu'édités, pas le modèle 3D.
  const recipe = computed(() => {
    if (tab.value !== "acoustic" || chosen.acoustic?.kind !== "balloons" || !data.value?.balloons) return null;
    return JSON.stringify([{ ...data.value, mesh: undefined }, speaker.value, cabinet.value]);
  });
  watch([recipe, distance, () => options.perOctave] as const, async ([now, distanceM, perOctave], before) => {
    if (!now) {
      // Dans l'onglet physique, il reste en mémoire pour le retour.
      if (tab.value !== "acoustic") return;
      // Un relevé choisi à sa place est déjà demandé.
      if (!set.value) drop();
      else if (loaded.value?.setId === null) loaded.value = null;
      return;
    }
    const mine = ++asked;
    computing.value = true;
    if (loaded.value?.setId) loaded.value = null;
    if (before[0] && before[0] !== now) await new Promise((r) => setTimeout(r, SETTLE_MS));
    if (mine !== asked) return;
    const both = await attempt(() =>
      api.computeSpeakerRadiation(plain(data.value!), plain(speaker.value), plain(cabinet.value), Number(distanceM), perOctave),
    );
    if (mine !== asked) return;
    computing.value = false;
    show(null, both);
  });

  const mic = computed(() => loaded.value?.shape.angles[position.value] ?? null);
  let wanted = 0;
  watch([loaded, position, () => options.removeDelay], async () => {
    const mine = ++wanted;
    const now = loaded.value;
    const id = now?.setId;
    const read = id ? await attempt(() => api.readResponse(speakerId, id, position.value, options.removeDelay)) : now && ofBalloon(now);
    if (mine === wanted) response.value = read;
  });

  /** Un ballon n'a pas de spectre plus fin que ses bandes. */
  function ofBalloon({ levels }: Loaded): MeasuredResponse {
    const levelsDb = Array.from(levels.frequenciesHz, (_, b) => levels.db[b * levels.positions + position.value]);
    return { frequenciesHz: [...levels.frequenciesHz], levelsDb, phasesDeg: null };
  }

  const band = useBand(loaded, frequency);
  return { loaded, response, position, mic, band, options, distance, computing };
}
export type Acoustics = ReturnType<typeof useAcoustics>;
