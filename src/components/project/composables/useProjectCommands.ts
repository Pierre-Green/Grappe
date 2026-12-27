// Ce que le menu Fichier fait au projet, et ce qu'il en montre.

import { computed, ref, watch } from "vue";
import { api } from "@/lib/api";
import { usePendingCommand, type ProjectCommand } from "@/composables/useAppMenu";
import type { ProjectList } from "@/lib/types";
import type { Layout } from "./useLayout";
import { fileName, type Project } from "./useProject";

export function useProjectCommands(project: Project, layout: Layout) {
  const { scene, path, drafts, recentFiles, loaded, selection } = project;
  const confirmingDelete = ref(false);

  async function run(command: ProjectCommand) {
    layout.adding = null;
    layout.importing = null;
    confirmingDelete.value = false;
    switch (command.kind) {
      case "new": return project.create();
      case "open": return project.pick();
      case "asked": return project.openAsked();
      case "recent": return project.openFile(command.id);
      case "draft": return project.openDraft(command.id);
      case "save": return project.save();
      case "saveAs": return project.saveAs();
      case "settings":
        selection.value = null;
        return layout.openSettings();
      case "delete": confirmingDelete.value = !!scene.value && !path.value;
    }
  }

  const pending = usePendingCommand();
  watch([pending, loaded], () => {
    const command = pending.value;
    if (!command || !loaded.value) return;
    pending.value = null;
    void run(command);
  }, { immediate: true });

  // Le projet ouvert n'est pas dans les listes : on y est déjà.
  const list = computed(() =>
    JSON.stringify({
      recent: recentFiles.value.filter((p) => p !== path.value).map((p) => ({ id: p, name: fileName(p) })),
      drafts: drafts.value.filter((s) => path.value || s.id !== scene.value?.id).map(({ id, name }) => ({ id, name })),
      opened: !!scene.value,
      draft: !!scene.value && !path.value,
    } satisfies ProjectList),
  );
  watch([list, loaded], () => {
    if (loaded.value) api.updateProjectMenu(JSON.parse(list.value)).catch(console.error);
  }, { immediate: true });

  return { confirmingDelete };
}
