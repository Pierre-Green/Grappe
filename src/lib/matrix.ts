// Matriçage : les canaux du programme que reçoit une source. Un canal absent n'arrive
// pas (−∞ dB). Rien ici ne suppose deux canaux : la liste suivra celle de Rust.

import type { Channel, Matrix } from "@/lib/types";

export const CHANNELS: Channel[] = ["L", "R"];

export const mono = (): Matrix => CHANNELS.map((channel) => ({ channel, gainDb: -6 }));
export const only = (channel: Channel): Matrix => [{ channel, gainDb: 0 }];

/** Le canal que la source joue presque seul, 6 dB au-dessus des autres ; `null` : un mélange.
 *  Même règle que `Matrix::side`. */
export function sideOf(matrix: Matrix): Channel | null {
  const [first, second] = [...matrix].sort((a, b) => b.gainDb - a.gainDb);
  return first && (!second || first.gainDb - second.gainDb >= 20 * Math.log10(2)) ? first.channel : null;
}

/** Le même mélange, quel que soit l'ordre des canaux. */
export const sameMatrix = (a: Matrix, b: Matrix) =>
  CHANNELS.every((c) => a.find((f) => f.channel === c)?.gainDb === b.find((f) => f.channel === c)?.gainDb);

/** `null` : −∞ dB, le canal n'arrive plus. */
export function setFeed(matrix: Matrix, channel: Channel, gainDb: number | null): Matrix {
  const others = matrix.filter((f) => f.channel !== channel);
  return gainDb === null ? others : [...others, { channel, gainDb }];
}
