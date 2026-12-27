// Export d'audit. Trois portées, un seul bouton : la grappe courante, les
// grappes cochées, ou toutes celles du projet. Le mode se déduit de l'état plutôt
// que d'être choisi dans un menu — cocher des grappes est déjà l'expression de
// l'intention.

import { computed, ref, type Ref } from "vue";
import { useCatalog } from "@/composables/useCatalog";
import { api } from "@/lib/api";
import { exportFileName } from "@/lib/format";
import type { Cluster } from "@/lib/types";

export function useAuditExport(opts: {
  clusters: Ref<Cluster[]>;
  /** Grappe affichée. */
  currentId: () => string | null;
}) {
  const { equipment } = useCatalog();
  const selection = ref<Set<string>>(new Set());
  const exporting = ref(false);
  const message = ref<{ text: string; failed: boolean } | null>(null);

  function toggle(id: string) {
    const next = new Set(selection.value);
    if (next.has(id)) next.delete(id);
    else next.add(id);
    selection.value = next;
  }

  /** Ce que le bouton exportera si on clique maintenant, dans l'ordre du projet. */
  const scope = computed(() => {
    const all = opts.clusters.value;
    const checked = all.filter((c) => selection.value.has(c.id));
    if (checked.length > 0) return { clusters: checked, label: `${checked.length} cochée(s)` };
    const current = all.filter((c) => c.id === opts.currentId());
    return current.length > 0 ? { clusters: current, label: "la grappe affichée" } : { clusters: all, label: "aucune" };
  });

  // Le nom de la grappe se retrouve dans le nom de fichier : un dossier d'audit
  // contient vite une dizaine de ces exports.
  const fileName = (clusters: Cluster[]) =>
    exportFileName("audit", clusters.length === 1 ? clusters[0].name : `${clusters.length}-grappes`);

  function toggleAll() {
    const all = opts.clusters.value;
    selection.value = new Set(selection.value.size < all.length ? all.map((c) => c.id) : []);
  }

  async function run() {
    exporting.value = true;
    message.value = null;
    try {
      const { clusters } = scope.value;
      const path = await api.exportClustersForAudit(clusters, equipment(), fileName(clusters));
      // Annuler la boîte de dialogue n'est pas une erreur : pas de bandeau
      // rouge pour un geste délibéré.
      message.value = path ? { text: `Exporté : ${path}`, failed: false } : null;
    } catch (e) {
      message.value = { text: String(e), failed: true };
    } finally {
      exporting.value = false;
    }
  }

  return { selection, toggle, toggleAll, scope, exporting, message, run };
}
