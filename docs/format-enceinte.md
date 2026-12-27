# Dossier d'enceinte, format 1

Tout ce qui décrit le rayonnement et la forme d'une enceinte, dans des fichiers
ouverts : du JSON, un modèle 3D dans un format courant et un binaire simple pour
les mesures. Le format est encore
jeune ; `formatVersion` changera s'il cesse d'être compatible, et une version
inconnue est refusée plutôt que mal lue.

```
speaker-data/<identifiant de la fiche>/
  speaker.json          origines, liste des mesures, pose du modèle 3D
  model-<date>.stl      modèle 3D : STL, 3MF ou GLB
  balloons-<date>.grain ballons complexes, au format Grain 0.1, gardés tels quels
  measurements/<id>.set un relevé : une voie, des milliers de positions
  captures/<id>/        une prise de l'assistant de mesure, brute
```

La masse, les cotes et le perçage restent dans la fiche de l'enceinte
(`speakers/` ou `cabinets/`), que lit le calcul des charges.

## Repère

x vers l'avant, y vers la gauche, z vers le haut, origine au centre de la caisse.
Les longueurs sont en mm, les distances de mesure en m, les angles en degrés.
L'azimut est positif vers la gauche, l'élévation vers le haut.

L'application place un micro par deux angles, vus de l'origine : horizontal, positif
à gauche, 180 derrière ; vertical, positif en haut.

Les fichiers gardent un autre couple, celui d'un ballon : l'angle hors axe
(`plateau`, 0 dans l'axe, 180 derrière) et la rotation autour de l'axe (`roll`, 0 à
gauche, 90 au-dessus, 180 à droite, 270 en dessous). C'est la même direction :

```
cos(hors axe) = cos(vertical) · cos(horizontal)
rotation      = atan2(sin(vertical), cos(vertical) · sin(horizontal))
```

## speaker.json

| Champ | Sens |
| --- | --- |
| `formatVersion` | 1 |
| `speakerId` | Fiche décrite |
| `mesh` | `file`, `unitMm` (taille d'une unité du fichier), `rotationDeg` (autour de x, y, z), `offsetMm` ; ou `null` |
| `origins[]` | `id`, `name`, `positionMm`, `azimuthDeg`, `elevationDeg` : un point et l'axe qui en part |
| `measurements[]` | voir ci-dessous |
| `balloons` | Absent sans ballons. `file`, `source` (nom d'origine), `variant` (version qui joue, ou `null`), `variants`, `bandHz`, `synthetic`, `madeFrom` (empreinte de la fiche et des relevés dont l'application l'a tiré ; absent s'il est importé) |

Un relevé :

| Champ | Sens |
| --- | --- |
| `id` | Nom de son fichier dans `measurements/` |
| `originId` | Origine d'où comptent la distance et les angles |
| `way` | Ce qui jouait : « Complet », « Aigu », « Grave »… |
| `symmetry` | `none`, `leftRight`, `topBottom` ou `quarter` : ce qu'on a le droit de recopier là où rien n'est mesuré |
| `level` | `{"kind": "spl", "inputVolts": 2.83}` : dB SPL au micro, pour cette tension efficace. `{"kind": "relative"}` : seuls les écarts comptent |
| `predictionHz` | `[de, à]`, Hz : là où la prédiction s'en sert ; `null` : seulement consulté |
| `farField` | `true` pour des polaires ramenées à l'infini, comme en sort une simulation : la distance des micros est ignorée |
| `axis` | Présent si le ballon fabriqué reprend sa réponse dans l'axe : `frequenciesHz`, `levelsDb`, `phasesDeg` (trajet retiré, ou `null`), `distanceM`. Recopiée du `.set`, parce qu'un projet n'embarque pas les courbes complètes |
| `simulated` | `true` s'il vient de l'enceinte simulée de l'assistant ; absent sinon |
| `name`, `source` | Nom affiché, fichier ou dossier d'origine |
| `positions`, `bandHz`, `hasPhase` | Résumé du fichier |

La symétrie est ici et non dans le relevé : la corriger ne touche pas aux mesures.
Une enceinte sans symétrie demande une rotation sur 360°.

## measurements/<id>.set

Une fois écrit, un relevé ne change plus.

```
0    « SPKSET01 »
8    u32 petit-boutiste : longueur de l'en-tête
12   en-tête JSON, complété par des espaces
     blocs de f32 petit-boutistes, alignés sur 64 octets
```

L'en-tête donne `hasPhase`, `bandsPerOctave` (24), et pour chaque bloc son
`offset` en octets depuis la fin de l'en-tête et sa `shape` :

| Bloc | Forme | Contenu |
| --- | --- | --- |
| `frequencies` | [F] | Hz, croissantes |
| `positions` | [N, 3] | angle hors axe, rotation (degrés), distance (m) |
| `bandFrequencies` | [B] | centres des bandes au 1/24 d'octave, Hz |
| `bandLevels` | [B, N] | dB, en énergie dans la bande |
| `bandPhases` | [B, N] | degrés, trajet retiré, NaN au-dessus de 2,5 kHz. Seulement dans la version réduite d'un relevé de la voie « Grave » |
| `spectrum` | [N, F, 2] | parties réelle et imaginaire ; 0 dB vaut 1. Phase mesurée, trajet compris. Absent des relevés réduits qu'un projet embarque |

Une position prévue mais pas mesurée vaut NaN.

`spectrum` est rangé par position : lire une courbe est une seule lecture, et un
banc peut écrire chaque position à sa place. `bandLevels` est rangé par fréquence :
c'est lui qui sert à dessiner, regroupé à la volée en 1/12, 1/6 ou 1/3 d'octave.

Ordres de grandeur, avec 4 096 fréquences (`cargo run --release -p grappe-loudspeaker
--example set_speed` les remesure) :

| | Positions | Fichier | Niveaux en mémoire |
| --- | --- | --- | --- |
| Quart de sphère, pas de 2° | 4 186 | 142 Mo | 5 Mo |
| Sphère complète, pas de 2° | 16 380 | 556 Mo | 19 Mo |

Lecture en Python :

```python
import json, numpy as np
raw = np.memmap("releve.set", mode="r")
size = int.from_bytes(raw[8:12].tobytes(), "little")
head = json.loads(raw[12:12 + size].tobytes())
def block(name):
    b = head[name]
    start = 12 + size + b["offset"]
    return raw[start:start + 4 * int(np.prod(b["shape"]))].view("<f4").reshape(b["shape"])
```

## captures/<id>/

Ce que l'assistant a enregistré, avant tout choix de fenêtre :

- `capture.json` : le sweep, l'échantillonnage et la liste des positions.
- `impulses.f32` : une réponse impulsionnelle par position, chacune à sa place.

Chaque position est écrite dès qu'elle est prise : une série interrompue se reprend,
et la fenêtre peut changer après coup. Enregistrer une prise écrit un `.set` et la
laisse là ; on peut la supprimer sans toucher au relevé. Un projet ne l'embarque pas.

## Ce qu'en fait la prédiction

Le modèle de la bouche reste la base, parce qu'il est juste à toute distance. Un
relevé le corrige dans les directions mesurées : la correction est l'écart, au tiers
d'octave et ramené à l'axe, entre le relevé et le modèle à la place du micro.

- Rotation tous les 45° ou moins, symétrie comprise : le relevé est lu comme un ballon.
- Sinon, comme des coupes : rotation 0 ou 180 pour l'horizontale, 90 ou 270 pour la
  verticale. Le reste est ignoré, y compris l'intérieur d'une grille régulière en
  horizontal et vertical.
- Entre deux positions, une correction ne va pas plus loin qu'un demi-lobe, ni que 15°.
- Sous −25 dB, relevé et modèle sont tenus pour égaux : le fond d'un creux n'est que du bruit.
  Ces 25 dB se comptent sous la perte de la fiche dans la même direction. L'arrière d'une
  enceinte, loin sous l'axe mais sans creux, reste donc corrigé.
- Si deux relevés couvrent la même fréquence, un ballon l'emporte, puis le premier de
  la liste.
- En dB SPL, il faut une position dans l'axe.

## Les ballons complexes

Un fichier au [format Grain 0.1](grain/spec-0.1.md) porte, pour chaque source de l'enceinte,
un ballon avec sa phase. Il s'ajoute dans l'onglet Acoustique de l'éditeur, « Fabriquer un ballon… », « Fichier .grain ». Là où il
est mesuré, il remplace le modèle de la bouche et les relevés.

- Son repère est celui de la caisse, origine au centre.
- Les sources s'additionnent avec leur phase, puis le tout est ramené à plat dans l'axe,
  fréquence par fréquence : le réglage du processeur n'est pas connu. La sensibilité du
  fichier ne sert donc pas.
- Plusieurs entrées jouent à la même tension, sans filtre entre elles.
- Hors de la bande, ou dans une direction non mesurée, le ballon fabriqué (ci-dessous) reprend.
- Un ballon n'est juste que loin de l'enceinte. Trop près, l'application le signale parmi
  ses hypothèses ; dans l'aigu, le modèle de la bouche y est meilleur.

### Fabriqués par l'application

La prédiction ne lit que des ballons. Une enceinte qui n'en a pas en reçoit un, tiré de sa
fiche et de ses relevés : au lancement pour la bibliothèque et les brouillons, à l'ouverture
pour un projet. Un ballon importé passe devant ; celui-ci le complète là où il ne dit rien.

L'onglet Acoustique dessine ce mélange tel que la prédiction le lit, sur une sphère de 3 m, de
10 m ou très lointaine autour du centre de la face avant : niveaux ramenés à 1 m, sans
l'absorption de l'air. Les bandes à plus de 48 dB sous la plus forte ne sont pas montrées.

Le dessin d'un guide part de son front, pas d'un point : chaque direction est attachée à
l'endroit du front d'où elle sort d'aplomb, sinon au bout le plus proche. Un front plan donne
une paroi droite, haute comme la sortie du guide. Seule la longueur du trait dit le niveau. Sous
le raccord avec les haut-parleurs de grave, la hauteur s'efface et le dessin repart du centre.

- **Forme** : omnidirectionnelle, ouvertures de la fiche, ou guide. Les coupes ou la sphère
  relevées la corrigent en niveau, sans leur phase.
- **Grave d'une enceinte à guide** : supposé omnidirectionnel, au centre de la face avant. Un
  relevé dont la voie est « Grave » (tous les haut-parleurs de grave ensemble, sans le guide) le
  remplace, niveau **et phase** : deux haut-parleurs dont un filtre passif coupe l'un, des
  évents, tout y est. L'origine du relevé peut être ailleurs que sur la face avant. Un relevé
  « Complet » ne sert alors qu'au-dessus de deux fois le raccord. Hors de sa bande, la fréquence
  la plus proche le prolonge.
  Vérifié sur une enceinte simulée, deux points à 66 cm dont un filtré à 225 Hz : mesurée à
  10 m, moins de 0,15 dB et 3° d'écart ; à 3 m, jusqu'à 0,5 dB et 11° sur le côté, parce que le
  haut-parleur le plus proche du micro y compte trop. Mieux vaut donc mesurer loin.
- **Guide** : découpé en tranches de 6 cm, une source chacune. Un seul ballon par boîte se
  tromperait de 9,5 dB à 3 m et 10 kHz ; les tranches restent justes de près.
- **Front courbé** : il garde la même courbure dans tous les azimuts. L'ouverture horizontale
  reste donc celle de la fiche, lue par rapport à l'axe.
- **Niveau** : 1 pour un front plan, dans l'axe, à 1 m. Un front courbé garde ce qu'il perd
  dans l'aigu. Le champ `acoustic.x_grappe` du fichier le dit (`"level": "map"`) et porte la
  liste de ce qui est mesuré ou supposé ; un tel ballon n'est pas ramené à plat à la lecture.
- **Réponse dans l'axe** : le générateur sait partir d'une mesure, phase comprise, à la place
  de la bande de la fiche. Elle est ramenée à 0 dB en moyenne sur la bande utile. Prise de près,
  elle est ramenée à l'infini par le modèle de la fiche ; sans phase, celle de la fiche sert.
  Hors de la mesure, la bande de la fiche la prolonge. Un seul relevé la donne.
- **Simulé** : si un des relevés l'est, le `.grain` est marqué `synthetic` et ses notes le disent.
- **Correction des relevés** : l'écart entre le relevé et la fiche, à la place du micro. Entre
  deux positions elle est lissée : sur des positions cachées au générateur, c'est plus juste
  que de la garder entière (CCA au-dessus de 4,5 kHz : 5,8 dB d'écart contre 6,6).
- **Départs proposés** par « Fabriquer un ballon… » : omni, axe et dispersion, deux coupes,
  Rototomatic, fichier `.grain`, fichier GLL. Chacun règle la fiche et l'assistant de mesure ; les relevés
  restent dans le dossier, et le ballon se refait à partir d'eux. Le Rototomatic ne pilote
  encore aucun moteur : seule l'enceinte simulée fait la série.
- **Périmé** : `madeFrom` dit de quoi il est tiré. Si la fiche ou les relevés changent,
  l'application le refait. Ce n'est donc jamais une différence entre un projet et la
  bibliothèque : seuls la fiche, les relevés et un ballon importé en sont.

## Fichiers de mesure lus

- Texte en colonnes : fréquence, niveau dB, phase en degrés si elle y est (FRD,
  REW, ARTA, CSV). Un fichier par position, tous aux mêmes fréquences.
- VACS « VACS_Data_Text », en `Ampl_Phase` ou `Complex`, courbes comme contours.

Les angles sont lus dans les noms, par exemple `grave_P010_R045.frd`.

## Pas encore là

- Sauf pour le grave d'une enceinte à guide, le ballon fabriqué n'utilise pas la phase des
  relevés hors de l'axe et suppose leur origine au centre de la face avant. Le niveau absolu
  ne sert jamais.
- D'un GLL, ni le niveau maximal ni les goupilles ne sont repris ([détails](format-gll.md)).
