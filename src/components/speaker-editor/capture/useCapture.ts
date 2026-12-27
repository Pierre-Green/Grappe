// L'assistant de mesure : où est le micro, ce qui est déjà pris, et la série en
// cours. Le son et les fichiers sont à Rust ; il prévient par l'événement « capture ».

import { computed, onScopeDispose, ref, shallowRef, watch } from "vue";
import { useLocalStorage } from "@vueuse/core";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { api } from "@/lib/api";
import { coalesced, plain } from "@/lib/objects";
import type {
  AudioDevice, CapturePlan, Coverage, CaptureProgress, CaptureState, CaptureSummary, CaptureTake, ImportPreview, MicAngles, NewSetFields, Symmetry, Wiring,
} from "@/lib/types";
import { newSetFields, wholeBand } from "../labels";
import { useBand, type Loaded } from "../useAcoustics";
import type { BalloonUse, SpeakerDocument } from "../useSpeakerDocument";

export type CaptureMode = "points" | "files" | "bench";
export interface Point {
  mic: MicAngles;
  /** Rang dans la prise ouverte ; `null` : pas encore donné à Rust. */
  rank: number | null;
  done: boolean;
  /** Fichier lu. */
  name?: string;
}

/** Ce qu'on vient mesurer pour fabriquer un ballon. */
export interface Goal {
  mode: CaptureMode;
  coverage: Coverage;
  symmetry: Symmetry;
}

/** Valeur de `inputId` pour s'entraîner sans matériel. */
export const SIMULATED = "simulated";
/** Entre deux rafraîchissements du ballon pendant une série, ms. */
const REFRESH_MS = 300;

const straight = (distanceM: number): MicAngles => ({ horizontalDeg: 0, verticalDeg: 0, distanceM });

export function useCapture(doc: SpeakerDocument) {
  const { speakerId, data, selection, attempt } = doc;
  const active = ref(false);
  const mode = ref<CaptureMode>("points");
  const originId = ref("");
  const points = ref<Point[]>([]);
  const selected = ref(0);
  /** Symétrie de positions prévues d'avance et mesurées à la main. */
  const handSymmetry = ref<Symmetry>("none");
  /** La forme doit venir de la fiche : les anciens relevés la corrigeraient encore. */
  const sheetShape = ref(false);

  // Gardé d'une fois sur l'autre : le câblage d'un labo ne change pas souvent.
  const settings = useLocalStorage(
    "measure-settings",
    {
      inputId: "", micChannel: 0, referenceChannel: null as number | null, outputId: "", outputChannel: 0, sampleRateHz: 48000,
      sweep: { fromHz: 20, toHz: 20000, durationS: 1.5, levelDbfs: -30 },
      windowMs: 10,
      /** Étalonnage, et l'entrée pour laquelle il vaut. */
      calibration: null as { input: string; db: number } | null,
    },
    { mergeDefaults: true },
  );
  const devices = shallowRef<AudioDevice[]>([]);
  const simulated = computed(() => settings.value.inputId === SIMULATED);
  const input = computed(() => devices.value.find((d) => d.id === settings.value.inputId));
  const output = computed(() => devices.value.find((d) => d.id === settings.value.outputId));
  const ready = computed(() => simulated.value || (!!input.value?.inputs && !!output.value?.outputs));
  const inputKey = computed(() => `${settings.value.inputId}/${settings.value.micChannel}`);
  const calibration = computed(() => {
    const c = settings.value.calibration;
    return c?.input === inputKey.value ? c.db : null;
  });
  const wiring = (): Wiring => {
    const { inputId, micChannel, referenceChannel, outputId, outputChannel } = settings.value;
    return { inputId, micChannel, referenceChannel, outputId, outputChannel };
  };

  async function findDevices() {
    const found = await attempt(api.listAudioDevices);
    if (!found) return;
    devices.value = found;
    const s = settings.value;
    if (s.inputId !== SIMULATED && !found.some((d) => d.id === s.inputId && d.inputs)) {
      s.inputId = (found.find((d) => d.defaultInput) ?? found.find((d) => d.inputs))?.id ?? SIMULATED;
    }
    if (!found.some((d) => d.id === s.outputId && d.outputs)) {
      s.outputId = (found.find((d) => d.defaultOutput) ?? found.find((d) => d.outputs))?.id ?? "";
    }
  }
  // Une autre carte n'a pas les mêmes voies ni les mêmes fréquences.
  watch([input, output], () => {
    const s = settings.value;
    if (input.value) {
      if (s.micChannel >= input.value.inputs) s.micChannel = 0;
      if (s.referenceChannel !== null && s.referenceChannel >= input.value.inputs) s.referenceChannel = null;
      const rates = input.value.sampleRatesHz;
      if (rates.length > 0 && !rates.includes(s.sampleRateHz)) s.sampleRateHz = rates.includes(48000) ? 48000 : rates[0];
    }
    if (output.value && s.outputChannel >= output.value.outputs) s.outputChannel = 0;
  });
  const calibrating = ref(false);
  async function calibrate() {
    calibrating.value = true;
    const db = await attempt(() => api.calibrateMicrophone(wiring(), settings.value.sampleRateHz));
    if (db !== null) settings.value.calibration = { input: inputKey.value, db };
    calibrating.value = false;
  }

  // La prise ouverte.
  const state = shallowRef<CaptureState | null>(null);
  const kept = shallowRef<CaptureSummary[]>([]);
  const running = ref(false);
  const busy = ref(false);
  /** Ce qui a arrêté la dernière série. */
  const trouble = ref<string | null>(null);
  const started = computed(() => points.value.some((p) => p.done));
  const remaining = computed(() => points.value.flatMap((p, i) => (p.done ? [] : [i])));
  let captureId = crypto.randomUUID() as string;

  const live = shallowRef<Loaded | null>(null);
  const take = shallowRef<CaptureTake | null>(null);
  const frequency = ref(1000);
  const band = useBand(live, frequency);

  const plan = ref<CapturePlan>({ coverage: "balloon", symmetry: "none", stepDeg: 10, widestDeg: 180, distanceM: 3 });
  const travelS = ref(0);
  /** Une prise reprise garde ses positions, plus le plan qui les a données. */
  const planned = ref(true);
  /** Durée d'une position : déplacement moyen, sweep, réponse. */
  const secondsLeft = computed(() => {
    const each = travelS.value / Math.max(1, points.value.length) + settings.value.sweep.durationS + 0.6;
    return remaining.value.length * each;
  });

  const readTake = coalesced(async () => {
    const [id, point] = [state.value?.id, points.value[selected.value]];
    take.value = id && point?.done && point.rank !== null ? await attempt(() => api.readCaptureTake(id, point.rank!)) : null;
  });
  watch([selected, state], readTake);

  /** Prises finies depuis le dernier affichage. */
  let finished: number[] = [];
  const refresh = coalesced(async () => {
    const id = state.value?.id;
    if (!id) return;
    for (const rank of finished.splice(0)) {
      const point = points.value[rank];
      if (point) point.done = true;
      if (running.value) selected.value = rank;
    }
    const symmetry = mode.value === "bench" ? plan.value.symmetry : handSymmetry.value;
    const both = started.value
      ? await attempt(() => Promise.all([api.computeCaptureDirectivity(id, symmetry, 3), api.readCaptureLevels(id, 3)]))
      : null;
    // La liste a pu changer pendant le calcul.
    live.value = both && both[1].positions === points.value.length ? { setId: id, shape: both[0], levels: both[1] } : null;
    await readTake();
    if (running.value) await new Promise((r) => setTimeout(r, REFRESH_MS));
  });

  function show(next: CaptureState) {
    state.value = next;
    points.value = next.positions.map((mic, rank) => ({ mic, rank, done: next.done[rank] }));
    void refresh();
  }

  function forget() {
    captureId = crypto.randomUUID();
    finished = [];
    [state.value, live.value, take.value, trouble.value] = [null, null, null, null];
    selected.value = 0;
    planned.value = true;
    handSymmetry.value = "none";
    sheetShape.value = false;
  }

  /** Donne à Rust la liste telle qu'elle est à l'écran. */
  async function prepare() {
    const { sampleRateHz, sweep, windowMs } = settings.value;
    // Reprise ou commencée, une série de banc a déjà ses positions.
    if (mode.value === "bench" && started.value) return state.value;
    const next = await attempt(() =>
      api.prepareCapture(speakerId, {
        id: captureId, originId: originId.value, simulated: simulated.value, windowS: windowMs / 1000,
        // La carte son rend 48 kHz ; l'enceinte simulée aussi.
        sampleRateHz: simulated.value ? 48000 : sampleRateHz,
        sweep: plain(sweep),
        positions: mode.value === "bench"
          ? { kind: "plan", plan: plain(plan.value) }
          : { kind: "list", list: points.value.map((p) => ({ mic: plain(p.mic), from: p.rank })) },
      }),
    );
    if (next) show(next);
    return next;
  }

  async function run(positions: number[]) {
    if (running.value || busy.value || positions.length === 0) return;
    busy.value = true;
    trouble.value = null;
    const opened = await prepare();
    busy.value = false;
    if (!opened) return;
    running.value = true;
    const went = await attempt(async () => {
      await api.runCapture({
        id: opened.id, positions, wiring: opened.simulated ? null : wiring(), splAtFullScaleDb: opened.simulated ? null : calibration.value,
      });
      return true;
    });
    if (!went) running.value = false;
  }
  const stop = () => attempt(api.stopCapture);

  const heard = getCurrentWebviewWindow().listen<CaptureProgress>("capture", ({ payload: p }) => {
    if (p.id !== state.value?.id) return;
    if (p.position !== null) finished.push(p.position);
    if (p.error) trouble.value = p.error;
    if (!p.running) running.value = false;
    void refresh();
  });
  onScopeDispose(() => void heard.then((off) => off()));

  async function setWindow(ms: number) {
    settings.value.windowMs = ms;
    const id = state.value?.id;
    if (!id || running.value) return;
    const next = await attempt(() => api.setCaptureWindow(id, ms / 1000));
    if (!next) return;
    state.value = next;
    await refresh();
  }

  // Les positions prévues par le banc suivent les réglages, avant de commencer.
  let asked = 0;
  watch(
    [plan, mode, active],
    async () => {
      if (!active.value || mode.value !== "bench" || started.value || running.value || !planned.value) return;
      const mine = ++asked;
      const next = await attempt(() => api.planCapture(plain(plan.value)));
      if (mine !== asked || !next || started.value) return;
      travelS.value = next.travelS;
      points.value = next.positions.map((mic) => ({ mic, rank: null, done: false }));
      selected.value = 0;
    },
    { deep: true },
  );

  // Fichiers lus, à placer.
  const files = shallowRef<ImportPreview | null>(null);
  async function pickFiles() {
    busy.value = true;
    const read = await attempt(() => api.pickMeasurements(speakerId, false));
    busy.value = false;
    if (!read) return;
    if (read.guessed.length === 0) {
      await attempt(() => Promise.reject(`${read.curves} courbes à la fois : passe par « Dossier », qui lit les angles dans les noms`));
      void api.cancelMeasurements(speakerId);
      return;
    }
    files.value = read;
    points.value = read.guessed.map(({ name, mic }) => ({ mic, name, rank: null, done: true }));
    selected.value = 0;
  }

  // La liste, à la main.
  const point = computed(() => points.value[selected.value]);
  function add() {
    // Repart de la place d'avant : souvent un seul angle change.
    points.value.push({ mic: plain(points.value[points.value.length - 1]?.mic ?? straight(2)), rank: null, done: false });
    selected.value = points.value.length - 1;
  }
  function remove(i: number) {
    points.value.splice(i, 1);
    selected.value = Math.max(0, Math.min(selected.value, points.value.length - 1));
    // Le ballon affiché compte une position de plus que la liste.
    live.value = null;
  }
  function place(i: number, mic: MicAngles) {
    if (points.value[i]) points.value[i].mic = mic;
  }

  const listKept = async () => (kept.value = (await attempt(() => api.listCaptures(speakerId))) ?? []);

  function setMode(next: CaptureMode) {
    if (running.value || next === mode.value) return;
    if (files.value) void api.cancelMeasurements(speakerId);
    files.value = null;
    forget();
    points.value = next === "points" ? [{ mic: straight(2), rank: null, done: false }] : [];
    mode.value = next;
    void listKept();
  }

  function open() {
    originId.value = selection.value.kind === "origin" ? selection.value.id : data.value!.origins[0].id;
    active.value = true;
    if (points.value.length === 0 && mode.value === "points") add();
    void findDevices();
    void listKept();
  }
  /** Ouvre l'assistant déjà réglé pour ce qui manque au ballon. Une prise en cours reste gardée. */
  async function openFor({ mode: next, coverage, symmetry }: Goal) {
    if (running.value) return;
    if (files.value) void api.cancelMeasurements(speakerId);
    files.value = null;
    forget();
    points.value = [];
    mode.value = next;
    sheetShape.value = coverage === "axis";
    plan.value = { ...plan.value, coverage, symmetry };
    open();
    if (next === "files") await pickFiles();
    else if (next === "points" && coverage !== "axis") {
      // Assez peu pour tout faire à la main ; chaque position reste réglable.
      const by = { ...plain(plan.value), stepDeg: 15, widestDeg: 90 };
      const found = await attempt(() => api.planCapture(by));
      if (!found) return;
      points.value = found.positions.map((mic) => ({ mic, rank: null, done: false }));
      handSymmetry.value = symmetry;
    }
  }
  async function close() {
    if (running.value) await stop();
    active.value = false;
  }
  /** Repart d'une liste vide ; ce qui est pris reste dans les prises gardées. */
  function restart() {
    forget();
    points.value = mode.value === "points" ? [{ mic: straight(2), rank: null, done: false }] : [];
    // Le plan n'a pas changé, mais ses positions viennent de partir.
    plan.value = { ...plan.value };
    void listKept();
  }

  async function resume(id: string) {
    const next = await attempt(() => api.openCapture(speakerId, id, settings.value.windowMs / 1000));
    if (!next) return;
    forget();
    captureId = id;
    mode.value = next.mode;
    planned.value = false;
    originId.value = data.value!.origins.some((o) => o.id === next.originId) ? next.originId : data.value!.origins[0].id;
    settings.value.sweep = { ...next.sweep };
    settings.value.sampleRateHz = next.sampleRateHz;
    if (next.simulated) settings.value.inputId = SIMULATED;
    else if (simulated.value) {
      settings.value.inputId = "";
      await findDevices();
    }
    show(next);
  }
  async function discard(id: string) {
    await attempt(() => api.deleteCapture(speakerId, id));
    if (state.value?.id === id) restart();
    else void listKept();
  }

  /** Toutes les positions sont dans l'axe : le relevé dit une réponse, pas une forme. */
  const axisOnly = computed(() => points.value.every(({ mic }) => Math.abs(mic.horizontalDeg) < 0.05 && Math.abs(mic.verticalDeg) < 0.05));
  /** Les champs du relevé à enregistrer, ou `null` si rien n'est prêt. */
  function fields(): NewSetFields | null {
    if (!data.value) return null;
    if (files.value) {
      const f = files.value;
      return newSetFields(data.value, {
        name: f.source.replace(/\.[^.]+$/, ""), source: f.source, originId: originId.value,
        level: f.relative ? { kind: "relative" } : { kind: "spl", inputVolts: 2.83 }, farField: f.relative,
        predictionHz: axisOnly.value ? null : wholeBand(f.bandHz), axis: axisOnly.value,
      });
    }
    const s = state.value;
    if (!s || !started.value) return null;
    const day = new Date().toLocaleDateString("fr-FR");
    return newSetFields(data.value, {
      name: `${s.simulated ? "Simulation" : "Mesure"} du ${day}`, source: s.simulated ? "Enceinte simulée" : "Assistant de mesure",
      originId: originId.value, symmetry: mode.value === "bench" && planned.value ? plan.value.symmetry : handSymmetry.value,
      predictionHz: axisOnly.value ? null : wholeBand(s.bandHz), axis: axisOnly.value,
      level: s.calibrated ? { kind: "spl", inputVolts: 2.83 } : { kind: "relative" },
    });
  }
  async function save(set: NewSetFields, use: BalloonUse) {
    busy.value = true;
    // L'origine se choisit au-dessus, avec les positions qui en partent.
    const chosen = { ...plain(set), originId: originId.value };
    const saved = await attempt(async () => {
      if (files.value) {
        return api.importMeasurements(speakerId, { ...chosen, placement: { kind: "list", mics: points.value.map((p) => plain(p.mic)) } });
      }
      // Un angle corrigé après la mesure doit partir avec elle.
      const now = await prepare();
      return now && api.saveCapture(now.id, chosen);
    });
    busy.value = false;
    if (!saved) return false;
    if (files.value) {
      files.value = null;
      points.value = [];
    }
    forget();
    if (mode.value === "points") points.value = [];
    active.value = false;
    void doc.addSet(saved, use);
    return true;
  }

  return {
    active, mode, setMode, open, openFor, close, originId, axisOnly, sheetShape,
    points, point, selected, add, remove, place,
    settings, devices, input, output, simulated, ready, calibration, calibrating, calibrate,
    state, kept, running, busy, trouble, started, remaining, run, stop, restart, resume, discard, setWindow,
    live, take, frequency, band, plan, planned, secondsLeft, files, pickFiles, fields, save,
  };
}
export type Capture = ReturnType<typeof useCapture>;
