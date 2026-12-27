// État partagé de l'espace de travail, fourni par `ProjectView` aux panneaux.
import { inject, provide, type InjectionKey } from "vue";
import type { Layout } from "./composables/useLayout";
import type { ListeningMode } from "./composables/useListening";
import type { Mount } from "./composables/useMount";
import type { Prediction } from "./composables/usePrediction";
import type { Project } from "./composables/useProject";
import { useProjectMenus } from "./composables/useProjectMenus";

export interface ProjectContext {
  project: Project;
  mount: Mount;
  prediction: Prediction;
  listening: ListeningMode;
  layout: Layout;
}

const key: InjectionKey<ProjectContext> = Symbol("project");

export const provideProject = (context: ProjectContext) => provide(key, context);

/** Les menus au clic droit, depuis n'importe quel panneau. */
export const useMenus = () => useProjectMenus(useProjectContext());

export function useProjectContext(): ProjectContext {
  const context = inject(key);
  if (!context) throw new Error("useProjectContext hors de ProjectView");
  return context;
}
