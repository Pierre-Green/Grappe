# Phase 1 : renommage et format Grain

## Fait

- **Renommage** : noyau, application, binaires, titres, CI, docs. La SA303 garde son nom.
- **Identifiant** `audio.grappe.app`. Les données vont dans un dossier `Grappe` : macOS prend un
  dossier en `.app` pour une application. Au premier lancement, elles sont copiées depuis
  `com.pierre.sa303`, qui reste intact.
- **Données SA303 sorties du noyau** : goupilles, tôles, enceinte et bumper par défaut du lot de
  cadre, fréquence de raccord. Noms neutres pour les trous de couronne.
- **`grain-format`** : lecture sûre, écriture reproductible, validation par schéma et par sens.
- **`grain validate`, `inspect`, `pack`**, trois exemples synthétiques dans
  [docs/grain/exemples](../grain/exemples/), trois éléments réels dans [grains](../../grains/).

## Mesures

| Contrôle | Résultat |
| --- | --- |
| Après le renommage | 4 fichiers de référence identiques à l'octet |
| Après la sortie des données SA303 | mêmes nombres. Deux textes changent : « couronne 660 » devient « couronne intérieure », et la phrase sur le raccord du grave |
| Cotes de `grains/sa303*` face aux fiches | identiques au bit près une fois en mm, sauf le CG du bumper : écart sous 10⁻⁶ mm, dû à un changement d'origine |

Les empreintes de [reference](reference/) sont celles d'après cette phase.

## Pas fait

- L'application lit encore les fiches JSON, pas les `.grain`. Le branchement passe par
  l'adaptateur de la phase 3. D'ici là, un test refuse tout écart entre les deux.
- `sa303.grain` n'a pas de partie acoustique : positions des haut-parleurs inconnues, et les
  simulations de guide restent à convertir (phase 2).
- Les projets s'écrivent toujours en `.sa303`. Le format `.grappe` vient en phase 3.
- La largeur de 1200 mm reste dans le noyau pour lire de vieilles fiches. Elle ne sert qu'au
  dessin.
- Pas de migration entre versions de Grain : il n'y en a qu'une.

## Inconnues de `sa303.grain`

Charge admissible des interfaces de l'enceinte, licence des données, ce que comprend la masse de
83,695 kg (barres arrière ou non), diamètre des perçages, limite d'élasticité des goupilles et
des flancs.
