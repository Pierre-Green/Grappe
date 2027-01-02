// Les modèles 3D de la salle : les importer dans le projet, et garder leurs formes prêtes à dessiner.
import { computed, ref, shallowRef, watch, type Ref } from "vue";
import type * as THREE from "three";
import { api } from "@/lib/api";
import { lightGeometry, lightModel, type LightModel } from "@/lib/lightModel";
import { guessFrame } from "@/lib/scenery";
import type { MeshPlacement, Point3, Scene, Scenery } from "@/lib/types";

/** Tel qu'il est dans le fichier : c'est la scène qui dit son unité et sa place. */
const asIs = (file: string): MeshPlacement => ({ file, unitMm: 1000, rotationDeg: [0, 0, 0], offsetMm: [0, 0, 0] });

/** Par empreinte, gardés tant que l'application tourne : annuler un retrait les remontre. */
const geometries = shallowRef(new Map<string, THREE.BufferGeometry>());
const keep = (file: string, light: LightModel) => {
  geometries.value = new Map(geometries.value).set(file, lightGeometry(light));
};

export function useScenery(scene: Ref<Scene | null>) {
  /** Nombre de fichiers en cours de lecture. */
  const importing = ref(0);
  const failed = ref(new Map<string, string>());
  const reading = new Set<string>();

  async function read(file: string) {
    if (reading.has(file)) return;
    reading.add(file);
    try {
      keep(file, await lightModel({ bytes: await api.readProjectFile(file), placement: asIs("light.glb"), scenery: "embedded" }));
      failed.value.delete(file);
    } catch (e) {
      failed.value.set(file, `Modèle 3D illisible : ${e}`);
    } finally {
      reading.delete(file);
    }
  }
  const files = computed(() => [...new Set(scene.value?.scenery.map((s) => s.file))].join());
  /** Il en reste à lire. */
  const loading = computed(() => files.value.split(",").some((f) => f && !geometries.value.has(f) && !failed.value.has(f)));
  watch(files, (now) => {
    for (const file of now.split(",").filter(Boolean)) if (!geometries.value.has(file)) void read(file);
  }, { immediate: true });

  /** Un fichier refusé n'empêche pas les autres. Rend ceux qui sont posés. */
  async function add(at: Point3 | null): Promise<{ added: Scenery[]; problems: string[] }> {
    const asked = scene.value;
    const paths = await api.pickScenery();
    const [added, problems]: [Scenery[], string[]] = [[], []];
    importing.value += paths.length;
    for (const path of paths) {
      const whole = path.replace(/^.*[/\\]/, "");
      const [name, extension] = [whole.replace(/\.[^.]*$/, ""), whole.split(".").pop()!.toLowerCase()];
      try {
        const bytes = await api.readScenery(path);
        const light = await lightModel({ bytes, placement: asIs(`model.${extension}`), scenery: "import" }).catch((e) => {
          console.warn(`${whole} :`, e);
          // Les lecteurs de three parlent anglais, et de l'intérieur du fichier.
          throw e instanceof Error && e.message.startsWith("ce ") ? e : "fichier abîmé ou compressé, réexporte-le sans compression";
        });
        const file = await api.storeProjectFile(light.glb);
        // Un autre projet a pu s'ouvrir pendant la lecture.
        if (!asked || scene.value !== asked) continue;
        if (!geometries.value.has(file)) keep(file, light);
        const [x, y, z] = at ?? [0, 0, 0];
        const made: Scenery = {
          id: crypto.randomUUID(), name, file, ...guessFrame(extension, geometries.value.get(file)!), x, y, z, azimuthDeg: 0, opacity: 1, materialId: null, wallMm: null, enabled: true,
        };
        scene.value!.scenery.push(made);
        added.push(made);
      } catch (e) {
        problems.push(`« ${whole} » : ${e instanceof Error ? e.message : e}`);
      } finally {
        importing.value--;
      }
    }
    return { added, problems };
  }

  return { geometries, importing, loading, failed, add };
}
