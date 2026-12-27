// Enregistrement automatique, un peu après la dernière modification. Rien ne se
// perd en quittant la page : ce qui attend part tout de suite.

import { onBeforeUnmount, ref } from "vue";
import { plain } from "@/lib/objects";

const DELAY_MS = 500;

export type SaveStatus = "saved" | "pending" | "error";

/** Ceux de cette fenêtre. */
const active = new Set<() => Promise<string | null>>();

/** Écrit tout ce qui attend dans cette fenêtre ; échoue si quelque chose ne s'enregistre pas. */
export async function saveAll() {
  const failed = (await Promise.all([...active].map((save) => save()))).find((e) => e !== null);
  if (failed) throw new Error(`une modification ne s'enregistre pas (${failed})`);
}

export function useAutosave<T>(save: (value: T) => Promise<void>) {
  const status = ref<SaveStatus>("saved");
  const error = ref<string | null>(null);
  let timer: ReturnType<typeof setTimeout> | undefined;
  let pending: T | null = null;

  // L'un après l'autre : deux écritures de front pourraient finir dans le désordre.
  let writing: Promise<void> = Promise.resolve();
  function flush() {
    clearTimeout(timer);
    return (writing = writing.then(write));
  }

  async function write() {
    const value = pending;
    pending = null;
    if (value === null) return;
    try {
      await save(value);
      error.value = null;
      if (pending === null) status.value = "saved";
    } catch (e) {
      // Gardé : enregistrer de nouveau doit réessayer.
      pending ??= value;
      status.value = "error";
      error.value = String(e);
    }
  }

  function schedule(value: T) {
    pending = plain(value);
    status.value = "pending";
    clearTimeout(timer);
    timer = setTimeout(flush, DELAY_MS);
  }

  /** Oublie ce qui attend : l'élément vient d'être supprimé. */
  async function cancel() {
    clearTimeout(timer);
    pending = null;
    // Une écriture en cours ferait revenir ce qu'on supprime.
    await writing;
    pending = null;
    status.value = "saved";
    error.value = null;
  }

  const settle = async () => {
    await flush();
    return error.value;
  };
  active.add(settle);
  onBeforeUnmount(() => {
    active.delete(settle);
    void flush();
  });

  return { status, error, schedule, flush, cancel };
}
