// Un élément de bibliothèque ouvert à l'édition : copie de travail, enregistrée
// d'elle-même s'il appartient à l'utilisateur, en lecture seule s'il est livré.

import { computed, onMounted, ref, watch, type Ref } from "vue";
import { plain } from "@/lib/objects";
import { useAutosave } from "./useAutosave";
import { trackDocument, useHistory } from "./useHistory";

interface Named {
  id: string;
  name: string;
}

interface EditableStore<T> {
  items: T[];
  fetchAll: () => Promise<void>;
  save: (item: T) => Promise<void>;
  remove: (id: string) => Promise<void>;
}

export function useLibraryDraft<T extends Named>(
  store: EditableStore<T>,
  isBuiltin: (id: string) => boolean,
  loadMore: () => Promise<unknown> = async () => {},
) {
  const draft = ref(null) as Ref<T | null>;
  const loaded = ref(false);
  const failure = ref<string | null>(null);
  const autosave = useAutosave<T>((item) => store.save(item));
  const readonly = computed(() => !!draft.value && isBuiltin(draft.value.id));

  // Ouvrir remplace l'objet, modifier non : seul le second cas s'enregistre.
  watch(
    draft,
    (now, before) => {
      if (now && now === before && !readonly.value) autosave.schedule(now);
    },
    { deep: true },
  );

  trackDocument(useHistory(), draft);

  async function open(item: T | undefined) {
    await autosave.flush();
    draft.value = item ? plain(item) : null;
    failure.value = null;
  }

  async function attempt(job: () => Promise<void>) {
    try {
      await job();
    } catch (e) {
      failure.value = String(e);
    }
  }

  const add = (item: T) =>
    attempt(async () => {
      await autosave.flush();
      await store.save(item);
      await open(item);
    });

  /** L'élément ouvert, ou un autre de la liste. */
  const pick = (id?: string) =>
    !id || id === draft.value?.id ? draft.value : (store.items.find((x) => x.id === id) ?? null);

  async function duplicate(id?: string) {
    const source = pick(id);
    if (source) await add({ ...plain(source), id: crypto.randomUUID(), name: `${source.name} (copie)` });
  }

  const remove = (id?: string) =>
    attempt(async () => {
      const target = pick(id);
      if (!target) return;
      const opened = target.id === draft.value?.id;
      if (opened) await autosave.cancel();
      await store.remove(target.id);
      if (opened) await open(store.items[0]);
    });

  onMounted(async () => {
    await attempt(async () => {
      await Promise.all([store.fetchAll(), loadMore()]);
      await open(store.items[0]);
    });
    loaded.value = true;
  });

  return {
    draft,
    loaded,
    readonly,
    status: autosave.status,
    error: computed(() => failure.value ?? autosave.error.value),
    open,
    add,
    duplicate,
    remove,
  };
}
