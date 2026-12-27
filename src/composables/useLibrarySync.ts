// Une fiche enregistrée dans une fenêtre se voit dans toutes les autres.
import { onScopeDispose } from "vue";
import { listen } from "@tauri-apps/api/event";
import { coalesced } from "@/lib/objects";
import { fetchLibrary } from "@/stores/library";

/** À chaque changement de la bibliothèque, de n'importe quelle fenêtre. */
export function useLibraryChange(changed: () => void) {
  const heard = listen("library-saved", changed);
  onScopeDispose(() => void heard.then((stop) => stop()));
}

export function useLibrarySync() {
  useLibraryChange(coalesced(async () => void (await fetchLibrary().catch(console.error))));
}
