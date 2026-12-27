# Fichier de pièces `.grain`

Une pièce, ou tout un système : enceintes, caissons, bumpers et barres dans un seul
fichier, avec le son (mesures, phase comprise), l'accroche (perçages, barre arrière,
masses, CMU) et les modèles 3D. Une archive zip ordinaire. Renommée en `.zip`, elle s'ouvre avec n'importe quel outil.

```text
parts.json            les fiches, et les dossiers des enceintes
files/<empreinte>     relevés, ballons et modèles 3D, nommés par le SHA-256 de leur contenu
```

`parts.json` porte `"format": "grain"`, `"version": 1` et les mêmes champs que
`scene.equipment` d'un [projet](format-projet.md) : `speakers`, `cabinets`, `bumpers`,
`bumperBars`, `folders`.

Une différence compte : un projet emporte des relevés réduits et des modèles allégés,
assez pour calculer. Ici les relevés sont **complets** et le modèle 3D est celui
d'**origine**, donc `mesh.light` est absent. Celui qui reçoit la pièce peut continuer à
travailler dessus. Les enregistrements bruts de l'assistant de mesure restent chez
l'auteur.

Les ballons complexes d'une enceinte voyagent avec elle. Leur fichier porte la même
extension, `.grain`, mais c'est un [autre format](grain/spec-0.1.md) : il s'ajoute dans
l'éditeur d'une enceinte et ne s'ouvre pas comme une pièce.

## Goupilles et tôles

Chaque enceinte porte les siennes dans `hardware`, en mm et MPa : `pin` (`diameter`,
`ultimate`, `netSection`) et `plate` (`flankThickness`, `barThickness`, `ultimate`). Entre
deux modèles différents, le calcul retient le plus défavorable des deux pour la bielle,
l'ancrage et le verrou ; la couronne est celle de l'enceinte du haut. Un bumper se vérifie
avec les goupilles de l'enceinte qui le touche.

Sans `hardware`, les assemblages de l'enceinte ne sont pas vérifiés, et l'application le dit.

## Règles

- Un bumper emporte toujours la barre qu'il utilise.
- Tout est vérifié avant d'écrire quoi que ce soit : empreintes, identifiants, relevés.
- Une pièce déjà présente n'est jamais remplacée sans que l'utilisateur le choisisse. Il
  peut garder la sienne, la remplacer, ou garder les deux : la nouvelle prend alors un
  autre identifiant, et les pièces reçues avec elle la suivent.
- La fiche d'une pièce livrée avec le logiciel ne se remplace pas. Ses mesures et son
  modèle 3D, si, quand la fiche est la même.
- Les projets existants gardent leur copie.

## `toConfirm`

Une enceinte, un bumper ou une barre créés de zéro portent `"toConfirm": true` : leurs
trous sont des cotes de départ, proposées pour que la pièce se monte. Tant que personne ne
les a confirmées dans l'éditeur, toute charge calculée avec elles s'affiche comme
provisoire. Le champ suit la pièce, dans un projet comme chez un autre utilisateur.
