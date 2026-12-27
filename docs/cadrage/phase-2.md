# Phase 2 : acoustique de base

## Fait

- **`grappe-acoustics`** : gain, délai, polarité, filtres et passif, ballon complexe interpolé,
  propagation, absorption de l'air, puis somme complexe. Aucune donnée propre à une enceinte.
- **Ballon ramené à sa source** avant interpolation, distance réelle du micro comprise : une
  source décentrée se mesure autour du centre de la caisse.
- **Une donnée inconnue reste inconnue** : hors bande mesurée, direction non relevée, passif
  absent.
- **Avertissements** : point trop près d'une source, relevé hors champ lointain, grille trop
  large, niveau non absolu.
- **[`grappe predict`](../commande-predict.md)** : une scène en JSON, un CSV et un rapport.

## Mesures

Détail par tiers d'octave : [erreurs-phase-2.md](erreurs-phase-2.md).

| Contrôle | Écart |
| --- | --- |
| Monopôle, −6 dB par doublement | sous 0,0001 dB |
| Deux monopôles, creux et sommes | sous 10⁻⁶ Pa pour 0,1 Pa |
| Piston, face à `2·J1(x)/x` | sous 0,1 % du niveau dans l'axe |
| Ligne de 8 monopôles, facteur de réseau | sous 0,002 pour 8 |
| Scène entière tournée et déplacée | sous un millionième |
| Monopôle décalé retrouvé | sous 0,001 dB et 0,01° |
| Fichier `.grain`, scène, CSV, jusqu'à 1 kHz | sous 0,005 dB et 0,05° |
| 12 boîtes × 3 sources × 10 000 points × 1/24 d'octave | 0,13 à 0,26 s sur M4 Max, chargement des ballons non compris |

Le moteur actuel donne les mêmes résultats qu'avant : références identiques.

## Limites mesurées

- **La grille compte plus que le calcul.** Trois voies à 5° : 0,3 dB à 8 kHz, 2,9 dB à 16 kHz. À
  10° : 4 dB à 8 kHz. Le moteur prévient dès 8 et 4 kHz.
- **Une source haute n'a pas un ballon valable partout.** Ruban de 464 mm relevé à 8 m avec une
  grille de 1° : à 10 kHz, 9,5 dB d'erreur à 3 m et 3,6 dB à 50 m. Les plus forts écarts sont hors
  axe. L'avertissement `2D²/λ` arrive tard : à 50 m, l'erreur atteint déjà 0,6 dB vers 4 kHz,
  pour une limite annoncée à 6,4 kHz.
- **La directivité n'est pas transposée en température.** Ballon relevé à 20 °C, salle à 12 °C :
  0,45° et 0,006 dB à 800 Hz sur l'exemple.

## Pas fait

- Effet des voisines, corrections mesurées : phase 5. Le rapport le dit à chaque calcul.
- Découpe d'une source haute en tranches : faite pour les guides décrits par une fiche, pas pour un
  ballon relevé d'un bloc.
- Imports WAV, texte et SOFA, export SOFA ; grille en liste libre de directions.
- Conversion des simulations de guide de la SA303, annoncée pour cette phase : les positions des
  haut-parleurs manquent. `sa303.grain` reste sans acoustique.
- L'application ne calcule plus que sur des ballons depuis décembre 2026 : importés, ou fabriqués
  à partir de la fiche et des relevés (`docs/format-enceinte.md`).
- Aucune comparaison à une mesure réelle : tout est vérifié contre des calculs.
