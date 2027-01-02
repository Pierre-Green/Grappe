// Le projet ouvert : sélection, ajouts, suppressions et enregistrement. Chaque
// modification s'enregistre d'elle-même dans son fichier : un projet en a toujours un.

import { computed, ref, watch } from "vue";
import { useStorage } from "@vueuse/core";
import { useAutosave } from "@/composables/useAutosave";
import { makeCatalog, noEquipment } from "@/composables/useCatalog";
import { trackDocument, useHistory } from "@/composables/useHistory";
import { api } from "@/lib/api";
import { mono, only } from "@/lib/matrix";
import { plain } from "@/lib/objects";
import { footingAt } from "@/lib/surfaces";
import type { SingleSource } from "@/lib/sources";
import type { Channel, Cluster, Equipment, EquippedScene, Matrix, PlacedArray, PlacedCabinet, Point3, Scene, Surface } from "@/lib/types";
import { useBuiltinsStore } from "@/stores/builtins";
import {
  useBumperModelsStore,
  useCabinetsStore,
  useMaterialsStore,
  useSpeakerModelsStore,
  useTargetsStore,
} from "@/stores/library";
import { syncLayers, useLayers } from "./useLayers";
import { useScenery } from "./useScenery";
import { useProjectEquipment } from "./useProjectEquipment";

export type ObjectKind = "array" | "cabinet" | "surface" | "mic" | "scenery";
export type Target = { kind: ObjectKind; id: string };

const PRESETS = {
  floor: { name: "Parterre", role: "audience", x: 6, z: 0, inclineDeg: 0, length: 40, frontWidth: 24, rearWidth: 36, earHeight: 1.7 },
  tier: { name: "Gradin", role: "audience", x: 46, z: 1, inclineDeg: 20, length: 15, frontWidth: 36, rearWidth: 40, earHeight: 1.2 },
  balcony: { name: "Balcon", role: "audience", x: 30, z: 6, inclineDeg: 15, length: 10, frontWidth: 30, rearWidth: 30, earHeight: 1.2 },
  wall: { name: "Mur", role: "wall", x: 50, z: 0, inclineDeg: 90, length: 10, frontWidth: 36, rearWidth: 36, earHeight: 0 },
} as const;

const RECENT_COUNT = 11;

/** Nom d'un projet rangé dans un fichier. */
export const fileName = (path: string) => path.replace(/^.*[/\\]/, "").replace(/\.grappe$/i, "");

export type SurfacePreset = keyof typeof PRESETS;

/** Écart au centre d'une paire gauche / droite, m ; les paires suivantes se
 * posent plus loin, sans se superposer. */
const PAIR_Y = 7;
const PAIR_STEP = 5;

function placeArray(clusterId: string, name: string, x: number, y: number, matrix: Matrix): PlacedArray {
  return {
    id: crypto.randomUUID(), name, clusterId, x, y, bumperHeight: null,
    azimuthDeg: 0, gainDb: 0, matrix, delayMs: 0, inverted: false, enabled: true,
  };
}

function newSurface(preset: SurfacePreset): Surface {
  return {
    id: crypto.randomUUID(), y: 0, azimuthDeg: 0, enabled: true,
    maxRelativeDb: null, targetLevelsDba: null, ...PRESETS[preset],
  };
}

export function useProject() {
  const cabinets = useCabinetsStore();
  const targets = useTargetsStore();
  const materials = useMaterialsStore();
  /** Chemins, du dernier ouvert au plus ancien. */
  const recentFiles = useStorage<string[]>("fichiers-recents", []);
  /** Rouvert au lancement. `draft` : un projet d'avant, sans fichier, jusqu'à ce qu'il en reçoive un. */
  const last = useStorage<{ path: string | null; draft?: string | null }>("projet-ouvert", {
    path: null, draft: localStorage.getItem("dernier-projet"),
  });
  /** Projets d'avant qui viennent de recevoir un fichier : leur chemin, tant qu'on ne l'a pas vu. */
  const moved = useStorage<string[]>("projets-mis-en-fichiers", []);
  const unmoved = ref<string[]>([]);
  /** Fichier du projet ouvert. */
  const path = ref<string | null>(null);

  const scene = ref<Scene | null>(null);
  const layers = useLayers(scene);
  const { selection } = layers;
  const loaded = ref(false);
  const failure = ref<string | null>(null);
  const autosave = useAutosave<EquippedScene>((s) => api.saveProjectFile(path.value!, s));

  // Ouvrir un projet remplace l'objet, le modifier non : seul le second cas est
  // à enregistrer.
  watch(
    scene,
    (now, before) => {
      if (now && now === before) {
        autosave.schedule(equipped(now));
      }
    },
    { deep: true },
  );

  const scenery = useScenery(scene);
  const history = useHistory();
  trackDocument(history, scene, layers.tidy);

  const own = useProjectEquipment(scene, history, () => {
    if (scene.value) autosave.schedule(equipped(scene.value));
  });
  const { equipment, equipped } = own;
  const catalog = makeCatalog(() => equipment.value);
  function updateEquipment(ids: string[]) {
    return own.update(ids);
  }

  async function attempt(job: () => Promise<void>) {
    try {
      await job();
      failure.value = null;
    } catch (e) {
      failure.value = String(e);
    }
  }

  function show({ equipment: parts, ...opened }: EquippedScene, file: string) {
    path.value = file;
    own.load(parts);
    // Un projet d'avant les calques les reçoit ici ; il ne se réécrit qu'à la première modification.
    syncLayers(opened);
    scene.value = opened;
    selection.value = null;
    last.value = { path: file };
    remember(file);
  }
  function remember(file: string) {
    recentFiles.value = [file, ...recentFiles.value.filter((p) => p !== file)].slice(0, RECENT_COUNT);
  }

  /** Avant de quitter un projet : on ne l'abandonne pas s'il n'a pas pu s'écrire. */
  async function settle() {
    await autosave.flush();
    if (scene.value && autosave.error.value) {
      throw new Error(`le projet ouvert ne s'enregistre pas (${autosave.error.value}) : enregistre-le ailleurs avant d'en changer`);
    }
  }

  const openFile = (file: string) =>
    attempt(async () => {
      await settle();
      let opened: EquippedScene;
      try {
        opened = await api.openProjectFile(file);
      } catch (e) {
        recentFiles.value = recentFiles.value.filter((p) => p !== file);
        throw e;
      }
      // Modifié pendant la lecture, l'ancien projet s'écrit encore dans son fichier à lui.
      await settle();
      show(opened, file);
    });

  async function pick() {
    let file: string | null = null;
    await attempt(async () => void (file = await api.pickProject()));
    if (file) await openFile(file);
  }

  /** Le projet double-cliqué dans le système, s'il y en a un. */
  async function openAsked() {
    const file = await api.takeAskedFile();
    if (file) await openFile(file);
    return !!file;
  }

  const saveAs = () =>
    attempt(async () => {
      const current = scene.value;
      if (!current) return;
      const file = await api.pickProjectDestination(fileName(path.value!));
      if (!file || scene.value !== current) return;
      await autosave.flush();
      await api.saveProjectFile(file, equipped(plain(current)));
      path.value = file;
      last.value = { path: file };
      remember(file);
      // Ce que l'ancien endroit a refusé part dans le nouveau.
      await autosave.flush();
    });

  const save = () => autosave.flush();

  /** Où ranger un projet qui n'existe pas encore. `null` si annulé. */
  async function destination(name: string) {
    const file = await api.pickProjectDestination(name);
    if (file && file === path.value) throw "ce fichier est celui du projet ouvert : choisis un autre nom";
    return file;
  }

  const create = () =>
    attempt(async () => {
      const file = await destination("Nouveau projet");
      if (!file) return;
      await settle();
      const created: EquippedScene = {
        id: crypto.randomUUID(),
        name: fileName(file),
        atmosphere: { temperatureC: 20, humidityPct: 50, pressureKpa: 101.325 },
        groundMaterialId: null,
        waves: false,
        phase: "real",
        clusters: [],
        arrays: [],
        cabinets: [],
        surfaces: [newSurface("floor")],
        mics: [],
        scenery: [],
        autofilter: { enabled: false, firMinHz: 600, sampleRateHz: 96000, taps: 512, maxAttenuationDb: 6, boxesPerChannel: 1 },
        target: null,
        equipment: noEquipment(),
        layers: [],
      };
      await api.saveProjectFile(file, created);
      await settle();
      show(plain(created), file);
    });

  /** L'application gardait des projets sans fichier : chacun en reçoit un. */
  async function moveDrafts() {
    const { files, problems } = await api.moveDrafts();
    unmoved.value = problems;
    if (files.length === 0) return;
    for (const f of files) remember(f.path);
    moved.value = [...moved.value, ...files.map((f) => f.path)];
    const opened = files.find((f) => f.id === last.value.draft);
    if (opened && !last.value.path) last.value = { path: opened.path };
  }

  async function init() {
    await attempt(async () => {
      await Promise.all([
        targets.fetchAll(),
        materials.fetchAll(),
        cabinets.fetchAll(),
        useSpeakerModelsStore().fetchAll(),
        useBumperModelsStore().fetchAll(),
        useBuiltinsStore().fetchOnce(),
      ]);
    });
    if (!failure.value) await attempt(moveDrafts);
    if (!failure.value && !(await openAsked()) && last.value.path) await openFile(last.value.path);
    loaded.value = true;
  }

  /** Ordonnée d'une source d'une paire : à l'endroit choisi s'il est assez
   * loin de l'axe, sinon à la place habituelle. */
  const pairY = (at: Point3 | null, usual: number) => (at && Math.abs(at[1]) > 0.5 ? Math.abs(at[1]) : usual);
  const round = (v: number) => Math.round(v * 10) / 10;

  /** Ajoute des montages au projet, sans les poser. `from` : le matériel du projet
   * d'où ils viennent. */
  function addClusters(added: Cluster[], from?: Equipment) {
    if (!scene.value) return;
    if (from) own.offer(from);
    const names = new Set(scene.value.clusters.map((c) => c.name));
    for (const c of added) {
      let name = c.name;
      for (let i = 2; names.has(name); i++) name = `${c.name} ${i}`;
      names.add(name);
      scene.value.clusters.push({ ...plain(c), name });
    }
  }
  const placedWith = (clusterId: string) => (scene.value?.arrays ?? []).filter((a) => a.clusterId === clusterId);
  /** Retire un montage, et ce qui le montre dans la salle. */
  function removeCluster(id: string) {
    if (!scene.value) return;
    scene.value.arrays = scene.value.arrays.filter((a) => a.clusterId !== id);
    scene.value.clusters = scene.value.clusters.filter((c) => c.id !== id);
    layers.tidy();
  }

  function addArrays(cluster: Cluster, pair: boolean, at: Point3 | null) {
    if (!scene.value) return;
    const pairs = scene.value.arrays.filter((a) => a.name.startsWith("Gauche")).length;
    const suffix = pairs > 0 ? ` ${pairs + 1}` : "";
    const y = pairY(at, PAIR_Y + pairs * PAIR_STEP);
    const alone = `${cluster.compartment === "stacked" ? "Stack" : "Grappe"} ${scene.value.arrays.length + 1}`;
    const place = (name: string, side: number, matrix = mono()) =>
      placeArray(cluster.id, name, round(at?.[0] ?? 0), round(side), matrix);
    const added = pair
      ? [place(`Gauche${suffix}`, y, only("R")), place(`Droite${suffix}`, -y, only("L"))]
      : [place(alone, at?.[1] ?? 0)];
    scene.value.arrays.push(...added);
    selection.value = { kind: "array", id: added[0].id };
  }

  function addSingle(source: SingleSource, pair: boolean, at: Point3 | null) {
    if (!scene.value) return;
    const { cabinets } = scene.value;
    // Côte à côte, pour que chaque nouvelle enceinte se voie.
    const last = cabinets[cabinets.length - 1];
    const beside = last ? last.y - source.width / 1000 - 0.3 : 0;
    const same = cabinets.filter((c) => c.modelId === source.id).length;
    const place = (name: string, y: number, matrix = mono()): PlacedCabinet => ({
      id: crypto.randomUUID(), name, modelId: source.id,
      x: round(at?.[0] ?? 1), y: round(y), z: round(at?.[2] ?? 0),
      azimuthDeg: 0, tiltDeg: 0, gainDb: 0, matrix, delayMs: 0, inverted: false, enabled: true, setup: null,
    });
    const suffix = same > 0 ? ` ${same + 1}` : "";
    const y = pairY(at, PAIR_Y);
    // Le grave se règle en mono : une paire de subs reçoit les deux canaux.
    const side = (c: Channel) => (source.kind === "subwoofer" ? mono() : only(c));
    const added = pair
      ? [place(`${source.name} gauche${suffix}`, y, side("R")), place(`${source.name} droite${suffix}`, -y, side("L"))]
      : [place(`${source.name}${suffix}`, at?.[1] ?? beside)];
    cabinets.push(...added);
    selection.value = { kind: "cabinet", id: added[0].id };
  }

  function addSurface(preset: SurfacePreset) {
    if (!scene.value) return;
    const added = newSurface(preset);
    scene.value.surfaces.push(added);
    selection.value = { kind: "surface", id: added.id };
  }

  /** `at` : la capsule. Sinon, au milieu du premier public, à hauteur d'oreille. */
  function addMic(at: Point3 | null) {
    if (!scene.value) return;
    const { mics, surfaces } = scene.value;
    const s = surfaces.find((x) => x.role === "audience");
    const [turn, half] = s ? [(s.azimuthDeg * Math.PI) / 180, (s.length * Math.cos((s.inclineDeg * Math.PI) / 180)) / 2] : [0, 0];
    const [x, y] = at ?? (s ? [s.x + half * Math.cos(turn), s.y + half * Math.sin(turn)] : [10, 0]);
    const z = at?.[2] ?? (s && footingAt([s], [x, y, 0])?.ear) ?? 1.7;
    const names = new Set(mics.map((m) => m.name));
    let number = 1;
    while (names.has(`Micro ${number}`)) number++;
    const cm = (v: number) => Math.round(v * 100) / 100;
    const added = { id: crypto.randomUUID(), name: `Micro ${number}`, x: cm(x), y: cm(y), z: cm(z) };
    mics.push(added);
    selection.value = { kind: "mic", id: added.id };
  }

  const addScenery = (at: Point3 | null) =>
    attempt(async () => {
      const { added, problems } = await scenery.add(at);
      if (added.length > 0) selection.value = { kind: "scenery", id: added[0].id };
      if (problems.length > 0) throw problems.join(" · ");
    });

  const selected = <T extends { id: string }>(kind: ObjectKind, list: () => T[] | undefined) =>
    computed(() =>
      selection.value?.kind === kind ? list()?.find((o) => o.id === selection.value?.id) : undefined,
    );
  const selectedArray = selected("array", () => scene.value?.arrays);
  const selectedCabinet = selected("cabinet", () => scene.value?.cabinets);
  const selectedSurface = selected("surface", () => scene.value?.surfaces);
  const selectedMic = selected("mic", () => scene.value?.mics);
  const selectedScenery = selected("scenery", () => scene.value?.scenery);
  /** La grappe que montrent les charges et la coupe : la choisie, à défaut la
   * première active. */
  const shownArray = computed(
    () => selectedArray.value ?? scene.value?.arrays.find((a) => !layers.is("muted", a.id)) ?? scene.value?.arrays[0],
  );

  return {
    recentFiles, moved, unmoved, path, catalog, equipment, differences: own.differences, updateEquipment,
    scene, selection, selectedArray, selectedCabinet, selectedSurface, selectedMic, selectedScenery, shownArray, loaded,
    status: autosave.status,
    error: computed(() => failure.value ?? autosave.error.value ?? own.error.value),
    /** Une demande refusée se lit puis se ferme ; les autres erreurs durent tant que leur cause. */
    refused: failure,
    init, create, pick, openFile, openAsked, save, saveAs, destination, addClusters, placedWith, removeCluster, addArrays, addSingle, addSurface, addMic, addScenery, scenery,
    layers, history,
  };
}

export type Project = ReturnType<typeof useProject>;
