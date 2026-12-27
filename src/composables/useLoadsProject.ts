// Le projet ouvert, transmis à la fenêtre des charges dimensionnantes. Il ne vit que
// dans la fenêtre principale : elle l'envoie à chaque changement, et sur demande.

import { onScopeDispose, shallowRef, watch } from "vue";
import { emitTo } from "@tauri-apps/api/event";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import type { Cluster, Equipment } from "@/lib/types";
import { noEquipment } from "./useCatalog";

export interface LoadsProject {
  name: string;
  clusters: Cluster[];
  /** Seulement ce que lit le calcul : ni mesures, ni morceaux. */
  equipment: Equipment;
}

const LOADS = "loads";
const PROJECT = "loads-project";
const ASKED = "loads-asked";

/** Gardé hors de la page du projet, pour répondre dès qu'on le demande. */
const current = shallowRef<LoadsProject | null>(null);

/** Dans la page du projet : dit ce qui est ouvert. `undefined` : on ne sait pas encore. */
export function shareLoadsProject(project: () => LoadsProject | null | undefined) {
  watch(
    () => {
      const p = project();
      if (!p) return p;
      const { speakers, bumpers, bumperBars } = p.equipment;
      return JSON.stringify({ ...p, equipment: { ...noEquipment(), speakers, bumpers, bumperBars } });
    },
    (json) => {
      if (json !== undefined) current.value = json && JSON.parse(json);
    },
    { immediate: true },
  );
}

/** À poser une fois, dans la fenêtre principale. */
export function useLoadsFeed() {
  const send = () => emitTo(LOADS, PROJECT, current.value).catch(console.error);
  watch(current, send);
  const heard = getCurrentWebviewWindow().listen(ASKED, send);
  onScopeDispose(() => void heard.then((stop) => stop()));
}

/** Dans la fenêtre des charges. `undefined` : pas encore reçu. */
export function useLoadsProject() {
  const project = shallowRef<LoadsProject | null>();
  const heard = getCurrentWebviewWindow().listen<LoadsProject | null>(PROJECT, (e) => (project.value = e.payload));
  heard.then(() => emitTo("main", ASKED)).catch(console.error);
  onScopeDispose(() => void heard.then((stop) => stop()));
  return project;
}
