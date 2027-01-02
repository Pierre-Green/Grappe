# Matériaux : sources et limites

Recherche du 2027-01-02. Ce document ne recopie pas les tableaux de valeurs : pour la plupart, rien
ne dit que le dépôt, public, peut les redistribuer.

## Ce qu'on peut reprendre

| Source | Contenu | Droits |
|---|---|---|
| [BRAS](https://depositonce.tu-berlin.de/items/38410727-febb-4769-8002-9c710ba393c4), TU Berlin et RWTH | Absorption et diffusion par tiers d'octave, 20 Hz à 20 kHz | CC BY-SA 4.0 : citer, garder la licence, ranger à part |
| [Base d'absorption de la PTB](https://www.ptb.de/cms/ptb/fachabteilungen/abt1/fb-16/ag-163/absorption-coefficient-database.html) | Plus de 2000 matériaux par octave, parfois la diffusion | « Used as you like » sur la page ; la redistribution n'est pas nommée |
| [NRC, CBD-239](https://doi.org/10.4224/20328703) | Masse et fréquence critique de dix matériaux, courbes de traversée | [Lecture personnelle](https://nrc-publications.canada.ca/eng/copyright/) : demander |
| Nordtest NT ACOU 104, Nord2000 | Classes de résistance à l'air des sols | Non vérifiés |
| Articles du JASA (Attenborough 2011, Beranek 2006, Adelman-Larsen 2010) | Sols, public assis, public debout | © ASA : demander |

D'après la recherche, sans contrôle ici : les valeurs de BRAS sous 100 Hz sont extrapolées ou
ajustées, pas mesurées, et beaucoup de ses matériaux de salle sont estimés.

## Ce que ça dit de nos fiches

- Béton, parpaing, contreplaqué, acier : densités proches du tableau 1 de CBD-239.
- Verre : ce tableau donne une vitesse de plaque d'environ 4300 m/s, contre 5300 dans la fiche.
  Écart non expliqué.
- Verre et plancher : leur absorption est celle des lignes 194 et 393 de la PTB, lues dans une
  citation, pas dans le fichier d'origine.
- Herbe : 200 000 Pa·s/m² tombe au milieu des valeurs publiées. Une telle valeur dépend du modèle qui
  l'a ajustée ; le nôtre est celui de Wilson.
- Public debout : reste une estimation. La seule mesure trouvée est une courbe, pour 2,7 personnes/m².

## Ce que le calcul de traversée oublie

Il suppose un son de face. Contre les courbes de CBD-239 (figure 1, lues à l'œil, à quelques dB près) :

| Paroi | 125 Hz | 250 Hz | 500 Hz | 1 kHz | 2 kHz | 4 kHz |
|---|---|---|---|---|---|---|
| Béton 100 mm, NRC | 42 | 42 | 46 | 54 | 59 | 66 |
| Béton 100 mm, calcul | 46 | 52 | 58 | 64 | 70 | 76 |
| Contreplaqué 16 mm, NRC | 14 | 20 | 25 | 20 | 22 | 30 |
| Contreplaqué 16 mm, calcul | 19 | 25 | 31 | 37 | 43 | 49 |

Il y a deux causes : le son arrive de partout, et la paroi se met à plier avec lui au-dessus d'une
certaine fréquence (la coïncidence). Cette fréquence baisse quand l'épaisseur augmente. À traiter
avant de se servir des traversées dans le médium et l'aigu.

## Ce qui manque

- Toute mesure sous 100 Hz des surfaces courantes ;
- le public debout selon la densité ;
- la diffusion mesurée de matériaux ordinaires ;
- brique, rideau, moquette, sable, terre battue : aucune source d'origine trouvée.
