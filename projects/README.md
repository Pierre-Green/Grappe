# Les projets d'exemple

Ce que propose l'application dans Fichier › « Projets d'exemple… ». Elle lit ce dossier au tag de sa
propre version, comme [`gll`](../gll/README.md) et [`grains`](../grains/README.md). On en enregistre
une copie où l'on veut, et rien ne la relie ensuite à l'exemple : il n'a donc pas de version.

```text
projects/manifest.json    nom, description, taille, empreinte et enceintes de chaque projet
projects/*.grappe
```

## Ajouter ou retoucher un exemple

Enregistre le projet dans ce dossier, ou ouvre celui qui y est : il s'enregistre à chaque
modification. Puis remets le manifest à jour :

```bash
node scripts/online.mjs projects describe
```

Le nom, la description et l'ordre s'écrivent à la main dans `manifest.json` ; la commande les garde.
La CI refuse un exemple qui a changé sans elle, ou qui dépasse 100 Mo.

`Dimensionnement accastillage SA303.grappe` est aussi lu par des tests.

Pour essayer avant de pousser, sers la racine du dépôt comme le décrit
[`grains`](../grains/README.md#essayer-avant-de-pousser).

## Avant de publier

Ce dépôt est public : n'y mets que ce que tu as le droit de redistribuer. Un projet n'embarque pas
les morceaux à écouter.
