// Le montage montré : celui de la grappe choisie dans la salle, ou celui choisi
// dans la page des grappes. Chaque configuration que le solveur accepte entre
// d'elle-même dans le projet ; une configuration refusée n'y entre jamais.

import { computed, nextTick, ref, watch } from "vue";
import { newCluster } from "@/components/cluster-editor/composables/clusterForm";
import { useClusterEditor } from "@/components/cluster-editor/composables/useClusterEditor";
import { plain } from "@/lib/objects";
import type { Cluster, Compartment } from "@/lib/types";
import type { Project } from "./useProject";

/** `inRoom` : la salle est affichée, plutôt que la page des grappes. */
export function useMount(project: Project, inRoom: () => boolean) {
  const { scene, shownArray, history, catalog } = project;

  /** Montage choisi dans la page des grappes. */
  const chosenId = ref<string | null>(null);
  const cluster = computed(() => {
    const clusters = scene.value?.clusters ?? [];
    if (inRoom()) return clusters.find((c) => c.id === shownArray.value?.clusterId);
    return clusters.find((c) => c.id === chosenId.value) ?? clusters[0];
  });

  const editor = useClusterEditor(catalog, () => {
    const height = inRoom() ? shownArray.value?.bumperHeight : null;
    return height == null ? null : height * 1000;
  });
  const now = () => JSON.stringify(editor.cluster.value);

  /** Le montage du projet que le formulaire montre. */
  let shown = "";
  /** La dernière configuration valable. `null` juste après l'ouverture, le temps
   * que les corrections automatiques du formulaire passent : ouvrir un montage
   * n'est pas le modifier. */
  const valid = ref<string | null>(null);

  function open(c: Cluster) {
    const before = now();
    editor.load(c);
    // À l'identique, rien ne se recalcule : aucun résultat ne viendrait valider.
    if (now() !== before) valid.value = null;
  }

  // Un autre montage, ou le même après « Annuler ».
  watch(
    () => JSON.stringify(cluster.value),
    (json) => {
      if (!json || json === shown) return;
      shown = json;
      open(cluster.value!);
    },
    { immediate: true, flush: "sync" },
  );

  watch([editor.result.result, editor.result.error], async ([result, error]) => {
    if (!result && !error) return;
    if (valid.value === null) {
      await nextTick();
      valid.value = now();
      return;
    }
    const after = now();
    if (!result || after === valid.value || !scene.value || editor.form.id !== cluster.value?.id) return;
    valid.value = after;
    shown = after;
    scene.value.clusters.splice(scene.value.clusters.indexOf(cluster.value), 1, JSON.parse(after));
  });

  history.setDraft({
    dirty: () => valid.value !== null && !!cluster.value && now() !== valid.value,
    discard: () => open(JSON.parse(valid.value!)),
  });

  /** Les autres grappes de la salle qui partagent ce montage. */
  const sharedWith = computed(() =>
    cluster.value ? project.placedWith(cluster.value.id).filter((a) => a.id !== shownArray.value?.id) : [],
  );

  /** Donne à la grappe montrée son propre montage. */
  function separate() {
    const [source, array] = [cluster.value, shownArray.value];
    if (!source || !array) return;
    const copy = { ...plain(source), id: crypto.randomUUID(), name: `${source.name} (${array.name})` };
    project.addClusters([copy]);
    array.clusterId = copy.id;
  }

  /** Ajoute un montage neuf au projet. */
  function create(compartment: Compartment): Cluster {
    const created = newCluster(catalog.speakers.value, catalog.bumpers.value, compartment);
    project.addClusters([created]);
    chosenId.value = created.id;
    return created;
  }

  function duplicate(id: string) {
    const source = scene.value?.clusters.find((c) => c.id === id);
    if (!source) return;
    const copy = { ...plain(source), id: crypto.randomUUID(), name: `${source.name} (copie)` };
    project.addClusters([copy]);
    chosenId.value = copy.id;
  }

  return { editor, cluster, chosenId, sharedWith, separate, create, duplicate };
}

export type Mount = ReturnType<typeof useMount>;
