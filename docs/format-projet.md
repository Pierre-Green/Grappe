# Fichier projet `.grappe`

Une archive zip ordinaire. Renommée en `.zip`, elle s'ouvre avec n'importe quel outil.

```text
project.json          la scène, ses grappes et les fiches de son matériel
files/<empreinte>     les fichiers lourds, nommés par le SHA-256 de leur contenu
```

## project.json

```json
{ "format": "grappe", "version": 1, "scene": { "...": "...", "equipment": {} } }
```

`scene.equipment` contient une copie complète de chaque pièce utilisée :

| Champ | Contenu |
| --- | --- |
| `speakers`, `bumpers`, `bumperBars` | Fiches des pièces qui se volent, perçage compris |
| `adapters` | Adaptateurs entre deux attaches. Prévu, pas encore calculé |
| `cabinets` | Subs et point sources posés |
| `targets` | Groupe de targets choisi |
| `materials` | Matériaux du sol et des modèles 3D |
| `folders` | Mesures et modèle 3D de chaque enceinte qui en a |

Un élément de `folders` :

- `data` : le `speaker.json` de l'enceinte (voir [format-enceinte.md](format-enceinte.md)) ;
- `sets` : pour chaque relevé, l'empreinte de sa version **réduite**. C'est le même
  format `.set`, sans le bloc `spectrum` : il reste les niveaux par 1/24 d'octave,
  tout ce dont la prédiction se sert. Un relevé de grave garde aussi sa phase par bande ;
- `balloons` : l'empreinte du `.grain` à ballons complexes, entier et rangé sans compression ;
  absent d'un projet d'avant les ballons, qui en reçoit à l'ouverture et les garde au prochain
  enregistrement ;
- `mesh.light` : l'empreinte du modèle 3D **allégé**, un GLB en mètres, déjà posé dans
  le repère de l'enceinte ;
- `mesh.source` : l'empreinte du modèle d'origine, qui n'est pas embarqué.

Les morceaux à écouter n'y sont pas : ils appartiennent à l'ordinateur. Les champs `sounds` d'un
projet d'avant sont ignorés, et disparaissent au prochain enregistrement.

Chaque grappe et chaque enceinte posée porte `matrix`, ce qu'elle reçoit du programme en
mode écoute : une liste de `{ "channel": "L", "gainDb": -6 }`. Un canal absent vaut −∞ dB.
Sans `matrix` (projet d'avant), la source est en mono : L et R à −6 dB. Les canaux sont `L`
et `R` ; la liste est faite pour en accueillir d'autres.

Chacune porte aussi `delayMs` (retard, ms) et `inverted` (polarité) ; absents d'une grappe
d'un projet d'avant, ils valent 0 et `false`.

Une enceinte posée porte aussi `setup`, `null` ou absent pour une caisse seule. Sinon c'est un
montage de subs : `module` (`single`, `endfire`, `gradient`, `flipped`), `depthCount`,
`depthSpacingM` et `balanced` pour le module ; `shape` (`line`, `arc`, `virtualArc`), `count`,
`spacingM` et `angleDeg` pour la rangée. `x` et `y` sont alors la caisse avant du milieu.
Positions, retards, gains et polarités des caisses se recalculent : ils ne sont pas enregistrés.

`scene.phase` : `real` (absente : celle-là), `sides` pour caler ensemble les sources du même canal en
gardant l'écart entre gauche et droite, `ideal` pour tout caler.

`scene.autofilter` : `enabled`, `firMinHz` (les FIR restent à plat en dessous), `sampleRateHz`, `taps`,
`maxAttenuationDb` et `boxesPerChannel`. Un projet d'avant portait `crossoverHz`, le
raccord de son enceinte : sa `firMinHz` devient 1,5 fois cette valeur, là où ses FIR agissaient déjà.
Sa `targetSlopeDb` est ignorée : la target dit seule la baisse avec la distance.

`scene.groundMaterialId` : le matériau du sol, plat à l'altitude 0. `null` ou absent : il ne renvoie
rien.

`scene.waves` : à `true`, le grave se calcule comme une onde. Absent : non. Son résultat n'est pas
enregistré.

`scene.mics` liste les micros, des places d'écoute fixes : `id`, `name` et la position de la
capsule `x`, `y`, `z`, en mètres.

`scene.scenery` liste les modèles 3D : `id`, `name`, puis

- `file` : l'empreinte d'un GLB **allégé**, sans textures, dans l'unité et les axes du fichier
  d'origine, qui n'est pas embarqué ;
- `unitMm` : une unité du fichier, en millimètres ; `tiltDeg` : bascule autour de x puis de y,
  pour redresser un fichier dont le haut n'est pas z. Le x du fichier est ensuite tourné vers la
  gauche de la salle ;
- `x`, `y`, `z` : milieu de l'emprise au sol et altitude du dessous, m ; `azimuthDeg` ;
- `opacity` : de 0 à 1 ;
- `materialId` : son matériau, `null` ou absent pour un simple décor ;
- `wallMm` : l'épaisseur de ses parois s'il est creux, mm ; `null` ou absent s'il est plein, et c'est
  alors son volume qui donne l'épaisseur à chaque endroit ;
- `enabled` : à `false`, hors du calcul ; absent : compté.

Un micro et un modèle sans matériau ne changent aucun niveau. Avec un matériau, les faces planes d'un
modèle, à partir de 1 m², renvoient le son. Absents d'un projet d'avant.

Un matériau porte `id`, `name`, `family`, puis

- `matter` : `densityKgM3`, `thicknessMm` (l'épaisseur proposée pour une paroi), et `kind` : `solid`
  avec `soundSpeedMS` et `lossFactor`, ou `porous` avec `flowResistivity` en Pa·s/m². `null` : matière
  inconnue, rien ne dit ce qui traverse ;
- `absorption` et `scattering` : six parts de 0 à 1, aux octaves de 125 Hz à 4 kHz. L'absorption
  compte aussi ce qui traverse ;
- `basis` : `measured`, `usual` ou `estimated`, et `note` : d'où viennent ces chiffres.

`scene.layers` est la liste des calques, dans l'ordre affiché. Un calque porte `id` (celui d'une
grappe, d'une enceinte, d'une surface, d'un micro ou d'un modèle 3D), `hidden`, `locked` et `group`. `group` vaut `null` pour
un objet ; pour un groupe : `name`, `enabled`, `collapsed` et `layers`, son contenu.

- `hidden` et `locked` ne changent aucun niveau.
- `enabled` à `false`, sur un objet ou un des groupes qui le contiennent, le sort du calcul.
  L'objet garde son propre `enabled`.
- Absent d'un projet d'avant : ses sources et ses surfaces reçoivent chacune leur groupe à
  l'ouverture, et une surface qui était décochée est aussi masquée, comme elle l'était.

## Règles

- Un projet se calcule avec ses propres pièces, jamais avec celles de la bibliothèque.
- L'ouvrir n'écrit rien dans la bibliothèque.
- Une pièce y est copiée quand on commence à s'en servir. Ensuite, si la bibliothèque
  en a une autre version, l'application le signale et ne remplace que sur demande.
- À l'enregistrement, une pièce qui ne sert plus est retirée si la bibliothèque l'a.
- Le facteur de sécurité et le coefficient dynamique viennent des réglages de
  l'application, pas du projet.
- À la lecture, chaque fichier est vérifié contre son empreinte. Aucun nom de l'archive
  ne devient un chemin sur le disque.

## Attaches

Une enceinte, un bumper ou un adaptateur peut déclarer :

```json
"attachments": { "top": "K2", "bottom": "Kara", "flown": true, "stacked": false, "maxSpeakersBelow": 6 }
```

Deux pièces se montent si le `bottom` de celle du dessus est le `top` de celle du
dessous. `flown`, `stacked` et `maxSpeakersBelow` sont les limites propres à la pièce.
Une paire déclarée dans `compatibleBelow` ou `compatibleSpeakers` l'emporte : c'est là
que se donnent les angles recommandés. `tags` range et filtre, sans effet sur ce qui
se monte.
