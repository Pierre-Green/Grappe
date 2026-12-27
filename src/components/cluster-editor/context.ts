// L'éditeur de grappe partagé par ses panneaux, fourni une fois par l'écran qui
// les monte — plutôt qu'une douzaine de props et d'événements redescendus.

import { inject, provide, type InjectionKey } from "vue";
import type { ClusterEditor } from "./composables/useClusterEditor";

const EDITOR_KEY: InjectionKey<ClusterEditor> = Symbol("cluster-editor");

export const provideEditor = (ctx: ClusterEditor) => provide(EDITOR_KEY, ctx);

export function useEditor(): ClusterEditor {
  const ctx = inject(EDITOR_KEY, null);
  if (!ctx) throw new Error("useEditor() sans éditeur de grappe");
  return ctx;
}
