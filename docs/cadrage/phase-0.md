# Phase 0 : cadrage

Aucun code applicatif modifié. Livrés : [conventions](../conventions.md),
[spec Grain 0.1](../grain/spec-0.1.md), [schémas](../grain/schemas/),
[inventaire du renommage](renommage.md), et les questions en fin de page.

## 1. État du code

Le programme fait déjà bien plus que ce que suppose la mission : statique, prédiction 3D,
FIR automatiques, import de mesures, assistant de mesure et banc simulé, projets,
bibliothèque de pièces. Il faut donc le découper, pas repartir de zéro.

| Crate prévue | Ce qui existe | Ce qui manque |
| --- | --- | --- |
| `grain-format` | Archives ZIP avec empreintes, limites de taille et migrations ; import de mesures | Le format Grain |
| `grappe-core` | Solveur, vérifications, bumper, pull-back, exports Ansys et cadre | Rien ; à renommer et à vider des données SA303 |
| `grappe-rigging` | — | Adaptateur, compatibilité par interfaces, états affichés |
| `grappe-acoustics` | Air ISO 9613-1, scène, zones, moteur par découpe de la bouche | Ballons complexes, somme complexe entre voies, voisines, calage |
| `grappe-filters` | FIR, PEQ, gains par boîte, optimisation | IIR par canal, retard ; objectif et sorties de la phase 7 |
| `grappe-cli` | Un binaire de lot | `validate`, `inspect`, `pack` |
| `grappe-app` | Application complète | Branchement sur les nouvelles crates |

Deux points d'architecture :

- **`grappe-measure`.** Le balayage et le banc de mesure n'ont pas de place dans le découpage
  de la mission. Je propose une crate à part.
- **Pas de cycle.** Le moteur acoustique lit aujourd'hui les filtres. `grappe-acoustics`
  recevra une réponse complexe par canal, sans connaître `grappe-filters`.

Je propose de garder le moteur acoustique actuel à côté du nouveau jusqu'à validation.
L'actuel n'utilise ni la phase mesurée ni le niveau absolu, et additionne le grave autrement.
En échange, il traite le champ proche de la bouche, ce qu'un ballon seul ne sait pas faire
(conventions, §7). La réponse proposée : découper une source haute en tranches grâce à
`radiating_height_m`, puis vérifier contre le ballon à la distance de mesure.

## 2. Vérifications faites

| Vérification | Résultat |
| --- | --- |
| `cargo test --workspace` sur une copie | 295 réussis, 0 échec, 5 ignorés (exports à la demande) |
| Référence des efforts et de l'acoustique | 151 grappes, 1 091 jonctions, 3 grappes refusées. Deux passages identiques à l'octet |
| Lot de cadre | 12 295 configurations, une exécution |
| Schémas JSON | 7 schémas, 46 cas valides et invalides conformes, plus l'exemple de la mission |
| Signe du splay, `e^(+jωt)` | déjà ceux de la mission |

Les empreintes et le programme qui les produit sont dans [reference/](reference/). Le
programme est en `.txt` pour ne pas entrer dans la compilation avant la phase 1. Les
empreintes valent pour cette machine et pour le code non commité du 23 décembre 2026.

**Non vérifié :** la compilation du front, un export AFMG réel, la phase des exports VACS,
le texte même des normes AES69 et AES75.

## 3. Réserves de l'audit de septembre 2026 encore présentes

L'audit confirme le modèle d'efforts, à 2·10⁻⁹ près. Ces points restent dans le code. Je n'y
touche pas sans ton accord.

| Réf. | Constat | Effet |
| --- | --- | --- |
| C1 | L'effort axial est partagé 50/50 entre ancrage et verrou | un des deux peut recevoir jusqu'à 68 % de plus que calculé |
| C2 | Le résidu de moment est faux avec un pull-back | jusqu'à 14,8 kN·m calculés sur 62 grappes ; 7,5·10⁻⁹ N·mm sans pull-back. C'est le contrôle qui est faux, pas un déséquilibre démontré |
| C3 | L'alerte d'inversion de la charnière teste le signe avec la gravité | alerte à interpréter avec prudence |
| C5 | Les efforts exportés changent de signe et de repère entre vol et stack | l'adaptateur doit en tenir compte |
| C6 | En stack, le basculement n'est pas vérifié | aucun état « conforme » possible en stack |
| C7 | Un pull-back dégénéré renvoie 0 | une valeur non calculable passe pour une tension nulle |
| C8 | Les barres arrière (2,32 kg) ne sont pas comptées | dépend de ce que contient la masse de 83,695 kg |

S'y ajoutent des valeurs par défaut contraires à la règle « absent = non vérifié » : bumper et
barre sans masse comptés à zéro, limite de boîtes absente lue comme « pas de limite ». Je
propose que l'adaptateur les bloque **avant** le solveur, sans toucher à ses formules.

## 4. Ce qui a changé par rapport à la mission

L'exemple d'`element.json` de la mission passe le schéma tel quel. La spec y ajoute :

- la grille, les fréquences, l'origine et la calibration d'un ballon, sans lesquelles il est
  inutilisable ;
- `passive`, séparé de `input` ;
- une règle de phase : elle part du centre de rotation, sinon la position d'un haut-parleur
  décentré compte deux fois ;
- un type d'interface, qui nomme le modèle de calcul capable de le résoudre.

L'exemple de la mission retire des sources `hf` et `mf` qu'il ne déclare pas. Le schéma ne
voit pas ce genre d'erreur ; `grain validate` la signalera. L'exemple livré déclare `hf`.

## 5. Questions ouvertes

Réponses du 23 décembre 2026 : 1, commit sur une branche ; 2, licence open source qui protège
(voir le [README](../../README.md)) ; 3, `audio.grappe.app` ; 4, 550 mm ; 5, inchangé ; 6, 10,5° ;
8, pas de limite pour l'instant ; 11, afficher `non vérifié`, corrections plus tard.
Les autres restent ouvertes.

### Bloquantes pour la phase 1

1. **Travail en cours.** Environ 195 fichiers ne sont pas commités (60 modifiés,
   65 supprimés, 70 nouveaux). Le renommage a besoin d'un point de départ propre. Est-ce que
   je commite tout tel quel d'abord, sur `main` ou sur une branche ?
2. **Licences.** Laquelle pour le code, laquelle pour le format ? Une clause non commerciale
   n'est pas de l'open source au sens de l'OSI. Le dépôt GitHub est déjà public, sans
   licence : personne n'a donc le droit de le réutiliser.
3. **Identifiant de l'application** et reprise des données (D1), et accord sur les autres
   points douteux du [renommage](renommage.md).

### Données de la SA303

4. **Hauteur avant : 500 ou 550 mm ?** Le code, les tests et le modèle Fusion disent tous
   550 (« sans la peinture »). Je n'ai trouvé 500 nulle part.
5. **Coupure 12 pouces / coaxial : 400 ou 600 Hz ?** Piste : dans le code, le raccord est à
   400 Hz et les FIR n'agissent qu'à partir de 1,5 × 400 = 600 Hz. Les deux nombres
   pourraient désigner ces deux choses.
6. **Angle : 10° ou 10,5° ?** Le code, les tests et la CAO disent 10,5 ; le solveur refuse 10.
   Le trou est-il bien percé à 10,5 ?
7. **Angles par variante : interdiction ou conseil ?** Aujourd'hui c'est un conseil. Une
   interdiction refuserait la grappe existante « Grappe droite 12u », en CCA à 0°.
8. **Nombre maximal de boîtes par configuration ?** Aucune limite dans le code. Les projets
   vont jusqu'à 14 en vol et 5 en stack ; le lot de cadre, jusqu'à 16 et 5. Ce sont des
   usages, pas des limites.
9. **Masse de 83,695 kg :** barres arrière comprises ou non ?
10. **Les deux 12 pouces** partagent-ils le même volume ? Si oui, couper l'un change la charge
    de l'autre, et leurs ballons ne sont plus indépendants.

### Calcul

11. **Réserves C1, C2, C6, C7 :** les corriger dans le noyau, dans une phase à part, ou les
    signaler seulement ? Tant qu'elles restent, je propose d'afficher `non vérifié` pour
    l'ancrage et le verrou, pour tout stack et pour toute grappe avec pull-back.
12. **Autofilter.** Le 22 décembre, nous avons décidé : FIR de 5,33 ms, atténuation seule,
    aucun steering. La mission demande gain, délai, IIR et 2 048 coefficients, soit 21,3 ms de
    latence en phase linéaire. Laquelle vaut pour la phase 7 ?
13. **Entre deux grappes,** la mission demande une somme complexe ; le code additionne en
    énergie. Proposition : complexe par défaut, énergie au choix.
14. **Distance du banc de mesure.** À 4 m par exemple, le champ lointain vertical s'arrête vers 3,2 kHz.
    Quelle distance est possible ?

### Format

15. **`kind: "cmu"`** désigne quoi ? Dans le code, CMU veut dire charge maximale utile.
16. **Taille des projets.** Un ballon complet pèse 137 Mo. D'accord pour embarquer un `.grain`
    réduit au 1/24 d'octave, qui cite l'original ?

## 6. Phase 1, après validation

Renommage selon l'inventaire, sortie des données SA303 du noyau, puis `grain validate`,
`inspect`, `pack` et trois exemples synthétiques. Fini quand les empreintes de référence sont
inchangées et que les anciens projets s'ouvrent.
