# Les GLL en ligne

Les GLL des constructeurs que l'application propose dans la bibliothèque, « Télécharger… ».
Les pièces entières, au format `.grain`, sont à côté, dans [`grains`](../grains/README.md).

```text
gll/manifest.json                    les marques, et la version proposée de chacune
gll/<marque>/<version>/manifest.json ses fichiers : id, nom, taille, empreinte, contenu
gll/<marque>/<version>/*.gll
```

## Ajouter ou mettre à jour une marque

```bash
node scripts/online.mjs gll add "Ma marque" 17 ~/Downloads/dossier-des-gll
```

L'outil copie les GLL, écrit les manifests et dit ce qui change. Les fichiers d'une version publiée
ne changent plus : une correction est une nouvelle version.

Il lit aussi chaque GLL (il faut donc Rust) pour écrire ce qu'il contient : ses modèles, leur type,
leurs cotes, leur masse, leur bande, leurs ouvertures, et ses bumpers. C'est ce que montre
l'application avant le téléchargement. Le nom affiché vient du nom du fichier, sans la marque, la
référence, la date ni la version ; il se corrige à la main dans le manifest, et une nouvelle version
le garde. Pour tout relire, noms compris, après un changement du lecteur de GLL :

```bash
node scripts/online.mjs gll describe
```

L'`id` relie un fichier d'une version à l'autre. L'outil le garde quand seuls la date ou le numéro
« V5.0 » du nom changent. Sinon il annonce un « nouveau » et un « disparu » : redonne l'ancien `id`
au nouveau dans le manifest, sans quoi personne ne verra la mise à jour.

```bash
node scripts/online.mjs check
```

La CI lance cette vérification, pour `gll` et `grains`, quand l'un des deux change.

## Ce qui arrive chez les utilisateurs

L'application lit ce dossier au tag de sa propre version, sur GitHub : un paquet n'arrive donc
qu'avec la version de Grappe qui suit. Lancée par `pnpm tauri dev`, elle lit celui
de la branche `main` : un paquet s'y voit dès qu'il est poussé, au plus tard après quelques minutes.

- Rien n'est dans l'installeur : un GLL se télécharge quand on le choisit, et son empreinte est
  vérifiée.
- Un GLL déjà importé qui a changé est signalé. On choisit de remplacer sa pièce, d'en faire une
  copie ou de la garder. Les projets gardent leur version et proposent la nouvelle.
- Hors connexion, seule cette liste manque.

## Copier le dépôt sans les GLL

Ils pèsent près d'un Go :

```bash
git clone --filter=blob:none --no-checkout git@github.com:Pierre-Green/Grappe.git && cd Grappe && git sparse-checkout set --no-cone '/*' '!*.gll' && git checkout main
```

## Avant de publier

- **Les droits** : ce dépôt est public. N'y mets que des fichiers que le constructeur t'autorise à
  redistribuer. Ils ne sont pas couverts par la licence de Grappe.
- **La taille** : GitHub refuse un fichier de plus de 100 Mo, et ce qui est poussé reste dans
  l'historique, même supprimé ensuite.
