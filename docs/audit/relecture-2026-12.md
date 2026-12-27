# Relecture du code, décembre 2026

Relecture faite le 27 décembre 2026, sur la branche `grappe` avec ses changements non commités.
C'est une lecture, complétée par les tests : aucune charge n'a été recalculée à la main.

## Le plus important

1. **Les charges affichées gardent des réserves connues** (tableau plus bas). La plus gênante :
   l'effort axial est partagé 50/50 entre ancrage et verrou, alors que l'un des deux peut en
   recevoir jusqu'à 68 % de plus.
2. **Une fiche importée d'un GLL n'a qu'une charnière.** Certaines enceintes en ont besoin de deux et se croisent encore.

## Corrigé pendant cette relecture

| Problème | Où |
|---|---|
| Les Meyer PANTHER se croisaient : le GLL donne leur axe de rotation, à l'arrière, et on le plaçait toujours à l'avant | `grappe-core/src/blank.rs`, `grappe-acoustics/src/gll/` |
| Les caisses « PF » de certains GLL étaient dessinées en rectangle au lieu de leur vraie forme | `grappe-acoustics/src/gll/` |
| Le pull-back s'accrochait devant sur une enceinte qui tourne à l'arrière ; son texte d'aide nommait le mauvais trou | `speaker/geometry.rs`, `RiggingPanel.vue` |
| Une pièce illisible dans la bibliothèque empêchait d'enregistrer un projet | `src-tauri/src/equipment.rs` |
| Réglages et liste des pièces livrées écrits directement : une coupure pouvait les laisser à moitié écrits | `src-tauri/src/persistence.rs` |
| Un enregistrement raté n'était jamais réessayé | `useAutosave.ts` |
| « Enregistrer sous » réussi ne levait pas l'erreur : le projet restait bloqué | `useProject.ts` |
| Deux enregistrements rapprochés pouvaient finir dans le désordre, et un élément supprimé pouvait revenir | `useAutosave.ts`, `useLibraryDraft.ts` |
| Après une erreur, certains recalculs ne repartaient plus | `lib/objects.ts` |
| Des bornes de champ affichaient `170.10000000000002` | `useBoundedNumber.ts` |
| Un modèle 3D minuscule entrait dans le projet sous forme de fichier invalide | `lib/lightModel.ts` |
| La suppression d'un projet disait que ses grappes restaient dans la bibliothèque. Elles partent avec lui | `DeleteProjectDialog.vue` |

### Meyer : pourquoi rien ne se calculait

| Problème | Correction |
|---|---|
| Une grappe neuve partait à 0°. PANTHER et LEOPARD n'ont pas de trou à 0°, leur premier est à 0,5° | Elle prend le trou percé le plus proche, à la création et au changement d'enceinte |
| Un bumper d'un ancien import, prévu pour un pivot avant, restait proposé pour une enceinte qui tourne sur l'arrière | Il est signalé, et l'éditeur de grappe propose celui qui se goupille |
| Le contrôle des trous refusait toute enceinte qui tourne sur l'arrière : distance signée comparée à une distance absolue | `speaker/geometry.rs` |
| « Pion avant » et « pion arrière » étaient inversés pour ces enceintes | Le nom suit le côté de la charnière |
| Le bumper prenait la taille de l'enceinte | Il prend celle de son dessin dans le GLL |

Les pièces déjà importées ne sont pas modifiées. Il faut réimporter le GLL des PANTHER, et
remplacer les copies que gardent les projets.

## Reste à faire : montage et charges

### Enceintes qui se croisent encore

Sur 432 enceintes de line array dans les GLL disponibles, 160 se croisaient de plus de 1 mm. Il en reste 74,
dont 31 de plus de 10 mm.

| Enceinte | Recouvrement |
|---|---|
| L2 / L2 TOP | 88 mm |
| Adamson Y10 / Y18 | 54 mm |
| K1 (fichier K SERIES K1) | 40 mm à 5° |
| KARA IIi + KDOWNi | 34 mm |
| KIVA II | 33 mm |
| AL / ALi 60 et 90 | 31 mm |

Pour le K1, la cause est connue : la caisse de transition demande une seconde charnière. Les autres
restent à étudier une par une.

### Réserves sur le calcul

Elles viennent du [rapport de septembre](validation-2026-09/rapport-validation.md). La relecture les retrouve
dans le code, sans les corriger : elles changent les résultats.

| Réserve | Effet |
|---|---|
| Partage 50/50 entre ancrage et verrou | un des deux peut porter jusqu'à 68 % de plus que calculé |
| Résidu de moment faux avec un pull-back | le contrôle est faux, pas forcément l'équilibre |
| Alerte de charnière inversée fondée sur le signe avec la gravité | à lire avec prudence |
| Efforts exportés : signe et repère changent entre vol et stack | à traiter par qui lit l'export |
| Basculement d'un stack jamais vérifié | un stack ne peut pas être dit conforme |
| Pull-back impossible à calculer : tension 0 (`pull_back/tension.rs`) | passe pour une vraie tension nulle |
| Masse des barres arrière (2,32 kg) non comptée | dépend de ce que contient la masse de la fiche |

S'y ajoutent, vus pendant la relecture :

- En stack, les compatibilités et la fermeture des cotes du bumper ne sont pas contrôlées (`cluster/solver.rs:1136`).
- Le palan du pull-back n'a pas de charge maximale, donc ne s'affiche jamais en surcharge.
- Une surcharge au levage n'entre pas dans le taux de travail affiché.
- L'import GLL ignore le centre de gravité (mis au centre) et le jeu entre boîtes à charnière avant.
- Un résultat non numérique ferait planter le choix des cas défavorables (`worst_cases_selector.rs:66`).

### Données de la SA303 encore inconnues

- La masse de 83,695 kg comprend-elle les barres arrière ?
- Charge admissible des interfaces, diamètre des perçages, limite d'élasticité des goupilles et des flancs.
- Positions des haut-parleurs, et si les deux 12 pouces partagent le même volume.
- Un angle par variante est un conseil, pas une interdiction. Aucun nombre maximal de boîtes.

## Application : tout est corrigé

| Gravité | Problème | Correction |
|---|---|---|
| Haute | Un fichier illisible bloquait toute sa famille, et aucun projet ne s'ouvrait au lancement | Les autres s'ouvrent ; un bandeau nomme le fichier, qui reste en place |
| Moyenne | Un import de mesures qui échouait à l'écriture était perdu | Il reste en attente : on recommence sans rechoisir les fichiers |
| Moyenne | L'étalonnage du micro ne réservait pas la carte son | Il la réserve, comme une série |
| Moyenne | Ouvrir une grappe dont une enceinte manque recalait sa chaîne sans le dire | Ouvrir ne change plus rien : ni les enceintes, ni le bumper |
| Faible | Un export FIR interrompu laissait un dossier incomplet | Le dossier ne prend son nom qu'une fois complet |
| Faible | Une copie de pièce était enregistrée avant ses mesures | Les mesures d'abord |
| Faible | Une erreur de prédiction en retard pouvait s'afficher sur le projet suivant | Elle est ignorée |
| Faible | Un ballon illisible une fois restait en erreur | Il est relu au calcul suivant |
| Faible | Vider le champ « écoute » mettait la hauteur à 0 | La hauteur d'avant reste |
| Faible | Aucune politique de sécurité de contenu | Ajoutée ; seule la police Geist vient encore d'Internet (Google Fonts) |
| Faible | Les outils de développement Vue étaient dans la version livrée | Ils n'y sont plus |

L'interface n'a aucun test automatique : tout ce qui touche à l'enregistrement repose sur la relecture.

## Ce qui tient bien

- Les projets et les pièces s'écrivent à côté puis se remplacent : pas de fichier à moitié écrit.
- Les fichiers reçus (`.grain`, `.grappe`, GLL) sont bornés et vérifiés avant usage.
- L'interface écarte presque partout les réponses arrivées en retard.
- Aucun vrai bug trouvé dans la lecture audio, l'analyse des mesures, l'autofiltre, les ballons ni les critères WST.

## Vérifications

- 433 tests Rust réussis, aucun échec, 6 ignorés (`cargo test --workspace`, application Tauri comprise).
- `clippy` : aucune erreur, des remarques de style seulement.
- Types TypeScript (`vue-tsc`) et construction de l'interface : aucune erreur.
- L'enregistrement automatique corrigé a été essayé à part, sans l'application : échec puis nouvel essai,
  ordre des écritures, annulation.
- La grappe de 8 PANTHER-L, de 1 à 9°, a été regardée dans un navigateur avec un Tauri simulé :
  elle s'ouvre à l'avant et ne se croise pas.

## Limites

- Tout le code Rust et toute l'interface ont été parcourus, sauf une partie des types TypeScript et les
  composants génériques de `src/components/ui`. Quelques fins de fichiers ont été survolées.
- Les corrections n'ont pas été essayées dans la vraie fenêtre de l'application.
- Les charges des Meyer viennent de trous proposés : elles restent provisoires.
