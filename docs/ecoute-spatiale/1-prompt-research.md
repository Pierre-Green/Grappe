# Prompt pour Claude Research

À coller tel quel dans Claude avec le mode Recherche. Enregistre le rapport dans
`docs/ecoute-spatiale/recherche.md` : le second prompt s'appuie dessus.

---

Je développe un logiciel de prédiction pour la sonorisation de concert (line arrays, points sources, subs). Il a un mode écoute : on clique une place dans la salle en 3D et on entend un morceau comme il sonnerait là. Je veux en faire un vrai **mode casque / écouteurs**, crédible pour un ingénieur du son. Le rendu actuel ne me convainc pas.

Fais une recherche approfondie et rends un rapport qui permette de **choisir et d'implémenter** un modèle, pas un cours général.

## Ce qui existe

- Champ direct seul : pour chaque enceinte, distance, absorption de l'air, directivité, filtres et retards, sommés en complexe. Les différences de temps d'arrivée entre enceintes y sont donc déjà.
- Une matrice L/R en dB par enceinte.
- Tête = sphère rigide de 8,75 cm : retard interaural de Woodworth, ombre de Brown et Duda (1998), normalisée pour qu'une source de face reste intacte. Pas de pavillon, d'élévation, ni de distinction avant/arrière.
- Ni réflexion, ni réverbération, ni égalisation de casque, ni suivi de tête. Enceintes supposées plates.
- Réponse impulsionnelle par canal et par oreille, puis convolution en temps réel dans un moteur maison en Rust. Calculer une place prend 15 à 40 ms aujourd'hui.

## Contexte physique

- 2 à 60 enceintes ou plus, réparties en grappes, à 5–100 m de l'auditeur ; écarts d'arrivée de 0 à plus de 100 ms ; plein air et salles.
- L'auditeur regarde la scène. Les sources sont souvent en hauteur, parfois derrière lui (rappels, surround).
- Le logiciel connaît la position et l'orientation de chaque enceinte et les surfaces du public. Il ne connaît ni la salle complète, ni ses matériaux.

## Questions

1. **Précédence (effet Haas).** Seuils de fusion, de localisation dominante et d'écho selon le retard, le niveau et le type de signal (transitoires, voix, musique). Point essentiel : si les arrivées sont physiquement justes à chaque oreille, le cerveau de l'auditeur produit-il l'effet tout seul au casque ? Dans quels cas faudrait-il quand même traiter le signal, et quel est le risque de compter l'effet deux fois ?
2. **Localisation.** Rôle et domaine de fréquence des différences de temps, de niveau et des indices spectraux. Limites mesurées de la tête sphérique face à une HRTF. Retard interaural dans le grave comparé à l'aigu.
3. **HRTF.** Mesurée, générique, choisie par l'utilisateur ou individualisée : que gagne-t-on vraiment en localisation, en confusions avant/arrière, en coloration ? Compare les bases libres (par exemple SADIE II, HUTUBS, CIPIC, MIT KEMAR, ARI) : résolution, distance, bande, format SOFA, et **licence exacte avec lien**, compatible ou non avec une distribution dans un logiciel AGPL-3.0. Interpolation entre directions, alignement temporel, phase minimale plus retard, égalisation champ diffus ou champ libre.
4. **Externalisation.** Pourquoi le son reste « dans la tête » au casque. Part des réflexions précoces, de la réverbération, du mouvement de tête et de l'individualisation. Quel est le minimum de réflexions utile en plein air (le sol, par exemple) et en salle, sans inventer une acoustique que l'utilisateur prendrait pour une prédiction ?
5. **Réflexions et réverbération.** Méthodes proportionnées quand on ne connaît que quelques surfaces : sources images, queue statistique (RT60 saisi), réseau de retards, réponse mesurée. Cohérence interaurale d'un champ diffus. Rapport direct/réverbéré.
6. **Casques et écouteurs.** Compensation du casque : quand elle aide, quand elle nuit, sources de courbes utilisables et leurs licences. Cible diffuse, champ libre ou Harman, et interaction avec l'égalisation de la HRTF. Différences entre circum-aural et intra-auriculaire. Que se passe-t-il si le système applique déjà une spatialisation ?
7. **Niveau d'écoute.** On écoute à 70 dB un système prévu à 100 dB : faut-il compenser avec les courbes isosoniques (ISO 226), comment, et quels sont les pièges ?
8. **Nombreuses sources cohérentes.** Filtrage en peigne et sommation à deux oreilles, démasquage binaural, largeur apparente (IACC, LEV), stabilité de l'image quand L et R arrivent décalés. Une grappe peut-elle être rendue comme une seule direction, ou faut-il une HRTF par boîte ? À partir de quelle distance ?
9. **Subs.** Comment rendre le grave au casque, sans les vibrations du corps, et sans mentir sur la coïncidence avec les têtes ?
10. **Suivi de tête.** Gain démontré, latence maximale, et ce qui est accessible sur macOS (AirPods, par exemple), Windows et Linux.
11. **Existant.** Comment procèdent les outils pros et les moteurs publics (L-ISA, d&b Soundscape, EASE/EARS, ODEON, CATT, Steam Audio, Resonance Audio, 3D Tune-In, libmysofa, par exemple). Distingue ce qui est documenté de ce qui est supposé. Vers l'objet et le multicanal : direct binaural, ambisonie ou haut-parleurs virtuels ?
12. **Validation.** Mesures objectives (retard et niveau interauraux, erreur spectrale, IACC, C50/C80) et protocole d'écoute simple, à l'aveugle, faisable par 1 à 5 personnes.

## Rendu attendu

1. **Synthèse d'une page** : les trois changements qui apporteraient le plus au casque, dans l'ordre, et pourquoi.
2. **Tableau de décision** : effet, déjà présent dans mon modèle (oui, non, en partie), gain perceptif attendu, coût, risque de faux réalisme, priorité.
3. **Modèle recommandé**, en trois paliers (minimum, bon, ambitieux) : schéma de la chaîne, équations, valeurs numériques avec unités, ordre des traitements et longueurs de réponse.
4. **Données à embarquer** : nom, lien, version, taille, licence, attribution à écrire.
5. **Tests chiffrés** avec valeurs de référence et tolérances, prêts à devenir des tests automatiques.
6. **Ce qu'il ne faut pas faire**, et les idées reçues.
7. **Points incertains**, et ce qui les trancherait.

## Exigences

- Privilégie articles évalués par des pairs, normes, thèses et documentations officielles. Cite chaque valeur avec sa source et ses conditions de mesure.
- Quand les études divergent, donne la fourchette et l'explication probable. N'invente ni chiffre ni référence ; écris « non trouvé » si c'est le cas.
- Sépare clairement **physique** (ce qui arrive aux oreilles), **perception** (ce que le cerveau en fait) et **agrément** (ce qui sonne bien sans être juste).
- Écris en français, avec les termes anglais utiles entre parenthèses.
