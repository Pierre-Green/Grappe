# Les pièces en clair

Un dossier par système, d'où l'on fait sa graine ([grains/README.md](../grains/README.md)) :

```text
speakers/ cabinets/ bumpers/ bumper-bars/    une fiche JSON par pièce, nommée par son identifiant
speaker-data/<fiche>/                        speaker.json, le modèle 3D, et measurements/*.set
speaker-data/shared/                         un modèle 3D commun à plusieurs enceintes
```

Les fiches sont au format exact de celles qu'écrit l'application dans son dossier de données.
`scripts/alleger-glb.py` réduit un GLB à ses formes et à leurs couleurs.

Les relevés des deux SA303 viennent des simulations de leurs guides, converties par
`cargo run -p grappe-core --example ship_guide_simulations`. Leurs ballons ne sont pas ici : `parts
pack` les fabrique et les met dans la graine.

## Ajouter une autre line source

La statique a besoin de toute la fiche : « Nouvelle pièce » dans la bibliothèque, ou une
copie d'une enceinte proche, puis reprendre chaque cote, masse, perçage et attache dans son
éditeur et les confirmer. Une fiche publiée ne doit plus porter `toConfirm`.
Il dit si la barre arrière et les bumpers tombent en face des trous.

### Sub ou point source qui se vole

Même fiche, plus `acoustics.direct` (le « Type » de l'éditeur) :

```json
"direct": { "kind": "subwoofer", "bandHz": [30, 90] }
```

`kind` vaut `subwoofer` ou `pointSource`. L'enceinte se monte alors en grappe,
seule de son type ou mélangée aux line sources, si les deux fiches se déclarent
compatibles (`compatibleBelow`) et que le bumper l'accepte. Elle compte dans la
carte, mais l'autofilter ne la règle pas. Sans ce champ, `wgFront` décide :
`isophase` pour une line source, `constantCurvature` pour une CCA.

## Attaches

`attachments` dit ce qu'une pièce présente en haut et en bas. Deux pièces de même
attache se montent sans se connaître ; `compatibleBelow` et `compatibleSpeakers`
restent là pour une paire précise et ses angles recommandés. Voir
[docs/format-projet.md](../docs/format-projet.md#attaches).

## Ce que les tests garantissent

- chaque grappe du projet de dimensionnement (`projects/`) passe le solveur, donc ses
  angles sont percés et ses jonctions déclarées compatibles ;
- le perçage des SA303 correspond au perçage de référence ;
- la graine proposée a les mêmes fiches que ce dossier.
