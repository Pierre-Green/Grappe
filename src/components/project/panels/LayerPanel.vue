<script setup lang="ts">
// Les calques du projet, comme dans un logiciel d'image : parcourir, choisir, masquer,
// exclure du calcul, verrouiller, grouper et ranger en glissant.
import { computed, ref, shallowRef, useTemplateRef } from "vue";
import { useEventListener } from "@vueuse/core";
import { CopyIcon, FolderPlusIcon, PlusIcon, SearchIcon, SlidersHorizontalIcon, Trash2Icon } from "@lucide/vue";
import { DropdownMenuContent, DropdownMenuItem, DropdownMenuPortal, DropdownMenuRoot, DropdownMenuSeparator, DropdownMenuTrigger } from "reka-ui";
import ActionMenu from "@/components/common/ActionMenu.vue";
import { MENU_PANEL } from "@/components/common/menuPanel";
import SegmentedControl from "@/components/common/SegmentedControl.vue";
import { Button } from "@/components/ui/button";
import InfoTip from "@/components/ui/info-tip/InfoTip.vue";
import { Input } from "@/components/ui/input";
import { usePanels } from "@/composables/usePanels";
import { decimal, formatDb, formatKg } from "@/lib/format";
import { familyOf, type Drop, type LayerFamily, type LayerNode, type LayerState } from "../composables/useLayers";
import { SURFACE_PRESETS } from "../composables/useProjectMenus";
import { useMenus, useProjectContext } from "../context";
import LayerRow from "./LayerRow.vue";

const { project, prediction, layout } = useProjectContext();
const { scene, layers } = project;
const { result, autofilter, againstTarget } = prediction;
const { layerMenu, roomMenu } = useMenus();
const panels = usePanels();

// --- Ce que montre la liste ------------------------------------------------------------
const search = ref("");
const family = ref<"all" | LayerFamily>("all");
const filtering = computed(() => search.value.trim() !== "" || family.value !== "all");
const rows = computed(() => {
  const all = [...layers.nodes.value.values()];
  if (!filtering.value) {
    const closed = new Set(all.filter((n) => n.layer.group?.collapsed).map((n) => n.id));
    return all.filter((n) => !n.parents.some((p) => closed.has(p)));
  }
  // Un objet trouvé vient avec ses groupes ; un groupe trouvé, avec son contenu.
  const words = search.value.toLowerCase().split(/\s+/).filter(Boolean);
  const named = (n: LayerNode) => words.every((w) => n.name.toLowerCase().includes(w));
  const kept = new Set<string>();
  for (const n of all) {
    if (n.kind === "group") {
      if (words.length > 0 && family.value === "all" && named(n)) kept.add(n.id);
      continue;
    }
    const right = family.value === "all" || familyOf(n.kind) === family.value;
    if (right && (named(n) || n.parents.some((p) => named(layers.nodes.value.get(p)!)))) [n.id, ...n.parents].forEach((id) => kept.add(id));
  }
  return all.filter((n) => kept.has(n.id));
});
const order = () => rows.value.map((r) => r.id);

const array = (id: string) => result.value?.arrays.find((a) => a.id === id);
const cabinet = (id: string) => result.value?.cabinets.find((c) => c.id === id);
const surface = (id: string) => result.value?.surfaces.find((s) => s.id === id);
const sceneryError = (id: string) => {
  const file = scene.value?.scenery.find((s) => s.id === id)?.file;
  return file && project.scenery.failed.value.get(file);
};
const errorOf = (id: string) => array(id)?.error ?? cabinet(id)?.error ?? sceneryError(id);
/** Ce qui doit se voir sans ouvrir l'objet, même au fond d'un groupe replié. */
function alarm(id: string): { text: string; class: string } | null {
  const loads = array(id)?.loads;
  if (loads && (loads.utilizationWorst > 1 || loads.hoists.some((h) => h.overloaded))) return { text: "surcharge", class: "text-status-alarm" };
  const over = autofilter.value?.caps.find((c) => c.surfaceId === id)?.controlled.db;
  return over !== undefined && over > 0.05 ? { text: `plafond +${decimal(over)}`, class: "text-status-warn" } : null;
}
function warning(n: LayerNode) {
  if (!n.layer.group) return alarm(n.id);
  if (!n.layer.group.collapsed || filtering.value) return null;
  const inside = layers.objectsUnder([n.id]);
  if (inside.some((t) => errorOf(t.id))) return { text: "erreur", class: "text-destructive" };
  return inside.map((t) => alarm(t.id)).find((a) => a) ?? null;
}
function reading(n: LayerNode): string {
  if (n.layer.group) return n.layer.group.collapsed ? String(layers.objectsUnder([n.id]).length) : "";
  if (n.own.muted || n.inherited.muted) return "exclu";
  if (n.kind === "array") {
    const a = array(n.id);
    return a?.loads ? `${a.boxes.length} × · ${formatKg(a.loads.massKg)}` : "";
  }
  if (n.kind === "cabinet") {
    const boxes = cabinet(n.id)?.boxes.length ?? 0;
    return boxes > 1 ? `${boxes} ×` : "";
  }
  if (n.kind === "mic") return prediction.mic.value?.id === n.id ? "affiché" : "";
  const s = surface(n.id);
  if (againstTarget.value && s?.target?.errorDb != null) return `écart ${decimal(s.target.errorDb)} dB`;
  if (!s?.stats) return "";
  return `${formatDb(s.stats.meanDb - (result.value?.referenceDb ?? s.stats.meanDb))} · σ ${decimal(s.stats.stdDb)}`;
}

// --- Boutons d'état : glisser sur la colonne en change plusieurs -----------------------
let sweep: { state: LayerState; on: boolean } | null = null;
function press(id: string, state: LayerState, e: PointerEvent) {
  // Un doigt ou un stylet garde la capture : sans elle, le survol des autres lignes se voit.
  (e.target as Element).releasePointerCapture?.(e.pointerId);
  if (e.altKey && state !== "locked") return layers.isolate(id, state);
  if (state === "muted" && !layers.nodes.value.get(id)!.acoustic) return;
  sweep = { state, on: !layers.nodes.value.get(id)!.own[state] };
  layers.set([id], state, sweep.on);
}
function sweepOver(id: string) {
  if (sweep) layers.set([id], sweep.state, sweep.on);
}
const flip = (id: string, state: LayerState) => layers.set([id], state, !layers.nodes.value.get(id)!.own[state]);

// --- Choisir et ranger -----------------------------------------------------------------
// Au pointeur plutôt qu'au glisser-déposer du navigateur, que la fenêtre Tauri intercepte.
const list = useTemplateRef<HTMLElement>("list");
const dragged = shallowRef<{ ids: string[]; x: number; y: number; started: boolean } | null>(null);
const over = shallowRef<Drop | "end" | null>(null);
const DRAG_PX = 4;
const EDGE_PX = 24;

function grab(id: string, e: PointerEvent) {
  if (e.button !== 0 || e.ctrlKey) return;
  list.value?.focus({ preventScroll: true });
  const ids = layers.picked.value.includes(id) ? [...layers.picked.value] : [id];
  dragged.value = { ids, x: e.clientX, y: e.clientY, started: false };
}
function choose(id: string, e: MouseEvent) {
  if (e.ctrlKey) return;
  layers.pick(id, e.shiftKey ? "range" : e.metaKey ? "toggle" : "only", order());
}
function dropAt(e: PointerEvent): Drop | "end" | null {
  const el = document.elementFromPoint(e.clientX, e.clientY);
  const row = el?.closest<HTMLElement>("[data-layer]");
  if (!row) return list.value?.contains(el) ? "end" : null;
  const node = layers.nodes.value.get(row.dataset.layer!);
  if (!node) return null;
  const { top, height } = row.getBoundingClientRect();
  const at = (e.clientY - top) / height;
  let drop: Drop = { id: node.id, where: at < 0.5 ? "before" : "after" };
  if (node.layer.group) {
    const first = node.layer.group.collapsed ? undefined : node.layer.group.layers[0];
    if (at >= 0.25 && at <= 0.75) drop = { id: node.id, where: "inside" };
    // Sous le titre d'un groupe ouvert, on est déjà dedans.
    else if (at > 0.75 && first) drop = { id: first.id, where: "before" };
  }
  return layers.canDrop(dragged.value!.ids, drop) ? drop : null;
}
useEventListener(window, "pointermove", (e) => {
  const d = dragged.value;
  if (!d) return;
  if (!d.started) {
    // Une liste filtrée n'a pas toutes ses lignes : on n'y range rien.
    if (filtering.value || Math.hypot(e.clientX - d.x, e.clientY - d.y) < DRAG_PX) return;
    if (!layers.picked.value.includes(d.ids[0])) layers.pick(d.ids[0]);
  }
  dragged.value = { ...d, started: true };
  const box = list.value!.getBoundingClientRect();
  if (e.clientY < box.top + EDGE_PX) list.value!.scrollBy(0, -8);
  else if (e.clientY > box.bottom - EDGE_PX) list.value!.scrollBy(0, 8);
  over.value = dropAt(e);
});
/** Le clic qui suit un glisser ne choisit rien. */
let justDropped = false;
function release(drop: boolean) {
  sweep = null;
  const [d, at] = [dragged.value, over.value];
  dragged.value = null;
  over.value = null;
  if (!d?.started) return;
  justDropped = true;
  setTimeout(() => (justDropped = false));
  if (!drop || !at) return;
  if (at === "end") layers.moveOut(d.ids);
  else layers.move(d.ids, at);
}
useEventListener(window, "pointerup", () => release(true));
useEventListener(window, "pointercancel", () => release(false));
useEventListener(window, "keydown", (e) => e.key === "Escape" && dragged.value && release(false));
const mark = (id: string) => (over.value && over.value !== "end" && over.value.id === id ? over.value.where : null);

const fold = (n: LayerNode) => (n.layer.group!.collapsed = !n.layer.group!.collapsed);
function onKey(e: KeyboardEvent) {
  if (e.metaKey || e.ctrlKey || e.altKey) return;
  const ids = order();
  const last = layers.picked.value[layers.picked.value.length - 1];
  const node = last ? layers.nodes.value.get(last) : undefined;
  const at = ids.indexOf(last);
  const go = (id: string | undefined) => {
    if (!id) return;
    layers.pick(id);
    list.value?.querySelector(`[data-layer="${CSS.escape(id)}"]`)?.scrollIntoView({ block: "nearest" });
  };
  if (e.key === "ArrowDown") go(ids[at + 1]);
  else if (e.key === "ArrowUp") go(ids[at < 0 ? ids.length - 1 : at - 1]);
  else if (e.key === "ArrowRight" && node?.layer.group) node.layer.group.collapsed = false;
  else if (e.key === "ArrowLeft" && node) {
    if (node.layer.group && !node.layer.group.collapsed) node.layer.group.collapsed = true;
    else go(node.parents[node.parents.length - 1]);
  } else if ((e.key === "Enter" || e.key === "F2") && node) layers.renaming.value = node.id;
  else return;
  e.preventDefault();
}
const removable = computed(() => layers.picked.value.some((id) => !layers.is("locked", id)));
const menuRow = "flex cursor-default items-center rounded-md px-2 py-1.5 outline-none select-none data-highlighted:bg-accent data-highlighted:text-accent-foreground";
</script>

<template>
  <section v-if="scene" class="flex min-h-0 flex-1 flex-col border-t border-border" aria-label="Calques">
    <div class="flex flex-col gap-2 p-3 pb-2">
      <div class="flex items-center justify-between">
        <h2 class="flex items-center text-sm font-semibold">
          Calques
          <InfoTip text="L'œil masque en 3D sans changer le calcul. Le haut-parleur exclut de l'acoustique : une source se tait, une surface devient grise. Un micro et un modèle 3D ne changent aucun niveau. Glisse sur une colonne pour en changer plusieurs, Alt+clic pour n'en garder qu'un. À droite d'une surface : son niveau moyen par rapport au public et l'écart type σ, ou l'écart à la target." />
        </h2>
        <DropdownMenuRoot>
          <DropdownMenuTrigger as-child><Button size="xs" variant="outline"><PlusIcon />Ajouter</Button></DropdownMenuTrigger>
          <DropdownMenuPortal>
            <DropdownMenuContent :class="MENU_PANEL" align="end" :side-offset="4" @close-auto-focus.prevent>
              <DropdownMenuItem :class="menuRow" @select="layout.adding = { at: null }">Grappe, sub ou point source…</DropdownMenuItem>
              <DropdownMenuSeparator class="-mx-1 my-1 h-px bg-border" />
              <DropdownMenuItem v-for="p in SURFACE_PRESETS" :key="p.preset" :class="menuRow" @select="project.addSurface(p.preset)">
                {{ p.label }}
              </DropdownMenuItem>
              <DropdownMenuSeparator class="-mx-1 my-1 h-px bg-border" />
              <DropdownMenuItem :class="menuRow" @select="project.addMic(null)">Micro</DropdownMenuItem>
              <DropdownMenuItem :class="menuRow" @select="void project.addScenery(null)">Modèle 3D (GLB, OBJ, STL, 3MF)…</DropdownMenuItem>
              <DropdownMenuItem :class="menuRow" @select="layers.group([])">Groupe vide</DropdownMenuItem>
            </DropdownMenuContent>
          </DropdownMenuPortal>
        </DropdownMenuRoot>
      </div>
      <div class="relative">
        <SearchIcon class="pointer-events-none absolute top-1/2 left-2 size-3.5 -translate-y-1/2 text-muted-foreground" />
        <Input v-model="search" type="search" placeholder="Chercher" aria-label="Chercher un calque" class="h-7 pl-7 text-sm" @keydown.esc="search = ''" />
      </div>
      <SegmentedControl
        v-model="family" label="Calques affichés" class="self-start"
        :options="[{ value: 'all', label: 'Tout' }, { value: 'source', label: 'Sources' }, { value: 'surface', label: 'Surfaces' }, { value: 'mic', label: 'Micros' }, { value: 'scenery', label: '3D' }]"
      />
    </div>

    <ActionMenu :items="() => (layers.picked.value.length > 0 ? layerMenu(layers.picked.value[0]) : roomMenu(null, null))">
      <div
        ref="list" role="tree" aria-label="Calques du projet" aria-multiselectable="true" tabindex="0"
        class="min-h-0 flex-1 overflow-y-auto px-1.5 pb-6 outline-none" @keydown="onKey"
        @click.self="layers.picked.value = []" @contextmenu.self="layers.picked.value = []"
      >
        <div
          v-for="n in rows" :key="n.id" class="relative" :class="dragged?.started && dragged.ids.includes(n.id) ? 'opacity-50' : ''"
          @contextmenu="layers.picked.value.includes(n.id) || layers.pick(n.id)"
          @pointerdown="grab(n.id, $event)" @pointerenter="sweepOver(n.id)"
        >
          <LayerRow
            :node="n" :error="errorOf(n.id)" :class="mark(n.id) === 'inside' ? 'ring-1 ring-primary ring-inset' : ''"
            @press="(state, e) => press(n.id, state, e)" @flip="flip(n.id, $event)" @fold="fold(n)"
            @click="justDropped || choose(n.id, $event)" @dblclick="($event.target as Element).closest('[data-toggle]') || (layers.renaming.value = n.id)"
          >
            <span v-if="warning(n)" class="mr-1 font-medium" :class="warning(n)!.class">{{ warning(n)!.text }}</span>{{ reading(n) }}
          </LayerRow>
          <span
            v-if="mark(n.id) === 'before' || mark(n.id) === 'after'" class="pointer-events-none absolute right-1 z-10 h-0.5 rounded bg-primary"
            :class="mark(n.id) === 'before' ? '-top-px' : '-bottom-px'" :style="{ left: `${52 + n.parents.length * 12}px` }"
          />
        </div>
        <p v-if="rows.length === 0" class="px-2 py-3 text-xs text-muted-foreground">
          {{ filtering ? "Aucun calque ne correspond." : "Ajoute une grappe, un sub, une surface, un micro ou un modèle 3D." }}
        </p>
        <p v-if="project.scenery.importing.value > 0" class="px-2 py-1.5 text-xs text-muted-foreground" role="status">Lecture du modèle 3D…</p>
        <span v-if="over === 'end'" class="mx-1 block h-0.5 rounded bg-primary" />
      </div>
    </ActionMenu>

    <div class="flex items-center gap-1 border-t border-border px-2 py-1.5">
      <span class="flex-1 px-1 text-xs text-muted-foreground">{{ layers.picked.value.length > 1 ? `${layers.picked.value.length} choisis` : "" }}</span>
      <Button
        v-if="!panels.room.right" size="icon-sm" variant="ghost" :disabled="layers.picked.value.length === 0"
        aria-label="Ouvrir les réglages" title="Ouvrir les réglages" @click="layout.openSettings()"
      ><SlidersHorizontalIcon /></Button>
      <Button size="icon-sm" variant="ghost" aria-label="Grouper" title="Grouper (⌘G)" @click="layers.group(layers.picked.value)"><FolderPlusIcon /></Button>
      <Button
        size="icon-sm" variant="ghost" :disabled="layers.picked.value.length === 0" aria-label="Dupliquer en symétrie" title="Dupliquer en symétrie (⌘D)"
        @click="layers.duplicate(layers.picked.value)"
      ><CopyIcon /></Button>
      <Button
        size="icon-sm" variant="ghost" :disabled="!removable" aria-label="Retirer du projet" title="Retirer du projet (⌫)"
        @click="layers.remove(layers.picked.value)"
      ><Trash2Icon /></Button>
    </div>
  </section>
</template>
