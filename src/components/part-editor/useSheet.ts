// La fiche ouverte dans une fenêtre d'édition : enregistrée toute seule si elle est à
// l'utilisateur, en lecture seule si elle est livrée.

import { computed, ref, watch, type Ref } from "vue";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { useAutosave, type SaveStatus } from "@/composables/useAutosave";
import { trackDocument, type History } from "@/composables/useHistory";
import { api } from "@/lib/api";
import { plain } from "@/lib/objects";
import type { PartKind } from "@/lib/types";
import { useBuiltinsStore } from "@/stores/builtins";

interface Store<T> {
  items: T[];
  save: (item: T) => Promise<void>;
}

/** `restored` : après annuler ou rétablir. */
export function useSheet<T extends { id: string; name: string }>(
  kind: PartKind, store: Store<T>, id: string, history: History, restored?: () => void,
) {
  const draft = ref(null) as Ref<T | null>;
  const builtins = useBuiltinsStore();
  const readonly = computed(() => builtins.isBuiltin(kind, id));
  const autosave = useAutosave<T>((item) => store.save(item));

  trackDocument(history, draft, restored, "sheet");
  watch(
    draft,
    (now, before) => {
      if (now && now === before && !readonly.value) autosave.schedule(now);
    },
    { deep: true },
  );
  // La barre de titre suit le nom.
  watch(() => draft.value?.name, (name) => name && void getCurrentWindow().setTitle(name).catch(console.error));

  /** La bibliothèque et la liste des pièces livrées doivent être lues. */
  function open() {
    const found = store.items.find((x) => x.id === id);
    draft.value = found ? plain(found) : null;
    return !!found;
  }

  /** Ouvre une copie modifiable dans sa propre fenêtre. */
  async function duplicate() {
    await autosave.flush();
    const copyId = crypto.randomUUID();
    await api.duplicatePart(kind, id, copyId);
    await api.openEditor(kind, copyId);
  }

  return { kind, draft, readonly, autosave, open, duplicate };
}
export type Sheet<T extends { id: string; name: string }> = ReturnType<typeof useSheet<T>>;

type Autosave = ReturnType<typeof useAutosave<never>>;

/** Le pire des états. */
export const worst = (all: Pick<Autosave, "status">[]): SaveStatus =>
  (["error", "pending", "saved"] as const).find((s) => all.some((a) => a.status.value === s)) ?? "saved";

/** Fermer la fenêtre détruit la page sans la démonter : ce qui attend doit partir
 * avant. Si le disque refuse, on reste ouvert une fois pour le dire. */
export function saveOnClose(all: Pick<Autosave, "status" | "flush">[]) {
  let warned = false;
  return getCurrentWindow().onCloseRequested(async (event) => {
    await Promise.all(all.map((a) => a.flush()));
    if (worst(all) === "error" && !warned) {
      warned = true;
      event.preventDefault();
    }
  });
}
