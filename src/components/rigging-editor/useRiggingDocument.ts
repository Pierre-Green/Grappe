// Un bumper ou une barre ouverts dans leur fenêtre, et ce que Rust en déduit.

import { computed, onMounted, shallowRef, watch, type Ref } from "vue";
import { saveOnClose, useSheet } from "@/components/part-editor/useSheet";
import { useHistory } from "@/composables/useHistory";
import { coalesced, plain } from "@/lib/objects";
import type { BumperBarModel, BumperModel, PartKind } from "@/lib/types";
import { useBuiltinsStore } from "@/stores/builtins";
import { fetchLibrary, useBumperBarModelsStore, useBumperModelsStore, useSpeakerModelsStore } from "@/stores/library";

export function useRiggingDocument<T extends BumperModel | BumperBarModel, R>(
  kind: PartKind, store: Parameters<typeof useSheet<T>>[1], id: string, describe: (part: T) => Promise<R>,
) {
  const sheet = useSheet<T>(kind, store, id, useHistory());
  const { draft, autosave } = sheet;
  const report = shallowRef<R | null>(null);
  const failure = shallowRef<string | null>(null);

  const refresh = coalesced(async () => {
    if (!draft.value) return;
    try {
      report.value = await describe(plain(draft.value) as T);
      failure.value = null;
    } catch (e) {
      failure.value = String(e);
    }
  });
  // Ce qui se monte dépend aussi des autres pièces.
  const others = [useSpeakerModelsStore(), useBumperModelsStore(), useBumperBarModelsStore()];
  watch([draft, ...others.map((s) => () => s.items)], () => void refresh(), { deep: true });

  onMounted(async () => {
    try {
      await Promise.all([fetchLibrary(), useBuiltinsStore().fetchOnce()]);
      if (!sheet.open()) failure.value = "Cette pièce n'est plus dans la bibliothèque.";
    } catch (e) {
      failure.value = String(e);
    }
    await saveOnClose([autosave]);
  });

  return {
    draft, report, readonly: sheet.readonly, status: autosave.status,
    error: computed(() => failure.value ?? autosave.error.value),
    duplicate: () => sheet.duplicate().catch((e) => (failure.value = String(e))),
  };
}
export type RiggingDocument = Pick<
  ReturnType<typeof useRiggingDocument<BumperModel | BumperBarModel, unknown>>, "readonly" | "status" | "error" | "duplicate"
> & { draft: Ref<{ name: string } | null> };
