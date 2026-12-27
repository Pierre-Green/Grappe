# Renommage SA303 → Grappe : inventaire

Rien n'est encore renommé. La liste ligne par ligne, avec la raison de chaque choix, est dans
[renommage-occurrences.csv](renommage-occurrences.csv) : 634 occurrences sur 564 lignes.

| Classe | Occurrences |
| --- | --- |
| Renommer | 300, dont 277 pour le nom du noyau |
| Garder | 300 : l'enceinte, ses pièces, ses données, ses essais |
| Douteux | 34, regroupées en 7 décisions ci-dessous |

Recherche faite dans tout le dépôt, hors `node_modules`, `target`, `dist`, `.git`,
`.claude`, `docs/audit`, les projets `.sa303` et les `frames*.json`. `sa3v` n'apparaît pas
dans le code. La classe est attribuée par règles puis relue ; le CSV sera relu une dernière
fois avant le commit.

## Douteux : à trancher

| # | Quoi | Où | Proposition |
| --- | --- | --- | --- |
| D1 | Identifiant Tauri `com.pierre.sa303` | `tauri.conf.json:5` | Le changer, **avec reprise automatique** du dossier de données (70 Mo) par copie, l'ancien restant en place. Il me faut l'identifiant voulu |
| D2 | Extensions `.sa303` et `.sa303part` | `project.rs`, `parts.rs`, `tauri.conf.json`, `useProject.ts`, docs | Écrire `.grappe` et `.grain` quand ces formats existeront (phases 1 et 3). Lire les anciens sans limite de durée. Au renommage, ne rien toucher |
| D3 | Marqueurs internes `sa303-project`, `sa303-parts` | `project.rs:22`, `parts.rs:24` | Les garder à vie pour la lecture : ils sont dans les fichiers existants |
| D4 | Exports `sa303-ansys-…json` | `AnsysExportDialog.vue:102`, lus par `Softwares/sa303_ansys` | Garder jusqu'à ce que les scripts Ansys, que tu veux conserver, acceptent les deux noms |
| D5 | `Settings::sa303_defaults()` | noyau, 9 occurrences | Renommer en `defaults()`. Les goupilles et tôles partent ensuite dans le type d'interface SA303, dans un commit à part |
| D6 | Export d'audit `docs/audit/sa303-audit-…` | `seed.rs:282` | Garder : c'est un ancien rapport |
| D7 | Dépôt GitHub `sa303` et dossier `Softwares/sa303` | hors du code | À toi de le faire. Le dossier du disque est référencé par d'autres outils |

## Renommer

- `crates/sa303-core` → `crates/grappe-core`, `sa303_core` → `grappe_core` ;
- paquet et bibliothèque Tauri `sa303`, `sa303_rigging_lib` → `grappe-app`, `grappe_app_lib` ;
- binaire `sa303-frame-batch` → `grappe-frame-batch` ;
- `package.json`, `index.html`, `APP_NAME`, `productName`, titre de fenêtre, README ;
- variables `SA303_CORPUS_IN/OUT` → `GRAPPE_CORPUS_IN/OUT`, dossier temporaire de test ;
- CI, commandes `cargo test -p sa303` des docs, `Cargo.lock`.

Aucune commande Tauri ne porte le nom SA303. `src-tauri/Cargo.lock` semble inutilisé
depuis que le dépôt est un workspace : à vérifier avant de le retirer.

## Garder

Identifiants `sa303-isophase`, `sa303-cca`, `sa303-bumper`, `sa303-bumper-bar`, l'attache
« SA303 », les modèles 3D, le projet de dimensionnement, les données de test, les fonctions de
test comme `sa303_bar()`, les commentaires sur la vraie boîte, `docs/audit`,
`docs/audit-charges-jonction.md`, `Softwares/sa303_ansys`, `Softwares/fusion_scripts`,
`Rigging`.

## Données SA303 encore dans le noyau

À sortir après le renommage, un commit par ligne, efforts identiques à chaque fois.

| Quoi | Où | Destination |
| --- | --- | --- |
| Goupille Ø12, Rm 1000, section 0,86 ; flancs 4 mm ; barre 10 mm ; Rm 510 | `settings/model.rs` | type d'interface SA303 |
| Largeur 1200 mm par défaut | `speaker/model.rs` | supprimée ; les anciennes fiches la reçoivent à la migration |
| Identifiants et tailles par défaut du lot de cadre | `frame.rs` | arguments obligatoires du binaire |
| « 400 Hz pour les SA303 » | `acoustics/predict.rs:122` | données de l'élément |
| Champs `up660`, `up680` | géométrie des trous | noms neutres, anciens noms lus en alias |
| Largeurs et marges de dessin des barres du bumper | `bumper/rigging.rs:121-125` | données du bumper |
| Arcs de splay SA303 | `seed.rs` | restent des données de test |

Les cotes, masses, centres de gravité et angles sont déjà dans des fichiers JSON.

## Déroulé proposé

1. Commit d'état des lieux du travail en cours (question 1).
2. Branche `renommage-grappe`. Rejouer la référence, `cargo test` et la compilation du front.
3. `git mv`, puis remplacements. Un seul commit, aucun calcul modifié.
4. Rejouer : tests et empreintes identiques. Ouvrir les projets existants.
5. Une ligne du tableau précédent par commit, avec la même vérification.
