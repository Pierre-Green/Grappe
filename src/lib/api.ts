// Fine wrapper autour des commandes Tauri : aucun calcul ici, uniquement du
// transport JSON vers les crates de calcul (brief §1).

import { invoke } from "@tauri-apps/api/core";
import type {
  AggregateReport,
  AnsysLoadCase,
  BandSelection,
  BuiltinIds,
  BumperBarModel,
  BumperModel,
  CabinetModel,
  Cluster,
  ClusterResult,
  Point3,
  Release,
  PointResponse,
  TargetGroup,
  Material,
  Matter,
  Wall,
  AutofilterResult,
  FilterSet,
  MeshPlacement,
  Arrangement,
  AudioDevice,
  CapturePlan,
  CaptureRun,
  CaptureState,
  CaptureSummary,
  CaptureTake,
  MicAngles,
  NewCapture,
  NewSetFields,
  Wiring,
  Directivity,
  ImportPreview,
  Levels,
  AxisCurve, MeasuredResponse,
  MeasurementSet,
  MicPlacement,
  NewMeasurementSet,
  Symmetry,
  BalloonFile,
  GllContent,
  GllExisting,
  GllWanted,
  OnlineBrand,
  ReceivedGrain,
  SpeakerData,
  SpeakerView,
  GainProposal,
  PredictionResult,
  WavesView,
  Settings,
  SpeakerSheet,
  BumperFit,
  Unreadable,
  BumperSheet,
  BarSheet,
  PartKind,
  SpeakerModel,
  WstInputs,
  WstReport,
  Difference,
  Equipment,
  EquippedScene,
  ExampleProject,
  MovedDrafts,
  ProjectList,
  IncomingPart,
  NewBar,
  NewBumper,
  NewSpeaker,
  PartChoice,
  PartKey,
  ListeningOutput,
  PlayerMix,
  Sound,
  SoundImport,
} from "./types";

export const api = {
  // Catalogue livré avec le logiciel : ces éléments ne sont ni modifiables ni
  // supprimables depuis l'application, seule une mise à jour les fait bouger.
  getBuiltinIds: () => invoke<BuiltinIds>("get_builtin_ids"),

  listSpeakerModels: () => invoke<SpeakerModel[]>("list_speaker_models"),
  saveSpeakerModel: (speaker: SpeakerModel) => invoke<void>("save_speaker_model", { speaker }),
  deleteSpeakerModel: (id: string) => invoke<void>("delete_speaker_model", { id }),
  listBumperModels: () => invoke<BumperModel[]>("list_bumper_models"),
  saveBumperModel: (bumper: BumperModel) => invoke<void>("save_bumper_model", { bumper }),
  deleteBumperModel: (id: string) => invoke<void>("delete_bumper_model", { id }),
  listBumperBarModels: () => invoke<BumperBarModel[]>("list_bumper_bar_models"),
  saveBumperBarModel: (bar: BumperBarModel) => invoke<void>("save_bumper_bar_model", { bar }),
  deleteBumperBarModel: (id: string) => invoke<void>("delete_bumper_bar_model", { id }),
  /** La copie appartient à l'utilisateur, dossier de mesures compris. */
  duplicatePart: (kind: PartKind, id: string, copyId: string) => invoke<void>("duplicate_part", { kind, id, copyId }),

  // Une pièce créée de zéro se monte tout de suite ; ses cotes restent à relire.
  createSpeaker: (speaker: NewSpeaker) => invoke<void>("create_speaker", { speaker }),
  createBumper: (bumper: NewBumper, on: string) => invoke<void>("create_bumper", { bumper, on }),
  createBumperBar: (bar: NewBar, on: string) => invoke<void>("create_bumper_bar", { bar, on }),
  // Fichiers de pièces. Les deux choix passent par la boîte du système ; `null` si annulé.
  sendParts: (keys: PartKey[], name: string) => invoke<string | null>("send_parts", { keys, name }),
  pickParts: () => invoke<string | null>("pick_parts"),
  /** Fichier double-cliqué dans le système, donné une seule fois. */
  takeAskedParts: () => invoke<string | null>("take_asked_parts"),
  previewParts: (path: string) => invoke<IncomingPart[]>("preview_parts", { path }),
  importParts: (path: string, choices: PartChoice[]) => invoke<void>("import_parts", { path, choices }),

  /** La bibliothèque dans sa fenêtre. */
  /** `null` : à jour. */
  checkUpdate: () => invoke<Release | null>("check_update"),
  downloadUpdate: () => invoke<void>("download_update"),
  /** Ferme les autres fenêtres, installe et relance. */
  installUpdate: () => invoke<void>("install_update"),
  openLibrary: (part: "parts" | "online" | "targets" | "materials" | "sounds") => invoke<void>("open_library", { part }),
  // Éditeurs, chacun dans sa fenêtre, et ce que donne la pièce telle qu'éditée.
  openEditor: (kind: PartKind, id: string) => invoke<void>("open_editor", { kind, id }),
  /** Quels bumpers se goupillent vraiment sur cette enceinte. */
  checkBumpers: (speaker: SpeakerModel, bumpers: BumperModel[]) => invoke<BumperFit[]>("check_bumpers", { speaker, bumpers }),
  describeSpeakerSheet: (speaker: SpeakerModel) => invoke<SpeakerSheet>("describe_speaker_sheet", { speaker }),
  /** Remet les trous de la barre arrière en face de ceux du caisson. */
  refitRearBar: (speaker: SpeakerModel) => invoke<SpeakerModel>("refit_rear_bar", { speaker }),
  describeBumper: (bumper: BumperModel) => invoke<BumperSheet>("describe_bumper", { bumper }),
  describeBumperBar: (bar: BumperBarModel) => invoke<BarSheet>("describe_bumper_bar", { bar }),

  getSettings: () => invoke<Settings>("get_settings"),
  saveSettings: (settings: Settings) => invoke<void>("save_settings", { settings }),

  // Prend la grappe elle-même (pas seulement son id) : sert de prévisualisation
  // live pendant l'édition, avant tout enregistrement.
  // `equipment` : les pièces du projet ; celles qui y manquent, ou toutes hors d'un
  // projet, viennent de la bibliothèque.
  computeClusterResult: (cluster: Cluster, equipment: Equipment | null) =>
    invoke<ClusterResult>("compute_cluster_result", { cluster, equipment }),

  computeAggregateReport: (clusters: Cluster[], equipment: Equipment | null) =>
    invoke<AggregateReport>("compute_aggregate_report", { clusters, equipment }),

  // Export d'audit, écrit via la boîte de dialogue système.
  exportClustersForAudit: (clusters: Cluster[], equipment: Equipment | null, suggestedFileName: string) =>
    invoke<string | null>("export_clusters_for_audit", {
      clusters,
      equipment,
      generatedAt: new Date().toISOString(),
      suggestedFileName,
    }),

  // Données Ansys de la popup Bumper : le cas de charge de la grappe telle
  // qu'éditée, dans le repère CAO du bumper.
  computeAnsysExport: (cluster: Cluster, equipment: Equipment | null) =>
    invoke<AnsysLoadCase>("compute_ansys_export", { cluster, equipment }),

  // Même cas, écrit en JSON via la boîte de dialogue. `null` si annulé.
  exportAnsysJson: (cluster: Cluster, equipment: Equipment | null, suggestedFileName: string) =>
    invoke<string | null>("export_ansys_json", { cluster, equipment, suggestedFileName }),

  // Efforts sur le cadre de chaque boîte de la grappe, écrits en JSON via la
  // boîte de dialogue. `null` si annulé.
  exportFrameJson: (cluster: Cluster, equipment: Equipment | null, suggestedFileName: string) =>
    invoke<string | null>("export_frame_json", { cluster, equipment, suggestedFileName }),

  // Critères WST : `speakerModelId` renseigné → le pas entre centres
  // acoustiques est dérivé de la géométrie réelle, angle par angle.
  computeWstReport: (inputs: WstInputs, speakerModelId: string | null) =>
    invoke<WstReport>("compute_wst_report", { inputs, speakerModelId }),

  listCabinets: () => invoke<CabinetModel[]>("list_cabinets"),
  saveCabinet: (cabinet: CabinetModel) => invoke<void>("save_cabinet", { cabinet }),
  deleteCabinet: (id: string) => invoke<void>("delete_cabinet", { id }),

  /** Fichiers du dossier de données que le logiciel ne sait pas lire. */
  listUnreadable: () => invoke<Unreadable[]>("list_unreadable"),

  // Fichiers projet. Les deux choix passent par la boîte du système ; `null` si annulé.
  updateProjectMenu: (list: ProjectList) => invoke<void>("update_project_menu", { list }),
  /** Fichier double-cliqué dans le système, donné une seule fois. */
  takeAskedFile: () => invoke<string | null>("take_asked_file"),
  pickProject: () => invoke<string | null>("pick_project"),
  pickProjectDestination: (name: string) => invoke<string | null>("pick_project_destination", { name }),
  saveProjectFile: (path: string, scene: EquippedScene) => invoke<void>("save_project_file", { path, scene }),
  /** Donne un fichier aux projets que l'application gardait sans. */
  moveDrafts: () => invoke<MovedDrafts>("move_drafts"),
  openProjectFile: (path: string) => invoke<EquippedScene>("open_project_file", { path }),

  // Projets d'exemple, en ligne. Le téléchargement dit où il en est par `example-progress`.
  listExamples: () => invoke<ExampleProject[]>("list_examples"),
  downloadExample: (id: string) => invoke<void>("download_example", { id }),
  /** Écrit l'exemple téléchargé. */
  saveExample: (path: string) => invoke<void>("save_example", { path }),

  // Matériel d'un projet. `extra` : celui d'un autre projet, pris avant la bibliothèque.
  equipProject: (scene: EquippedScene, extra: Equipment | null) => invoke<Equipment>("equip_project", { scene, extra }),
  compareEquipment: (equipment: Equipment) => invoke<Difference[]>("compare_equipment", { equipment }),
  updateEquipment: (equipment: Equipment, ids: string[]) => invoke<Equipment>("update_equipment", { equipment, ids }),
  /** Rend l'empreinte du fichier. */
  pickScenery: () => invoke<string[]>("pick_scenery"),
  readScenery: (path: string) => invoke<ArrayBuffer>("read_scenery", { path }),
  storeProjectFile: (bytes: Uint8Array) => invoke<string>("store_project_file", bytes),
  readProjectFile: (hash: string) => invoke<ArrayBuffer>("read_project_file", { hash }),

  listTargets: () => invoke<TargetGroup[]>("list_targets"),
  saveTarget: (target: TargetGroup) => invoke<void>("save_target", { target }),
  deleteTarget: (id: string) => invoke<void>("delete_target", { id }),
  listMaterials: () => invoke<Material[]>("list_materials"),
  saveMaterial: (material: Material) => invoke<void>("save_material", { material }),
  deleteMaterial: (id: string) => invoke<void>("delete_material", { id }),
  materialWall: (matter: Matter, thicknessMm: number) => invoke<Wall>("material_wall", { matter, thicknessMm }),

  // Morceaux à écouter. Le choix des fichiers passe par la boîte du système.
  listSounds: () => invoke<Sound[]>("list_sounds"),
  saveSound: (sound: Sound) => invoke<void>("save_sound", { sound }),
  deleteSound: (id: string) => invoke<void>("delete_sound", { id }),
  importSounds: () => invoke<SoundImport>("import_sounds"),

  // Le lecteur : tout le son se calcule et se joue dans Rust. Un ordre pour un lecteur
  // fermé ou remplacé est ignoré.
  openPlayer: () => invoke<number>("open_player"),
  closePlayer: (player: number) => invoke<void>("close_player", { player }),
  setPlayerMix: (player: number, mix: PlayerMix) => invoke<void>("set_player_mix", { player, mix }),
  /** Reprend le morceau à cet instant, s. */
  seekPlayer: (player: number, seconds: number) => invoke<void>("seek_player", { player, seconds }),
  getPlayerPosition: (player: number) => invoke<number | null>("get_player_position", { player }),
  setPlayerSound: (player: number, id: string | null) => invoke<void>("set_player_sound", { player, id }),
  /** Rend le niveau de la place par rapport à la moyenne du public, dB. */
  setPlayerPlace: (player: number, scene: EquippedScene, point: Point3 | null, output: ListeningOutput, filters: FilterSet | null) =>
    invoke<number | null>("set_player_place", { player, scene, point, output, filters }),

  // Prédiction acoustique 3D de la scène telle qu'éditée. `sliceArrayId` : la
  // grappe dans l'axe de laquelle calculer une coupe verticale.
  computePrediction: (
    scene: EquippedScene,
    band: BandSelection,
    spacingM: number,
    sliceArrayId: string | null,
    filters: FilterSet | null,
    waves: number | null,
  ) => invoke<PredictionResult>("compute_prediction", { scene, band, spacingM, sliceArrayId, filters, waves }),

  computePointResponse: (scene: EquippedScene, point: Point3, surfaceId: string | null, filters: FilterSet | null, waves: number | null) =>
    invoke<PointResponse>("compute_point_response", { scene, point, surfaceId, filters, waves }),

  // Le grave de la même scène, calculé comme une onde : quelques secondes. Un nouvel appel
  // arrête le précédent, qui rend alors `null`.
  computeWaves: (scene: EquippedScene, sliceArrayId: string | null, filters: FilterSet | null) =>
    invoke<WavesView | null>("compute_waves", { scene, sliceArrayId, filters }),
  cancelWaves: () => invoke<void>("cancel_waves"),

  // Un FIR par boîte, sous les plafonds des surfaces.
  computeAutofilter: (scene: EquippedScene) => invoke<AutofilterResult>("compute_autofilter", { scene }),
  computeGainProposals: (scene: EquippedScene) => invoke<GainProposal[]>("compute_gain_proposals", { scene }),
  exportFilters: (scene: EquippedScene, filters: FilterSet) =>
    invoke<string | null>("export_filters", { scene, filters }),

  // Éditeur d'enceinte.
  loadSpeakerData: (speakerId: string) => invoke<SpeakerData>("load_speaker_data", { speakerId }),
  saveSpeakerData: (data: SpeakerData) => invoke<void>("save_speaker_data", { data }),
  /** La fiche telle qu'éditée : l'une ou l'autre. */
  describeSpeaker: (data: SpeakerData, speaker: SpeakerModel | null, cabinet: CabinetModel | null) =>
    invoke<SpeakerView>("describe_speaker", { data, speaker, cabinet }),
  // Les choix de fichier passent par la boîte du système ; vide ou `null` si annulé.
  importSpeakerMesh: (speakerId: string) => invoke<string | null>("import_speaker_mesh", { speakerId }),
  importSpeakerBalloons: (speakerId: string) => invoke<BalloonFile | null>("import_speaker_balloons", { speakerId }),
  /** Choisir un GLL, puis dire quoi en prendre. `ticket` désigne le fichier ouvert. */
  pickGll: () => invoke<string | null>("pick_gll"),
  openGll: (path: string) => invoke<GllContent>("open_gll", { path }),
  /** Les GLL des constructeurs, en ligne. `refresh` : relire la liste. */
  listOnline: (refresh: boolean) => invoke<OnlineBrand[]>("list_online", { refresh }),
  openOnlineGll: (brand: string, file: string) => invoke<GllContent>("open_online_gll", { brand, file }),
  openOnlineGrain: (brand: string, file: string) => invoke<ReceivedGrain>("open_online_grain", { brand, file }),
  closeGll: (ticket: number) => invoke<void>("close_gll", { ticket }),
  /** Ce que la bibliothèque a déjà sous le nom de ces caisses et de ces cadres, dans le même ordre. */
  findGllExisting: (ticket: number, boxes: number[], frames: number[]) =>
    invoke<{ boxes: (GllExisting | null)[]; frames: (GllExisting | null)[] }>("find_gll_existing", { ticket, boxes, frames }),
  importGllCabinets: (ticket: number, wanted: GllWanted[], frames: GllWanted[]) => invoke<void>("import_gll_cabinets", { ticket, wanted, frames }),
  importGllBalloons: (ticket: number, index: number, speakerId: string, depthMm: number, withModel: boolean) =>
    invoke<{ balloons: BalloonFile; mesh: MeshPlacement | null }>("import_gll_balloons", { ticket, index, speakerId, depthMm, withModel }),
  makeSpeakerBalloon: (data: SpeakerData, speaker: SpeakerModel | null, cabinet: CabinetModel | null) =>
    invoke<BalloonFile>("make_speaker_balloon", { data, speaker, cabinet }),
  /** Le ballon que lit la prédiction, vu à cette distance. */
  computeSpeakerRadiation: async (
    data: SpeakerData, speaker: SpeakerModel | null, cabinet: CabinetModel | null, distanceM: number, perOctave: number,
  ): Promise<[Directivity, Levels]> => {
    const args = { data, speaker, cabinet, distanceM, perOctave };
    const buffer = await invoke<ArrayBuffer>("compute_speaker_radiation", args);
    const end = 4 + new Uint32Array(buffer, 0, 1)[0];
    return [JSON.parse(new TextDecoder().decode(new Uint8Array(buffer, 4, end - 4))), decodeLevels(buffer.slice(end))];
  },
  /** Les autres enceintes qui ont un modèle 3D : identifiant et nom. */
  listSpeakerMeshes: (speakerId: string) => invoke<[string, string][]>("list_speaker_meshes", { speakerId }),
  copySpeakerMesh: (speakerId: string, from: string) => invoke<MeshPlacement>("copy_speaker_mesh", { speakerId, from }),
  readSpeakerMesh: (speakerId: string, file: string) => invoke<ArrayBuffer>("read_speaker_mesh", { speakerId, file }),
  pickMeasurements: (speakerId: string, folder: boolean) =>
    invoke<ImportPreview | null>("pick_measurements", { speakerId, folder }),
  arrangeMeasurements: (speakerId: string, placement: MicPlacement) =>
    invoke<Arrangement>("arrange_measurements", { speakerId, placement }),
  cancelMeasurements: (speakerId: string) => invoke<void>("cancel_measurements", { speakerId }),
  importMeasurements: (speakerId: string, set: NewMeasurementSet) =>
    invoke<MeasurementSet>("import_measurements", { speakerId, set }),
  computeDirectivity: (speakerId: string, setId: string, symmetry: Symmetry, perOctave: number) =>
    invoke<Directivity>("compute_directivity", { speakerId, setId, symmetry, perOctave }),
  readLevels: async (speakerId: string, setId: string, perOctave: number) =>
    decodeLevels(await invoke<ArrayBuffer>("read_levels", { speakerId, setId, perOctave })),
  readAxis: (speakerId: string, setId: string) => invoke<AxisCurve | null>("read_axis", { speakerId, setId }),
  readResponse: (speakerId: string, setId: string, position: number, removeDelay: boolean) =>
    invoke<MeasuredResponse | null>("read_response", { speakerId, setId, position, removeDelay }),

  // Assistant de mesure. Une seule prise ouverte à la fois ; la série avance seule
  // et prévient par l'événement « capture ».
  listAudioDevices: () => invoke<AudioDevice[]>("list_audio_devices"),
  /** dB SPL qu'aurait un signal pleine échelle, un calibreur posé sur le micro. */
  calibrateMicrophone: (wiring: Wiring, sampleRateHz: number) =>
    invoke<number>("calibrate_microphone", { wiring, sampleRateHz }),
  planCapture: (plan: CapturePlan) => invoke<{ positions: MicAngles[]; travelS: number }>("plan_capture", { plan }),
  prepareCapture: (speakerId: string, capture: NewCapture) =>
    invoke<CaptureState>("prepare_capture", { speakerId, capture }),
  listCaptures: (speakerId: string) => invoke<CaptureSummary[]>("list_captures", { speakerId }),
  openCapture: (speakerId: string, id: string, windowS: number) =>
    invoke<CaptureState>("open_capture", { speakerId, id, windowS }),
  deleteCapture: (speakerId: string, id: string) => invoke<void>("delete_capture", { speakerId, id }),
  runCapture: (run: CaptureRun) => invoke<void>("run_capture", { run }),
  stopCapture: () => invoke<void>("stop_capture"),
  setCaptureWindow: (id: string, windowS: number) => invoke<CaptureState>("set_capture_window", { id, windowS }),
  computeCaptureDirectivity: (id: string, symmetry: Symmetry, perOctave: number) =>
    invoke<Directivity>("compute_capture_directivity", { id, symmetry, perOctave }),
  readCaptureLevels: async (id: string, perOctave: number) =>
    decodeLevels(await invoke<ArrayBuffer>("read_capture_levels", { id, perOctave })),
  readCaptureTake: (id: string, position: number) => invoke<CaptureTake | null>("read_capture_take", { id, position }),
  saveCapture: (id: string, set: NewSetFields) => invoke<MeasurementSet>("save_capture", { id, set }),
};

/** Nombre de bandes, leurs fréquences, puis les niveaux ; petit-boutiste, comme
 * toutes les machines où tourne l'application. */
function decodeLevels(buffer: ArrayBuffer): Levels {
  const bands = new Uint32Array(buffer, 0, 1)[0];
  const db = new Float32Array(buffer, 4 + 4 * bands);
  return { frequenciesHz: new Float32Array(buffer, 4, bands), positions: db.length / bands, db };
}
