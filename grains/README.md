# Les graines en ligne

Les pièces entières, au format `.grain` ([docs/format-pieces.md](../docs/format-pieces.md)), que
l'application propose dans la bibliothèque, « Télécharger… », à côté des GLL. Une graine contient
des enceintes avec leur son et leur modèle 3D, et toute leur accroche. Aucune enceinte n'est livrée
dans l'application : la SA303 est ici.

```text
grains/manifest.json                       les marques, et la version proposée de chacune
grains/<marque>/<version>/manifest.json    ses fichiers : id, nom, taille, empreinte, contenu
grains/<marque>/<version>/*.grain
```

La même structure que [`gll`](../gll/README.md), et le même outil : les règles sur les versions, les
`id` et la taille y sont décrites.

## Ajouter ou mettre à jour une marque

Dans l'application, « Envoyer… » sur une pièce fabrique le `.grain`. Mets dans un dossier toutes
celles de la marque, puis :

```bash
node scripts/online.mjs grains add "Ma marque" 1.0 ~/Downloads/dossier-des-graines
```

Une pièce doit garder son identifiant d'une version à l'autre : c'est ainsi que l'application sait
laquelle remplacer.

## La SA303

Ses fiches, relevés et modèle 3D sont en clair dans `pieces/sa303`, que lisent aussi les tests. Après
un changement, refais sa graine, puis publie-la sous un nouveau numéro :

```bash
mkdir -p /tmp/graines && cargo run --release -p grappe-cli --bin parts -- pack pieces/sa303 /tmp/graines/SA303.grain
```

```bash
node scripts/online.mjs grains add "Sound Agency" 1.1 /tmp/graines
```

Un test vérifie que la version proposée a les mêmes fiches que `pieces/sa303`. Garde le dossier
`1.0` : c'est par lui que l'application reconnaît la SA303 que livraient les versions jusqu'à 0.9.0.

## Essayer avant de pousser

Sers la racine du dépôt, puis lance l'application dessus :

```bash
python3 -m http.server 8123 --bind 127.0.0.1
```

```bash
GRAPPE_ONLINE=http://127.0.0.1:8123 pnpm tauri dev
```

## Avant de publier

Ce dépôt est public : n'y mets que ce que tu as le droit de redistribuer. Les données de la SA303 ne
sont pas couvertes par la licence de Grappe, tous droits réservés.
