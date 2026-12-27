// Le menu natif, construit par `src-tauri/src/menu.rs` : il n'envoie que des
// identifiants. L'interface agit, puis lui rend la liste des projets récents.

import { onScopeDispose, shallowRef } from "vue";
import { useRouter } from "vue-router";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { inOtherText, useActiveHistory } from "./useHistory";
import { usePanels, viewOf } from "./usePanels";
import { useUpdate } from "./useUpdate";

export type ProjectCommand =
  | { kind: "new" | "open" | "asked" | "save" | "saveAs" | "settings" | "delete" }
  | { kind: "recent" | "draft"; id: string };

/** Demande en attente : la page du projet n'est peut-être pas encore affichée. */
const pending = shallowRef<ProjectCommand | null>(null);
export const usePendingCommand = () => pending;

/** À poser une fois par fenêtre. */
export function useAppMenu() {
  const router = useRouter();
  const history = useActiveHistory();
  const panels = usePanels();
  const update = useUpdate();

  async function run(id: string) {
    if (id === "undo" || id === "redo") {
      // Dans une recherche ou une fenêtre ouverte, on annule la frappe.
      if (inOtherText(document.activeElement)) document.execCommand(id);
      else await history.value?.[id]();
      return;
    }
    if (id === "view-left" || id === "view-right") {
      const shown = panels.value[viewOf(router.currentRoute.value.path)];
      const side = id === "view-left" ? "left" : "right";
      shown[side] = !shown[side];
      return;
    }
    if (id === "update-check") return void update.check(true);
    const [, family, rest] = /^(\w+)[-:](.*)$/s.exec(id)!;
    pending.value = (family === "project" ? { kind: rest } : { kind: family, id: rest }) as ProjectCommand;
    // Les réglages sont avec la salle ; le reste vaut sur toutes les vues du projet.
    if (id === "project-settings" || !router.currentRoute.value.path.startsWith("/project")) await router.push("/project");
  }

  const heard = getCurrentWebviewWindow().listen<string>("menu", (e) => void run(e.payload));
  onScopeDispose(() => void heard.then((stop) => stop()));
}
