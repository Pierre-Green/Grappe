# Grappe

Application de bureau pour préparer un système : poser les grappes, les subs et
les points sources dans une salle en 3D, vérifier leurs charges et leur accroche,
prédire le son et régler les filtres.

## Organisation de l'application

- **Projet** : l'espace de travail. Un projet est un fichier `.grappe`
  qu'on range et qu'on envoie ; tout passe par le menu Fichier. Deux vues :
  - *Salle* : à gauche les calques, au centre la 3D, les charges ou les deux, à
    droite les réglages de l'objet choisi ou du son. Un clic droit sur un objet
    ou dans la salle donne les actions.
  - *Grappes et stacks* : les montages du projet, posés dans la salle ou non.
- **Calques** : la liste des sources, des surfaces, des micros et des modèles 3D. L'œil masque en 3D sans changer le
  calcul ; le haut-parleur exclut de l'acoustique, et une surface exclue reste visible, en
  gris ; le cadenas empêche de déplacer, régler ou retirer. Glisser sur une colonne change
  plusieurs lignes, Alt+clic n'en garde qu'une. ⌘G groupe, ⇧⌘G dégroupe, ⌘D duplique, et
  glisser une ligne la range. Un groupe transmet son état sans effacer celui de son contenu.
- **Micros** : une place d'écoute fixe. En choisir un, dans la liste ou en 3D, affiche sa courbe,
  et *Écouter* s'y place ; les deux suivent quand on le déplace. Clic droit sur une surface, *Poser
  un micro ici*, ou *Garder en micro* sur la courbe d'un point cliqué.
- **Modèles 3D** : *Ajouter* › *Modèle 3D* importe une scène, un pont ou une salle en GLB, OBJ, STL
  ou 3MF. Le projet en embarque une copie allégée. On dit de quel matériau il est fait, et s'il est plein
  ou creux : ses faces planes de 1 m² et plus renvoient alors le son. Sans le calcul d'ondes, il n'arrête pas
  le son direct.
- **Sol** : dans les réglages du projet, son matériau dit ce qu'il renvoie. Sans matériau, le
  calcul reste en champ libre. Une réflexion rebondit une fois, ou deux si l'un des rebonds est au
  sol.
- **Calcul d'ondes dans le grave** : dans les réglages du projet. Jusqu'à 175 Hz, le son contourne
  les objets, résonne dans une salle et traverse les parois légères. Il tourne sur la carte
  graphique, même intégrée, ou à défaut sur le processeur, et se relance après chaque changement.
- **Vue d'accueil** : un clic droit sur la maison du cube de vue garde la vue actuelle comme
  accueil du projet, sur cet ordinateur. Le projet s'ouvre alors dessus.
- **Écouter** : dans la salle, ce mode joue un morceau comme il sonne à la place
  cliquée. Cliquer ailleurs change de place sans couper le morceau. Le choix *Casque /
  Écouteurs* ajoute l'effet de la tête ; *Haut-parleurs* s'en passe, puisque la tête de
  l'auditeur est déjà là, et place chaque source entre les deux enceintes.
- **Panneaux** : la salle s'ouvre sans ses réglages, pour laisser la place à la 3D. Les
  boutons aux deux bouts de l'en-tête, ou le menu Présentation, affichent et masquent
  les côtés ; dans les calques, un double-clic renomme.
- **Bibliothèque** : le matériel (enceintes, bumpers, barres de déport), les targets, les
  matériaux et les sons à écouter (WAV, AIFF, FLAC, MP3), dans sa fenêtre : bouton de l'en-tête ou menu Outils.
  Un onglet pour chacun. Le matériel se range par marque, et se filtre par type.
  *Ajouter une source* ouvre le même navigateur, réduit à ce qui se pose dans la
  salle, grappes du projet comprises. Chaque ligne a sa vignette 3D, et l'aperçu se fait tourner.
  Une pièce s'ouvre dans son éditeur ; une pièce d'origine se duplique
  pour être modifiée.
- **Éditeur de bumper et de barre** : plan coté des trous, montage sur une enceinte,
  attaches. C'est le bumper qui choisit sa barre (`bumperBarId`).
- **Éditeur d'enceinte** : une fenêtre par enceinte. Fiche, accastillage,
  compatibilités, modèle 3D, origines acoustiques et relevés de mesures. Format décrit dans `docs/format-enceinte.md`. Son assistant de mesure
  joue un sweep et relève les réponses, place des courbes importées, ou répète une
  série complète sur un banc motorisé, simulé pour l'instant.
- **Menu Outils** : chaque outil dans sa fenêtre. *Afficher les charges dimensionnantes*
  montre les pires cas sur toutes les grappes du projet ouvert, et suit ses
  modifications ; *Calculette WST* donne les critères WST.

Une grappe appartient à son projet : la modifier ne change aucun autre projet. Pour
en réutiliser une, on la reprend d'un autre projet, en copie. L'accastillage de la
SA303 se dimensionne dans `projects/Dimensionnement accastillage SA303.grappe` ; des
tests lisent ce fichier. Un projet a toujours son fichier, choisi dès sa création, et tout s'y
enregistre de soi-même. Ctrl+Z et
Ctrl+Y (⌘ sur Mac) annulent et rétablissent, tant qu'on reste sur la page.

Un projet emporte tout son matériel : fiches, accroche, targets, matériaux, mesures et modèles 3D.
Les morceaux à écouter n'en font pas partie : ils restent sur l'ordinateur, pour tous les projets.
Il s'ouvre et se calcule donc pareil partout, sans toucher à la bibliothèque. Si
celle-ci a une autre version d'une pièce, l'application propose la mise à jour. Format
décrit dans [docs/format-projet.md](docs/format-projet.md).

Une pièce de la bibliothèque, ou tout un système, tient dans un fichier `.grain`,
mesures complètes comprises : [docs/format-pieces.md](docs/format-pieces.md). Une pièce créée
de zéro a des cotes de départ ; ses charges restent signalées comme provisoires jusqu'à ce
qu'on les confirme dans son éditeur.

L'application lit aussi les GLL d'EASE : une caisse devient une enceinte, à poser ou en grappe,
avec son ballon mesuré et son modèle 3D, et ses cadres deviennent des bumpers. Elle peut aussi
donner son ballon à une fiche existante. Ce qui est repris et ce qui ne l'est pas :
[docs/format-gll.md](docs/format-gll.md).

Aucune enceinte n'est livrée dans l'application. Le bouton « Télécharger… » de la bibliothèque
montre dans une même fenêtre les GLL des constructeurs ([`gll`](gll/README.md)) et les graines, des
pièces entières comme la SA303 ([`grains`](grains/README.md)), avec leur provenance. L'application
lit ces dossiers au tag de sa propre version : une nouvelle version de Grappe apporte les mises à
jour. Sans Internet, seule cette liste manque.

Fichier › *Projets d'exemple…* lit de la même façon ceux de [`projects`](projects/README.md), et en
enregistre une copie où l'on veut.

## Organisation du code

| Dossier | Rôle |
| --- | --- |
| `crates/grappe-rigging` | La statique : pièces qui s'accrochent, efforts d'une grappe, vérifications, exports Ansys et cadre |
| `crates/grappe-acoustics` | Le son : prédiction, autofilter, gains, targets, matériaux, critères WST |
| `crates/grappe-wave` | Le calcul d'ondes dans le grave, sur carte graphique (wgpu) ou processeur |
| `crates/grappe-loudspeaker` | Le dossier d'une enceinte : relevés binaires, import, directivité |
| `crates/grappe-measure` | L'assistant de mesure : sweep, réponse impulsionnelle, plan du banc, prises |
| `crates/grappe-playback` | Jouer un morceau à travers les réponses d'une place : rééchantillonnage, convolution, limiteur |
| `crates/grappe-core` | Les fiches complètes, les projets, les fichiers `.grappe` et `.grain`, et le pont entre statique et son |
| `crates/grain-format` | Une proposition plus complète du format, dont l'application ne lit que les ballons ([spec](docs/grain/spec-0.1.md)) |
| `crates/grappe-cli` | Mis de côté : les commandes de `grain-format`, et la somme complexe de ballons mesurés (`grappe-acoustics`) |
| `docs/grain/sa303` | Les éléments SA303 au format de cette spec, à empaqueter |
| `pieces/sa303` | Les fiches, relevés et modèle 3D de la SA303 : les tests les lisent, et sa graine en est faite |
| `grains` | Les graines proposées en ligne, par marque et par version ([mode d'emploi](grains/README.md)) |
| `gll` | Les GLL des constructeurs proposés en ligne, par marque et par version ([mode d'emploi](gll/README.md)) |
| `projects` | Les projets d'exemple proposés en ligne ([mode d'emploi](projects/README.md)) |
| `src-tauri` | Commandes, fichiers JSON de l'utilisateur, catalogue livré (`assets`) |
| `src/components/project` | L'espace de travail |
| `src/components/cluster-editor` | Montage d'une grappe : formulaire, accroche, enceintes |
| `src/components/library`, `src/components/sources` | Le navigateur de la bibliothèque, l'aperçu 3D d'une pièce et sa vignette |
| `src/components/part-editor` | Ce que partagent les éditeurs : fiche enregistrée seule, champs, listes de trous |
| `src/components/rigging-editor` | Les fenêtres de l'éditeur de bumper et de barre |
| `src/components/speaker-editor` | La fenêtre de l'éditeur d'enceinte : un onglet physique, un onglet acoustique |
| `src/components/array-viewer` | Vue 2D des charges |
| `src/stores`, `src/composables` | Bibliothèques, enregistrement automatique, annuler / rétablir (`useHistory`) |

Chaque domaine se compile et se teste seul, par exemple `cargo test -p grappe-rigging` :

```text
grappe-rigging      ne dépend d'aucun autre
grappe-loudspeaker  ne dépend d'aucun autre
grappe-measure      → grappe-loudspeaker
grappe-wave         ne dépend d'aucun autre
grappe-acoustics    → grappe-loudspeaker, grappe-wave
grappe-playback     ne dépend d'aucun autre
grappe-core         → réunit la statique, les enceintes et le son
```

La statique ne connaît pas le son, et le son ne connaît pas la statique : `grappe-acoustics`
reçoit des enceintes déjà posées (`SoundScene`), que `grappe-core` place à partir des grappes
calculées (`prediction`). Un calcul va dans le crate de son domaine ; `grappe-core` n'en
contient pas.

L'interface ne calcule jamais de physique : elle affiche ce que renvoie Rust. Elle ne
joue aucun son non plus : `src-tauri/src/player.rs` tient la carte son. Les
types de `src/lib/types` recopient ceux de `serde`.

## Commandes

```bash
pnpm install
```

```bash
pnpm tauri dev
```

```bash
cargo test --workspace
```

```bash
pnpm build
```

Fabriquer, vérifier et décrire un fichier `.grain` :

```bash
cargo run -p grappe-cli --bin grain -- pack docs/grain/sa303/sa303
```

```bash
cargo run -p grappe-cli --bin grain -- validate sa303.grain
```

```bash
cargo run -p grappe-cli --bin grain -- inspect sa303.grain
```

## Versions

Le numéro de version, le tag et `CHANGELOG.md` se font seuls, à partir des messages de commit :

| Début du message | Effet avant la 1.0 |
| --- | --- |
| `feat: …` | 0.7.0 → 0.8.0, sous « Nouveautés » |
| `fix: …`, `perf: …` | 0.7.0 → 0.7.1, sous « Corrections » ou « Performances » |
| `feat!: …` | Casse l'existant : 0.7.0 → 0.8.0, signalé en tête |
| `docs:`, `refactor:`, `test:`, `build:`, `ci:`, `chore:` | Ni version, ni ligne au changelog |

Un message sans type est refusé, par git (le crochet `.githooks` s'active avec `pnpm install`) et par
la CI.

1. Chaque push sur `main` lance les tests sur Mac, Windows et Linux, puis met à jour une pull request
   « release » : le prochain numéro et son changelog.
2. **La fusionner sort la version** : tag `vX.Y.Z`, installeurs Mac, Windows et Linux, puis publication.
   Si un installeur échoue, la release reste en brouillon : relancer les étapes échouées suffit.

Pour essayer les installeurs sans sortir de version : onglet *Actions*, *Version*, *Run workflow*. Le
numéro ne s'écrit que dans `package.json` ; `src-tauri` et `Cargo.lock` suivent.

Une application installée cherche la dernière release au lancement, et par *Rechercher les mises à
jour…* ; elle ne l'installe que sur demande. Les mises à jour sont signées : la clé publique est dans
`tauri.conf.json`, la clé privée dans les secrets du dépôt (`TAURI_SIGNING_PRIVATE_KEY` et
`TAURI_SIGNING_PRIVATE_KEY_PASSWORD`). Perdue, plus aucune application installée ne se met à jour.

Les installeurs ne sont pas signés par un compte Apple ou Microsoft : au premier lancement, macOS et
Windows demandent une confirmation.

## Autres modèles d'enceintes

- **Sub ou point source posé** : Bibliothèque, puis « Nouvelle pièce ».
- **Enceinte qui se monte en grappe, bumper, barre** : « Nouvelle pièce », ou une
  copie d'une pièce proche, puis reprendre ses cotes dans l'éditeur.

Une pièce en cours de saisie s'enregistre même si ses cotes ne ferment pas, mais le
solveur refuse alors toute grappe qui l'utilise (`check_joint`, `check_closure`).
Pour proposer une pièce en ligne, voir [grains/README.md](grains/README.md).

## Limites connues

- La prédiction est provisoire : la directivité horizontale et la voie grave ne
  sont pas mesurées, le vertical vient d'une simulation des guides, et les niveaux
  des subs et points sources sont relatifs. Le grave d'une line source ou d'une CCA est coupé
  au `Fs` de sa fiche, à 24 dB par octave : pente et phase supposées. Sous 160 Hz, tout ce qui
  joue s'additionne avec sa phase, celle des filtres et des distances ; au-dessus de 320 Hz, les
  grappes s'additionnent en énergie. La phase propre des haut-parleurs et du processeur n'est
  pas mesurée : un retard trouvé ici est un point de départ, à vérifier sur place.
- Les montages de subs (endfire, gradient, cardioïde retourné, en ligne ou en arc) supposent des
  caisses omnidirectionnelles et sans masquage : l'arrière s'annule mieux ici qu'en vrai.
- Le calcul d'ondes s'arrête à 175 Hz, plus bas si la scène est très étendue, et demande la phase
  réelle. Sous 125 Hz, l'absorption des matériaux est supposée la même qu'à 125 Hz, sauf celle d'un
  sol poreux. Une caisse n'y arrête pas le son. L'écoute, l'autofilter et les gains proposés gardent
  le calcul rapide.
- L'écoute suit la prédiction : champ direct et premières réflexions, sans réverbération, enceintes
  supposées plates. Chaque source reçoit L et R selon son matriçage ; les cartes, elles,
  supposent le même signal partout. On écoute tourné vers la scène, sans suivi de tête et sans réverbération.
  Au casque, la tête est celle d'un mannequin (KU100), rendue symétrique : ce n'est pas celle
  de l'auditeur, et l'avant peut encore se confondre avec l'arrière. Ce qui est au milieu
  arrive pareil aux deux oreilles et risque de rester dans la tête. Une sphère, l'ancien
  calcul, reste disponible pour comparer à niveau égal. Sur haut-parleurs, rien ne dépasse les
  deux enceintes, supposées à 30° de chaque côté. Pour voir en chiffres ce que chaque oreille
  reçoit, sans rien jouer : `cargo run -p grappe-core --example mesurer_ecoute -- projet.grappe x,y`.
- Un sub ou une point source n'a pas de calcul d'accroche.
- L'autofilter règle les line sources et les CCA des grappes, et les enceintes posées seules, sauf
  les subs. Une enceinte seule n'a qu'un filtre : il l'équilibre avec les autres et porte le timbre
  de la target, mais ne change pas sa couverture. Une point source montée en grappe n'est pas réglée.

## Licences

Copyright (C) 2026 les auteurs de Grappe.

| Quoi | Licence |
| --- | --- |
| L'application et les moteurs de calcul | [AGPL-3.0 ou ultérieure](LICENSE) : une version modifiée, même proposée en ligne, doit publier son code |
| `crates/grain-format` et les schémas JSON | [MPL-2.0](crates/grain-format/LICENSE) : utilisable dans tout logiciel, les fichiers modifiés restent ouverts |
| La tête mesurée (`crates/grappe-acoustics/data`), de l'université de York | [Apache 2.0](crates/grappe-acoustics/data/NOTICE.md) : à citer |
| La police [Geist](https://github.com/vercel/geist-font), livrée dans l'application | SIL OFL 1.1 |
| Le texte de la spec Grain | [CC BY 4.0](docs/grain/LICENSE) |

Les données de la SA303 (`pieces/sa303`, `grains`, `docs/grain/sa303`, `projects` : cotes, modèles 3D,
relevés) ne sont couvertes par aucune de ces licences : tous droits réservés.
