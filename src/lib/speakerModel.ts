// Le modèle 3D d'une enceinte, allégé : celui du projet s'il en a une copie, sinon celui
// de la bibliothèque.
import { ref } from "vue";
import { listen } from "@tauri-apps/api/event";
import { api } from "@/lib/api";
import { lightModel, type LightModel } from "@/lib/lightModel";
import type { Equipment, MeshPlacement } from "@/lib/types";

/** Un modèle embarqué est déjà posé, en mètres. */
const PLACED: MeshPlacement = { file: "light.glb", unitMm: 1000, rotationDeg: [0, 0, 0], offsetMm: [0, 0, 0] };

/** Par empreinte, gardés tant que l'application tourne : revenir au projet les montre
 * tout de suite. */
const embedded = new Map<string, Promise<LightModel>>();
export function readEmbedded(file: string): Promise<LightModel> {
  const known = embedded.get(file);
  if (known) return known;
  const job = api.readProjectFile(file).then((bytes) => lightModel({ bytes, placement: PLACED }));
  job.catch(() => embedded.delete(file));
  embedded.set(file, job);
  return job;
}

/** Ceux de la bibliothèque : seuls les derniers vus sont gardés, elle peut en avoir des
 * centaines. */
const KEPT = 12;
const recent = new Map<string, Promise<LightModel>>();
function readLibrary(speakerId: string, placement: MeshPlacement): Promise<LightModel> {
  // Un fichier de modèle a un nom à lui : plusieurs enceintes peuvent partager le même.
  const key = JSON.stringify(placement);
  const job = recent.get(key) ?? api.readSpeakerMesh(speakerId, placement.file).then((bytes) => lightModel({ bytes, placement }));
  recent.delete(key);
  recent.set(key, job);
  job.catch(() => recent.delete(key));
  if (recent.size > KEPT) recent.delete(recent.keys().next().value!);
  return job;
}

/** `null` : elle n'en a pas, ou il est illisible ; sa caisse simplifiée le remplace. */
export async function speakerModel(speakerId: string, equipment: Equipment | null): Promise<LightModel | null> {
  try {
    const light = equipment?.folders.find((f) => f.data.speakerId === speakerId)?.mesh?.light;
    if (light) return await readEmbedded(light);
    const { mesh } = await api.loadSpeakerData(speakerId);
    return mesh && (await readLibrary(speakerId, mesh));
  } catch (e) {
    console.warn(`modèle 3D de ${speakerId} :`, e);
    return null;
  }
}

/** Avance à chaque dossier d'enceinte enregistré, dans n'importe quelle fenêtre : son
 * modèle a pu changer. */
const revision = ref(0);
let heard = false;
export function useModelRevision() {
  // Écouté une fois pour toutes : une liste fermée doit rouvrir à jour.
  if (!heard) void listen("speaker-data-saved", () => revision.value++);
  heard = true;
  return revision;
}
