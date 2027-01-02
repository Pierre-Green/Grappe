// Les pièces de la bibliothèque, rangées par famille, et ce qu'on peut en faire. Dans un
// projet, ses propres copies passent avant : ce sont elles qu'on y pose.

import { computed, ref } from "vue";
import { useCatalog } from "@/composables/useCatalog";
import { useSourceCatalog } from "@/composables/useSourceCatalog";
import { api } from "@/lib/api";
import { formatKg } from "@/lib/format";
import { confirmDelete, type MenuItem } from "@/lib/menu";
import type { SingleSource } from "@/lib/sources";
import type { BumperBarModel, BumperModel, GllContent, PartKey, PartKind, ReceivedGrain } from "@/lib/types";
import { useBuiltinsStore } from "@/stores/builtins";
import {
  fetchLibrary, useBumperBarModelsStore, useBumperModelsStore, useCabinetsStore, useSpeakerModelsStore,
} from "@/stores/library";

export interface Part {
  kind: PartKind;
  id: string;
  name: string;
  facts: string;
  /** Vide : sans marque. */
  brand: string;
  tags: string[];
  toConfirm?: boolean;
  source?: SingleSource;
  bumper?: BumperModel;
  bar?: BumperBarModel;
}

const count = (n: number, one: string, many: string) => `${n} ${n > 1 ? many : one}`;

export function useParts() {
  const stores = {
    speakers: useSpeakerModelsStore(), cabinets: useCabinetsStore(), bumpers: useBumperModelsStore(), bumperBars: useBumperBarModelsStore(),
  };
  const builtins = useBuiltinsStore();
  const { singleGroups } = useSourceCatalog();
  const { equipment } = useCatalog();

  const failure = ref<string | null>(null);
  const notice = ref<string | null>(null);
  async function attempt(job: () => Promise<unknown>) {
    failure.value = null;
    notice.value = null;
    await job().catch((e) => (failure.value = String(e)));
  }

  /** La copie d'un projet a pu être prise avant qu'on donne sa marque à la fiche. */
  const brandOf = (s: { id: string; brand?: string }) =>
    [...stores.speakers.items, ...stores.cabinets.items].find((x) => x.id === s.id)?.brand || s.brand || "";
  const sources = computed(() =>
    singleGroups.value.map((g) => ({
      id: g.kind as string,
      label: g.plural,
      parts: g.sources.map((source): Part => {
        const { speaker, cabinet } = source;
        const s = (speaker ?? cabinet)!;
        return {
          kind: speaker ? "speakers" : "cabinets", id: s.id, name: s.name, brand: brandOf(s), tags: speaker?.tags ?? [], toConfirm: speaker?.toConfirm, source,
          facts: `${[s.width, s.height, s.depth].map(Math.round).join(" × ")} mm, ${formatKg(s.massKg)}`,
        };
      }),
    })),
  );
  const rigging = computed(() => [
    {
      id: "bumpers", label: "Bumpers",
      parts: stores.bumpers.items.map((b): Part => ({
        kind: "bumpers", id: b.id, name: b.name, brand: b.brand ?? "", tags: b.tags ?? [], toConfirm: b.toConfirm, bumper: b,
        facts: [count(b.rigging.shackleHoles.length, "trou de manille", "trous de manille"), b.cad && formatKg(b.cad.massKg)].filter(Boolean).join(", "),
      })),
    },
    {
      id: "bumperBars", label: "Barres de déport",
      parts: stores.bumperBars.items.map((b): Part => ({
        kind: "bumperBars", id: b.id, name: b.name, brand: b.brand ?? "", tags: [], toConfirm: b.toConfirm, bar: b,
        facts: [count(b.geometry.pickupHoles.length, "trou de levage", "trous de levage"), b.mass && formatKg(b.mass.massKg)].filter(Boolean).join(", "),
      })),
    },
  ]);

  const origin = (p: Part) => (p.toConfirm ? "À confirmer" : builtins.isBuiltin(p.kind, p.id) ? "D'origine" : "À toi");
  /** Un projet reçu peut contenir des pièces que la bibliothèque n'a pas. */
  const inLibrary = (p: Part) => stores[p.kind].items.some((x) => x.id === p.id);
  /** Le projet garde sa copie : modifier la fiche ne le change pas. */
  const copied = (p: Part) => {
    const own = equipment();
    return !!own && [...own.speakers, ...own.cabinets].some((x) => x.id === p.id);
  };

  const open = (p: PartKey) => attempt(() => api.openEditor(p.kind, p.id));
  const duplicate = (p: PartKey) =>
    attempt(async () => {
      const id = crypto.randomUUID();
      await api.duplicatePart(p.kind, p.id, id);
      await api.openEditor(p.kind, id);
    });

  const sending = ref<Part | null>(null);
  /** La barre d'un bumper part toujours avec lui. */
  const bar = computed(() => {
    const bumper = sending.value?.bumper;
    if (!bumper) return undefined;
    const named = stores.bumperBars.items.find((b) => b.id === bumper.bumperBarId);
    return named ?? (bumper.bumperBarId ? undefined : stores.bumperBars.items.find((b) => b.compatibleBumpers.some((c) => c.bumperModelId === bumper.id)));
  });
  const others = computed(() =>
    [...sources.value, ...rigging.value].flatMap((g) => g.parts).filter((p) => inLibrary(p) && p.id !== sending.value?.id && p.id !== bar.value?.id),
  );
  function sent(path: string) {
    sending.value = null;
    notice.value = `Enregistré dans « ${path.split(/[\\/]/).pop()} ». Tu peux envoyer ce fichier : il s'ouvre d'un double-clic.`;
  }
  function send(p: Part) {
    sending.value = p;
    notice.value = null;
  }

  /** Fichier de pièces en cours d'import. Pris en ligne, il dit ce qu'on en avait déjà. */
  const importing = ref<{ path: string } | ReceivedGrain | null>(null);
  /** GLL ouvert : ses caisses deviennent des enceintes. */
  const gll = ref<GllContent | null>(null);
  const pick = () =>
    attempt(async () => {
      const path = await api.pickParts();
      if (path && /\.gll$/i.test(path)) gll.value = await api.openGll(path);
      else importing.value = path ? { path } : null;
    });
  const imported = (n: number) =>
    attempt(async () => {
      await fetchLibrary();
      notice.value = n > 1 ? `${n} pièces importées.` : "Pièce importée.";
    });

  /** Un projet a sa propre copie ; un bumper, lui, perdrait sa barre. */
  function warning(p: Part) {
    const users = p.kind === "bumperBars" ? stores.bumpers.items.filter((b) => b.bumperBarId === p.id).map((b) => b.name) : [];
    return users.length > 0 ? `Barre utilisée par ${users.join(", ")}.` : "Les projets qui l'utilisent gardent leur copie.";
  }
  const menu = (p: Part): MenuItem[] =>
    inLibrary(p)
      ? [
          { label: "Ouvrir l'éditeur", run: () => void open(p) },
          { label: "Dupliquer", run: () => void duplicate(p) },
          { label: "Envoyer…", run: () => send(p) },
          ...(builtins.isBuiltin(p.kind, p.id) ? [] : [confirmDelete(() => void attempt(() => stores[p.kind].remove(p.id)), warning(p))]),
        ]
      : [{ label: "Seulement dans ce projet", disabled: true }];

  const load = () => attempt(() => Promise.all([fetchLibrary(), builtins.fetchOnce()]));

  return { sources, rigging, origin, inLibrary, copied, open, duplicate, send, sending, bar, others, sent, importing, pick, imported, gll, menu, load, failure, notice };
}
