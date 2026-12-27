# Catalogue de base

Un dossier par famille (`speakers`, `bumpers`, `bumper-bars`,
`targets`, `cabinets`), un fichier JSON par élément, au format exact de ceux qu'écrit l'application dans
son dossier de données.

Ces éléments sont **immuables côté application** : l'interface les affiche en
lecture seule et la persistance refuse de les enregistrer ou de les supprimer.
Ils ne changent que par une mise à jour du logiciel.

## Comment ça se propage

À chaque lancement, `persistence::sync_builtins` réécrit tous ces fichiers dans
le dossier de données. Une mise à jour corrige donc une installation existante
sans qu'il faille effacer ce dossier.

Un `builtins.json` est tenu à jour à côté des catalogues : il liste ce que la
version installée a livré. C'est lui qui permet de retirer un élément qu'une
mise à jour ne livre plus, **et seulement celui-là** — tout ce que
l'utilisateur a créé lui est inconnu, donc intouchable.

Les réglages (gravité, coefficient dynamique, ...) ne sont pas dans ce
catalogue : l'utilisateur les ajuste, ils ne sont créés que s'ils manquent.

## Comment en ajouter un

Le composer dans l'application, puis copier son fichier depuis le dossier de
données vers le dossier de la bonne famille. Rien d'autre : `build.rs` recense
le contenu des dossiers, il n'y a pas de liste à tenir à jour.

Le nom du fichier doit être l'identifiant de l'élément, sans quoi il serait
introuvable par son propre `id` — un test le vérifie.

## Les dossiers d'enceinte

`speaker-data/<fiche>/` est à part : l'utilisateur complète ces dossiers, donc rien
n'y est réécrit. Un relevé ou un modèle 3D livré est ajouté une seule fois, et
`speaker-data/shipped.json`, dans le dossier de données, retient lesquels : s'il est
retiré, il ne revient pas. Pour livrer une nouvelle version d'un relevé, changer son
`id`. Un modèle 3D se dépose à côté de `speaker.json`, qui le cite dans `mesh`, ou
dans `speaker-data/shared/` s'il sert à plusieurs enceintes. En changer demande un
nouveau nom de fichier. `scripts/alleger-glb.py` réduit un GLB à ses formes et à leurs couleurs.

Les relevés des deux SA303 viennent des simulations de leurs guides, converties par
`cargo run -p grappe-core --example ship_guide_simulations`.

Leurs ballons ne sont pas livrés : l'application les fabrique au premier lancement, à partir
de la fiche et de ces relevés (`speaker_files::give_balloons`).

## Ajouter une autre line source

La statique a besoin de toute la fiche : « Nouvelle pièce » dans la bibliothèque, ou une
copie d'une enceinte livrée, puis reprendre chaque cote, masse, perçage et attache dans son
éditeur et les confirmer. Une fiche livrée ne doit plus porter `toConfirm`.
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

### Sans perçage

Les subs et point sources simplement posés (`cabinets/`) se créent dans l'application. Aucun
n'est livré : il n'y a pas encore de fiche mesurée.

## Attaches

`attachments` dit ce qu'une pièce présente en haut et en bas. Deux pièces de même
attache se montent sans se connaître ; `compatibleBelow` et `compatibleSpeakers`
restent là pour une paire précise et ses angles recommandés. Voir
[docs/format-projet.md](../../docs/format-projet.md#attaches).

Un projet garde sa copie des pièces : changer une fiche livrée ne change pas les
projets existants, l'application leur propose la mise à jour.

## Ce que les tests garantissent

- chaque asset se désérialise (`every_asset_is_named_after_the_id_it_declares`) ;
- chaque grappe du projet de dimensionnement (`projects/`) passe le solveur, donc ses
  angles sont percés et ses jonctions déclarées compatibles ;
- le perçage des enceintes livrées correspond au perçage de référence ;
- une mise à jour ne supprime que ce qu'une version précédente avait installé.
