// Les menus au clic droit du projet, les mêmes dans la liste, en 3D et sur les
// charges.

import type { MenuItem } from "@/lib/menu";
import { kindOf } from "@/lib/sources";
import { usePanels } from "@/composables/usePanels";
import type { PlacedArray, Point3 } from "@/lib/types";
import type { ProjectContext } from "../context";
import { familyOf, type LayerState } from "./useLayers";
import type { ArrayTab } from "./useLayout";
import type { SurfacePreset, Target } from "./useProject";

export const SURFACE_PRESETS: { preset: SurfacePreset; label: string }[] = [
  { preset: "floor", label: "Parterre" },
  { preset: "tier", label: "Gradin" },
  { preset: "balcony", label: "Balcon" },
  { preset: "wall", label: "Mur" },
];

export function useProjectMenus({ project, mount, prediction, listening, layout }: ProjectContext) {
  const { scene, selection, layers } = project;
  const panels = usePanels();

  function openTab(target: Target, tab: ArrayTab) {
    selection.value = target;
    layout.openSettings(tab);
  }

  function openObject(target: Target) {
    selection.value = target;
    layout.openSettings();
  }

  /** Ce qui vaut pour un objet, un groupe ou plusieurs lignes choisies. */
  function layerMenu(id: string): MenuItem[] {
    const node = layers.nodes.value.get(id);
    if (!node) return [];
    // Un clic droit hors de la sélection la remplace, comme partout.
    if (!layers.picked.value.includes(id)) layers.pick(id);
    const ids = [...layers.picked.value];
    const own = (state: LayerState) => layers.share(ids, state) === "all";
    const flip = (state: LayerState) => () => layers.flip(ids, state);
    const acoustic = ids.some((i) => layers.nodes.value.get(i)?.acoustic);
    const alone = ids.length === 1;
    const locked = ids.every((i) => layers.is("locked", i));
    const source = layers.objectsUnder([id]).some((t) => familyOf(t.kind) === "source");
    const groups = [...layers.nodes.value.values()].filter((n) => n.kind === "group" && layers.canDrop(ids, { id: n.id, where: "inside" }));
    return [
      { label: "Affiché en 3D", checked: !own("hidden"), keys: "⇧⌘H", run: flip("hidden") },
      ...(acoustic ? [{ label: "Compte dans l'acoustique", checked: !own("muted"), keys: "⇧⌘M", run: flip("muted") }] : []),
      { label: "Verrouillé", checked: own("locked"), keys: "⇧⌘L", run: flip("locked") },
      ...(alone
        ? [
            { label: layers.isIsolated(id, "hidden") ? "Réafficher les autres" : "Afficher seul", separated: true, run: () => layers.isolate(id, "hidden") },
            ...(source
              ? [{ label: layers.isIsolated(id, "muted") ? "Réactiver les autres sources" : "Écouter seul", run: () => layers.isolate(id, "muted") }]
              : []),
          ]
        : []),
      ...(alone && node.kind !== "group" ? objectItems({ kind: node.kind, id }) : []),
      { label: "Grouper", keys: "⌘G", separated: true, run: () => layers.group(ids) },
      ...(ids.some((i) => layers.nodes.value.get(i)?.kind === "group") ? [{ label: "Dégrouper", keys: "⇧⌘G", run: () => layers.ungroup(ids) }] : []),
      ...(groups.length > 0
        ? [{ label: "Déplacer dans", children: groups.map((g) => ({ label: g.name, run: () => layers.move(ids, { id: g.id, where: "inside" }) })) }]
        : []),
      ...(ids.some((i) => layers.nodes.value.get(i)?.parents.length) ? [{ label: "Sortir du groupe", run: () => layers.moveOut(ids) }] : []),
      ...(alone && panels.value.room.left ? [{ label: "Renommer", separated: true, run: () => (layers.renaming.value = id) }] : []),
      { label: "Dupliquer en symétrie", keys: "⌘D", separated: !alone || !panels.value.room.left, run: () => layers.duplicate(ids) },
      { label: "Retirer du projet", keys: "⌫", danger: true, disabled: locked, run: () => layers.remove(ids) },
    ];
  }
  const objectMenu = (target: Target) => layerMenu(target.id);

  /** Ce qui n'a de sens que pour un objet seul. */
  function objectItems(target: Target): MenuItem[] {
    const items: MenuItem[] = [];
    if (target.kind === "array") {
      const shared = scene.value!.arrays.some((a) => a.id !== target.id && a.clusterId === (layers.object(target.id) as PlacedArray).clusterId);
      items.push(
        { label: "Placement", separated: true, run: () => openTab(target, "place") },
        { label: "Filtres", run: () => openTab(target, "filters") },
        { label: "Montage et accroche", run: () => openTab(target, "mount") },
        {
          label: "Voir les charges",
          run: () => {
            selection.value = target;
            if (layout.center === "room") layout.center = "both";
          },
        },
        // Le montage partagé n'est chargé que pour la grappe montrée.
        ...(shared && project.shownArray.value?.id === target.id
          ? [{ label: "Séparer le montage des autres grappes", run: () => mount.separate() }]
          : []),
      );
    }
    const source = familyOf(target.kind) === "source" && [...scene.value!.arrays, ...scene.value!.cabinets].find((s) => s.id === target.id);
    if (source) {
      items.push({
        label: "Polarité inversée", checked: source.inverted, separated: true, run: () => (source.inverted = !source.inverted),
      });
    }
    const cabinet = target.kind === "cabinet" && scene.value!.cabinets.find((c) => c.id === target.id);
    if (cabinet) {
      const kind = kindOf(cabinet.modelId, { speakers: project.catalog.speakers.value, cabinets: project.catalog.cabinets.value });
      items.push(
        ...(kind && kind !== "subwoofer"
          ? [
              { label: "Placement", run: () => openTab(target, "place") },
              { label: "Filtres", run: () => openTab(target, "filters") },
            ]
          : [{ label: "Réglages de l'enceinte", separated: false, run: () => openObject(target) }]),
      );
    }
    if (target.kind === "surface") {
      items.push({ label: "Réglages de la surface", separated: true, run: () => openObject(target) });
    }
    if (target.kind === "mic") {
      items.push(
        { label: "Voir la réponse", separated: true, run: () => prediction.probeMic(target.id) },
        {
          label: "Écouter ici",
          run: () => {
            prediction.probeMic(target.id);
            listening.start();
          },
        },
        { label: "Réglages du micro", run: () => openObject(target) },
      );
    }
    if (target.kind === "scenery") items.push({ label: "Réglages du modèle 3D", separated: true, run: () => openObject(target) });
    return items;
  }

  /** La vue 3D : l'objet sous le curseur, puis l'endroit, puis les repères. */
  function roomMenu(target: Target | null, point: Point3 | null): MenuItem[] {
    const surface = target?.kind === "surface" && scene.value?.surfaces.find((s) => s.id === target.id);
    // Le point visé est à hauteur d'oreille : une source se pose sur la surface.
    const ground: Point3 | null =
      point && surface ? [point[0], point[1], Math.max(0, point[2] - surface.earHeight)] : null;
    return [
      ...(target ? objectMenu(target) : []),
      ...(point && surface
        ? [{
            label: "Lire la réponse ici", separated: true,
            run: () => prediction.probe(point, surface.id),
          }, {
            label: "Écouter ici",
            run: () => {
              prediction.probe(point, surface.id);
              listening.start();
            },
          }, { label: "Poser un micro ici", run: () => project.addMic(point) }]
        : []),
      {
        label: ground ? "Ajouter une source ici…" : "Ajouter une source…", separated: !ground,
        run: () => (layout.adding = { at: ground }),
      },
      { label: "Ajouter une surface", children: SURFACE_PRESETS.map((p) => ({ label: p.label, run: () => project.addSurface(p.preset) })) },
      ...(surface ? [] : [{ label: "Ajouter un micro", run: () => project.addMic(null) }]),
      { label: ground ? "Importer un modèle 3D ici…" : "Importer un modèle 3D…", run: () => void project.addScenery(ground) },
      {
        label: "Repères", separated: true,
        children: [
          { label: "Axes des enceintes", checked: prediction.display.axes, run: () => (prediction.display.axes = !prediction.display.axes) },
          { label: "Points de levage", checked: prediction.display.hoists, run: () => (prediction.display.hoists = !prediction.display.hoists) },
        ],
      },
    ];
  }

  return { layerMenu, objectMenu, roomMenu };
}

export type ProjectMenus = ReturnType<typeof useProjectMenus>;
