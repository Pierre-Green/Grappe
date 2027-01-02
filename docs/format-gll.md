# Lire un GLL d'EASE

Le format GLL n'est pas publié. Voici ce qui en est compris, et comment chaque point a été
vérifié. Référence : 132 fichiers de version 6, de L-Acoustics, d&b, Meyer Sound et Adamson. Ils
s'ouvrent tous. Ils ne sont pas dans le dépôt : ce sont des données de constructeur.

Code : `crates/grappe-acoustics/src/gll`. Les tests écrivent leur propre GLL inventé.

## Ce que l'application en fait

- **Bibliothèque, « Importer… »** : chaque caisse choisie devient une enceinte, rangée sous sa
  marque, avec ses cotes, sa masse, sa bande, ses ouvertures, son modèle 3D et son ballon. Celle
  qui s'accroche à une autre devient une boîte de grappe, avec les angles du fichier ; les autres
  se posent.
- **Au même endroit, les bumpers** : les cadres d'accroche des boîtes choisies.
- **Un GLL déjà importé** : pour chaque pièce du même nom, au choix, remplacer celle de la
  bibliothèque, en faire une copie numérotée (« K2 (1) »), ou ne pas l'importer. Remplacer garde la
  marque, les étiquettes et les mesures ; un projet garde sa version et propose la nouvelle.
- **« Télécharger… »** : les mêmes imports, depuis les fichiers du dossier [`gll`](../gll/README.md),
  rangés par marque et par type, avec leurs modèles. Les graines de [`grains`](../grains/README.md)
  sont dans la même fenêtre.
  Grappe retient ce qui en vient (`gll-online.json`) et signale la version suivante.
- **Éditeur d'enceinte, « Fabriquer un ballon », « Fichier GLL »** : le ballon d'une caisse va
  sur une fiche existante. Les faces avant coïncident, même si les profondeurs diffèrent.

Le GLL est converti en `.grain` ordinaire ; le fichier d'origine n'est pas gardé.

| Repris | Pas repris |
|---|---|
| Niveau et phase, toutes directions, au 1/24 d'octave | Le niveau maximal |
| Plusieurs sources par caisse, leur place et leur orientation | Les autres préréglages que le premier |
| Les filtres du premier préréglage, donc le raccord entre les voies | Son retard commun (la note du ballon le donne) et son niveau : la réponse est ramenée à plat dans l'axe |
| Cotes, masse, dessin de la caisse | Les goupilles et les trous d'accroche de l'enceinte : absents du fichier |
| Angles entre deux boîtes, et le côté sur lequel elles tournent | L'angle propre entre un cadre et la première boîte |
| Cadres suspendus : masse, centre de gravité, trous de levage quand ils y sont | Leur charge admissible : absente du fichier. Les supports au sol |

La bande est prise à −6 dB du niveau médian dans l'axe. Une caisse qui ne monte pas à 1 kHz
est un sub.

Une boîte dont le plus petit angle est d'au moins 5° est une CCA, sinon une line source. Des
côtés droits et des angles de plus de 10° : une enceinte ordinaire, montée par paire, qui se pose.

Les versions qui se montent au-dessus et en dessous l'une de l'autre dans le fichier (K2 70 et
K2 110) prennent la même attache, « K2 » : elles se mélangent, même importées en deux fois. Un lien
dans un seul sens, comme K2 au-dessus de KARA II, n'est repris qu'entre des boîtes importées
ensemble. Toutes les boîtes reliées ont la même jonction proposée, celle qui tient dans la plus
petite : un adaptateur du constructeur n'est donc pas représenté. Un angle prévu pour une seule
paire est percé quand même, et signalé hors plage sur les autres.

**Le côté qui tourne.** Des boîtes à côtés droits (PANTHER, K1-SB) ne peuvent s'incliner qu'en
tournant sur l'arrière : la grappe s'ouvre devant. La charnière proposée est alors derrière, et la
barre qui règle l'angle, devant. Nos fiches n'ont qu'une charnière pour le dessus et le dessous :
dans un fichier où des boîtes des deux sortes se relient (K1 avec K2), toutes tournent sur
l'avant, et les caisses droites s'y croisent à l'arrière sur le dessin.

Un bumper prend la largeur, la profondeur, la hauteur et la place de son dessin. Quand le fichier
n'a pas de dessin (K1, K3), il prend la largeur et la profondeur de l'enceinte, faute de mieux.

L'enceinte et le bumper restent « à confirmer ». Leurs goupilles sont une proposition. La CMU d'un
bumper s'affiche « inconnue » : sa charge est donnée, mais jamais vérifiée. Certains fichiers
laissent aussi la masse du cadre à zéro (K3, KIVA II) : il ne pèse alors rien dans le calcul.

Refusés, avec une phrase : une autre version, une symétrie ou une grille jamais vue, une source
tournée et penchée à la fois, un filtre inconnu entre deux sources, une caisse sans ballon
(réponse parfaitement plate : barres, et six subs Adamson), et le sub arrière d'un montage
cardioïde, dont tout le son part vers l'arrière.

**À savoir.** EASE décrit une boîte de line array par un seul point, ou quelques-uns. Tout
près, dans l'aigu, c'est moins juste que les tranches de 6 cm d'un guide fabriqué ici.

## Le conteneur

Petit-boutiste. Un texte est une longueur `u16` puis de l'UTF-8. Un bloc est une
taille `u32`, elle comprise, deux `u16` de version, puis son contenu. Une liste est un bloc :
un nombre `u32`, puis des blocs.

- `EGLL`, `u32`, texte « EASE_GLL », version `u32`. Le premier bloc est à l'octet `0x3e`.
- Ce bloc : nom, `f64`, nom, `u32`, fabricant, cinq textes, `u32`, puis le bloc principal.
- Bloc principal : images, **types de caisses**, **cadres**, **accouplements**, un bloc,
  **définitions de sources**, un bloc, **filtres**, le reste.

**Type de caisse** : nom, détail, liste de sources (définition, x, y, z, angle de côté, angle
vers le haut, angle autour de l'axe, en m et en radians, nom, clé), liste de préréglages, dessin.
Les 96 derniers octets sont douze nombres : l'origine de la boîte du dessous quand les deux sont
droites (x, y, z), un point de référence, le centre de gravité, la masse, puis deux ouvertures,
souvent fausses et ignorées. L'origine d'une boîte est le point sur lequel elle tourne.

**Préréglage** : nom, clé, liste d'entrées {nom, `u32` nombre, autant de paires (clé de source,
clé de filtre), impédance}. Une source que le premier préréglage ne nomme pas ne joue pas.

**Dessin** : `u32` (1 : une moitié seulement, l'autre est son image), 8 octets, liste de points
(`u32`, x, y, z), liste de traits (`u32`, deux numéros de points). Les points se comptent à partir
de 1 ; un numéro négatif est l'image du point. Il n'y a pas de faces : elles sont retrouvées en
cherchant les contours fermés. Si elles ne ferment pas la caisse, l'application montre une boîte.

**Filtre** : nom, clé, liste de variantes ; la première est la neutre. Une variante : nom, clé, un
bloc {8 octets, `u32` polarité (1 : inversée), gain en dB, retard en s, étages}. Un étage de genre 1
est une section : genre (0 passe-bas, 1 passe-haut, 2 passe-tout, 4 cloche, 5 et 6 étagères), forme,
ordre, fréquence, famille (1 Butterworth, 2 Linkwitz-Riley), Q, gain. Un étage de genre 2 est un
tableau de valeurs complexes à pas constant depuis 0 Hz.

**Accouplement** : clé du dessus (caisse ou cadre), clé du dessous, un texte, liste d'angles
{étiquette, radians}.

**Cadre** : nom, `u32` (1 : suspendu, 0 : au sol), dessin, le point où tombe l'origine de la
première boîte, le centre de gravité, la masse, liste de trous {nom, x, y, z}, clé.

**Définition** : clé, puis un bloc : trois textes, deux fréquences, `u32`, le bloc des
directions, 12 octets, la **réponse dans l'axe**. Le bloc des directions : `u32`, un bloc
{symétrie, `u32` (1 : mesurée devant seulement), pas entre méridiens, pas le long d'un méridien}, le
nombre de directions, une réponse par direction. Un pas de 90° entre méridiens : seuls les plans
horizontal et vertical sont mesurés, le reste est interpolé en ellipse.

**Réponse** : `u32` lignes par octave, première fréquence, nombre de lignes, un bloc avec deux
flux, puis un retard en s. Les flux sont le niveau (0,01 dB) et la phase (0,001 rad).

**Flux** : un bloc `u32`, nombre de valeurs, nombre de mots de 16 bits, puis les bits, de poids
faible d'abord. Les valeurs sont des écarts à la précédente, par groupes de huit : quatre bits
disent la largeur moins un, puis huit écarts signés de cette largeur.

## Les conventions, et leur preuve

| Convention | Preuve |
|---|---|
| Phase totale = phase − 2πf × retard | C'est avec ce signe que la place des haut-parleurs se retrouve, à 2 à 5 cm près |
| Une direction est relative à l'axe ; la réponse dans l'axe la multiplie | Le CS1 est décrit en une source et en deux : les deux sommes s'accordent à 0,2 dB dans l'axe |
| x à gauche, y vers l'arrière, z en haut | Les versions « HF Right » et « HF Down » ont leur grave du côté attendu |
| Le méridien 0 est à gauche, 90 en haut | Le « 90L » est plus large à gauche, le « 90R » est son miroir |
| Symétrie 0 : ronde ; 1 : par quart, 0 à 90° ; 2 : haut et bas pareils, 0 à 180° ; 3 : gauche et droite pareils, 90 à 270° ; 4 : aucune | Même preuve, et le nombre de directions |
| Un angle de côté positif tourne à gauche, un angle vers le haut lève | Mêmes fichiers |
| Un angle autour de l'axe positif couche le haut vers la droite | Les d&b 10A et 10AL : le grave dessiné et le retard de l'aigu tombent du même côté |
| Polarité, retard et pentes des filtres | Au raccord des KSL, GSL et XSL, la somme dans l'axe perd 0,4 à 1 dB ; sans la polarité, 6 à 8 dB |
| Partie imaginaire des tableaux, prise telle quelle | Adamson P12P et P15P : 0,4 à 0,8 dB de perte, jusqu'à 17 dB avec l'autre signe |
| Un trou de levage et l'accroche d'un cadre | Sur les cadres d&b, l'avant et le dessus des boîtes tombent en face du dessin |
| La phase d'une source est prise à sa propre place | La somme des sources du SYVA et du CS1 |

Ordre des directions : tout le premier méridien, les deux pôles compris, puis les autres
sans les pôles.

Derrière le CS1, là où presque tout s'annule, les deux descriptions diffèrent de quelques dB, et
jusqu'à 14 dB à 70 Hz (−11 et −25 dB) : à ces niveaux, un petit écart de mesure compte
beaucoup. Sur les côtés, elles s'accordent à 2 dB.

Aucune comparaison avec EASE lui-même n'a été faite.
