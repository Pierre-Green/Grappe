# Mode casque crédible pour un logiciel de prédiction de sonorisation : recherche et modèle à implémenter

Le changement qui apportera le plus à votre mode casque est de remplacer la tête sphérique par une HRTF mesurée appliquée enceinte par enceinte (SADIE II, sous Apache-2.0, compatible AGPL-3.0), dans une chaîne casque « propre » (spatialiseur du système coupé, égalisation champ diffus). Viennent ensuite le suivi de tête, puis un minimum de réflexions (sol, queue diffuse) explicitement étiquetées comme hypothèses. N'ajoutez aucun traitement « effet Haas » : si les arrivées sont justes à chaque oreille, c'est le cerveau de l'auditeur qui produit l'effet, y compris au casque.

## TL;DR

- **Priorité 1 : HRTF mesurée par enceinte et chaîne casque propre.** Utiliser SADIE II D1 (KU100), 48 kHz, 256 points, en champ diffus, interpolée et alignée en temps. On obtient d'un coup l'élévation, l'avant/arrière, l'ITD qui dépend de la fréquence et un timbre réaliste. Couper le spatialiseur de l'OS. Le surcoût de calcul reste dans le budget actuel de 15 à 40 ms.
- **Priorité 2 : suivi de tête.** C'est le levier le mieux démontré contre les confusions avant/arrière et la perte d'externalisation des sources frontales. Visez moins de 40 ms entre le mouvement et le son, et jamais plus de 60 ms. AirPods via CMHeadphoneMotionManager sous macOS 14 et plus ; tracker dédié (MIDI/OSC/UDP) sous Windows et Linux.
- **Priorité 3 : réflexions minimales, affichées comme supposées.** En plein air, une réflexion de sol par enceinte, réglable (béton, herbe, public). En salle, une queue statistique calée sur un RT60 et un volume saisis. Sa cohérence interaurale est tirée de la HRTF elle-même et son niveau de la puissance acoustique des enceintes. Le tout est désactivable et clairement séparé du « champ direct prédit ».

---

## 1. Synthèse d'une page

**Diagnostic du rendu actuel.**

- *Physique.* Votre modèle a déjà le plus difficile : la somme complexe des arrivées, avec retards, directivités, filtres et absorption de l'air. Les peignes, les écarts de temps entre grappes et les échos des délais sont donc déjà physiquement présents.
- *Perception.* Il lui manque ce que le cerveau utilise pour placer ces arrivées dans l'espace :
  - les indices spectraux du pavillon (élévation, avant/arrière) ;
  - un retard interaural qui dépend de la fréquence ;
  - un signal qui varie quand la tête bouge ;
  - un minimum d'énergie réfléchie.
- La sphère de Woodworth donne un retard interaural indépendant de la fréquence. Or le modèle de Kuhn (1977, JASA 62:157-167) prévoit, pour une sphère rigide, `ITD_BF = (3a/c)·sin θ` sous 500 Hz et `ITD_HF = (2a/c)·sin θ` au-dessus d'environ 2 kHz, soit un rapport de 3/2. Votre rendu sous-estime donc l'ITD dans le grave (voir l'annexe, Q2).
- Sans pavillon, une enceinte de rappel placée derrière et une enceinte en façade produisent les mêmes indices interauraux : c'est le « cône de confusion ».

**Les trois changements, dans l'ordre.**

1. **HRTF mesurée appliquée à chaque enceinte, et chaîne casque propre** (gain le plus large, coût faible).
   - Chaque boîte reçoit sa propre paire de filtres d'oreille selon sa direction dans le repère de la tête, avant la somme complexe.
   - On gagne ainsi l'élévation des grappes suspendues, la distinction avant/arrière (imparfaite sans suivi de tête), l'ombre de tête réelle et la dispersion de l'ITD.
   - Il faut en même temps :
     - égaliser la HRTF en champ diffus ;
     - demander à l'utilisateur de couper Spatial Audio (Apple), Windows Sonic ou Dolby Atmos for Headphones ;
     - proposer une égalisation de casque facultative.
   - Pourquoi en premier : rien d'autre n'est crédible sans indices spectraux. Le suivi de tête et les réflexions s'appuient sur la HRTF.
2. **Suivi de tête** (gain démontré, coût moyen).
   - Hendrickx et al. (2017, JASA 141:2011-2023), avec des HRTF non individuelles, montrent que les mouvements de tête suivis augmentent nettement l'externalisation, surtout pour les sources frontales et arrière, et que cet effet persiste après l'arrêt du mouvement.
   - Brimijoin, Boyd et Akeroyd (2013, PLoS ONE 8(12):e83068) rapportent 65 % d'essais externalisés pour des signaux fixes dans le monde pendant que la tête bouge, toutes proportions de mélange tête présente/absente confondues.
   - Pourquoi en deuxième : les sources de concert sont surtout frontales, là où l'externalisation statique échoue le plus. Begault et Wenzel (1993) observent que les stimuli latéraux sont presque toujours externalisés, alors que les stimuli frontaux ou arrière sont beaucoup plus souvent perçus dans la tête.
3. **Réflexions minimales et étiquetées** (gain réel, risque de faux réalisme).
   - La revue de Best et al. (2020, Trends in Hearing 24) désigne la réverbération et les contingences sensorimotrices (le lien entre mouvement et son) comme les indices clés de l'externalisation. L'individualisation de la HRTF et la cohérence visuelle ne la renforcent que dans certaines conditions.
   - Pourquoi en troisième : c'est le seul des trois changements qui ajoute de l'information que le logiciel ne connaît pas. Il doit donc rester une hypothèse visible.

**À ne pas faire en priorité.** HRTF individualisée, compensation isosonique, réseau de retards (FDN) sophistiqué : gain incertain ou relevant de l'agrément, pour un risque d'erreur élevé.

---

## 2. Tableau de décision

Légende — P : physique, Pe : perception, A : agrément.

| # | Effet | Déjà présent ? | Gain perceptif attendu | Coût | Risque de faux réalisme | Priorité |
|---|---|---|---|---|---|---|
| 1 | Arrivées multiples, peignes, écarts entre grappes (P) | Oui | Déjà acquis | — | Faible | Conserver |
| 2 | Précédence / effet Haas (Pe) | Oui, implicitement (le cerveau le fait) | Aucun si on ajoute un traitement ; négatif si on le simule | Nul | **Élevé si simulé** (comptage double) | Ne rien ajouter |
| 3 | HRTF mesurée par enceinte : pavillon, élévation, avant/arrière (P) | Non | Très élevé | Faible (une FFT par boîte et par oreille) | Faible | **1** |
| 4 | ITD dépendant de la fréquence (P) | Non (Woodworth constant) | Moyen (grave latéral) | Inclus dans 3 | Faible | 1 (via 3) |
| 5 | Extension basse fréquence de la HRTF (P) | En partie (la sphère est juste dans le grave) | Moyen (subs) | Faible | Faible | 1 |
| 6 | Égalisation champ diffus de la HRTF (P/Pe) | Non (normalisation sur la source de face) | Moyen (timbre) | Faible | Faible | 1 |
| 7 | Coupure du spatialiseur de l'OS (P) | Non | Élevé (évite une double HRTF) | Très faible (consigne et test) | — | **1** |
| 8 | Égalisation du casque (P) | Non | Variable : + si mesurée sur le même type de tête, − si mal inversée | Faible à moyen | Moyen | 2 (option) |
| 9 | Suivi de tête (Pe) | Non | Très élevé pour l'externalisation et l'avant/arrière | Moyen | Faible | **2** |
| 10 | Réflexion de sol en plein air (P) | Non | Moyen (externalisation, timbre) | Faible (une image par boîte) | Moyen (dépend du sol et du public) | **3** |
| 11 | Réflexions précoces des surfaces connues (P) | Non | Moyen | Moyen | Moyen | 3 (bon) |
| 12 | Queue statistique avec RT60 saisi (P supposée) | Non | Élevé pour l'externalisation | Moyen (longue convolution) | **Élevé** si non étiquetée | 3 |
| 13 | Cohérence interaurale du champ diffus (P) | Non | Moyen (largeur, enveloppement) | Faible | Faible | Avec 12 |
| 14 | HRTF au choix de l'utilisateur (parmi N) (Pe) | Non | Faible à moyen, très variable selon l'auditeur | Faible | Faible | Bon |
| 15 | HRTF individualisée (Pe) | Non | Incertain pour l'externalisation, réel pour l'avant/arrière | Élevé | Faible | Ambitieux |
| 16 | Compensation isosonique ISO 226 (A) | Non | Agrément (équilibre du grave à bas niveau) | Faible | **Élevé** (fausse la balance tonale prédite) | Option désactivée par défaut |
| 17 | Vibrations corporelles des subs (Pe) | Non | Non reproductible au casque | — | — | Afficher l'avertissement |
| 18 | Rendu ambisonique et rotation (P approchée) | Non | Permet un suivi de tête bon marché | Moyen à élevé | Moyen (erreurs d'ordre en aigu) | Ambitieux |

---

## 3. Modèle recommandé

### 3.0 Conventions communes

- Fréquence d'échantillonnage interne : `fs = 48 000 Hz`.
- Vitesse du son : `c = 331,3 + 0,606·T` m/s, avec T en °C ; c = 343,4 m/s à 20 °C.
- Repère de la tête :
  - x vers l'avant (le nez), y vers la gauche, z vers le haut ;
  - azimut φ positif vers la gauche, élévation δ positive vers le haut ;
  - convention SOFA « spherical », en degrés.
- L'orientation de la tête est un quaternion `q`. Par défaut, la tête regarde le point de visée de la scène (le centre de la façade, à hauteur de la tête de l'auditeur).
- Pour chaque enceinte i, en tenant compte de `q` :
  - vecteur `r_i = p_i − p_tête` ;
  - direction dans la tête `u_i = q⁻¹ · r_i/|r_i|` ;
  - distance `d_i = |r_i|`.
- Spectre direct existant (inchangé) : `S_i(f) = D_i(f, angle) · F_i(f) · A_air(f, d_i) · (1/d_i) · e^{−j2πf(d_i/c + τ_DSP,i)}`.

### 3.1 Palier MINIMUM (à livrer d'abord)

**Chaîne :**
```
pour chaque place cliquée :
  pour chaque canal programme k (L, R du morceau) :
    pour chaque enceinte i (avec le gain de matrice M_k,i) :
      S_i(f)                                 # déjà calculé
      (h_L,i, h_R,i, τ_L,i, τ_R,i) = HRTF(u_i)   # interpolée, alignée en temps
      Y_L,k(f) += M_k,i · S_i(f) · H_L,i(f) · e^{−j2πf τ_L,i}
      Y_R,k(f) += M_k,i · S_i(f) · H_R,i(f) · e^{−j2πf τ_R,i}
    BRIR_L,k = IFFT(Y_L,k) ; BRIR_R,k = IFFT(Y_R,k)
  moteur temps réel : out_L = Σ_k x_k ∗ BRIR_L,k ; out_R = Σ_k x_k ∗ BRIR_R,k
  puis égalisation casque facultative (filtre statique, identique sur L et R ou propre à chaque oreille)
```

**Points clés :**

- **La matrice L/R en dB par enceinte disparaît du calcul binaural.** Elle était un substitut de l'ILD : la conserver en plus de la HRTF compterait l'ombre de tête deux fois. Ne gardez que la matrice de routage programme → enceinte (`M_k,i`).
- **Jeu de HRTF par défaut :** SADIE II D1 (KU100), version 48 kHz / 24 bits / 256 points, égalisée en champ diffus par le fournisseur (Armstrong et al. 2018, Applied Sciences 8(11):2029 : « all measurements are diffuse field equalised »). Il couvre 8802 directions pour les têtes artificielles. Distance de mesure : 1,2 m du centre de la tête (Genelec 8010, Armstrong et al. 2018 et fiche du jeu de données de York).
- **Interpolation alignée en temps :**
  1. Hors ligne, estimer pour chaque HRIR le début τ₀ : premier échantillon dépassant −20 dB du pic, après passe-bas à 3 kHz, avec affinage sous-échantillon par interpolation parabolique.
  2. Avancer chaque HRIR de τ₀ (HRIR alignée).
  3. En ligne, trouver les 3 directions mesurées qui encadrent `u_i`. Le maillage est une triangulation de Delaunay sur la sphère, calculée hors ligne.
  4. Poids barycentriques `w₁ + w₂ + w₃ = 1` ; `h = Σ w_n·h_aligné,n` ; `τ = Σ w_n·τ₀,n`.
  5. L'alignement conserve la dispersion résiduelle (ITD plus grand dans le grave), que perdrait une décomposition en phase minimale avec un ITD unique.
- **Extension basse fréquence :**
  - En dessous de `f_c = 200 Hz`, remplacer progressivement (fondu en cosinus sur l'octave 100-200 Hz) la HRTF par `|H| = |H(f_c)|` lissé, avec la phase d'un retard pur `τ_BF = (3a/c)·sin θ_lat`, `a = 0,0875 m`.
  - θ_lat est l'angle latéral : `sin θ_lat = u_y`.
  - Justification : sous ~200 Hz la tête est acoustiquement petite, l'ILD tend vers 0 et l'ITD vers l'asymptote de Kuhn. Les mesures sont en outre peu fiables dans le grave, à cause de la réponse limitée des haut-parleurs de mesure.
- **Retard d'oreille :**
  - Les arrivées physiques `d_i/c` sont référencées au centre de la tête.
  - `τ_L,i` et `τ_R,i` sont les débuts d'onde de la HRIR interpolée, mesurés par rapport au centre de la tête. Dans SADIE, ils sont relatifs à l'instant de référence de la mesure : soustraire le τ₀ moyen des deux oreilles pour la direction frontale.
- **Taille de FFT :** `N = 2^⌈log₂(fs·(t_max − t_min) + 256 + L_filtres)⌉`. Pour 100 ms d'écart entre arrivées : N = 8192 (170 ms). Pour 300 ms : N = 16384. Les HRIR de 256 points sont complétées par des zéros jusqu'à N.
- **Coût estimé :** 60 boîtes × 2 oreilles × 1 FFT réelle de N = 16384, soit quelques ms avec rustfft. Le budget actuel de 15 à 40 ms est tenu (estimation à mesurer, voir le test T12).
- **Hygiène de la sortie :**
  - Signaler et faire désactiver Spatial Audio / « Spatialize Stereo » (macOS), Windows Sonic / Dolby Atmos for Headphones / DTS Headphone:X (Windows), et tout virtualiseur PipeWire (Linux).
  - Test intégré à la mise en route : un sinus de 500 Hz est envoyé uniquement à gauche. Si l'utilisateur l'entend aussi à droite ou « devant », un virtualiseur ou un crossfeed est actif.
- **Sortie :** aucun limiteur et aucune normalisation dépendant de la place. Un gain de lecture global unique est fixé par l'utilisateur, pour que les différences de niveau entre places restent audibles.

### 3.2 Palier BON

Il ajoute au palier minimum :

**a) Suivi de tête par grille de BRIR précalculées.**

- Précalculer les BRIR pour des lacets (yaw) de −180° à +180° par pas de 2°, soit 180 orientations, avec tangage et roulis à 0.
- Coût : 180 × (15 à 40 ms) ≈ 3 à 7 s sur un cœur, environ 1 s sur 8 cœurs, en tâche de fond après le clic.
- Mémoire : 180 × 4 IR × 16384 échantillons × 4 octets ≈ 47 Mo (canaux programme L/R × 2 oreilles).
- En temps réel, sélectionner les deux lacets voisins et les fondre linéairement par bloc de 256 échantillons (5,3 ms). Cela double la convolution pendant le fondu.
- Budget de latence entre mouvement et son : cible < 40 ms, limite 60 ms.
  - Brungart et al. (ICAD 2005) : seuils de détection à 70 % d'environ 60 ms sans référence, et jusqu'à 36-38 ms avec une référence à faible latence.
  - Lindau (2009) : seuil minimal de 52-53 ms ; moyenne de 107,63 ms (écart-type 30,39 ms), sans effet du stimulus ni de la réverbération.
  - Rappin et al. (Forum Acusticum 2023) trouvent des seuils médians de 195,0 à 206,7 ms selon la vitesse de rotation (latence minimale du système : 31,73 ± 4,88 ms), mais des seuils de 44 ms pour les sujets les plus exigeants, et recommandent une latence totale inférieure à 40 ms.
- Recentrage : un bouton « recentrer » et un recentrage lent automatique (constante de temps d'environ 20 s) contre la dérive des gyroscopes MEMS.

**b) Réflexion de sol (plein air) par sources images.**

- Pour chaque boîte, une image miroir sous le plan du sol (ou du public) : `p_i' = (x, y, −z_i)` si le sol est à z = 0.
- Hauteur d'oreille `h_r` : 1,2 m assis, 1,65 m debout (valeurs de travail à exposer dans l'interface).
- Spectre réfléchi : `S_i'(f) = D_i(f, angle_image) · F_i(f) · A_air(f, d_i') · R(f) / d_i' · e^{−j2πf(d_i'/c + τ_DSP,i)}`, rendu avec la HRTF de la direction de l'image (élévation négative).
- R(f) au choix de l'utilisateur, toujours affiché :
  - « dur » (béton, scène) : R = 0,95 ;
  - « herbe » : R(f) passe-bas, d'environ 0,9 sous 200 Hz à environ 0,5 au-dessus de 1 kHz (valeurs de travail ; un modèle d'impédance de Delany-Bazley serait plus juste) ;
  - « public debout » : réflexion désactivée au-dessus de 300 Hz (le corps masque le sol en incidence rasante).
- Ces coefficients sont des hypothèses d'ingénierie, non des valeurs mesurées issues de cette recherche.

**c) Égalisation de casque facultative.**

- Avec SADIE II, utiliser les réponses du Beyerdynamic DT990 fournies avec la base : « .wav files, .sofa files, DT990 Headphone IRs and anthropomorphic data ».
- Avec HUTUBS, utiliser les réponses des Sennheiser HD800S (96 sujets) et HD650 (64 sujets).
- Inversion régularisée : `EQ(f) = H*(f) / (|H(f)|² + β(f))`, avec β = 10^(−30/10) entre 50 Hz et 8 kHz, montant jusqu'à 10^(−10/10) à 16 kHz.
- Lissage au 1/3 d'octave, gain maximal +12 dB, version en phase minimale.
- Pour les autres casques, importer un fichier d'égalisation paramétrique fourni par l'utilisateur (format AutoEq « ParametricEQ.txt »), sans embarquer les mesures (voir la section 4).

**d) Choix de la HRTF par l'utilisateur.** Proposer 4 à 6 jeux sous licence compatible : SADIE II D1 et D2, quelques sujets humains SADIE II et HUTUBS, MIT KEMAR. Ajouter une procédure de choix rapide (§5.3).

### 3.3 Palier AMBITIEUX

**a) Queue de salle statistique.**

- Entrées : RT60 par octave, de 125 Hz à 4 kHz, et volume V (m³), saisis ou importés d'une mesure.
- Absorption équivalente (Sabine) : `A(f) = 0,161·V / T60(f)` (m²).
- Puissance acoustique de chaque boîte : `W_i(f) = ∮ I_i dS`, obtenue en intégrant le ballon de directivité connu.
- Densité d'énergie réverbérée stationnaire : `w_rev(f) = 4·Σ_i W_i(f) / (c·A(f))`.
- Pression quadratique : `p²_rev = ρc²·w_rev`, soit un niveau `L_rev = L_W,tot + 10·log10(4/A)` dB.
- Enveloppe : `e(t, f) = exp(−6,91·(t − t₀)/T60(f))` pour t ≥ t₀.
  - t₀ = arrivée directe la plus précoce + retard de la première réflexion connue (calculé par source image sur les surfaces connues), ou 20 ms par défaut.
  - Montée en cosinus sur 10 ms.
- Synthèse :
  - deux bruits blancs gaussiens indépendants n₁ et n₂ ;
  - filtrés par bande (octaves ou tiers d'octave, banc à reconstruction parfaite) ;
  - mis en forme par e(t, f) et normalisés pour que `∫ h²_tail dt` corresponde à `p²_rev/p²_direct`, rapporté à l'énergie de la BRIR directe.
- Cohérence interaurale cible, tirée de la HRTF embarquée (cohérente avec la tête choisie, sans chiffre externe) :
  `γ(f) = Re{Σ_n w_n H_L(Ω_n,f) H_R*(Ω_n,f)} / √(Σ w_n|H_L|² · Σ w_n|H_R|²)`, avec w_n les poids de quadrature de la grille.
- Mélange par bande : `L = cos(α)·n₁ + sin(α)·n₂`, `R = cos(α)·n₁ − sin(α)·n₂`, avec `α(f) = ½·arccos(γ(f))`. On obtient ainsi une cohérence `cos 2α = γ`.
- Puis appliquer l'égalisation champ diffus de la tête : |H_DF| moyen, égal à 1 si la HRTF est déjà en champ diffus.
- Rapport direct/réverbéré attendu : `D/R = (r_c/r)²` avec `r_c = 0,057·√(Q·V/T60)`. Il sert de vérification du calcul ci-dessus, et non de second calcul.
- Ce modèle de Sabine est stationnaire et ignore la décroissance du niveau réverbéré avec la distance, que décrit la « théorie révisée » de Barron (non revérifiée ici).
- Étiquette obligatoire dans l'interface : « Champ réverbéré supposé (RT60 = … s, V = … m³) — non prédit ».

**b) Réflexions précoces des surfaces du public** (gradins, balcons connus) : sources images du premier ordre, coefficient de réflexion réglable, visibilité testée par lancer de rayons simple.

**c) Ambisonie d'ordre supérieur pour le suivi de tête à faible coût.**

- Encoder chaque arrivée (boîte et image) dans une réponse ambisonique d'ordre N = 3 à 5 par canal programme : `a_nm,k(t) = Σ_i M_k,i · s_i(t) · Y_nm(u_i)`, avec s_i la réponse impulsionnelle directe de la boîte.
- Rotation de tête : matrice de rotation des harmoniques sphériques, (N+1)² × (N+1)², par bloc.
- Décodage binaural statique en MagLS (moindres carrés en module au-dessus d'environ 2 kHz).
- Limite physique : un ordre N n'est exact que jusqu'à environ `f ≈ N·c/(2π·a)`, soit environ 1,9 kHz pour N = 3. Au-dessus, la localisation repose sur le décodeur MagLS, au prix d'un étalement spatial.
- Ce palier remplace la grille de lacets quand il faut aussi le tangage et le roulis, ou une latence plus basse.

**d) Individualisation :** choix guidé parmi 96 sujets HUTUBS, ou import d'un SOFA personnel (mesure, ou calcul par éléments de frontière à partir d'un scan).

### 3.4 Ordre des traitements et longueurs (récapitulatif)

```
[hors ligne] SOFA → conversion vers un format binaire maison (+ NOTICE) : HRIR alignées 256 pts @48 kHz,
             τ₀ par direction et par oreille, triangulation, γ(f) du champ diffus, |H_DF|(f)
[par place]  1. géométrie → u_i, d_i (et images)       2. S_i(f) (existant)
             3. HRTF interpolée + extension BF + e^{−j2πfτ}  4. somme complexe par oreille et par canal programme
             5. IFFT → BRIR directe (N = 8192 à 16384)      6. [option] + queue (longueur ≈ 1,0 × T60 max, ≤ 3 s)
             7. [bon] répéter pour 180 lacets
[temps réel] 8. convolution partitionnée non uniforme (premier bloc 128-256 éch.)
             9. fondu entre lacets   10. égalisation casque (FIR 512-1024 pts, phase minimale)   11. gain global
```

Ordre de grandeur des longueurs :
- HRIR : 256 points (5,3 ms) ;
- BRIR directe : 170 à 340 ms ;
- queue : jusqu'à 3 s, soit 144 000 échantillons. C'est ce qui impose la convolution partitionnée.

---

## 4. Données à embarquer

| Donnée | Lien | Version | Taille | Licence (exacte) | AGPL-3.0 ? | Attribution à écrire |
|---|---|---|---|---|---|---|
| **SADIE II D1 (KU100)**, 48 kHz, 24 bits, 256 points, SOFA | https://www.york.ac.uk/sadie-project/database.html ; Zenodo DOI 10.5281/zenodo.12092466 | v2-2 (18-06-2024) | Non trouvée. Estimation calculée : 8802 dir. × 2 × 256 × 4 octets ≈ 18 Mo en float32 | « Copyright 2018, University of York. Licensed under the Apache License, Version 2.0 » | **Oui** (Apache-2.0 est compatible avec la GPLv3 et l'AGPLv3 dans ce sens) | Fichier NOTICE : « This product includes data developed at The Audio Lab, University of York, UK (Cal Armstrong, Lewis Thresh, Gavin Kearney) as part of the SADIE Project. » + mention des modifications + citation d'Armstrong et al. 2018 |
| SADIE II D2 (KEMAR) et sujets humains (2818 ou 2114 directions) | idem | v2-2 | Estimation ≈ 18 Mo (D2) | idem | Oui | idem |
| SADIE II, réponses de casque DT990 | idem (incluses dans chaque sujet) | v2-2 | Petite | idem | Oui | idem |
| **HUTUBS** (96 jeux, 440 directions mesurées et 1730 simulées, 1,47 m, réponses HD800S et HD650) | https://doi.org/10.14279/depositonce-8487 | Publication 2019 | Non trouvée. Estimation : 440 × 2 × 256 × 4 ≈ 0,9 Mo par sujet (si 256 points) | « provided under the free culture CC BY license … https://creativecommons.org/licenses/by/4.0/ » | Oui (la FSF juge CC BY 4.0 compatible avec la GPLv3) | « HUTUBS HRTF database, F. Brinkmann et al., TU Berlin, CC BY 4.0 » + citation de Brinkmann et al. 2019 (JAES) + modifications |
| **MIT KEMAR** (710 positions, de −40° à +90°, 1,4 m, 44,1 kHz) | sound.media.mit.edu (page d'origine non consultée) | 1994 | Petite | « provided without any usage restrictions. It is requested that you cite Gardner and Martin (1995) » (texte reproduit par le dépôt tiers stereoffice/myhead-heads ; page MIT d'origine non consultée) | Oui | Citation de Gardner et Martin, JASA 97(6):3907-3908, 1995 |
| CIPIC (45 sujets, 1250 directions, 200 points ≈ 4,5 ms, 44,1 kHz) | Page UC Davis (non consultée directement) | Release 1.0 / 1.2 | Petite | « The Regents of the University of California hereby grant users permission to reproduce and/or use materials … for any purpose — educational, research or commercial » ; la notice de copyright est obligatoire | Oui, avec la notice | « Copyright (c) 2001 The Regents of the University of California. All Rights Reserved » + Algazi et al. 2001 |
| ARI (> 250 sujets, 1550 positions, de −30° à +80°, 256 points à 48 kHz, DTF disponibles) | https://projects.ari.oeaw.ac.at/research/experimental_audiology/hrtf/database/hrtfBtESOFA.html | — | — | Page ARI : CC BY-SA 3.0 Unported. L'écosystème SONICOM indique **CC BY-SA 4.0** pour ARI (2019-2023) : **conflit** | CC BY-SA 3.0 : **non** compatible GPL ; CC BY-SA 4.0 : compatible avec la GPLv3 dans un seul sens | Ne pas embarquer ; téléchargement par l'utilisateur |
| Princeton 3D3A (extensions BF modélisées, variantes en champ diffus ; 0,76 m de distance de mesure, Sridhar, Tylka et Choueiri, AES 2017) | 3d3a.princeton.edu | — | — | « made available to the public under a Creative Commons Attribution 4.0 International License » (page du 3D3A Lab) | Oui (CC BY 4.0) | Citation de Sridhar et al. 2017 + mention CC BY 4.0 |
| ITA (RWTH), CHEDAR | — | — | — | CC BY-NC-SA 4.0 | **Non** (clause non commerciale) | Ne pas embarquer |
| Mesures de casques AutoEq | https://github.com/jaakkopasanen/AutoEq | — | ~4 Go (dépôt) | Le **code** est sous MIT ; les **mesures** n'ont pas de licence propre. Les conditions de Rtings interdisent d'en faire une base ; oratory1990 interdirait l'usage commercial (non vérifié directement) | **Non** pour les données | Import par l'utilisateur seulement |

**Bibliothèques :**
- Steam Audio (Apache-2.0 pour tout le code, SDK et plugins, depuis la v4.5.2 annoncée par Valve le 19 février 2024 ; v4.8.1 ; lit les SOFA) : réutilisable.
- 3D Tune-In Toolkit : LGPL-3.0-only depuis février 2026 ; les versions antérieures restent sous GPLv3. Compatible AGPL.
- libmysofa et Resonance Audio : licences non vérifiées dans cette recherche.

Recommandation : un convertisseur SOFA hors ligne écrit en Rust, pour ne pas dépendre de HDF5 à l'exécution, avec empreinte SHA-256, LICENSE et NOTICE copiés tels quels.

Mise en garde : les anciennes versions de SADIE portaient une licence non commerciale de York. Les mises à jour 1.3 et 1.4 (2020) ont changé la licence et ses métadonnées. N'embarquez que la v2-2 et conservez son LICENSE.txt. Ce tableau n'est pas un avis juridique.

---

## 5. Tests chiffrés (prêts à automatiser)

Conditions communes : fs = 48 kHz, T = 20 °C (c = 343,4 m/s), a = 0,0875 m, sauf indication contraire.

### 5.1 Tests objectifs

| ID | Test | Référence | Tolérance |
|---|---|---|---|
| T1 | Source unique à 0°/0°, 20 m, tête de face | ITD = 0 ; ILD (bande 0,2-8 kHz) = 0 dB | ± 1 échantillon (20,8 µs) ; ± 0,3 dB (asymétrie résiduelle du KU100) |
| T2 | Asymptote de l'ITD dans le grave à 90°, via l'extension BF | Kuhn : 3a/c = **764 µs** | ± 10 µs (IPD/ω moyenné sur 50-150 Hz) |
| T3 | Modèle de sphère conservé en référence : Woodworth à 90° | (a/c)(π/2 + 1) = **655 µs** ; à 45° : **380 µs** | ± 1 µs (test du code existant) |
| T4 | ITD à large bande à 90° avec SADIE D1 | ITD de la même direction extraite par le convertisseur, même méthode (seuil à −20 dB, passe-bas 3 kHz) | ± 10 µs ; plage plausible de 600 à 800 µs (W&K 1989 : asymptotes d'environ 700 µs en HF et 780 µs en BF chez un sujet humain) |
| T5 | Interpolation : on retire une direction mesurée et on l'interpole à partir des voisines | Spectre mesuré | Erreur spectrale moyenne `ESD = mean_f |20 log10(|Ĥ|/|H|)|` < 1 dB de 0,2 à 8 kHz, < 3 dB de 8 à 16 kHz (tolérance proposée) ; ITD ± 15 µs |
| T6 | Champ diffus : moyenne énergétique pondérée sur la sphère de \|H\|² (HRTF en champ diffus) | 0 dB | ± 0,5 dB par tiers d'octave, de 100 Hz à 16 kHz |
| T7 | Deux boîtes identiques, même distance, même direction | +6,02 dB à toutes les fréquences | ± 0,05 dB |
| T8 | Même chose, l'une retardée de 1 ms | Creux du peigne à f = 500, 1500, 2500… Hz | ± 1 bin ; profondeur > 30 dB |
| T9 | Ordre d'arrivée : source à gauche (90°) | début d'onde L < début d'onde R ; niveau L > niveau R au-dessus de 2 kHz | Strict |
| T10 | **Non-double comptage de la précédence** : avance 0 ms et retard 10 ms, deux boîtes identiques à des azimuts symétriques | Énergie de la fenêtre [10, 15] ms = énergie de la fenêtre [0, 5] ms | ± 0,1 dB (aucune atténuation du retard n'est appliquée) |
| T11 | Absence de matrice L/R résiduelle | ILD calculée par la chaîne = ILD de la HRTF seule | ± 0,05 dB |
| T12 | Temps de calcul d'une place, 60 boîtes, N = 16384 | Budget actuel | ≤ 40 ms (minimum) ; ≤ 8 s pour 180 lacets sur un cœur (bon) |
| T13 | Réflexion de sol : boîte à 8 m de haut, oreille à 1,65 m, distance horizontale 30 m, R = 1 | Δt = (√(30² + 9,65²) − √(30² + 6,35²))/c = (31,514 − 30,665)/343,4 = **2,47 ms** ; premier creux à 202 Hz | ± 1 échantillon ; ± 1 bin |
| T14 | Queue : T30 par intégration inverse de Schroeder, par octave | RT60 saisi | ± 5 % |
| T15 | Cohérence de la queue : cohérence interaurale mesurée (fenêtres de 4096 points) | γ(f) cible | ± 0,05 par tiers d'octave |
| T16 | Niveau de la queue : rapport des énergies réverbérée et directe | `(r_c/r)²` avec Q issu du ballon | ± 1 dB |
| T17 | IACC (ISO 3382-1) : `IACC = max_{|τ|≤1 ms} |∫p_L(t)p_R(t+τ)dt| / √(∫p_L²∫p_R²)` | Source unique de face, sans queue : IACC > 0,9 ; queue seule : IACC proche de la valeur moyenne de γ sur 0,5-2 kHz | ± 0,05 |
| T18 | C50 et C80 : `C_te = 10·log10(∫₀^te p² / ∫_te^∞ p²)` sur la BRIR (moyenne L/R) | Calcul analytique : impulsion directe d'énergie E_d + queue exponentielle | ± 0,2 dB (seuil différentiel usuel de C80 dans l'ISO 3382-1 : 1 dB) |
| T19 | Latence entre mouvement et son, mesurée avec un plateau tournant ou une photodiode et un micro | — | < 40 ms (cible) ; échec si > 60 ms |
| T20 | Égalisation casque : \|H_casque · EQ\| | 0 dB | ± 1 dB de 100 Hz à 8 kHz ; gain maximal ≤ +12 dB |

### 5.2 Protocole d'écoute à l'aveugle (1 à 5 personnes)

1. **Discrimination ABX** pour chaque changement (ancien rendu contre nouveau, avec ou sans réflexion de sol, etc.).
   - 16 essais par personne et par comparaison, ordre aléatoire, niveau égalisé à ± 0,5 dB (sonie LUFS à court terme).
   - Seuil de significativité à p < 0,05 : **≥ 12/16** (p = 0,038). Avec 20 essais : ≥ 15/20 (p = 0,021).
   - Extraits imposés : voix parlée sèche, caisse claire isolée (transitoires), mix pop complet.
2. **Localisation sur cibles.**
   - 12 directions virtuelles : 0°, ±30°, ±90°, ±150°, 180°, à 0° et +30° d'élévation.
   - Bruit rose, rafales de 250 ms ; réponse par clic sur une vue de dessus et un curseur d'élévation.
   - Métriques : taux de confusions avant/arrière (réponse dans l'hémisphère opposé, hors ±10° autour de 90°), erreur absolue d'azimut après correction des confusions, erreur d'élévation.
   - Comparer sphère, HRTF, puis HRTF + suivi de tête.
   - Repère : Wenzel et al. (1993) montrent qu'avec une HRTF non individuelle les confusions avant/arrière et haut/bas augmentent nettement au casque. Une fois les confusions résolues, la localisation reste comparable au champ libre pour 12 sujets sur 16.
3. **Externalisation :** échelle de 0 (dans la tête) à 3 (à la position de la source), sur 6 directions, avec et sans queue et suivi de tête.
4. **Plausibilité sur site :** quand c'est possible, comparer avec un enregistrement réalisé sur une tête artificielle à la même place, dans la même salle et sur le même système. C'est la seule référence qui tranche entre « juste » et « agréable ».
5. **Choix de la HRTF (palier bon) :** tournoi par paires parmi 4 à 6 jeux, sur la localisation avant/arrière d'une source à 30° et 150°. On retient celui qui donne le moins de confusions, et non celui qui « sonne le mieux ».

---

## 6. Ce qu'il ne faut pas faire, et les idées reçues

- **Ne pas simuler l'effet Haas.** Il ne faut ni atténuer les arrivées tardives, ni panoramiquer l'image vers la première arrivée, ni « fusionner » les retards. Ces expériences se font couramment au casque : stimuli ITD/ILD ou espace auditif virtuel filtré par HRTF (Brown, Stecker et Tollin 2015, JARO 16:1-28). Le cerveau de l'auditeur fusionne, localise et supprime lui-même. Simuler l'effet le compterait deux fois et masquerait précisément ce que l'ingénieur veut entendre : un délai mal calé, un écho de rappel.
- **Ne pas garder la matrice L/R en dB en plus de la HRTF** : l'ombre de tête serait comptée deux fois.
- **Ne pas normaliser chaque place à niveau constant.** Les différences de niveau sont une information de la prédiction.
- **Ne pas présenter une queue de réverbération comme une prédiction.** L'étiqueter, l'afficher et permettre l'écoute A/B.
- **Ne pas appliquer une cible Harman en plus d'une HRTF en champ diffus.** La cible Harman est une cible de préférence (agrément), pas une référence de transmission. La combiner avec une HRTF en champ diffus fausse l'équilibre du grave et de l'aigu de la prédiction.
- **Ne pas laisser un spatialiseur système actif** : double HRTF, double suivi de tête (la tête serait compensée deux fois).
- **Ne pas compter sur les AirPods pour un usage critique sans mesurer la latence totale.** La latence audio Bluetooth s'ajoute entièrement au budget entre mouvement et son et n'est pas chiffrée ici ; elle peut à elle seule dépasser 60 ms. Pour le travail exigeant, préférer un casque filaire avec un tracker dédié.
- **Idée reçue : « une HRTF individuelle est indispensable pour externaliser ».** La revue de Best et al. (2020) place la réverbération et les mouvements de tête avant l'individualisation, qui ne renforce l'illusion que dans certaines conditions. L'individualisation aide surtout l'avant/arrière et l'élévation.
- **Idée reçue : « une grappe peut être une seule direction ».** Inutile ici, puisqu'une HRTF par boîte ne coûte qu'une FFT. C'est même faux en élévation de près : une ligne de 8 m vue à 50 m couvre 2·atan(4/50) = 9,1° ; à 20 m, 22,6°.
- **Idée reçue : « l'effet Haas, c'est 30 ms ».** Les seuils vont de 2 à plus de 100 ms selon le signal, la tâche et le critère (Brown et al. 2015).
- **Ne pas compenser automatiquement avec ISO 226.** Voir l'annexe, Q7 : le niveau réel au tympan est inconnu, et 100 phones sortent du domaine de validité de la norme.
- **Ne pas embarquer de données sous clause NC** (ITA, CHEDAR) ni les mesures AutoEq dans un logiciel AGPL.

---

## 7. Points incertains et ce qui les trancherait

| Point | État | Ce qui trancherait |
|---|---|---|
| Audibilité de la dispersion de l'ITD (alignement temporel contre phase minimale + ITD unique) pour des sources de concert | Non tranché dans cette recherche | ABX interne (§5.2) sur une source à 45° ou 60°, bruit et grosse caisse ; si ≤ 11/16, garder la phase minimale (plus simple) |
| Rôle respectif des réflexions précoces et de la réverbération tardive dans l'externalisation | Catic et al. (2015, JASA 138:1154) : les indices monauraux de réverbération suffisent pour une source latérale ; les fluctuations à court terme des indices binauraux suivent les notes d'externalisation. Pas de chiffre par condition trouvé | Test d'externalisation (§5.2-3) : sol seul, queue seule, les deux |
| Audibilité réelle des échos de délais dans un rendu sec, comparée à la salle | La réverbération peut masquer des échos ; un rendu sec peut les exagérer (non chiffré) | Enregistrement sur tête artificielle sur site, comparé au rendu |
| Licence ARI (CC BY-SA 3.0 ou 4.0) | Sources contradictoires | Écrire à l'ARI ; ne pas embarquer en attendant |
| Fréquence d'échantillonnage et longueur des HRIR de HUTUBS, distance et plage d'élévation de CIPIC, distance ARI | Non vérifiées (vraisemblablement 44,1 kHz et 256 points pour HUTUBS ; 1 m et −45° à +230,6° pour CIPIC) | Lire les métadonnées SOFA au moment de la conversion (l'outil doit les afficher) |
| Latence Bluetooth des AirPods sous macOS et fréquence réelle de CMHeadphoneMotionManager | Non mesurées ici. Exigences connues : macOS 14+ ; AirPods 3 et 4, Pro, Max, Beats équipés ; données d'un seul écouteur à la fois | Test T19 sur le matériel cible |
| Coefficients de réflexion du sol et du public | Hypothèses d'ingénierie | Mesures sur site (réponse impulsionnelle à 1,65 m au-dessus de l'herbe ou du public) |
| Formule ISO 226:2023 identique à celle de 2003 | Non vérifiée (norme payante) | Achat de la norme ; tests sur ses valeurs tabulées |
| Externalisation statique (sans suivi de tête) des sources frontales en hauteur | Littérature : faible à 0°, meilleure latéralement | Test §5.2-3 |

---

## Annexe — Réponses question par question

**Q1. Précédence.**
- *Seuils (perception) :*
  - Localisation sommée (image intermédiaire) : sous environ 1 ms, et surtout sous 0,5 ms.
  - Seuil d'écho de fusion pour des clics : environ 5 ms ; le retard est entendu dans 50 % des essais entre 5 et 9 ms (tableau de Litovsky et al. 1999, JASA 106:1633-1654).
  - Rafales de bruit de 1 ms au casque : 4 à 7 ms pour 4 sujets sur 6, alors que la dominance de localisation persiste au-delà de 10 ms (Litovsky et Shinn-Cunningham 2001, cités par Brown et al. 2015).
  - Parole : 30 à 40 ms pour un critère « écho gênant » (tableau de Litovsky 1999) et jusqu'à environ 50 ms (Haas 1951).
  - Musique : au-delà de 50 ms (Wallach 1949, cité dans PMC4522208).
  - Ensemble de la littérature : de 2 à plus de 100 ms.
- *Facteurs qui modifient ces seuils :*
  - la répétition élève le seuil (« buildup ») ;
  - un changement de configuration le fait chuter (« breakdown », surtout en présence d'ILD) ;
  - la séparation spatiale entre l'avance et le retard le réduit ;
  - l'information sous 1,5 kHz domine.
- Niveau : un retard plus fort peut l'emporter ; la valeur classique de Haas (environ +10 dB tolérés vers 10-30 ms) n'est pas revérifiée ici.
- *Au casque :* oui, l'effet se produit tout seul si les arrivées sont justes à chaque oreille. Les études de précédence utilisent elles-mêmes le casque.
- *Quand traiter quand même :* jamais pour « créer » l'effet. En revanche, il faut corriger ce qui fausse les indices dont il dépend : directions avant/arrière fausses (la sphère), absence de mouvement de tête, absence de réverbération.
- *Risque de double comptage :* il masque les défauts réels du système.

**Q2. Localisation.**
- *Physique et perception :*
  - L'ITD domine sous environ 1,5 kHz.
  - L'ILD domine au-dessus de 1,5 kHz (théorie duplex, valeur classique).
  - Les indices spectraux du pavillon, au-dessus d'environ 4-5 kHz, servent à l'élévation et à l'avant/arrière.
- *ITD de la sphère dans le grave et dans l'aigu :* `3a/c·sin θ` sous 500 Hz et `2a/c·sin θ` au-dessus d'environ 2 kHz (Kuhn 1977). Kuhn a dû porter a à 9,3 cm pour retrouver l'ITD de KEMAR dans le grave.
- *Mesures sur un sujet à 90° :* environ 780 µs dans le grave et environ 700 µs dans l'aigu (Wightman et Kistler 1989). L'écart grave-aigu approche 200 µs pour des sources modérément latérales.
- *Conséquence pour votre modèle :* à 45°, Woodworth donne 380 µs, contre 541 µs pour l'asymptote BF de Kuhn.
- *Limites de la sphère :* pas d'élévation, cône de confusion, ILD trop régulière. Aucun chiffre comparatif publié précis n'a été trouvé.

**Q3. HRTF.**
- *Non individuelle :* azimut robuste, mais davantage de confusions avant/arrière et haut/bas (Wenzel et al. 1993).
- *Individuelle :* gain surtout sur ces confusions et sur l'élévation ; gain incertain sur l'externalisation (Best et al. 2020).
- *Choix par l'utilisateur :* compromis raisonnable.
- Bases, licences et compatibilité : voir la section 4.
- *Traitements :*
  - interpolation barycentrique alignée en temps (§3.1) ;
  - phase minimale + ITD en option ;
  - égalisation champ diffus, pour que le casque (supposé réglé en champ diffus) ne double pas la coloration de l'oreille.

**Q4. Externalisation.**
- Le son reste dans la tête quand les indices sont incohérents : absence de réverbération, absence de dynamique liée à la tête, spectre étranger, et sources frontales (Begault et Wenzel 1993).
- Ordre d'importance (Best et al. 2020) :
  1. réverbération et mouvement de tête ;
  2. puis individualisation et cohérence visuelle.
- Minimum utile :
  - en plein air : la réflexion de sol, quand le sol est visible ;
  - en salle : une queue calée sur le RT60 et V, étiquetée, avec une cohérence interaurale cohérente avec la tête choisie.

**Q5. Réflexions et réverbération.** Méthodes, de la moins chère à la plus chère :
1. sources images sur les surfaces connues ;
2. queue statistique (§3.3) ;
3. FDN : seulement pour l'agrément, car sa densité et sa coloration ne se déduisent pas de la salle ;
4. réponse mesurée importée : la meilleure option quand elle existe.

Cohérence : `γ(f)` calculée à partir de la HRTF, et non la `sinc(kd)` de deux micros. Rapport direct/réverbéré : `(r_c/r)²`.

**Q6. Casques.**
- La compensation aide si elle est mesurée sur le même type de tête que la HRTF (DT990 pour SADIE, HD800S et HD650 pour HUTUBS), avec régularisation et lissage. Elle nuit si elle est fine et inversée en aigu, car la réponse varie avec le repositionnement du casque.
- Une cible en champ diffus est cohérente avec une HRTF en champ diffus. La cible Harman relève de l'agrément.
- Circum-aural : le casque excite en partie le pavillon de l'auditeur.
- Intra-auriculaire : contourne la conque et le conduit externe. La HRTF mesurée conduit bouché s'applique mieux, mais l'intra a besoin de sa propre égalisation (critère de couplage FEC de Møller 1992, référence classique non revérifiée ici).
- Spatialisation système déjà active : double HRTF, à couper (§3.1).

**Q7. Niveau d'écoute (agrément).**
- Formule d'ISO 226:2003, dont l'identité avec la version 2023 reste à vérifier :
  `A_f = 4,47·10⁻³·(10^{0,025·L_N} − 1,15) + [0,4·10^{(T_f+L_U)/10 − 9}]^{α_f}` ; `L_p = (10/α_f)·log10(A_f) − L_U + 94`.
- Correction à ajouter après une simple atténuation Δ = φ_d − φ_l : `C(f) = L_p(f, φ_d − Δ) − [L_p(f, φ_d) − Δ]`.
- Pièges :
  - le niveau réel au tympan est inconnu sans calibration ;
  - 100 phones sortent du domaine de validité (20-90 phones en 2003) ;
  - la correction est statique alors que la musique varie ;
  - elle se cumule avec la basse d'une cible Harman ;
  - elle fausse la balance tonale prédite.
- Option désactivée par défaut, affichée « agrément ».

**Q8. Nombreuses sources cohérentes.**
- Les peignes propres à chaque oreille sont déjà dans la physique, puisque la somme complexe se fait par oreille.
- La décoloration binaurale et le démasquage binaural (BMLD, jusqu'à environ 15 dB à 500 Hz pour N0Sπ, valeur de manuel non revérifiée) sont faits par le cerveau et n'appellent aucun traitement.
- Largeur : IACC précoce (0-80 ms) pour l'ASW ; énergie latérale tardive pour la LEV (ISO 3382-1).
- Quand L et R arrivent décalés de plus d'environ 1 ms, l'image bascule vers la première arrivée. C'est un comportement juste, et le suivi de tête stabilise l'ensemble.
- Une HRTF par boîte, toujours.

**Q9. Subs.**
- Rendre l'arrivée physique exacte (retard et phase) avec l'extension BF : ILD de 0 et ITD de Kuhn.
- Ne pas remonter le grave pour remplacer le toucher.
- Afficher : « vibrations corporelles non reproduites ; la perception du grave sera inférieure à celle du site ».
- La coïncidence entre têtes et subs reste juste, puisque les phases sont calculées et non retouchées.

**Q10. Suivi de tête.**
- Gain : Hendrickx 2017, Brimijoin 2013 (§1). Greif, Best et Baumgartner (2026, Trends in Hearing 30) trouvent que les mouvements de tête corrigent mieux les confusions avant/arrière que les ruptures d'externalisation.
- Latence : cible < 40 ms, maximum 60 ms.
- macOS : CMHeadphoneMotionManager (macOS 14+, annoncé à la WWDC23 ; AirPods Pro, Max, 3, 4, Beats) ; aucun accès aux capteurs des AirPods sous Windows ni Linux.
- Windows et Linux : trackers dédiés en MIDI ou OSC (Supperware Head Tracker 1, recommandé pour L-ISA), webcam via le protocole UDP d'OpenTrack (port 4242).

**Q11. Existant.**

Documenté :
- **d&b ArrayCalc System Auralization** (bêta, 22/09/2026) : rendu binaural temps réel du **champ direct** de la configuration, déplacement à la première personne, 20 positions d'écoute, comparaison d'instantanés. Votre approche est donc exactement celle du marché ; vous pouvez vous différencier par la HRTF par boîte, le suivi de tête et les réflexions étiquetées.
- **d&b vCore** : rendu binaural de Soundscape, 64 entrées, macOS et Windows.
- **L-ISA Studio** : moteur binaural gratuit (« Binaural Parametric »), suivi de tête en MIDI ou OSC.
- **EASE 5 (AFMG)** : EARS. Champ direct seul en JR, queue statistique en Standard, lancer de rayons AURA en Pro, fichiers BIR et B-format.
- **Steam Audio** : HRTF par SOFA, réflexions physiques, Apache-2.0.
- **3D Tune-In** : LGPL-3.0.

Non vérifié ici : ODEON, CATT, Resonance Audio (les méthodes internes de L-ISA et d&b, en particulier la HRTF utilisée, ne sont pas documentées).

Choix d'architecture :
- binaural direct par arrivée pour le rendu statique (minimum) ;
- grille de BRIR par lacet pour le suivi (bon) ;
- ambisonie d'ordre 3 à 5 avec MagLS (ambitieux).

Les « haut-parleurs virtuels » sont ici superflus : les sources sont déjà les enceintes réelles.

**Q12. Validation :** section 5.
