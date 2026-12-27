#!/usr/bin/env python3
"""Réduit une tête mesurée (SOFA, SADIE II) au fichier que lit `grappe-acoustics`.

    pip install numpy pyfive
    python3 scripts/convertir-hrtf.py D1_48K_24bit_256tap_FIR_SOFA.sofa crates/grappe-acoustics/data/ku100.hrtf

- Une seule oreille, la gauche : la droite est son miroir. Une source au milieu reste au
  milieu, ce que les petites différences entre les deux oreilles du mannequin empêchent.
- Une direction sur cinq en azimut, soit 4,5° : `hrtf.rs` interpole entre elles.
- Chaque réponse est avancée du trajet autour d'une sphère (`head::path`), que `hrtf.rs`
  remet ensuite. Des réponses à peu près alignées s'interpolent sans peigne, et l'écart
  entre la vraie tête et la sphère reste dans la réponse.
- Niveau ramené à 0 dB en champ diffus. Rien d'autre : la source a déjà étendu le grave et
  égalisé le champ diffus.

Format, petit-boutiste : « GRAPHRTF » ; fréquence, échantillons par réponse, nombre
d'anneaux (u32) ; valeur d'une unité, instant de l'arrivée dans une réponse (échantillons),
rayon de la sphère (m) (f32) ; par anneau, du bas vers le haut : élévation (f32, degrés) et
nombre d'azimuts (u32, depuis l'avant et vers la gauche) ; puis les réponses (i16).
"""
import struct
import sys

import numpy as np
import pyfive

STEP = 5  # une direction gardée sur…
BEFORE = 80  # échantillons gardés avant l'arrivée : le grave étendu commence avant elle
LENGTH = 256
RADIUS_M = 0.0875
SPEED = 343.2
UP = 16  # finesse de la recherche du retard
N = 1024


def minimum_phase(h):
    log = np.log(np.maximum(abs(np.fft.fft(h, N)), 1e-6))
    c = np.fft.ifft(log).real
    c[1 : N // 2] *= 2
    c[N // 2 + 1 :] = 0
    return np.exp(np.fft.fft(c))


def delay(h):
    """Retard sur la réponse de même module à phase minimale, en échantillons."""
    cross = np.fft.fft(h, N) * np.conj(minimum_phase(h))
    wide = np.zeros(N * UP, complex)
    wide[: N // 2], wide[-N // 2 :] = cross[: N // 2], cross[N // 2 :]
    return np.fft.ifft(wide).real[: 256 * UP].argmax() / UP


def advance(h, by):
    """Avance de `by` échantillons, fractions comprises."""
    f = np.fft.rfftfreq(N)
    return np.fft.irfft(np.fft.rfft(h, N) * np.exp(2j * np.pi * f * by), N)


def path(cos):
    """Trajet du centre à l'oreille, en rayons : celui de `head::path`."""
    angle = np.arccos(np.clip(cos, -1, 1))
    return np.where(angle < np.pi / 2, -cos, angle - np.pi / 2)


def rings(elevations):
    found = np.array(sorted(set(elevations)))
    edges = np.radians(np.r_[-90, (found[1:] + found[:-1]) / 2, 90])
    return found, np.sin(edges[1:]) - np.sin(edges[:-1])


def main(source, target):
    sofa = pyfive.File(source)
    ears, positions = sofa["Data.IR"][()], sofa["SourcePosition"][()]
    rate = int(np.ravel(sofa["Data.SamplingRate"][()])[0])
    elevations = np.round(positions[:, 1], 2)
    found, areas = rings(elevations)

    kept, energy = [], 0.0
    for elevation, area in zip(found, areas):
        ring = np.flatnonzero(elevations == elevation)
        ring = ring[np.argsort(np.round(positions[ring, 0] % 360, 2))]
        left = ears[ring, 0]
        energy += area / 2 * (abs(np.fft.rfft(left, N)) ** 2).mean(axis=0)
        cos = np.cos(np.radians(elevation)) * np.sin(np.radians(positions[ring, 0]))
        kept.append((elevation, left[::STEP], path(cos)[::STEP] * RADIUS_M / SPEED * rate))

    f = np.fft.rfftfreq(N, 1 / rate)
    audible = (f > 100) & (f < 16000)
    gain = 1 / np.sqrt(np.exp(np.log(energy[audible]).mean()))
    front = delay(next(left[0] for e, left, _ in kept if e == 0))
    out = [(e, [advance(h, front + d - BEFORE)[:LENGTH] * gain for h, d in zip(left, delays)]) for e, left, delays in kept]
    unit = max(abs(h).max() for _, ring in out for h in ring) / 32767
    with open(target, "wb") as file:
        file.write(b"GRAPHRTF" + struct.pack("<IIIfff", rate, LENGTH, len(out), unit, BEFORE, RADIUS_M))
        for elevation, ring in out:
            file.write(struct.pack("<fI", elevation, len(ring)))
        for _, ring in out:
            for h in ring:
                file.write(np.round(h / unit).astype("<i2").tobytes())
    print(f"{sum(len(r) for _, r in out)} directions, {rate} Hz, gain {20 * np.log10(gain):+.1f} dB")


if __name__ == "__main__":
    main(*sys.argv[1:])
