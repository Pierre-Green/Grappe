// Où tombe un point sur les surfaces d'écoute, comme `Surface::at` en Rust.
import type { Point3, Surface } from "@/lib/types";

/** Un micro plus loin que cela de la hauteur d'écoute n'est plus sur la surface, m. */
const NEAR_M = 1.5;

/** Hauteur d'une surface à l'aplomb du point, sans la hauteur d'écoute ; `null` : à côté. */
function heightAt(s: Surface, x: number, y: number): number | null {
  const [azimuth, incline] = [(s.azimuthDeg * Math.PI) / 180, (s.inclineDeg * Math.PI) / 180];
  const [dx, dy] = [x - s.x, y - s.y];
  const along = dx * Math.cos(azimuth) + dy * Math.sin(azimuth);
  const across = dy * Math.cos(azimuth) - dx * Math.sin(azimuth);
  const v = along / (s.length * Math.cos(incline));
  const width = s.frontWidth + (s.rearWidth - s.frontWidth) * v;
  if (!(v >= -1e-6 && v <= 1 + 1e-6) || Math.abs(across) > width / 2 + 1e-6) return null;
  return s.z + s.length * v * Math.sin(incline);
}

export interface Footing {
  surface: Surface;
  /** Altitude de la surface à cet endroit, et celle de l'écoute, m. */
  floor: number;
  ear: number;
}
/** La surface du public à cet aplomb dont la hauteur d'écoute est la plus proche. */
export function footingAt(surfaces: Surface[], [x, y, z]: Point3): Footing | null {
  const found = surfaces.flatMap((surface) => {
    const floor = surface.role === "audience" && surface.inclineDeg < 80 ? heightAt(surface, x, y) : null;
    return floor === null ? [] : [{ surface, floor, ear: floor + surface.earHeight }];
  });
  return found.sort((a, b) => Math.abs(a.ear - z) - Math.abs(b.ear - z))[0] ?? null;
}
export const isOn = (footing: Footing | null, z: number): footing is Footing => !!footing && Math.abs(footing.ear - z) <= NEAR_M;
