// Une fiche enregistrée dans une fenêtre se voit dans toutes les autres.
import { onScopeDispose } from "vue";
import { listen } from "@tauri-apps/api/event";
import { coalesced } from "@/lib/objects";
import { fetchLibrary } from "@/stores/library";

export function useLibrarySync() {
  const refresh = coalesced(async () => void (await fetchLibrary().catch(console.error)));
  const heard = listen("library-saved", refresh);
  onScopeDispose(() => void heard.then((stop) => stop()));
}
