// Les calques du projet : l'arbre de la liste de gauche. Un objet garde son propre
// `enabled` ; ce fichier tient l'ordre, les groupes, ce qui est masqué ou verrouillé,
// et ce qui est choisi. Un groupe transmet son état sans effacer celui de son contenu.
// Rust relit la même règle pour le calcul (`grappe_core::layers`).

import { computed, ref, watch, type Ref } from "vue";
import { plain } from "@/lib/objects";
import type { Layer, Mic, PlacedArray, PlacedCabinet, Scene, Scenery, Surface } from "@/lib/types";
import type { ObjectKind, Target } from "./useProject";

type Placed = PlacedArray | PlacedCabinet | Surface | Mic | Scenery;
export type LayerFamily = "source" | "surface" | "mic" | "scenery";
/** `muted` : hors du calcul acoustique. */
export type LayerState = "hidden" | "muted" | "locked";
export interface LayerNode {
  id: string;
  layer: Layer;
  kind: ObjectKind | "group";
  name: string;
  /** Faux pour un micro ou un décor sans matériau, que le calcul ne lit pas, et un groupe qui n'a que cela. */
  acoustic: boolean;
  /** Du plus haut au plus proche. */
  parents: string[];
  /** Ce que la ligne dit d'elle-même, et ce que ses groupes lui imposent. */
  own: Record<LayerState, boolean>;
  inherited: Record<LayerState, boolean>;
}
export type Drop = { id: string; where: "before" | "inside" | "after" };

const FAMILY_NAMES: Record<LayerFamily, string> = { source: "Sources audio", surface: "Surfaces", mic: "Micros", scenery: "Éléments 3D" };
export const familyOf = (kind: ObjectKind): LayerFamily => (kind === "array" || kind === "cabinet" ? "source" : kind);
const KINDS: ObjectKind[] = ["array", "cabinet", "surface", "mic", "scenery"];
const listIn = (s: Scene, kind: ObjectKind): Placed[] =>
  ({ array: s.arrays, cabinet: s.cabinets, surface: s.surfaces, mic: s.mics, scenery: s.scenery })[kind];
const leaf = (id: string, hidden = false): Layer => ({ id, hidden, locked: false, group: null });
const folder = (name: string, layers: Layer[]): Layer => ({
  id: crypto.randomUUID(), hidden: false, locked: false, group: { name, enabled: true, collapsed: false, layers },
});

function objectsOf(scene: Scene): Map<string, { kind: ObjectKind; object: Placed }> {
  return new Map(KINDS.flatMap((kind) => listIn(scene, kind).map((object) => [object.id, { kind, object }] as const)));
}

/** La liste qui contient ce calque, et sa place. */
function locate(layers: Layer[], id: string): { list: Layer[]; index: number } | null {
  const index = layers.findIndex((l) => l.id === id);
  if (index >= 0) return { list: layers, index };
  for (const l of layers) {
    const found = l.group && locate(l.group.layers, id);
    if (found) return found;
  }
  return null;
}
const leaves = (layer: Layer): Layer[] => (layer.group ? layer.group.layers.flatMap(leaves) : [layer]);

/** Accorde l'arbre aux objets : retire ceux qui n'existent plus, range les nouveaux après
 * le dernier de leur famille. Ne touche à rien quand tout est déjà en place. */
export function syncLayers(scene: Scene) {
  const objects = objectsOf(scene);
  // Avant les calques, une surface décochée ne se voyait plus.
  const migrating = (scene.layers ??= []).length === 0;
  const seen = new Set<string>();
  const prune = (layers: Layer[]) => {
    for (let i = layers.length - 1; i >= 0; i--) {
      const { id, group } = layers[i];
      if (seen.has(id) || (!group && !objects.has(id))) layers.splice(i, 1);
      else {
        seen.add(id);
        if (group) prune(group.layers);
      }
    }
  };
  prune(scene.layers);
  const last = new Map<LayerFamily, string>();
  for (const l of scene.layers.flatMap(leaves)) last.set(familyOf(objects.get(l.id)!.kind), l.id);
  for (const [id, { kind, object }] of objects) {
    if (seen.has(id)) continue;
    const family = familyOf(kind);
    const added = leaf(id, migrating && kind === "surface" && !(object as Surface).enabled);
    const after = last.get(family);
    const at = after && locate(scene.layers, after);
    if (at) at.list.splice(at.index + 1, 0, added);
    else scene.layers.splice(family === "source" ? 0 : scene.layers.length, 0, folder(FAMILY_NAMES[family], [added]));
    last.set(family, id);
  }
}

export function useLayers(scene: Ref<Scene | null>) {
  // Posé avant l'historique et l'enregistrement : ils voient l'arbre déjà accordé.
  watch(
    () => scene.value && [...objectsOf(scene.value).keys()].join(),
    () => scene.value && syncLayers(scene.value),
  );

  const objects = computed(() => (scene.value ? objectsOf(scene.value) : new Map<string, { kind: ObjectKind; object: Placed }>()));
  const counts = (layer: Layer): boolean => {
    if (layer.group) return layer.group.layers.length === 0 || layer.group.layers.some(counts);
    const found = objects.value.get(layer.id);
    if (!found || !("enabled" in found.object)) return false;
    return !("materialId" in found.object) || found.object.materialId !== null;
  };
  /** Tout l'arbre, dans l'ordre de la liste. */
  const nodes = computed(() => {
    const all = new Map<string, LayerNode>();
    const walk = (layers: Layer[], parents: string[], inherited: Record<LayerState, boolean>) => {
      for (const layer of layers) {
        const found = objects.value.get(layer.id);
        if (!found && !layer.group) continue;
        const holder = layer.group ?? found!.object;
        const acoustic = counts(layer);
        const own = { hidden: layer.hidden, locked: layer.locked, muted: "enabled" in holder && !holder.enabled };
        all.set(layer.id, {
          id: layer.id, layer, kind: found?.kind ?? "group", name: holder.name, acoustic, parents, own,
          inherited: acoustic ? inherited : { ...inherited, muted: false },
        });
        if (layer.group) {
          walk(layer.group.layers, [...parents, layer.id], {
            hidden: own.hidden || inherited.hidden, locked: own.locked || inherited.locked, muted: own.muted || inherited.muted,
          });
        }
      }
    };
    walk(scene.value?.layers ?? [], [], { hidden: false, locked: false, muted: false });
    return all;
  });
  const is = (state: LayerState, id: string) => {
    const n = nodes.value.get(id);
    return !!n && (n.own[state] || n.inherited[state]);
  };
  const idsIn = (state: LayerState) => computed(() => [...nodes.value.keys()].filter((id) => is(state, id)));

  // --- Ce qui est choisi ---------------------------------------------------------------
  const picked = ref<string[]>([]);
  /** Départ d'une sélection en plage. */
  let anchor: string | null = null;
  function pick(id: string, mode: "only" | "toggle" | "range" = "only", order: string[] = []) {
    const [a, b] = [order.indexOf(anchor ?? id), order.indexOf(id)];
    if (mode === "range" && a >= 0 && b >= 0) {
      picked.value = order.slice(Math.min(a, b), Math.max(a, b) + 1);
      return;
    }
    anchor = id;
    if (mode === "toggle") picked.value = picked.value.includes(id) ? picked.value.filter((p) => p !== id) : [...picked.value, id];
    else picked.value = [id];
  }
  /** Oublie ce qui n'existe plus. */
  const tidy = () => {
    if (picked.value.some((id) => !nodes.value.has(id))) picked.value = picked.value.filter((id) => nodes.value.has(id));
  };
  /** Les réglages de droite ne portent que sur un objet choisi seul. */
  const selection = computed<Target | null>({
    get() {
      const node = picked.value.length === 1 ? nodes.value.get(picked.value[0]) : undefined;
      return node && node.kind !== "group" ? { kind: node.kind, id: node.id } : null;
    },
    set(target) {
      picked.value = target ? [target.id] : [];
      anchor = target?.id ?? null;
    },
  });
  /** Ceux qu'on nomme, sans ce que leurs groupes contiennent déjà, dans l'ordre de la liste. */
  function tops(ids: string[]): LayerNode[] {
    const set = new Set(ids);
    return [...nodes.value.values()].filter((n) => set.has(n.id) && !n.parents.some((p) => set.has(p)));
  }
  const objectsUnder = (ids: string[]): Target[] =>
    tops(ids).flatMap((n) => leaves(n.layer)).map((l) => ({ kind: objects.value.get(l.id)!.kind, id: l.id }));
  /** Les objets choisis, contenu des groupes compris. */
  const targets = computed(() => objectsUnder(picked.value));
  const object = (id: string) => objects.value.get(id)?.object;

  // --- Afficher, compter, verrouiller --------------------------------------------------
  function set(ids: string[], state: LayerState, on: boolean) {
    for (const id of ids) {
      const node = nodes.value.get(id);
      if (!node) continue;
      if (state !== "muted") node.layer[state] = on;
      else {
        const holder = node.layer.group ?? object(id)!;
        if (node.acoustic && "enabled" in holder) holder.enabled = !on;
      }
    }
  }
  /** Combien de ceux que cet état concerne l'ont déjà : aucun, tous, ou une partie. */
  function share(ids: string[], state: LayerState): "none" | "some" | "all" {
    const concerned = ids.flatMap((id) => nodes.value.get(id) ?? []).filter((n) => state !== "muted" || n.acoustic);
    const count = concerned.filter((n) => n.own[state]).length;
    return count === 0 ? "none" : count === concerned.length ? "all" : "some";
  }
  const flip = (ids: string[], state: LayerState) => set(ids, state, share(ids, state) !== "all");
  type Kept = { state: LayerState; on: string[]; off: string[]; after: string };
  let kept: Kept | null = null;
  const snapshot = (state: LayerState) => JSON.stringify([...nodes.value.values()].map((n) => [n.id, n.own[state]]));
  const isIsolated = (id: string, state: "hidden" | "muted") => {
    const { inside, others } = isolation(id, state);
    return others.length > 0 && inside.every((i) => !is(state, i)) && others.every((i) => is(state, i));
  };
  /** Faire taire une source ne concerne pas les surfaces, et inversement. */
  function isolation(id: string, state: "hidden" | "muted") {
    const concerned = (i: string) => state === "hidden" || !!nodes.value.get(i)?.acoustic;
    const inside = objectsUnder([id]).filter((t) => concerned(t.id));
    const families = new Set(inside.map((t) => familyOf(t.kind)));
    const others = [...objects.value].filter(
      ([other, { kind }]) => !inside.some((t) => t.id === other) && concerned(other) && (state === "hidden" || families.has(familyOf(kind))),
    );
    return { inside: inside.map((t) => t.id), others: others.map(([other]) => other) };
  }
  /** Ne garder que celui-ci ; le refaire remet tout comme avant. */
  function isolate(id: string, state: "hidden" | "muted") {
    const { inside, others } = isolation(id, state);
    const withParents = (ids: string[]) => [...ids, ...ids.flatMap((i) => nodes.value.get(i)!.parents)];
    if (isIsolated(id, state)) {
      const before = kept?.state === state && kept.after === snapshot(state) ? kept : null;
      set(before?.off ?? withParents([...inside, ...others]), state, false);
      if (before) set(before.on, state, true);
      kept = null;
      return;
    }
    const all = [...nodes.value.values()];
    const [on, off] = [all.filter((n) => n.own[state]), all.filter((n) => !n.own[state])].map((l) => l.map((n) => n.id));
    set(others, state, true);
    set(withParents(inside), state, false);
    kept = { state, on, off, after: snapshot(state) };
  }

  // --- Ranger --------------------------------------------------------------------------
  function take(ids: string[]): Layer[] {
    return tops(ids).map(({ id }) => {
      const at = locate(scene.value!.layers, id)!;
      return at.list.splice(at.index, 1)[0];
    });
  }
  /** Un groupe ne va pas dans lui-même. */
  const canDrop = (ids: string[], { id }: Drop) => {
    const over = nodes.value.get(id);
    return !!over && !ids.includes(id) && !over.parents.some((p) => ids.includes(p));
  };
  function move(ids: string[], drop: Drop) {
    if (!scene.value || !canDrop(ids, drop)) return;
    const moved = take(ids);
    const at = locate(scene.value.layers, drop.id)!;
    const group = at.list[at.index].group;
    if (drop.where === "inside" && group) {
      group.layers.push(...moved);
      group.collapsed = false;
    } else at.list.splice(at.index + (drop.where === "before" ? 0 : 1), 0, ...moved);
  }
  /** Hors de tout groupe, en bas de la liste. */
  function moveOut(ids: string[]) {
    scene.value?.layers.push(...take(ids));
  }
  /** Le nom en cours de saisie dans la liste. */
  const renaming = ref<string | null>(null);
  function group(ids: string[]) {
    if (!scene.value) return;
    const names = new Set([...nodes.value.values()].map((n) => n.name));
    let number = 1;
    while (names.has(`Groupe ${number}`)) number++;
    const added = folder(`Groupe ${number}`, []);
    const first = tops(ids)[0];
    const at = first && locate(scene.value.layers, first.id)!;
    if (at) at.list.splice(at.index, 0, added);
    else scene.value.layers.push(added);
    locate(scene.value.layers, added.id)!.list.find((l) => l.id === added.id)!.group!.layers.push(...take(ids));
    pick(added.id);
    renaming.value = added.id;
  }
  /** Le contenu garde l'état que le groupe lui donnait : rien ne change à l'écran ni au son. */
  function ungroup(ids: string[]) {
    const freed: string[] = [];
    for (const id of ids) {
      const node = nodes.value.get(id);
      if (!node?.layer.group || !scene.value) continue;
      const inside = node.layer.group.layers.map((l) => l.id);
      for (const state of ["hidden", "muted", "locked"] as const) if (node.own[state]) set(inside, state, true);
      const at = locate(scene.value.layers, id)!;
      at.list.splice(at.index, 1, ...node.layer.group.layers);
      freed.push(...inside);
    }
    if (freed.length > 0) picked.value = freed;
  }
  function rename(id: string, name: string) {
    const node = nodes.value.get(id);
    if (node && name.trim()) (node.layer.group ?? object(id)!).name = name.trim();
  }

  // --- Copier, retirer -----------------------------------------------------------------
  const listOf = (kind: ObjectKind) => listIn(scene.value!, kind);
  /** Les copies prennent la place symétrique, de l'autre côté de l'axe. Si l'une tombe sur
   * un objet déjà là (une paire, un objet dans l'axe), toutes se décalent de 1 m. */
  function duplicate(ids: string[]) {
    if (!scene.value) return;
    const near = (a: number, b: number) => Math.abs(a - b) < 0.05;
    const taken = objectsUnder(ids).some(({ kind, id }) => {
      const source = object(id)!;
      return listOf(kind).some((o) => near(o.x, source.x) && near(o.y, -source.y));
    });
    const copy = (layer: Layer, top: boolean): Layer => {
      const made: Layer = { ...plain(layer), id: crypto.randomUUID(), locked: false };
      const suffix = top ? " (copie)" : "";
      if (layer.group) {
        made.group = { ...made.group!, name: layer.group.name + suffix, layers: layer.group.layers.map((l) => copy(l, false)) };
        return made;
      }
      const { kind, object: source } = objects.value.get(layer.id)!;
      const y = -source.y + (taken ? 1 : 0);
      listOf(kind).push({ ...plain(source), id: made.id, name: source.name + suffix, y });
      return made;
    };
    const made = tops(ids).map((n) => ({ after: n.id, layer: copy(n.layer, true) }));
    for (const { after, layer } of made) {
      const at = locate(scene.value.layers, after)!;
      at.list.splice(at.index + 1, 0, layer);
    }
    picked.value = made.map((m) => m.layer.id);
  }
  /** Retire du projet, sauf ce qui est verrouillé et les groupes qui le contiennent. */
  function remove(ids: string[]) {
    if (!scene.value) return;
    const gone = new Set<string>();
    const mark = (layer: Layer): boolean => {
      const all = (layer.group?.layers ?? []).map(mark).every(Boolean);
      const free = all && !is("locked", layer.id);
      if (free) gone.add(layer.id);
      return free;
    };
    tops(ids).forEach((n) => mark(n.layer));
    const clear = (layers: Layer[]) => {
      for (let i = layers.length - 1; i >= 0; i--) {
        if (gone.has(layers[i].id)) layers.splice(i, 1);
        else if (layers[i].group) clear(layers[i].group!.layers);
      }
    };
    clear(scene.value.layers);
    for (const kind of KINDS) {
      const list = listOf(kind);
      for (let i = list.length - 1; i >= 0; i--) if (gone.has(list[i].id)) list.splice(i, 1);
    }
    tidy();
  }

  return {
    nodes, picked, pick, tidy, selection, targets, objectsUnder, object, is, hidden: idsIn("hidden"), muted: idsIn("muted"), locked: idsIn("locked"),
    set, share, flip, isolate, isIsolated, canDrop, move, moveOut, group, ungroup, renaming, rename, duplicate, remove,
  };
}

export type Layers = ReturnType<typeof useLayers>;
