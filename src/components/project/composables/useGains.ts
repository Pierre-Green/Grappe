// Les gains proposés, avec de quoi les appliquer aux sources du projet.

import { computed } from "vue";
import { useProjectContext } from "../context";

export function useGains() {
  const { project, prediction } = useProjectContext();
  const { scene } = project;

  const rows = computed(() =>
    prediction.gains.value.flatMap((g) => {
      const all = [...(scene.value?.arrays ?? []), ...(scene.value?.cabinets ?? [])];
      const source = all.find((o) => o.id === g.id);
      if (!source) return [];
      const pending = g.status === "proposed" && Math.abs(g.gainDb! - source.gainDb) > 0.05;
      const apply = () => (source.gainDb = g.gainDb!);
      return [{ ...g, name: source.name, currentDb: source.gainDb, pending, apply }];
    }),
  );
  const applyAll = () => rows.value.filter((r) => r.pending).forEach((r) => r.apply());

  return { rows, applyAll };
}
