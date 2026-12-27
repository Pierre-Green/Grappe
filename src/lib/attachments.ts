// Ce qui se monte sur quoi. Une paire déclarée l'emporte ; à défaut, les attaches
// décident. La même règle que `grappe-rigging`, qui a le dernier mot.

import type { Attachments, BumperModel, Compartment, SpeakerModel } from "@/lib/types";

const fits = (upper: Attachments | undefined, lower: Attachments | undefined, compartment: Compartment) =>
  !!upper?.bottom && upper.bottom === lower?.top && upper[compartment] && lower[compartment];

/** `lower` se monte-t-elle directement sous `upper` ? */
export function acceptsBelow(upper: SpeakerModel, lower: SpeakerModel, compartment: Compartment): boolean {
  const pair = upper.compatibleBelow.find((c) => c.speakerModelId === lower.id);
  return pair ? pair[compartment] : fits(upper.attachments, lower.attachments, compartment);
}

/** Le bumper se pose au-dessus de l'enceinte en vol, en dessous en stack. */
export function bumperAccepts(bumper: BumperModel, speaker: SpeakerModel, compartment: Compartment): boolean {
  const pair = bumper.compatibleSpeakers.find((c) => c.speakerModelId === speaker.id);
  if (pair) return pair[compartment];
  return compartment === "flown"
    ? fits(bumper.attachments, speaker.attachments, compartment)
    : fits(speaker.attachments, bumper.attachments, compartment);
}
