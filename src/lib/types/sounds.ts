/** Un morceau à écouter dans la salle. */
export interface Sound {
  /** Empreinte de son fichier. */
  id: string;
  name: string;
  format: string;
  durationS: number;
  channels: number;
  sampleRateHz: number;
  sizeBytes: number;
}

export interface SoundImport {
  sounds: Sound[];
  /** Pourquoi les autres fichiers n'ont pas pu entrer. */
  problems: string[];
}

/** Ce sur quoi on écoute. `sphere` : au casque aussi, à travers la tête simplifiée d'avant. */
export type ListeningOutput = "headphones" | "sphere" | "speakers";

/** Réglages du lecteur. */
export interface PlayerMix {
  playing: boolean;
  /** Le morceau tel quel, sans la salle. */
  original: boolean;
  /** Compense le niveau de la place : il ne reste que le timbre. */
  leveled: boolean;
  volumeDb: number;
}

/** Envoyé par Rust à chaque changement. */
export interface PlayerStatus {
  player: number;
  /** Le limiteur a baissé le son il y a peu. */
  limited: boolean;
  /** La sortie son est perdue. */
  error: string | null;
}
