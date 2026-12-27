// Forme et fiche courte d'une source. La forme et les charges d'une grappe
// viennent du solveur, comme partout ailleurs.

import { ref, watch } from "vue";
import { useCatalog } from "@/composables/useCatalog";
import { useSourceCatalog } from "@/composables/useSourceCatalog";
import { api } from "@/lib/api";
import { decimal, formatHz, formatKg } from "@/lib/format";
import { kindLabel, type SingleSource } from "@/lib/sources";
import type { BumperBarModel, BumperModel, CabinetModel, Cluster, ClusterResult, SpeakerModel, Vec2 } from "@/lib/types";
import type { Shape } from "./SideDrawing.vue";
import { bumperSolid, clusterSolid, sourceSolid, type SolidBox } from "./solids";

export type Previewed = { cluster: Cluster } | { single: SingleSource } | { bumper: BumperModel } | { bar: BumperBarModel } | null;
type Row = [label: string, value: string, alarm?: boolean];
interface Sheet {
  id: string;
  name: string;
  /** Vide : pas de forme 3D, la silhouette la remplace. */
  boxes: SolidBox[];
  shapes?: Shape[];
  rows: Row[];
  error?: string;
}

const metres = (mm: number) => `${decimal(mm / 1000, 2)} m`;
const degrees = (rad: number) => `${decimal((rad * 180) / Math.PI)}°`;
const rect = (x: number, w: number, h: number): Vec2[] => [
  { x, y: 0 }, { x: x + w, y: 0 }, { x: x + w, y: h }, { x, y: h },
];
const size = (b: { width: number; height: number; depth: number }) =>
  `${b.width} × ${b.height} × ${b.depth} mm`;

function cabinetSheet(c: CabinetModel): Sheet {
  const rows: Row[] = [
    ["Type", kindLabel(c.kind)],
    ["Largeur × hauteur × profondeur", size(c)],
    ["Masse", formatKg(c.massKg)],
    ["Bande utile", `${formatHz(c.bandHz[0])} à ${formatHz(c.bandHz[1])}`],
    ["Ouverture", c.kind === "subwoofer" ? "omnidirectionnel" : `${c.coverageHorizontalDeg}° × ${c.coverageVerticalDeg}°`],
    ["Accroche", "non décrite"],
  ];
  return { id: c.id, name: c.name, boxes: [], rows };
}

function speakerSheet(s: SpeakerModel): Sheet {
  const a = s.acoustics;
  const kind = a.direct?.kind;
  const vertical = a.wgFront === "isophase" && !a.direct ? "front plan" : `${a.directivityVertical}°`;
  const rows: Row[] = [
    ["Type", kindLabel(kind ?? (a.wgFront === "constantCurvature" ? "cca" : "lineSource"))],
    ["Largeur × hauteur × profondeur", size(s)],
    ["Masse", formatKg(s.massKg)],
    ...(a.direct ? [["Bande utile", `${formatHz(a.direct.bandHz[0])} à ${formatHz(a.direct.bandHz[1])}`] as Row] : []),
    ["Ouverture", kind === "subwoofer" ? "omnidirectionnel" : `${a.directivityHorizontal}° × ${vertical}`],
    ["Accroche", `en grappe, angles ${s.splayGrid[0]} à ${s.splayGrid[s.splayGrid.length - 1]}°`],
  ];
  return { id: s.id, name: s.name, boxes: [], rows };
}

function bumperSheet(b: BumperModel): Sheet {
  return {
    id: b.id,
    name: b.name,
    boxes: [],
    shapes: [{ points: rect(0, b.depth, b.height), tone: "bumper" }],
    rows: [
      ["Type", "bumper"],
      b.width ? ["Largeur × hauteur × profondeur", size({ ...b, width: b.width })] : ["Profondeur × hauteur", `${b.depth} × ${b.height} mm`],
      ...(b.cad ? [["Masse", formatKg(b.cad.massKg)] as Row] : []),
      ["Trous de manille", String(b.rigging.shackleHoles.length)],
    ],
  };
}

export async function barShapes(b: BumperBarModel): Promise<Shape[]> {
  const outline = await api.describeBumperBar(b).then((s) => s.outline, () => []);
  return outline.length > 0 ? [{ points: outline.map(([x, y]) => ({ x, y })), tone: "bumper" }] : [];
}

async function barSheet(b: BumperBarModel): Promise<Sheet> {
  return {
    id: b.id,
    name: b.name,
    boxes: [],
    shapes: await barShapes(b),
    rows: [
      ["Type", "barre de déport"],
      ...(b.mass ? [["Masse", formatKg(b.mass.massKg)] as Row] : []),
      ["Trous de levage", String(b.geometry.pickupHoles.length)],
    ],
  };
}

function clusterRows(cluster: Cluster, r: ClusterResult, composition: string): Row[] {
  const last = r.speakers[r.speakers.length - 1];
  const points = r.bumperView.rigging?.points ?? [];
  return [
    ["Type", cluster.compartment === "flown" ? "grappe suspendue" : "stack"],
    ["Enceintes", composition],
    ["Masse, bumper compris", formatKg(r.totalMassKg + r.bumperMassKg + r.barMassKg)],
    ["Hauteur", metres(r.elevation.highestPointMm - r.elevation.lowestPointMm)],
    ["Inclinaison, haut et bas", `${degrees(r.speakers[0].phi)} et ${degrees(last.phi)}`],
    ...points.map((p): Row => [p.label, `${formatKg(p.loadKg)} / ${p.wllKg === null ? "CMU inconnue" : formatKg(p.wllKg)}`, p.overloaded]),
  ];
}

export function useSourcePreview(target: () => Previewed) {
  const sheet = ref<Sheet | null>(null);
  const { composition } = useSourceCatalog();
  const { speakers, equipment } = useCatalog();
  const pieces = () => ({ speakers: speakers.value, equipment: equipment() });
  // Une réponse en retard ne doit pas remplacer la fiche choisie depuis.
  let latest = 0;

  watch(
    target,
    async (t) => {
      const mine = ++latest;
      if (!t) return void (sheet.value = null);
      if ("cluster" in t) {
        const { cluster } = t;
        const base = { id: cluster.id, name: cluster.name, boxes: [] };
        let next: Sheet;
        try {
          const r = await api.computeClusterResult(cluster, equipment());
          next = { ...base, boxes: clusterSolid(cluster, r, pieces()), rows: clusterRows(cluster, r, composition(cluster)) };
        } catch (e) {
          next = { ...base, rows: [["Enceintes", composition(cluster)]], error: String(e) };
        }
        if (mine === latest) sheet.value = next;
        return;
      }
      if ("bumper" in t) return void (sheet.value = { ...bumperSheet(t.bumper), boxes: bumperSolid(t.bumper, pieces()) });
      if ("bar" in t) {
        const next = await barSheet(t.bar);
        if (mine === latest) sheet.value = next;
        return;
      }
      const { speaker, cabinet } = t.single;
      const next = speaker ? speakerSheet(speaker) : cabinetSheet(cabinet!);
      next.boxes = await sourceSolid(t.single, pieces());
      if (mine === latest) sheet.value = next;
    },
    { immediate: true, deep: true },
  );

  return sheet;
}
