# Format Grain 0.1

> **Lu en partie.** Les pièces que l'application échange suivent un autre format, décrit dans
> [format-pieces.md](../format-pieces.md). D'un fichier de cette proposition, elle ne lit que
> les ballons, ajoutés à une enceinte : [format-enceinte.md](../format-enceinte.md).

Brouillon à valider. Un fichier `.grain` décrit **un élément** : enceinte, renfort de
grave, bumper, barre, palan. Unités, repères et phase : [conventions](../conventions.md).
Les schémas sont dans [schemas/](schemas/), trois éléments synthétiques complets dans
[exemples/](exemples/).

## 1. L'archive

ZIP (ZIP64 admis), extension `.grain`. Méthodes `stored` et `deflate` seulement.

```
manifest.json         obligatoire
element.json          obligatoire
balloons/*.npy        ballons bruts, axes de directions et de fréquences
filters/*             biquads et fonctions de transfert .json, FIR .npy
corrections/*         corrections .json et leurs tableaux .npy
sessions/*            mesures lointaines .json et leurs tableaux .npy
limits/*.json         compression, limites thermiques et d'excursion
interfaces/*.json     définition des types d'interface utilisés
geometry/*.glb        forme 3D, sans lien externe
docs/*                pdf, md, txt, png, jpg, webp
```

### manifest.json

Nom, version, auteur, licence des **données**, et pour chaque autre fichier : chemin,
taille en octets et SHA-256. Un fichier absent de la liste, ou listé mais absent, est une
erreur. Le SHA-256 prouve que le fichier est intact, pas qui l'a écrit.

**Empreinte d'un `.grain`.** Refaire le ZIP change ses octets sans changer son contenu. Les
rapports citent donc l'empreinte du contenu : le SHA-256 des lignes `<sha256>  <chemin>\n`,
manifeste compris, triées par chemin en ordre d'octets.

### Tableaux `.npy`

`<c8` pour les ballons, `<f8` ou `<f4` pour le reste. Petit-boutiste, ordre C. Les types
`object` sont refusés. La taille du fichier doit être exactement celle qu'annonce sa forme.

## 2. element.json

| Champ | Sens |
| --- | --- |
| `grain_version` | `0.1.0` |
| `synthetic` | `true` : données d'exemple. L'interface et les rapports l'affichent |
| `id` | identifiant stable, par exemple `sa303` |
| `kind` | liste ouverte : `loudspeaker`, `bumper`, `cmu`, `link_bar`, `hoist`, `sling`, `other`. Une valeur inconnue se lit, elle n'empêche rien |
| `origin_note` | où est l'origine du repère, en clair |
| `mechanical` | masse, centre de gravité, dimensions. Facultatif |
| `acoustic` | entrées, sources, contextes. Facultatif |
| `variants` | configurations du même élément |
| `interfaces` | points d'accroche. Facultatif |

`kind` sert à ranger et à choisir une icône. Aucun calcul n'en dépend : un élément rayonne
s'il a des sources, il s'accroche s'il a des interfaces.

### Sources

Une source rayonnante a une position, une orientation, un ou plusieurs ballons, une entrée
et des limites. Les deux 12 pouces sont deux sources, même s'ils partagent une entrée.

- `input` désigne une entrée de `acoustic.inputs`, c'est-à-dire un canal d'ampli.
- `passive` est ce qu'il y a entre cette entrée et les bornes du haut-parleur :
  `{"kind": "none"}`, `{"kind": "measured", "file": "filters/…"}` ou `null` (inconnu).
  Deux sources d'une même entrée peuvent avoir des passifs différents : c'est le cas
  envisagé pour les deux 12 pouces de la SA303.
- `radiating_height_m` et `radiating_width_m` donnent la limite de champ lointain.
- `mouth` décrit la bouche rayonnante pour les effets de voisinage.

La chaîne complète est : preset → `input` → `passive` → ballon.

### Ballons

Un ballon peut être déclaré sans grille, fréquences ni calibration : le fichier reste
valide, mais le ballon est inutilisable et `grain validate` dit ce qui manque.

Forme `[directions, fréquences]`, une ligne par direction. Une direction prévue mais pas
mesurée vaut NaN sur toute sa ligne.

- `grid` : grille régulière (`polar` × `roll`, le roulis varie le plus vite), ou liste libre
  dans un `.npy` `[directions, 2]` en degrés.
- `frequencies` : axe régulier, ou `.npy` `[fréquences]`.
- `calibration` : `absolute` (Pa/V à 1 m) ou `relative` (seuls les écarts comptent).
  Aucun niveau absolu ne se calcule avec un ballon relatif. Les simulations de guide
  actuelles sont relatives.
- `origin` : `measured`, `simulated` ou `synthetic`.
- `symmetry` : ce qu'on a le droit de recopier là où rien n'est mesuré. Le fichier garde
  seulement ce qui a été mesuré.

Une grille de 2° sur un quart de sphère fait 4 186 directions. Avec 4 096 fréquences, un
ballon pèse 137 Mo **par source et par contexte**. Il ne se compresse presque pas.

### Contextes

Chaque ballon cite un contexte : distance, centre de rotation, air, délai retiré, tension
de référence, voisines présentes, état électrique des haut-parleurs muets
(`amplifier_on`, `shorted`, `open`, `connected_passive` ou `null`).

Une voisine se décrit par des grandeurs physiques : côté, angle, distance des bouches,
dimensions de la bouche. Son nom est facultatif et aucun modèle ne le lit.

### Variantes

Si `variants` n'est pas vide, un projet doit toujours en choisir une. L'élément de base
n'est jamais utilisé seul, ce qui évite un cas ambigu.

Une variante peut `remove_sources`, `modify_sources` (déplacer, remplacer des ballons ou le
passif), remplacer `mechanical`, ou `modify_interfaces` (réduire les angles). Retirer une source qui n'existe pas est une erreur que
`grain validate` signale. Un champ
absent est hérité ; un champ à `null` devient inconnu. Retirer une compression change
probablement la masse : une variante qui retire une source sans donner sa masse la rend
inconnue, et `grain validate` le dit.

`aliases` garde les anciens identifiants. `sa303-isophase` devient `sa303` variante
`isophase`, et les anciens projets s'ouvrent toujours.

`recommended_splay` donne un conseil acoustique. Il n'interdit rien (question ouverte 7).

## 3. Interfaces et compatibilité

Une interface a un `type`, une `type_version`, un `side` (`upper` ou `lower`), un repère,
des angles permis et une charge admissible.

La définition du type est embarquée dans `interfaces/`. Elle contient entraxes, diamètres,
épaisseurs, matières, et surtout `joint_model` : le nom du modèle de calcul qui sait la
résoudre. Trois noms existent : `front_link_rear_bar`, `two_pin_bar` (barre de déport) et
`shackle_point`. Si le solveur ne connaît pas ce modèle, l'assemblage se dessine mais ses charges
sont `non vérifié`.

`joint_parameters` porte les cotes propres à l'élément. Pour `front_link_rear_bar`, le côté
`lower` donne bielle, couronne et barre arrière, le côté `upper` donne ancrage et verrou.
Trous de barre : abscisse depuis le petit bout, puis déport vers l'avant.

Deux éléments s'accrochent si :

1. l'un présente un côté `lower`, l'autre un côté `upper` ;
2. le type et la version sont égaux ;
3. les deux définitions embarquées ont le même contenu. Sinon l'un des fichiers est
   faux : l'assemblage est refusé et les deux empreintes affichées ;
4. le mode (`flown`, `stacked`) est permis par les deux côtés.

Angles proposés : intersection des deux interfaces, puis des variantes. Une liste contient
des trous percés, comparés à 10⁻⁶ degré près. `{"min": …, "max": …}` décrit un réglage
continu, `{"free": true}` une articulation libre, comme une manille : elle ne restreint
rien. Si un côté vaut `null`, aucun angle n'est proposé.

Un adaptateur est un élément ordinaire, avec deux interfaces de types différents.

### Position de la boîte du bas

Un simple pivot ne suffit pas. Sur la SA303, une bielle relie les deux boîtes et tourne de
la moitié du splay. C'est donc le modèle de jonction qui donne la transformation :

```
pose(bas) = pose(haut) · repère(interface lower du haut) · T(splay) · repère(interface upper du bas)⁻¹
```

Modèle `front_link_rear_bar` version 1, celui que `grappe-rigging` résout, avec L l'entraxe de
la bielle : `T(θ)` = translation `(−L·sin(θ/2), 0, −L·cos(θ/2))`, puis rotation de +θ autour
de Y. Le repère `lower` est au trou avant bas, le repère `upper` au trou avant haut.

## 4. Filtres

- `biquads` : coefficients `b0 b1 b2 a1 a2` (a0 = 1) et leur fréquence d'échantillonnage.
  `H(z) = (b0 + b1·z⁻¹ + b2·z⁻²) / (1 + a1·z⁻¹ + a2·z⁻²)`.
- `fir` : `.npy` `<f8`, fréquence d'échantillonnage, latence.
- `transfer_function` : complexe selon la fréquence, avec sa condition de mesure. C'est la
  forme d'un passif : tension aux bornes du haut-parleur **chargé**, divisée par la tension
  d'entrée.

## 5. Corrections

Une correction ne modifie jamais un ballon. Elle s'ajoute au calcul, se désactive, et porte
une version, son origine (`measurement`, `bem`, `fit`), les empreintes des données dont elle
sort, son domaine de validité et son incertitude.

- `parametric` : gain complexe lisse en fréquence, fonction de grandeurs physiques nommées.
- `ratio_table` : rapport complexe « avec voisines / seule », par fréquence et, au choix, par
  direction. C'est le **format d'import des résultats BEM**. Pour la même source et le même
  point d'écoute, le calcul externe fournit la pression avec et sans les voisines.

Hors du domaine déclaré, la correction ne s'extrapole pas : elle s'éteint et l'incertitude
s'élargit.

## 6. Sessions

Une session décrit une grappe entière mesurée par quelques micros : éléments et empreintes,
poses, preset, positions des micros et leur incertitude, air, fichiers. Elle sert au calage,
jamais à lire un niveau par interpolation. `role` vaut `fit` ou `holdout` : une session mise
de côté ne sert pas au calage.

## 7. Limites

Par source : compression selon le niveau et la bande, tension efficace thermique avec sa
durée, tension crête limitée par l'excursion selon la fréquence, et signal d'essai utilisé
(M-Noise selon AES75-2022, par exemple). Sans courbe de compression, le logiciel affiche
« niveau max non déterminé ».

## 8. Lecture sûre

Un `.grain` vient d'inconnus. Le lecteur refuse, avec un message clair :

| Risque | Règle |
| --- | --- |
| Chemin | relatif, `/` seulement, ASCII `[A-Za-z0-9._-]`, ni `..`, ni segment commençant par un point, ni nom réservé de Windows, 200 caractères au plus |
| Entrées | ni lien, ni fichier chiffré, ni doublon, même à la casse près |
| Taille | 4 096 fichiers, 16 Mo par JSON, 2 Go par tableau, 8 Go en tout. Réglable |
| Bombe | on compte les octets qui sortent et on s'arrête à la taille du manifeste |
| JSON | UTF-8, ni clé en double, ni NaN, 64 niveaux au plus |
| `.npy` | en-tête lu par un analyseur strict, jamais évalué |
| glTF | aucune URI externe |
| Documents | jamais ouverts sans un clic ; ni HTML, ni SVG, ni script |

Rien n'est écrit sur le disque avant que tout soit vérifié. Un `.grain` ne contient jamais
de code exécutable.

## 9. Versions

- `0.x` : un lecteur 0.1 ne lit que 0.1.x. À partir de 1.0, une version mineure ajoute sans
  casser, une version majeure peut casser.
- Un champ inconnu est refusé, sauf s'il commence par `x_` : il est alors gardé tel quel à
  la réécriture.
- Une migration crée un nouveau fichier. Elle ne touche jamais aux ballons.

## 10. Projet `.grappe`

Archive ZIP avec les mêmes règles de lecture. Elle reprend le projet `.sa303` version 3,
qui embarque déjà son matériel : salle, éléments posés avec leur variante, angles, presets,
mesures, coefficients. Chaque élément y est désigné par son empreinte de contenu.

Point à trancher en phase 3 : un projet embarque aujourd'hui des relevés **réduits**
(1/24 d'octave, sans phase). Embarquer les ballons complets peut peser plusieurs Go.
Proposition : un `.grain` dérivé, complexe mais au 1/24 d'octave, qui cite l'empreinte de
l'original. Le schéma de `.grappe` sera écrit à ce moment-là.

## 11. Échanges

- SOFA (AES69) : convention `FreeFieldDirectivityTF`, une par source. Ses axes et ses angles
  seront vérifiés sur la norme avant d'écrire l'export.
- glTF binaire pour la forme : Y vers le haut, conversion à la lecture.
- Relevés actuels `.set` : leur spectre est déjà du `complex64` petit-boutiste rangé par
  position, délai retiré nul. Un relevé en dB SPL se convertit par un facteur réel (20 µPa,
  tension, distance). Un relevé relatif reste `relative`. Le `.set` d'origine est conservé.
- `.gll` d'EASE : lu par l'application, qui en fait un `.grain` à ballons ([détails](../format-gll.md)).
