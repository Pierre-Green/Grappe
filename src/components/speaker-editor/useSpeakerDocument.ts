// L'enceinte ouverte : sa fiche et son dossier (3D, origines, mesures), enregistrés
// tout seuls, et sa géométrie recalculée par Rust à chaque changement.

import { computed, onMounted, reactive, ref, shallowReactive, shallowRef, watch } from "vue";
import { saveOnClose, useSheet, worst } from "@/components/part-editor/useSheet";
import { useAutosave } from "@/composables/useAutosave";
import { trackDocument, useHistory } from "@/composables/useHistory";
import { api } from "@/lib/api";
import { coalesced, plain } from "@/lib/objects";
import type { BalloonFile, CabinetModel, GllContent, GllWanted, MeasurementSet, SpeakerData, SpeakerModel, SpeakerSheet, SpeakerView } from "@/lib/types";
import { replaces } from "./labels";
import { useBuiltinsStore } from "@/stores/builtins";
import { fetchLibrary, useBumperModelsStore, useCabinetsStore, useSpeakerModelsStore } from "@/stores/library";

export type Selection =
  | { kind: "sheet" | "hardware" | "fit" | "acoustics" }
  | { kind: "mesh" }
  | { kind: "balloons" }
  | { kind: "rigging"; name: string }
  | { kind: "origin" | "set"; id: string };

/** Ce qu'un relevé qu'on enregistre fait au ballon. */
export interface BalloonUse {
  make: boolean;
  /** Les relevés déjà utilisés qu'il remplace sont mis de côté, sans être effacés. */
  alone: boolean;
}

/** Les deux faces d'une enceinte, un onglet chacune : l'objet, et ce qu'il rayonne. */
export type EditorTab = "physical" | "acoustic";
const ACOUSTIC: Selection["kind"][] = ["acoustics", "balloons", "origin", "set"];
export const tabOf = ({ kind }: Selection): EditorTab => (ACOUSTIC.includes(kind) ? "acoustic" : "physical");

export function useSpeakerDocument(speakerId: string) {
  const data = ref<SpeakerData | null>(null);
  const view = shallowRef<SpeakerView | null>(null);
  const failure = ref<string | null>(null);
  /** Chaque onglet garde ce qu'on y regardait ; l'acoustique le choisit à sa première ouverture. */
  const chosen = shallowReactive<{ physical: Selection; acoustic: Selection | null }>({ physical: { kind: "sheet" }, acoustic: null });
  const shownTab = ref<EditorTab>("physical");
  const tab = computed({
    get: () => shownTab.value,
    set: (next) => {
      if (next === "acoustic" && !chosen.acoustic) {
        const first = data.value?.measurements[0];
        // La prédiction ne lit que le ballon : c'est lui qu'on montre d'abord.
        if (data.value?.balloons) chosen.acoustic = { kind: "balloons" };
        else chosen.acoustic = first ? { kind: "set", id: first.id } : { kind: "acoustics" };
      }
      shownTab.value = next;
    },
  });
  /** Choisir un élément ouvre son onglet. */
  const selection = computed<Selection>({
    get: () => (tab.value === "acoustic" && chosen.acoustic) || chosen.physical,
    set: (s) => {
      if (tabOf(s) === "acoustic") chosen.acoustic = s;
      else chosen.physical = s;
      shownTab.value = tabOf(s);
    },
  });
  const layers = reactive({
    /** L'enceinte, dans l'onglet acoustique. */
    speaker: true,
    body: true, mesh: true, centreOfGravity: true, rigging: true, wavefront: true, microphones: true, balloon: true,
  });
  const autosave = useAutosave<SpeakerData>((d) => api.saveSpeakerData(d));
  const history = useHistory();
  trackDocument(history, data, () => follow());
  // Une enceinte à accastillage ou un simple caisson : l'une des deux reste vide.
  const [speakers, bumpers] = [useSpeakerModelsStore(), useBumperModelsStore()];
  const speaker = useSheet<SpeakerModel>("speakers", speakers, speakerId, history, () => follow());
  const cabinet = useSheet<CabinetModel>("cabinets", useCabinetsStore(), speakerId, history, () => follow());
  const sheet = computed(() => (cabinet.draft.value ? cabinet : speaker));

  /** Annuler ce qui se voit dans l'autre onglet y ramène : rien ne change en cachette. */
  function facets(): Record<EditorTab, string> {
    const { acoustics, ...hardware } = speaker.draft.value ?? {};
    const { kind, bandHz, coverageHorizontalDeg, coverageVerticalDeg, ...box } = cabinet.draft.value ?? {};
    const { mesh, ...sound } = data.value ?? {};
    return {
      physical: JSON.stringify([hardware, box, mesh]),
      acoustic: JSON.stringify([acoustics, kind, bandHz, coverageHorizontalDeg, coverageVerticalDeg, sound]),
    };
  }
  let seen = facets();
  watch([data, speaker.draft, cabinet.draft], () => (seen = facets()), { deep: true });
  function follow() {
    const now = facets();
    const other = tab.value === "physical" ? "acoustic" : "physical";
    if (now[tab.value] === seen[tab.value] && now[other] !== seen[other]) tab.value = other;
  }

  const saves = [autosave, speaker.autosave, cabinet.autosave];
  /** Ce que donne la fiche telle qu'éditée. */
  const report = shallowRef<SpeakerSheet | null>(null);

  const describe = coalesced(async () => {
    if (!data.value) return;
    try {
      const [s, c] = [plain(speaker.draft.value), plain(cabinet.draft.value)];
      view.value = await api.describeSpeaker(plain(data.value), s, c);
      if (s) report.value = await api.describeSpeakerSheet(s);
      failure.value = null;
    } catch (e) {
      failure.value = String(e);
    }
  });

  watch(
    data,
    (now, before) => {
      if (!now) return;
      if (now === before) autosave.schedule(now);
      void describe();
    },
    { deep: true },
  );

  // Ce qui se monte avec elle dépend aussi des autres pièces.
  watch([speaker.draft, cabinet.draft, () => speakers.items, () => bumpers.items], () => void describe(), { deep: true });

  async function attempt<T>(job: () => Promise<T>): Promise<T | null> {
    try {
      failure.value = null;
      return await job();
    } catch (e) {
      failure.value = String(e);
      return null;
    }
  }

  onMounted(async () => {
    await attempt(async () => {
      await Promise.all([fetchLibrary(), useBuiltinsStore().fetchOnce()]);
      if (!speaker.open() && !cabinet.open()) throw new Error("Cette enceinte n'est plus dans la bibliothèque.");
      data.value = await api.loadSpeakerData(speakerId);
    });
    await saveOnClose(saves);
  });

  const origin = computed(() => {
    const s = chosen.acoustic;
    return s?.kind === "origin" ? data.value?.origins.find((o) => o.id === s.id) : undefined;
  });
  const set = computed(() => {
    const s = chosen.acoustic;
    return s?.kind === "set" ? data.value?.measurements.find((m) => m.id === s.id) : undefined;
  });
  // Annuler peut retirer ce qu'on regardait.
  watch([origin, set, () => data.value?.mesh, () => data.value?.balloons], () => {
    const kind = chosen.acoustic?.kind;
    const lost = (kind === "origin" && !origin.value) || (kind === "set" && !set.value) || (kind === "balloons" && !data.value?.balloons);
    if (lost) chosen.acoustic = { kind: "acoustics" };
    if (chosen.physical.kind === "mesh" && !data.value?.mesh) chosen.physical = { kind: "sheet" };
  });

  function addOrigin() {
    const id = crypto.randomUUID();
    const [front] = data.value!.origins;
    data.value!.origins.push({ ...plain(front), id, name: `Origine ${data.value!.origins.length + 1}` });
    selection.value = { kind: "origin", id };
  }
  const setsFrom = (originId: string) => data.value?.measurements.filter((m) => m.originId === originId).length ?? 0;
  function removeOrigin(id: string) {
    data.value!.origins = data.value!.origins.filter((o) => o.id !== id);
  }
  function removeSet(id: string) {
    data.value!.measurements = data.value!.measurements.filter((m) => m.id !== id);
  }

  async function refitRearBar() {
    const fitted = await attempt(() => api.refitRearBar(plain(speaker.draft.value!)));
    if (fitted) Object.assign(speaker.draft.value!, fitted);
  }

  async function importMesh() {
    const file = await attempt(() => api.importSpeakerMesh(speakerId));
    if (!file) return;
    // Un GLB est en mètres, y en haut et face vers z ; STL et 3MF sont en mm.
    const glb = file.endsWith(".glb");
    data.value!.mesh = {
      file, unitMm: glb ? 1000 : 1, rotationDeg: glb ? [90, 0, 90] : [0, 0, 0], offsetMm: [0, 0, 0],
    };
    selection.value = { kind: "mesh" };
  }

  /** Vérifier un gros fichier prend quelques secondes. */
  const readingBalloons = ref(false);
  const importBalloons = () => takeBalloons(() => api.importSpeakerBalloons(speakerId));
  /** GLL ouvert : reste à dire quelle caisse décrit cette enceinte. */
  const gll = ref<GllContent | null>(null);
  const pickGll = () =>
    attempt(async () => {
      const path = await api.pickGll();
      if (path) gll.value = await api.openGll(path);
    });
  async function takeGll(content: GllContent, [{ index }]: GllWanted[]) {
    const depth = speaker.draft.value?.depth ?? cabinet.draft.value?.depth ?? 0;
    // Un modèle 3D déjà choisi reste.
    const { balloons, mesh } = await api.importGllBalloons(content.ticket, index, speakerId, depth, !data.value!.mesh);
    data.value!.balloons = balloons;
    if (mesh && !data.value!.mesh) data.value!.mesh = mesh;
    selection.value = { kind: "balloons" };
  }
  /** D'après la fiche et les relevés tels qu'édités. */
  const madeNow = () => api.makeSpeakerBalloon(plain(data.value!), plain(speaker.draft.value), plain(cabinet.draft.value));
  const makeBalloon = () => takeBalloons(madeNow);

  /** Raccord d'une enceinte à guide avec ses haut-parleurs de grave ; `null` : une seule voie. */
  const crossoverHz = computed(() => view.value?.mouth?.omniBelowHz ?? null);
  /** Un relevé de cette voie prend-il la place de celui-ci ? */
  const replaced = (way: string, m: MeasurementSet) => crossoverHz.value === null || replaces(way, m.way);

  /** Pourquoi un relevé tout juste enregistré n'a pas donné de ballon. */
  const refused = ref<{ setId: string; reason: string } | null>(null);
  /** Ajoute un relevé au dossier et, si on le veut, en fait le ballon. */
  async function addSet(added: MeasurementSet, { make, alone }: BalloonUse) {
    const sets = data.value!.measurements;
    if (!make) sets.push(added);
    else {
      // Une seule réponse dans l'axe sert ; à fréquence égale, le premier relevé l'emporte.
      const others = sets.map((m) => {
        // Une répétition sur l'enceinte simulée ne se mêle pas à une vraie mesure.
        const fake = !!m.simulated && !added.simulated;
        return { ...m, axis: added.axis || fake ? undefined : m.axis, predictionHz: (alone && replaced(added.way, m)) || fake ? null : m.predictionHz };
      });
      data.value!.measurements = [added, ...others];
    }
    selection.value = { kind: "set", id: added.id };
    refused.value = null;
    if (!make) return;
    readingBalloons.value = true;
    try {
      data.value!.balloons = await madeNow();
      selection.value = { kind: "balloons" };
    } catch (e) {
      // Le relevé est gardé, mais rien ne doit changer à ce que lit la prédiction.
      data.value!.measurements = [...sets, { ...added, axis: undefined, predictionHz: null }];
      refused.value = { setId: added.id, reason: String(e) };
    }
    readingBalloons.value = false;
  }
  /** Prend ou rend la réponse dans l'axe d'un relevé. */
  async function useAxis(id: string, on: boolean) {
    const axis = on ? await attempt(() => api.readAxis(speakerId, id)) : null;
    if (on && !axis) {
      failure.value ??= "Ce relevé n'a pas de position dans l'axe.";
      return;
    }
    for (const m of data.value!.measurements) if (on || m.id === id) m.axis = m.id === id ? (axis ?? undefined) : undefined;
  }
  async function takeBalloons(job: () => Promise<BalloonFile | null>) {
    readingBalloons.value = true;
    const found = await attempt(job);
    readingBalloons.value = false;
    if (!found) return;
    data.value!.balloons = found;
    selection.value = { kind: "balloons" };
  }

  /** Reprend le modèle d'une autre enceinte, déjà posé. */
  async function copyMesh(from: string) {
    const mesh = await attempt(() => api.copySpeakerMesh(speakerId, from));
    if (!mesh) return;
    data.value!.mesh = mesh;
    selection.value = { kind: "mesh" };
  }

  return {
    speakerId, data, view, crossoverHz, replaced, tab, chosen, selection, layers, origin, set, attempt, report,
    speaker: speaker.draft, cabinet: cabinet.draft,
    readonly: computed(() => sheet.value.readonly.value),
    duplicate: () => attempt(() => sheet.value.duplicate()),
    refitRearBar,
    status: computed(() => worst(saves)),
    error: computed(() => failure.value ?? saves.find((s) => s.error.value)?.error.value ?? null),
    addOrigin, removeOrigin, setsFrom, removeSet, importMesh, copyMesh, importBalloons, gll, pickGll, takeGll, makeBalloon, readingBalloons, addSet, useAxis, refused,
  };
}
export type SpeakerDocument = ReturnType<typeof useSpeakerDocument>;
