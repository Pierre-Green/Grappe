// Raccourcis des calques, valables dans la liste comme dans la vue 3D.

import { useEventListener } from "@vueuse/core";
import type { LayerState } from "./useLayers";
import type { Project } from "./useProject";

/** Une saisie, un menu ou une fenêtre ouverte garde ses touches. */
const busy = (target: EventTarget | null) =>
  (target instanceof Element && !!target.closest("input, textarea, select, [contenteditable], [role=dialog], [role=menu], [role=listbox], [role=combobox]")) ||
  !!document.querySelector("[role=dialog], [role=menu]");

export function useLayerShortcuts({ scene, layers }: Project, active: () => boolean) {
  const flip = (state: LayerState) => layers.flip(layers.picked.value, state);
  useEventListener(window, "keydown", (e: KeyboardEvent) => {
    if (!active() || !scene.value || e.defaultPrevented || e.altKey || busy(e.target)) return;
    const ids = layers.picked.value;
    const key = e.key.toLowerCase();
    if (!e.metaKey && !e.ctrlKey) {
      if ((key === "backspace" || key === "delete") && ids.length > 0) layers.remove(ids);
      else if (key === "escape" && ids.length > 0) layers.picked.value = [];
      else return;
    } else if (key === "a" && !e.shiftKey) {
      layers.picked.value = [...layers.nodes.value.values()].filter((n) => n.parents.length === 0).map((n) => n.id);
    } else if (ids.length === 0) return;
    else if (key === "g") (e.shiftKey ? layers.ungroup : layers.group)(ids);
    else if (key === "d" && !e.shiftKey) layers.duplicate(ids);
    else if (key === "h" && e.shiftKey) flip("hidden");
    else if (key === "m" && e.shiftKey) flip("muted");
    else if (key === "l" && e.shiftKey) flip("locked");
    else return;
    e.preventDefault();
  });
}
