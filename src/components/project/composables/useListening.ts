// Écouter la salle : un morceau du projet, joué comme il sonne au point choisi. Le
// point est celui de la réponse affichée ; en changer ne coupe pas le morceau. Le son
// se calcule et se joue dans Rust : ici, on dit seulement quoi écouter.

import { computed, onScopeDispose, reactive, ref, watch } from "vue";
import { listen } from "@tauri-apps/api/event";
import { useIntervalFn, useStorage } from "@vueuse/core";
import { api } from "@/lib/api";
import { mono, sameMatrix } from "@/lib/matrix";
import { coalesced } from "@/lib/objects";
import type { ListeningOutput, PlayerStatus, Sound } from "@/lib/types";
import { useSoundsStore } from "@/stores/library";
import type { Prediction } from "./usePrediction";
import type { Project } from "./useProject";

export function useListening(project: Project, prediction: Prediction, visible: () => boolean) {
  const { scene, equipment, layers } = project;
  const { point, filters, parts, heard } = prediction;
  const library = useSoundsStore();

  const active = ref(false);
  const playing = ref(false);
  const error = ref<string | null>(null);
  /** Le morceau choisi ne se lit pas, ou n'est pas sur cet ordinateur. */
  const soundError = ref<string | null>(null);
  const limited = ref(false);
  /** Niveau de la place écoutée par rapport à la moyenne du public, dB. */
  const placeDb = ref<number | null>(null);
  const chosen = ref<string | null>(null);
  const settings = reactive({
    original: false,
    leveled: false,
    /** De la marge : les premiers rangs et les subs dépassent la moyenne du public. */
    volumeDb: useStorage("volume-ecoute", -12),
  });
  /** Dépend de ce qui est branché à cet ordinateur : il ne va pas dans le projet. */
  const output = useStorage<ListeningOutput>("sortie-ecoute", "headphones");
  /** Numéro du lecteur ouvert dans Rust. */
  const player = ref<number | null>(null);

  /** Ceux du projet, dans l'ordre d'ajout. */
  const own = computed(() => {
    const known = [...equipment.value.sounds, ...library.items];
    return (scene.value?.sounds ?? []).flatMap((id) => known.find((s) => s.id === id) ?? []);
  });
  /** Tout ce qui joue reçoit la même chose : le morceau sort sans largeur. */
  const flat = computed(() => {
    const sources = [...(scene.value?.arrays ?? []), ...(scene.value?.cabinets ?? [])].filter((s) => !layers.is("muted", s.id));
    return sources.length > 0 && sources.every((s) => sameMatrix(s.matrix, mono()));
  });
  const others = computed(() => library.items.filter((s) => !scene.value?.sounds.includes(s.id)));
  const sound = computed(() => own.value.find((s) => s.id === chosen.value) ?? own.value[0] ?? null);

  // --- Le morceau et la place ------------------------------------------------------
  const loading = ref(false);
  const load = coalesced(async () => {
    const target = player.value;
    if (target === null) return;
    loading.value = true;
    try {
      await api.setPlayerSound(target, sound.value?.id ?? null);
      if (player.value === target) soundError.value = null;
    } catch (e) {
      if (player.value === target) soundError.value = String(e);
    } finally {
      loading.value = false;
    }
  });
  const refresh = coalesced(async () => {
    const [target, current] = [player.value, scene.value];
    if (target === null || !current) return;
    try {
      const db = await api.setPlayerPlace(target, { ...current, equipment: equipment.value }, point.value, output.value, filters.value);
      if (player.value !== target) return;
      placeDb.value = db;
      error.value = null;
    } catch (e) {
      if (player.value !== target) return;
      placeDb.value = null;
      error.value = String(e);
    }
  });

  // --- Où en est le morceau ----------------------------------------------------------
  const positionS = ref(0);
  /** Une réponse partie avant un saut montrerait l'ancien endroit. */
  let jumps = 0;
  useIntervalFn(async () => {
    const [target, before] = [player.value, jumps];
    if (target === null) return;
    const at = await api.getPlayerPosition(target).catch(() => null);
    if (at !== null && player.value === target && jumps === before) positionS.value = at;
  }, 100);
  async function seek(seconds: number) {
    if (player.value === null) return;
    jumps++;
    positionS.value = seconds;
    await api.seekPlayer(player.value, seconds);
  }

  // --- Commandes ---------------------------------------------------------------------
  const toggle = () => (playing.value = !playing.value);

  async function open() {
    error.value = null;
    try {
      const opened = await api.openPlayer();
      if (!active.value) return void api.closePlayer(opened);
      // Rust ne garde que le dernier ouvert.
      player.value = Math.max(opened, player.value ?? 0);
    } catch (e) {
      playing.value = false;
      error.value = String(e);
    }
  }
  function start() {
    if (active.value) return;
    active.value = true;
    playing.value = true;
    void library.fetchAll().catch((e) => (error.value = String(e)));
  }
  function stop() {
    if (player.value !== null) void api.closePlayer(player.value);
    player.value = null;
    active.value = false;
    playing.value = false;
    limited.value = false;
    placeDb.value = null;
    positionS.value = 0;
    soundError.value = null;
  }

  /** Un son de la bibliothèque entre dans le projet dès qu'on s'en sert. */
  function choose(id: string) {
    if (!scene.value) return;
    if (!scene.value.sounds.includes(id)) scene.value.sounds.push(id);
    chosen.value = id;
    playing.value = true;
  }
  function removeFromProject(id: string) {
    if (scene.value) scene.value.sounds = scene.value.sounds.filter((s) => s !== id);
  }
  async function add() {
    try {
      const { sounds, problems } = await api.importSounds();
      const before = sound.value?.id;
      await library.fetchAll();
      sounds.forEach((s: Sound) => scene.value?.sounds.includes(s.id) || scene.value?.sounds.push(s.id));
      if (sounds.length > 0) choose(sounds[0].id);
      // Celui qui manquait vient d'arriver : même identifiant, à relire.
      if (sounds.some((s) => s.id === before) && sound.value?.id === before) void load();
      error.value = problems.join(" · ") || null;
    } catch (e) {
      error.value = String(e);
    }
  }

  // Aussi après une sortie perdue : relancer la lecture en ouvre une autre.
  watch(playing, (now) => now && player.value === null && void open());
  watch([player, () => sound.value?.id], load);
  watch([player, heard, parts, filters, point, output], refresh);
  watch([player, playing, settings], () => {
    if (player.value !== null) void api.setPlayerMix(player.value, { ...settings, playing: playing.value });
  }, { deep: true });
  // Rien ne joue dans le dos de l'utilisateur.
  watch(visible, (now) => !now && (playing.value = false));
  watch(() => scene.value?.id, stop);
  const status = listen<PlayerStatus>("player-status", ({ payload }) => {
    if (payload.player !== player.value) return;
    limited.value = payload.limited;
    if (!payload.error) return;
    player.value = null;
    playing.value = false;
    error.value = payload.error;
  });
  onScopeDispose(() => {
    stop();
    void status.then((off) => off());
  });

  return { active, playing, loading, error: computed(() => soundError.value ?? error.value), limited, placeDb, positionS, seek, player, settings, output, sound, own, others, flat, start, stop, toggle, choose, removeFromProject, add };
}

export type ListeningMode = ReturnType<typeof useListening>;
