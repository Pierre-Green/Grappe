// Les GLL des constructeurs et les graines proposés en ligne avec cette version de Grappe, et ceux
// qui ont changé depuis qu'on les a importés. Hors connexion, il manque seulement cette liste.

import { computed, ref } from "vue";
import { useLibraryChange } from "@/composables/useLibrarySync";
import { api } from "@/lib/api";
import type { OnlineBrand } from "@/lib/types";

const brands = ref<OnlineBrand[]>([]);
const loading = ref(false);
const error = ref<string | null>(null);
const outdated = computed(() => brands.value.flatMap((b) => b.files.filter((f) => f.status === "outdated").map((f) => ({ ...f, brand: b.name }))));

/** `again` : relire la liste en ligne, plutôt que seulement ce qui a été importé. */
async function refresh(again = false) {
  if (loading.value) return;
  loading.value = true;
  try {
    brands.value = await api.listOnline(again);
    error.value = null;
  } catch (e) {
    error.value = String(e);
    console.warn("En ligne :", e);
  } finally {
    loading.value = false;
  }
}

/** Suit ce qui s'importe. Sans liste, hors connexion par exemple, rien n'est à revoir. */
export const useOnlineSync = () => useLibraryChange(() => void (brands.value.length > 0 && refresh()));

export const useOnline = () => ({ brands, outdated, loading, error, refresh });
