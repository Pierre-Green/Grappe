// Annuler et rétablir. Une seule pile par page, dans l'ordre des gestes, même
// quand la page modifie plusieurs documents (un projet et ses montages).
//
// Une étape garde l'état du document avant et après, en JSON : rien à prévoir
// pour chaque nouvelle action.

import { computed, nextTick, onScopeDispose, shallowRef, watch, type Ref } from "vue";
import { useEventListener } from "@vueuse/core";

/** Une frappe continue ne fait qu'une étape. */
const MERGE_MS = 500;
const MAX_STEPS = 200;

type Apply = (snapshot: string) => unknown;
interface Step {
  key: string;
  before: string;
  after: string;
  apply: Apply;
}
/** Une saisie que le calcul refuse n'est pas une étape : annuler l'efface. */
interface Draft {
  dirty: () => boolean;
  discard: () => void;
}

const active = shallowRef<History | null>(null);
/** L'historique de la page affichée, s'il y en a un. */
export const useActiveHistory = () => active;

export function useHistory() {
  const done = shallowRef<Step[]>([]);
  const undone = shallowRef<Step[]>([]);
  const draft = shallowRef<Draft | null>(null);

  // La dernière étape grandit encore tant qu'elle est ouverte.
  let open = false;
  let lastAt = 0;
  let held = false;
  // Chaque clic commence une étape ; un glisser n'en fait qu'une, pauses comprises.
  useEventListener(window, "pointerdown", () => ((held = true), (open = false)), { capture: true });
  useEventListener(window, ["pointerup", "pointercancel"], () => (held = false), { capture: true });

  function record(step: Step) {
    if (step.before === step.after) return;
    const now = performance.now();
    const last = done.value[done.value.length - 1];
    const merge = open && last?.key === step.key && (held || now - lastAt < MERGE_MS);
    const kept = merge ? done.value.slice(0, -1) : done.value;
    const added = merge ? { ...step, before: last.before } : step;
    // Revenu au point de départ : il ne s'est rien passé.
    done.value = added.before === added.after ? kept : [...kept, added].slice(-MAX_STEPS);
    undone.value = [];
    open = added.before !== added.after;
    lastAt = now;
  }

  function clear() {
    done.value = [];
    undone.value = [];
    open = false;
  }

  // L'une après l'autre : remettre un montage peut attendre le disque.
  let queue: Promise<unknown> = Promise.resolve();
  const enqueue = (job: () => unknown) => (queue = queue.then(job).catch(console.error).then(() => nextTick()));

  const undo = () =>
    enqueue(async () => {
      open = false;
      if (draft.value?.dirty()) return draft.value.discard();
      const step = done.value[done.value.length - 1];
      if (!step) return;
      done.value = done.value.slice(0, -1);
      undone.value = [...undone.value, step];
      await step.apply(step.before);
    });

  const redo = () =>
    enqueue(async () => {
      open = false;
      const step = undone.value[undone.value.length - 1];
      if (!step || draft.value?.dirty()) return;
      undone.value = undone.value.slice(0, -1);
      done.value = [...done.value, step];
      await step.apply(step.after);
    });

  const history = {
    canUndo: computed(() => done.value.length > 0 || !!draft.value?.dirty()),
    canRedo: computed(() => undone.value.length > 0 && !draft.value?.dirty()),
    record, clear, undo, redo,
    setDraft: (d: Draft) => (draft.value = d),
  };
  active.value = history;
  onScopeDispose(() => {
    if (active.value === history) active.value = null;
  });
  return history;
}

export type History = {
  canUndo: Ref<boolean>;
  canRedo: Ref<boolean>;
  record: (step: Step) => void;
  clear: () => void;
  undo: () => Promise<unknown>;
  redo: () => Promise<unknown>;
  setDraft: (d: Draft) => void;
};

/** Suit un document modifié sur place. Le remplacer, c'est en ouvrir un autre :
 * l'historique repart de zéro. `key` : à donner quand une page en suit plusieurs. */
export function trackDocument<T extends object>(history: History, document: Ref<T | null>, restored?: () => void, key = "document") {
  let current = "";
  const apply: Apply = (snapshot) => {
    if (!document.value) return;
    current = snapshot;
    const past = JSON.parse(snapshot);
    // Un champ facultatif ajouté depuis doit disparaître aussi.
    for (const field of Object.keys(document.value)) {
      if (!(field in past)) delete (document.value as Record<string, unknown>)[field];
    }
    Object.assign(document.value, past);
    restored?.();
  };
  watch(
    document,
    (now, before) => {
      const snapshot = JSON.stringify(now);
      if (now !== before) history.clear();
      else if (snapshot !== current) history.record({ key, before: current, after: snapshot, apply });
      current = snapshot;
    },
    { deep: true, immediate: true },
  );
}

/** Une recherche ou une fenêtre ouverte ne touche pas au document. */
export const inOtherText = (target: EventTarget | null) =>
  target instanceof Element && !!target.closest("input[type=search], [role=dialog], [role=menu], [role=listbox]");

/** Raccourcis de toute l'application, à poser une fois. */
export function useHistoryShortcuts() {
  useEventListener(window, "keydown", (e: KeyboardEvent) => {
    if (!active.value || e.defaultPrevented || e.altKey || !(e.ctrlKey || e.metaKey)) return;
    const key = e.key.toLowerCase();
    if (key !== "z" && key !== "y") return;
    if (inOtherText(e.target)) return;
    e.preventDefault();
    void (key === "y" || e.shiftKey ? active.value.redo() : active.value.undo());
  });
}
