// Ce que montre l'espace de travail : la salle, les charges ou les deux, et
// l'onglet ouvert dans les réglages d'une source.

import { reactive } from "vue";
import { useStorage } from "@vueuse/core";
import { usePanels } from "@/composables/usePanels";
import type { Point3 } from "@/lib/types";

export type CenterView = "room" | "both" | "loads";

export type ArrayTab = "place" | "filters" | "mount";

export function useLayout() {
  const panels = usePanels();
  const layout = reactive({
    center: useStorage<CenterView>("vue-centrale", "room"),
    /** Gardé d'une source à l'autre, pour les comparer. */
    arrayTab: "place" as ArrayTab,
    /** Fenêtre d'ajout ouverte, et où poser la source si l'endroit est choisi. */
    adding: null as { at: Point3 | null } | null,
    /** Reprise de grappes d'un autre projet, et l'ajout à rouvrir ensuite. */
    importing: null as { then: { at: Point3 | null } | null } | null,
    /** Demandés par un geste précis : le panneau s'ouvre s'il était fermé. */
    openSettings(tab?: ArrayTab) {
      if (tab) layout.arrayTab = tab;
      panels.value.room.right = true;
    },
  });
  return layout;
}

export type Layout = ReturnType<typeof useLayout>;
