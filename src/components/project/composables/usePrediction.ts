// Relance le calcul à chaque modification du projet, des grappes qu'il montre ou
// de la lecture. Un seul calcul à la fois (voir `coalesced`).

import { computed, onScopeDispose, reactive, ref, shallowRef, watch, type Ref } from "vue";
import { api } from "@/lib/api";
import { coalesced } from "@/lib/objects";
import { footingAt, isOn } from "@/lib/surfaces";
import type { AutofilterResult, BandSelection, Equipment, GainProposal, Layer, Point3, PointResponse, PredictionResult, Scene, WavesView } from "@/lib/types";

/** Tiers d'octave proposés, Hz ; 0 = large bande. */
export const BANDS_HZ = [
  0, 31.5, 40, 50, 63, 80, 100, 125, 160, 200, 250, 315, 400, 500, 630, 800, 1000, 1250, 1600, 2000, 2500, 3150,
  4000, 5000, 6300, 8000, 10000, 12500,
];

export function usePrediction(scene: Ref<Scene | null>, equipment: Ref<Equipment>, sliceTarget: () => string | null) {
  const equipped = (s: Scene) => ({ ...s, equipment: equipment.value });
  const display = reactive({
    bandHz: 2000,
    spacingM: 0.5,
    stepDb: 3,
    slice: false,
    axes: true,
    /** Points de levage et leur charge, en 3D. */
    hoists: true,
    /** Carte lue par rapport à la target plutôt qu'à la moyenne du public. */
    versusTarget: true,
  });
  const result = shallowRef<PredictionResult | null>(null);
  const error = ref<string | null>(null);
  /** Le projet du dernier calcul fini, réussi ou non. */
  const answered = ref<string | null>(null);
  /** Le point cliqué, et la surface qui le porte. */
  const clicked = shallowRef<{ at: Point3; surfaceId: string | null } | null>(null);
  const micId = ref<string | null>(null);
  /** Le micro choisi, à la place d'un point cliqué : la réponse et l'écoute le suivent. */
  const mic = computed(() => scene.value?.mics.find((m) => m.id === micId.value) ?? null);
  const point = computed<Point3 | null>(() => (mic.value ? [mic.value.x, mic.value.y, mic.value.z] : (clicked.value?.at ?? null)));
  /** Surface qui porte le point : c'est elle qui dit la target. */
  const pointSurface = computed(() => {
    if (!mic.value) return clicked.value?.surfaceId ?? null;
    const under = footingAt(scene.value!.surfaces, point.value!);
    return isOn(under, mic.value.z) ? under.surface.id : null;
  });
  function probe(at: Point3 | null, surfaceId: string | null = null) {
    micId.value = null;
    clicked.value = at && { at, surfaceId };
  }
  function probeMic(id: string) {
    clicked.value = null;
    micId.value = id;
  }
  const againstTarget = computed(() => display.versusTarget && !!result.value?.surfaces.some((s) => s.target));
  const response = shallowRef<PointResponse | null>(null);

  const band = computed<BandSelection>(() =>
    display.bandHz === 0
      ? { kind: "wide" }
      : { kind: "thirdOctave", frequencyHz: display.bandHz },
  );
  const sliceId = computed(() => (display.slice ? sliceTarget() : null));

  // Les filtres ne dépendent que de la scène : changer de bande ne les refait pas.
  const autofilter = shallowRef<AutofilterResult | null>(null);
  const autofilterError = ref<string | null>(null);
  const filters = computed(() => autofilter.value?.filters ?? null);

  const refreshFilters = coalesced(async () => {
    const current = scene.value;
    if (!current?.autofilter.enabled) {
      autofilter.value = null;
      autofilterError.value = null;
      return;
    }
    try {
      const r = await api.computeAutofilter(equipped(current));
      if (scene.value !== current || !current.autofilter.enabled) return;
      autofilter.value = r;
      autofilterError.value = null;
    } catch (e) {
      if (scene.value !== current) return;
      autofilter.value = null;
      autofilterError.value = String(e);
    }
  });

  /** Le calcul d'ondes : le dernier fini, tant qu'il vaut pour la scène, ou pourquoi il n'y en a pas. */
  const waves = reactive<{ done: WavesView | null; error: string | null }>({ done: null, error: null });
  const wavesId = computed(() => waves.done?.id ?? null);

  const refresh = coalesced(async () => {
    const current = scene.value;
    if (!current) {
      result.value = null;
      error.value = null;
      return;
    }
    try {
      const r = await api.computePrediction(equipped(current), band.value, display.spacingM, sliceId.value, filters.value, wavesId.value);
      // Scène fermée ou changée entre-temps : ce résultat n'est plus le bon.
      if (scene.value === current) {
        result.value = r;
        error.value = null;
        answered.value = current.id;
      }
    } catch (e) {
      if (scene.value !== current) return;
      error.value = String(e);
      answered.value = current.id;
    }
  });

  const refreshPoint = coalesced(async () => {
    const [current, p] = [scene.value, point.value];
    if (!current || !p) {
      response.value = null;
      return;
    }
    try {
      const r = await api.computePointResponse(equipped(current), p, pointSurface.value, filters.value, wavesId.value);
      if (scene.value === current && point.value) response.value = r;
    } catch {
      // Rien ne joue, ou scène invalide : `refresh` porte le message.
      if (scene.value === current) response.value = null;
    }
  });

  /** Gain proposé pour chaque source. Vide sans target, ou si elle ne se calcule pas : `TargetPanel` dit alors pourquoi. */
  const gains = shallowRef<GainProposal[]>([]);
  const refreshGains = coalesced(async () => {
    const current = scene.value;
    if (!current?.target) {
      gains.value = [];
      return;
    }
    try {
      const r = await api.computeGainProposals(equipped(current));
      if (scene.value === current) gains.value = r;
    } catch {
      if (scene.value === current) gains.value = [];
    }
  });

  // Le modèle 3D embarqué ne change pas un niveau.
  const parts = computed(() => {
    const { folders, ...sheets } = equipment.value;
    return JSON.stringify([sheets, folders.map((f) => [f.data.origins, f.data.measurements, f.sets, f.balloons, f.data.balloons?.variant])]);
  });
  /** Ce que le calcul lit du projet : masquer, verrouiller ou ranger ne le relance pas. */
  const heard = computed(() => {
    if (!scene.value) return null;
    const { layers, mics: _mics, scenery, ...rest } = scene.value;
    // D'un objet, le calcul lit la forme, la place et le matériau.
    const solids = scenery
      .filter((s) => s.materialId && s.enabled)
      .map(({ name: _name, opacity: _opacity, wallMm, ...s }) => ({ ...s, hollow: wallMm !== null }));
    const cut = (list: Layer[], off: boolean): string[] =>
      list.flatMap((l) => (l.group ? cut(l.group.layers, off || !l.group.enabled) : off ? [l.id] : []));
    return JSON.stringify([rest, solids, cut(layers, false).sort()]);
  });
  /** De quoi arrêter ou renvoyer le son. */
  const wavesWanted = computed(() => {
    const s = scene.value;
    return !!s?.waves && s.phase === "real" && (s.groundMaterialId !== null || s.scenery.some((m) => m.materialId && m.enabled));
  });
  /** Ce que lit le calcul d'ondes ; `null` : il ne sert pas. */
  const wavesKey = computed(() => {
    if (!wavesWanted.value || !heard.value) return null;
    // Les filtres suivent la target et l'autofilter ; les niveaux visés n'y changent rien.
    return JSON.stringify([heard.value, parts.value, filters.value, sliceId.value, scene.value!.mics.map((m) => [m.x, m.y, m.z])]);
  });
  let waiting: ReturnType<typeof setTimeout> | undefined;
  watch(
    wavesKey,
    (key) => {
      clearTimeout(waiting);
      waves.done = null;
      waves.error = null;
      void api.cancelWaves();
      if (!key) return;
      // On attend la fin d'un glissement ou d'une saisie.
      waiting = setTimeout(async () => {
        const current = scene.value;
        if (!current) return;
        try {
          const done = await api.computeWaves(equipped(current), sliceId.value, filters.value);
          if (wavesKey.value === key) waves.done = done;
        } catch (e) {
          if (wavesKey.value === key) waves.error = String(e);
        }
      }, 600);
    },
    { immediate: true },
  );
  onScopeDispose(() => {
    clearTimeout(waiting);
    void api.cancelWaves();
  });
  watch([heard, parts], refreshFilters, { immediate: true });
  watch([heard, parts, filters, band, () => display.spacingM, sliceId, wavesId], refresh, { immediate: true });
  watch([heard, parts], refreshGains, { immediate: true });
  watch([heard, parts, filters, point, pointSurface, wavesId], refreshPoint);
  watch(
    () => scene.value?.id,
    () => {
      probe(null);
      autofilter.value = null;
    },
  );

  return { display, result, error, answered, point, pointSurface, mic, probe, probeMic, againstTarget, response, autofilter, autofilterError, gains, filters, parts, heard, waves, wavesWanted };
}

export type Prediction = ReturnType<typeof usePrediction>;
