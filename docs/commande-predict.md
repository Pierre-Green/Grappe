# `grappe predict`

Calcule la pression de plusieurs enceintes en des points, et écrit un CSV.

```bash
cargo run -p grappe-cli --bin grain -- pack docs/grain/exemples/enceinte -o docs/exemples/enceinte.grain
```

```bash
cargo run --release -p grappe-cli --bin grappe -- predict docs/exemples/scene.json -o resultat.csv
```

## La scène

Exemple complet : [scene.json](exemples/scene.json). Repères et signes : [conventions](conventions.md).

| Champ | Sens |
| --- | --- |
| `atmosphere` | Température, humidité, pression. `"absorption": false` retire l'absorption de l'air |
| `frequencies` | Une liste en Hz, ou `per_octave` / `from_hz` / `to_hz` |
| `elements[].grain` | Chemin du `.grain`, depuis le dossier de la scène |
| `elements[].variant` | Obligatoire si l'élément a des variantes |
| `elements[].inputs` | Un réglage par entrée : `voltage_v` (V efficaces), `gain_db`, `delay_s`, `inverted`, `filters` (format Grain) |
| `points` | Les points d'écoute |

Une entrée sans réglage est une erreur. Pour couper une voie, mettre `voltage_v` à 0.

## Le résultat

Une ligne par point et par fréquence : niveau (dB re 20 µPa), phase (degrés), pression complexe
(Pa efficaces) et `far_field`.

- La phase contient le trajet : elle se compare d'une ligne à l'autre à la même fréquence.
- **Cellule vide** : une donnée nécessaire est inconnue. Ce n'est jamais un silence. Un silence
  donne une pression à 0 et un niveau vide.
- `level_db_relative` remplace `level_db_spl` si un ballon n'a pas de niveau absolu : seuls les
  écarts ont alors un sens.
- `far_field` vaut `no` quand le point est trop près d'une source (`2D²/λ`), `unknown` si les
  dimensions de la source sont inconnues.

À côté du CSV, `resultat.report.json` garde l'empreinte des `.grain` et tous les avertissements.
