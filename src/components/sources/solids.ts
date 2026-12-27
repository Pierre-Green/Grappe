// La forme 3D d'une pièce ou d'une grappe : des caisses posées, en mètres, dans le repère
// de l'enceinte (x avant, y gauche, z haut). Les cotes viennent de Rust.

import { api } from "@/lib/api";
import { bumperAccepts } from "@/lib/attachments";
import type { SingleSource } from "@/lib/sources";
import type { BumperModel, Cluster, ClusterResult, Equipment, Point3, SpeakerModel, Vec2 } from "@/lib/types";

export type Tone = "box" | "sub" | "bumper";
export interface SolidBox {
  /** Flanc gauche puis droit : avant haut, arrière haut, arrière bas, avant bas. */
  corners: Point3[];
  tone: Tone;
  /** L'enceinte dont le modèle 3D remplace la caisse, s'il existe, et sa pose. */
  speaker?: { id: string; at: Point3; tiltRad: number };
}
export interface Pieces {
  speakers: SpeakerModel[];
  /** Le matériel du projet ; `null` hors d'un projet. */
  equipment: Equipment | null;
}

/** Le plan de la statique, en mm, a x vers l'arrière et y vers le haut. */
const lift = (p: Vec2, y: number): Point3 => [-p.x / 1000, y / 1000, p.y / 1000];
const extrude = (side: Vec2[], width: number) => [width / 2, -width / 2].flatMap((y) => side.map((p) => lift(p, y)));
const block = (width: number, height: number, depth: number) => {
  const [d, h] = [depth / 2, height / 2];
  return extrude([{ x: -d, y: h }, { x: d, y: h }, { x: d, y: -h }, { x: -d, y: -h }], width);
};
/** Un contour du repère de l'enceinte, tel que le solveur l'a posé. */
const placed = ({ o, phi, outline }: ClusterResult["speakers"][number]): Vec2[] =>
  outline.map((p) => ({
    x: o.x + p.x * Math.cos(phi) - p.y * Math.sin(phi),
    y: o.y + p.x * Math.sin(phi) + p.y * Math.cos(phi),
  }));
const toneOf = (kind: string | undefined): Tone => (kind === "subwoofer" ? "sub" : "box");

export async function sourceSolid({ speaker, cabinet }: SingleSource, { equipment }: Pieces): Promise<SolidBox[]> {
  const s = (speaker ?? cabinet)!;
  const box = { tone: toneOf(speaker ? speaker.acoustics.direct?.kind : cabinet!.kind), speaker: { id: s.id, at: [0, 0, 0] as Point3, tiltRad: 0 } };
  if (speaker) {
    // Une caisse de grappe est un trapèze, que seul Rust sait tracer.
    const folder = equipment?.folders.find((f) => f.data.speakerId === s.id)?.data;
    const view = await Promise.resolve(folder ?? api.loadSpeakerData(s.id))
      .then((data) => api.describeSpeaker(data, speaker, null))
      .catch(() => null);
    if (view) return [{ ...box, corners: view.cornersMm.map((c) => c.map((v) => v / 1000) as Point3) }];
  }
  return [{ ...box, corners: block(s.width, s.height, s.depth) }];
}

/** Les enceintes que ce bumper porte, en vol ou en stack. */
export const carried = (b: BumperModel, speakers: SpeakerModel[]) =>
  speakers.filter((s) => bumperAccepts(b, s, "flown") || bumperAccepts(b, s, "stacked"));

/** Sans largeur dans sa fiche, il prend celle de l'enceinte qu'il porte, comme dans la
 * salle. Vide si aucune n'est connue. */
export function bumperSolid(b: BumperModel, { speakers }: Pieces): SolidBox[] {
  const width = b.width ?? Math.max(0, ...carried(b, speakers).map((s) => s.width));
  return width > 0 ? [{ corners: block(width, b.height, b.depth), tone: "bumper" }] : [];
}

export function clusterSolid(cluster: Cluster, result: ClusterResult, { speakers }: Pieces): SolidBox[] {
  const models = cluster.speakerModelIds.map((id) => speakers.find((s) => s.id === id));
  const width = Math.max(0, ...models.map((m) => m?.width ?? 0));
  return [
    { corners: extrude(result.bumperView.outlineGlobal, result.bumperView.widthMm ?? width), tone: "bumper" },
    ...result.speakers.map((s, i): SolidBox => ({
      corners: extrude(placed(s), models[i]?.width ?? width),
      tone: toneOf(models[i]?.acoustics.direct?.kind),
      speaker: { id: cluster.speakerModelIds[i], at: lift(s.o, 0), tiltRad: s.phi },
    })),
  ];
}
