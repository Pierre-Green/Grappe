// État de la fenêtre, fourni par `SpeakerEditor` à ses panneaux.
import { inject, provide, type InjectionKey } from "vue";
import type { Capture } from "./capture/useCapture";
import type { Acoustics } from "./useAcoustics";
import type { SpeakerDocument } from "./useSpeakerDocument";

export interface EditorContext {
  document: SpeakerDocument;
  acoustics: Acoustics;
  capture: Capture;
}
const key: InjectionKey<EditorContext> = Symbol("speaker-editor");
export const provideSpeakerEditor = (context: EditorContext) => provide(key, context);
export function useSpeakerEditor(): EditorContext {
  const context = inject(key);
  if (!context) throw new Error("useSpeakerEditor hors de SpeakerEditor");
  return context;
}
