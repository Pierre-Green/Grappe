# Grappe : feuille de route vers une prédiction acoustique de salle complète (grave → aigu) en Rust

La recommandation est la suivante : un **hybride à trois étages**. (1) Un **solveur FDTD temporel** sur grille régulière, sur GPU via wgpu (f32), avec une référence CPU en f64, pour le grave jusqu'à 150–700 Hz selon la taille de la salle. (2) Un moteur **géométrique** : sources images « phasées » pour les premières réflexions, plus un tracé de rayons stochastique avec diffusion pour la queue. (3) Le **champ direct actuel de Grappe** reste l'ancre de niveau et de phase. Les trois sont raccordés par des filtres complémentaires et précalculés **par enceinte**, ce qui permet de changer retards, gains, filtres et polarités sans aucun recalcul.

## TL;DR

- **Architecture** : FDTD wgpu pour le grave (subs, modes, ombres derrière les balcons, seat-dip), sources images phasées et tracé de rayons sur BVH pour le médium-aigu, champ direct existant comme référence. Chaque réponse est stockée par enceinte, puis recombinée par bus quand l'utilisateur change le DSP. C'est la seule voie réaliste pour une petite équipe en Rust, et elle va plus loin qu'EASE 5. Dans les documents AFMG consultés, EASE 5 ne décrit aucun solveur ondulatoire : AURA y est un hybride « cone tracing + ray tracing stochastique ».
- **Ce qui est rapide et ce qui est long** : d'après mes calculs (à partir de débits publiés), une FDTD à 125 Hz sur un Zénith de 100 000 m³ demande environ 48 Mo et 5 à 20 s par source sur un portable. Les subs « sur site » en quelques secondes avec obstacles sont donc réalistes. En revanche, 1 kHz en ondulatoire sur 100 000 m³ demande environ 25 Go et plus d'une heure sur un GPU de bureau : c'est hors portée d'un portable.
- **Mode exploration** : un précalcul long, puis une grille de réponses graves (ambisonie d'ordre 1, échantillonnée à λ/4) sur les zones d'audience. Les premières réflexions sont recalculées exactement à chaque déplacement, et la queue tardive est paramétrique, sur une grille grossière. Le tout passe par la convolution partitionnée existante (ambisonie d'ordre 3 → KU100). Il faut promettre honnêtement des écarts de l'ordre de 1 à 2 JND au médium et de ±3 à 6 dB dans le grave, car l'incertitude sur les matériaux domine.

---

## 1. Synthèse d'une page : l'architecture recommandée

**Pourquoi la FDTD et pas la DG-FEM, la FEM ou la BEM ?** Treble, la référence commerciale ondulatoire, utilise une DG-FEM nodale (des maillages tétraédriques étanches, la mise au point des flux et des conditions aux limites, un code GPU lourd). Pour un développeur seul en Rust, une FDTD sur grille cartésienne présente trois avantages décisifs :
- elle se voxelise directement depuis des maillages sales, sans maillage tétraédrique étanche ;
- son noyau (stencil 7 ou 13 points) tient en environ 50 lignes de WGSL et dépend de la bande passante mémoire, ce qui la rend portable sur Metal, Vulkan et DX12 ;
- un code de référence MIT existe (PFFDTD, Brian Hamilton, Université d'Édimbourg, 2021) : stencil cartésien 7 points ou FCC 13 points, impédances dépendantes de la fréquence, moteurs CPU et CUDA en simple et double précision, correction de la surface en escalier.

**Pourquoi garder le géométrique au-dessus ?** Le coût de la FDTD croît en f⁴ : chaque octave supplémentaire coûte 8 fois la mémoire et 16 fois le temps. Au-dessus de quelques centaines de hertz dans une grande salle, seule l'acoustique géométrique est abordable. C'est ce que font Treble, Wayverb et tous les hybrides publiés.

**Pourquoi garder le moteur direct actuel comme ancre ?** Il est déjà validé contre l'analytique, il gère les ballons complexes GLL et .grain, et il est exact en phase. Le moteur de salle ne doit donc calculer que la **partie réfléchie** (réponse totale moins champ libre). Cela règle en grande partie le calage de niveau et de phase entre moteurs, qui est le problème classique des hybrides.

**Pourquoi précalculer par enceinte ?** L'acoustique de salle est linéaire et invariante dans le temps. Si l'on note h_i(x,t) la réponse de l'enceinte i au point x, alors p(x,t) = Σ_i (g_i * h_i)(x,t), où g_i regroupe le retard, le gain, l'EQ et la polarité. Un changement de DSP n'est qu'une recombinaison, sans nouvelle simulation. Déplacer une enceinte demande en revanche de recalculer cette enceinte seulement, à moins d'utiliser la réciprocité (voir §6).

**Séparation des modes :**

| Mode | Moteurs | Budget | Usage |
|---|---|---|---|
| Rapide (sur site) | Sabine/Eyring + sources images phasées (ordre 1–3) + FDTD grossière ≤ 160 Hz sur GPU | 1–30 s | subs, premières réflexions, RT/STI approchés |
| Précis (étude) | FDTD jusqu'à f_t + géométrique complet + diffraction | minutes → heures | cartes ISO 3382, RIR, validation |
| Exploration (écoute) | précalcul du mode précis sur une grille d'audience, puis rendu interactif | précalcul long, rendu < 50 ms par déplacement | auralisation 6DoF |

---

## 2. État de l'art : ce que font vraiment les logiciels

### 2.1 Tableau des logiciels

| Logiciel | Sous le capot (documenté) | Grave / ondulatoire | Licence | Remarques |
|---|---|---|---|---|
| **EASE 5 (AFMG), 4e édition** | Moteur Acousteer temps réel (champ direct), réflexions spéculaires temps réel jusqu'à l'ordre 20 (nouveauté de la 4e édition), cartographie statistique Sabine/Eyring, « Mapping with reflections » | Aucun solveur ondulatoire dans la documentation consultée | Propriétaire | La diffusion n'est prise en compte que dans AURA : « currently scattering information is used only in the AURA raytracing calculations » (historique des versions AFMG) |
| **AURA (module EASE)** | « hybrid Ray Tracing engine, which uses both a deterministic Image Model (Cone Tracing) and Stochastic Ray Tracing », développé avec l'ITA de la RWTH Aachen, réponses pleine longueur sans extrapolation de la queue | Géométrique seulement | Propriétaire | Le module EARS fait l'auralisation. AFMG Reflex calcule des coefficients de diffusion |
| **ODEON** | Hybride : sources images + « early scattering rays » sous l'ordre de transition, puis ray tracing/radiosité avec sources secondaires, « vector based scattering » et « reflection based scattering » (Rindel, Christensen) | Géométrique. Diffraction de bord par sources secondaires sur les premières réflexions | Propriétaire | Référence des consultants |
| **CATT-Acoustic / TUCT** | Cone tracing, trois algorithmes (rayons diffus stochastiques ou division des rayons diffus) | Géométrique | Propriétaire | |
| **Treble** | DG-FEM nodale (wave) + géométrique (sources images + ray radiosity), raccord à une fréquence de transition réglable | Oui (DG-FEM). Géométrie étanche requise | Propriétaire, SaaS | Transition 355 Hz dans une étude DTU, 5 kHz pour le jeu Treble10, 2 kHz pour FFASR |
| **Soundvision, ArrayCalc, MAPP 3D** | Champ direct. MAPP 3D modélise une réflexion du 1er ordre sur un « Ground Plane », avec une limite de 50 enceintes | Aucun | Propriétaire | Grappe joue déjà dans cette catégorie |
| **I-Simpa / SPPS** | Interface + codes SPPS (particules) et TCR (théorie classique) | Non | GPL-3.0-or-later | Université Gustave Eiffel |
| **Pachyderm** | Ray tracing + sources images, volumes finis (modes propres, diffusion), matrices de transfert | FVM | GPL-3.0-or-later | Plugin Rhino. Un comparatif commercial annonce « MIT », ce qui est **faux** : le dépôt dit GPL-3.0-or-later |
| **Wayverb** | Sources images + ray tracing stochastique + guide d'onde rectilinéaire (OpenCL) | Oui (DWM) | GPL-2.0 (voir §10) | « not under active development » |
| **PFFDTD** | FDTD cartésienne 7 points / FCC 13 points, impédances dépendantes de la fréquence, CPU/CUDA, multi-GPU | Oui | MIT | Forks actifs (ST-LINE, tobanteAudio) |
| **pyroomacoustics** | Sources images + ray tracing, salles polyédriques | Non | MIT (depuis 0.1.4) | v0.11.0 en décembre 2026 |
| **Steam Audio** | Réflexions par lancer de rayons, baking | Non | Apache-2.0 (depuis la 4.5.2, février 2024) | Orienté jeu |
| **gpuRIR, RAVEN, NoizCalc/SoundPLAN, Ramsete** | Sources images sur GPU (gpuRIR, boîtes rectangulaires) ; RAVEN (RWTH) géométrique ; outils environnementaux | Non | Licences **non vérifiées** ici | |

### 2.2 Où Grappe peut faire mieux, de façon crédible

1. **Le grave ondulatoire en local**, ce qu'EASE ne documente pas. C'est le vrai trou du marché : prédire l'interférence des subs, les modes, les ombres et le seat-dip sur un portable, sans cloud (contrairement à Treble).
2. **Une phase cohérente de bout en bout** : ballons complexes, sommation complexe et sources images phasées avec facteurs de réflexion complexes. La plupart des outils géométriques travaillent en énergie.
3. **La recombinaison DSP instantanée** grâce au précalcul par enceinte. Dans la documentation consultée, EASE recalcule AURA.
4. **L'exploration 6DoF interactive** avec la HRTF déjà intégrée.

Il ne faut **pas** espérer battre ODEON, CATT ou EASE sur la maturité des bases de matériaux, l'ergonomie de modélisation et la validation accumulée depuis des décennies (voir §12).

---

## 3. Méthodes ondulatoires pour le grave

### 3.1 Comparatif des méthodes

| Méthode | Précision / dispersion | Points par λ | Coût vs V, f_max | Impédance Z(ω) | Géométrie complexe | GPU | Difficulté en Rust | Verdict |
|---|---|---|---|---|---|---|---|---|
| Modes analytiques (boîte rectangulaire) | Exacte si la salle est une boîte | — | N_modes ∝ V f³ | Approchée (perturbation) | Non | inutile | Très facile | **Mode rapide, test** |
| FEM modale | Très bonne | 6–10 (P2) | Problème aux valeurs propres, N_modes ≈ (4π/3)V(f/c)³ | Amortissement modal approché | Oui (tétras) | Moyen | Difficile (solveur propre creux) | Petites salles seulement |
| FEM fréquentielle | Très bonne, mais pollution en haute fréquence | 6–10 | 1 système creux indéfini par fréquence | Exacte (Z(ω) direct) | Oui | Faible | Difficile (Helmholtz indéfini) | Non |
| FEM temporelle / éléments spectraux | Bonne | 4–6 | Explicite si la masse est condensée | ADE | Oui | Bon | Difficile | Non (pour l'instant) |
| **DG-FEM nodale (temporelle)** | Excellente, faible dispersion en ordre élevé | ~3–5 effectifs | Explicite, beaucoup de ddl par élément | ADE (Pind, DTU) | Excellente (courbes) | Excellent | Très difficile | Cible à long terme (choix de Treble) |
| **FDTD SRL 7 points** | Dispersion anisotrope, erreur maximale sur les axes | ~10 pour quelques % | V/h³ nœuds × T c√3/h pas | ADE localement réactive | Escalier (correctible) | Excellent | **Facile** | **Retenue (v1)** |
| FDTD FCC 13 points / schémas interpolés | Plus isotrope | ~6 | ≈5× moins de mémoire que le SRL (selon ST-LINE) | ADE | Escalier | Excellent | Moyen | **Retenue (v2)** |
| FVTD | Bonne, conforme aux parois | 6–10 | ≈ FDTD | ADE | Bonne | Bon | Moyen–difficile | Plus tard |
| ARD | Spectrale dans des boîtes, « as low as 3 points per wavelength » | 3 | 10–100× plus rapide que la FDTD (Raghuvanshi, JASA 2012) | Difficile (interfaces, PML) | Voxels | Bon (DCT) | Difficile | Option, mais risque brevet (§11) |
| PSTD | Spectrale | 2–4 | FFT globales | Limitée | Faible | Bon | Moyen | Non |
| BEM / FMM-BEM / H-matrices | Exacte sur la surface | 6–10 sur S | Dense O(N²), FMM O(N log N), par fréquence | Oui | Oui | Moyen | Très difficile (bempp-rs au stade « early ») | Seulement pour la diffusion des diffuseurs |
| Bases réduites / Green équivalentes | Selon l'apprentissage | — | Hors ligne coûteux, en ligne bon marché | — | — | — | Recherche | Non |

### 3.2 Chiffres : FDTD SRL pour 4 volumes et 4 fréquences

**Hypothèses (calcul de l'auteur)** :
- c = 343 m/s, 10 points par longueur d'onde à f_max, donc h = c/(10 f_max) ;
- Courant λ = 1/√3, donc Δt = h/(c√3) ;
- durée simulée T = 2 s, donc N_t = T·c·√3/h ;
- f32 avec deux champs de pression et un octet d'étiquette, soit environ 10 octets par nœud ;
- débits supposés : environ **1 Gnœud/s** sur un CPU de portable (8–12 cœurs, ~100 Go/s), environ **4 Gnœuds/s** sur un GPU de portable (M3 Pro/Max, RTX 4060 mobile), environ **20 Gnœuds/s** sur un GPU de bureau (classe RTX 4090).

**Ancrages publiés pour ces débits** :
- un mémoire EPCC (Webber, 2017) mesure 4 484 Mvox/s pour la FDTD de salle sur un GPU de 2017 ;
- une FDTD électromagnétique (Yee, environ 84 octets par cellule, donc plus lourde) atteint 2,5–3,1×10¹⁰ mises à jour de cellule par seconde sur H200 (arXiv 2609.30039) ;
- PFFDTD, utilisé avec f_max = 500 Hz, 5 PPW et S = 1/√3, donne h = 0,137 m et Δt = 2,3×10⁻⁴ s (arXiv 2602.06937), ce qui est cohérent avec ces formules.

Nombre de nœuds : N = V/h³, avec h = 0,274 / 0,137 / 0,0686 / 0,0343 m pour 125 / 250 / 500 / 1000 Hz. Nombre de pas : N_t = 4 331 / 8 662 / 17 323 / 34 645.

| V (m³) | f_max | Nœuds | Mémoire (f32) | Mises à jour N·N_t | CPU portable | GPU portable | GPU bureau |
|---|---|---|---|---|---|---|---|
| 500 | 125 Hz | 2,4×10⁴ | 0,24 Mo | 1,0×10⁸ | 0,1 s | <0,1 s | <0,01 s |
| 500 | 250 Hz | 1,9×10⁵ | 1,9 Mo | 1,7×10⁹ | 1,7 s | 0,4 s | 0,1 s |
| 500 | 500 Hz | 1,6×10⁶ | 16 Mo | 2,7×10¹⁰ | 27 s | 7 s | 1,3 s |
| 500 | 1 kHz | 1,2×10⁷ | 124 Mo | 4,3×10¹¹ | 7 min | 1,8 min | 21 s |
| 5 000 | 125 Hz | 2,4×10⁵ | 2,4 Mo | 1,0×10⁹ | 1 s | 0,3 s | 0,05 s |
| 5 000 | 250 Hz | 1,9×10⁶ | 19 Mo | 1,7×10¹⁰ | 17 s | 4 s | 0,8 s |
| 5 000 | 500 Hz | 1,6×10⁷ | 155 Mo | 2,7×10¹¹ | 4,5 min | 67 s | 13 s |
| 5 000 | 1 kHz | 1,2×10⁸ | 1,2 Go | 4,3×10¹² | 72 min | 18 min | 3,6 min |
| 20 000 | 125 Hz | 9,7×10⁵ | 10 Mo | 4,2×10⁹ | 4 s | 1 s | 0,2 s |
| 20 000 | 250 Hz | 7,7×10⁶ | 77 Mo | 6,7×10¹⁰ | 67 s | 17 s | 3,4 s |
| 20 000 | 500 Hz | 6,2×10⁷ | 620 Mo | 1,1×10¹² | 18 min | 4,5 min | 54 s |
| 20 000 | 1 kHz | 5,0×10⁸ | 5,0 Go | 1,7×10¹³ | 4,8 h | 72 min | 14 min |
| 100 000 | 125 Hz | 4,8×10⁶ | 48 Mo | 2,1×10¹⁰ | 21 s | 5 s | 1 s |
| 100 000 | 250 Hz | 3,9×10⁷ | 390 Mo | 3,4×10¹¹ | 5,6 min | 84 s | 17 s |
| 100 000 | 500 Hz | 3,1×10⁸ | 3,1 Go | 5,4×10¹² | 1,5 h | 22 min | 4,5 min |
| 100 000 | 1 kHz | 2,5×10⁹ | 25 Go | 8,6×10¹³ | ~24 h | ne tient pas en mémoire | 72 min (GPU 32 Go) |

**Comment lire ce tableau :**
- Les temps sont **par source** et sont des estimations, à ±×3 près selon l'implémentation.
- Le schéma FCC ou un schéma interpolé à ~6 PPW divise la mémoire par environ 5 et le travail par environ 8,5. ST-LINE en tire « three quarters of an octave » de bande en plus à machine égale (source secondaire, cohérente avec la loi en f³).
- Pour la cohérence, ST-LINE publie pour 500 m³ (6 PPW, 24 octets par nœud en f64, 1,5 s) 64 Mo et 4,2×10¹⁰ mises à jour à 1 kHz. C'est du même ordre que mon calcul.
- **Conséquence : les subs, jusqu'à environ 160 Hz, tiennent dans le mode rapide, même pour une aréna.**

**DG-FEM (Treble), pour comparaison :**
- La documentation Treble indique qu'en doublant la fréquence de transition, le nombre d'éléments est multiplié par 8 (2³), à 360 puis 720 Hz pour une boîte de 2 m³.
- Melander et al. (IJHPCA 2024, libParanumal) démontrent la mise à l'échelle sur plusieurs GPU A100 avec environ 200 k éléments par GPU.
- Je n'ai pas trouvé de temps publiés directement comparables à mon tableau : je n'en avance donc pas.

**FEM modale, ordre de grandeur :**
- Le nombre de modes sous f vaut N(f) ≈ (4π/3)·V·(f/c)³.
- À 125 Hz : environ 100 modes pour 500 m³, environ 1 000 pour 5 000 m³, environ 4 000 pour 20 000 m³ et environ 20 000 pour 100 000 m³. À 250 Hz, il faut multiplier par 8.
- La base modale n'est intéressante que pour les clubs et petites salles en dessous de ~150 Hz.

---

## 4. Acoustique géométrique pour le médium-aigu

**Méthodes retenues :**
- **Sources images** jusqu'à l'ordre 2–3, validées par lancer de rayons (comme le « mixed method » d'ODEON), avec **facteurs de réflexion complexes** R(θ,ω) quand une impédance est connue : cela donne la phase et les interférences des premières réflexions.
- **Ray tracing stochastique** avec diffusion (modèle vectoriel « vector based scattering » d'ODEON, coefficient s ISO 17497) pour la queue.
- Pour des cartes à 1 000–50 000 points, une accumulation d'énergie **sur les surfaces ou en voxels** (« diffuse rain », radiosité acoustique / ART) au lieu de sphères de réception.

**Nombre de rayons.** Pour qu'une sphère de réception de rayon r soit touchée au moins une fois à l'instant t, il faut N ≥ 4(ct)²/r². Pour t = 1 s et r = 1 m, cela donne environ 4,7×10⁵ rayons par source. La variance de l'énergie par intervalle décroît en 1/N, donc il faut 4 fois plus de rayons pour diviser l'écart-type par 2. Critère pratique : T30 stable à ±2 % d'un tirage à l'autre.

**Diffraction :**
- Ordre 1, avec la **méthode Biot-Tolstoy-Medwin / Svensson** (EDtoolbox, licence BSD, qui sert de référence de test) pour les zones d'ombre derrière les balcons et les poteaux.
- **UTD** pour un ordre supérieur bon marché.
- Au-dessous de f_t, la FDTD diffracte naturellement. Il est inutile de raffiner la diffraction géométrique dans le grave.

**Public, balcons, ponts.** Ils sont représentés comme surfaces absorbantes (un volume boîte à la hauteur du dossier). L'occlusion du direct par la géométrie s'obtient avec un BVH. C'est le premier gain visible par rapport à Soundvision.

**Accélération :**
- CPU : `obvhs` (MIT/Apache-2.0, v0.4.0, octobre 2026, BVH2 PLOC et CWBVH 8 voies, rayon) ou `bvh` (MIT, 0.13.0).
- GPU : wgpu `EXPERIMENTAL_RAY_QUERY`. Les structures d'accélération Metal sont arrivées dans wgpu 29 (PR #8071). Le suivi gfx-rs indique Vulkan, DX12 et Metal pris en charge pour les ray queries. Les pipelines de ray tracing complets n'existent que pour Vulkan.
- La fonctionnalité est **expérimentale**. Le CPU reste la voie de référence.

---

## 5. Couplage hybride

**La fréquence de Schroeder n'est pas le bon critère dans les grandes salles.** f_S = 2000·√(T/V).
- Dans le round robin de Brinkmann et al. (JASA 2019), f_S vaut 234 Hz pour 145 m³, 47 Hz pour 2 350 m³ et 31 Hz pour 8 650 m³.
- Pour une aréna de 100 000 m³ avec T = 2,5 s, on obtient environ 10 Hz.
- Pourtant, au-dessus de f_S, ce qui casse le géométrique dans une aréna, ce ne sont pas les modes. Ce sont **les interférences cohérentes** (sommation des subs, sol, plafond), **la diffraction** autour d'objets de taille comparable à λ (λ = 5,4 m à 63 Hz) et **le seat-dip** (environ 100–300 Hz).
- Il faut donc choisir f_t selon **le budget de calcul et l'échelle des obstacles**. Treble recommande de modéliser les détails jusqu'au quart de longueur d'onde à la fréquence de transition.

**Valeurs recommandées pour f_t :**
- environ 500–700 Hz pour une salle de moins de 1 000 m³ ;
- environ 250–355 Hz pour 5 000–20 000 m³ ;
- environ 150–200 Hz pour plus de 50 000 m³.

**Calage :**
1. Même normalisation de source dans les deux moteurs (débit volumique unitaire, puissance de référence du GLL).
2. Retirer le direct de chaque moteur et réinjecter celui du moteur Grappe validé.
3. Vérifier, dans une **bande de recouvrement** d'une octave autour de f_t, l'égalité des niveaux de la partie réfléchie (moyennes énergétiques spatiales sur la zone d'audience). Une correction scalaire par bande est admise si l'écart est inférieur à 1 dB ; au-delà, il y a un bug.
4. Filtres de raccord : paire complémentaire à phase linéaire (FIR, somme en amplitude égale à 1) ou Linkwitz-Riley d'ordre 4 (somme plate en amplitude, all-pass en phase). La phase linéaire est préférable pour l'auralisation.

**Résultats publiés.** Aretz (thèse RWTH, petites salles), Southern et al. (IEEE TASLP 2013), Wayverb (Thomas, thèse de Huddersfield) et Treble ont tous recours à ce raccord en fréquence. Chez Treble, l'étude DTU utilise 355 Hz et trouve un bon accord à partir de 250 Hz. Je n'ai pas vérifié les valeurs chiffrées d'Aretz et de Southern dans le cadre de cette recherche.

---

## 6. Matériaux et conditions aux limites

**Le problème central.** Les bases publient des α de Sabine (ISO 354) en octaves, sans phase. Un solveur ondulatoire demande une impédance Z(ω), et beaucoup d'impédances différentes donnent le même α : le problème inverse est mal posé.

**Démarche défendable :**
1. Convertir le α de Sabine en α d'incidence aléatoire. Selon Jeong (« Converting Sabine absorption coefficients to random incidence absorption coefficients », JASA 133(6), 2013), « the Sabine absorption coefficient is overestimated compared to the random incidence absorption coefficient, on average by 0.12 » pour les poreux ; et d'après Jeong (JASA 125(4), 2009), le α d'incidence aléatoire d'une surface localement réactive ne peut pas dépasser 0,951.
2. Ajuster un **modèle physique à peu de paramètres** par la formule de Paris : poreux de Miki (σ, d, lame d'air), panneau masse-ressort (m, d), ou modèle générique d'oscillateur amorti ou fractionnaire (Mondet et al., Applied Acoustics 2020).
3. Approcher Y(s) = 1/Z(s) par une **fraction rationnelle passive** (vector fitting) pour l'implémenter en ADE dans la FDTD.
4. Propager l'incertitude par des tirages Monte-Carlo (±Δα), ce qui ne coûte pas cher dans le grave. Pind et Jeong montrent que l'incertitude sur les données d'entrée domine l'erreur numérique.

**Réaction locale ou étendue.** La réaction locale suffit en général. Les poreux épais sur lame d'air et les incidences rasantes la mettent en défaut : Jeong publie un guide sur ce point, et Pind propose un modèle temporel de réaction étendue.

**Public et sièges.** Modélisés comme un bloc absorbant à la hauteur des dossiers. Le seat-dip ne sort qu'en ondulatoire ; BRAS RS7 permet de le valider. Pour le public debout (concerts), utiliser des α « public debout » de la littérature, avec une forte incertitude.

**Bases ouvertes et licences :**

| Base | Contenu | Licence | Utilisable dans Grappe (AGPL) ? |
|---|---|---|---|
| openMat (code, format XML) | α, s, diffusion, impédances, BDTF | LGPL (code) | Oui pour le format et le code |
| Base PTB (plus de 2 000 matériaux convertis au format openMat) | α | Diffusée « by permission of the PTB ». Conditions de redistribution **non vérifiées** | **Ne pas embarquer** sans accord écrit |
| Acoustic Index | 4 373 mesures ISO 354 | Licence des données non vérifiée (export CSV, API) | Étude seulement |
| FOAM 01 (EAA benchmark, Zenodo) | Tube d'impédance | Apache-2.0 | Oui (avec citation) |
| RoomTreat Absorption Coefficients | 60 matériaux | CC BY 4.0 | Oui (avec attribution) |
| Matériaux I-Simpa | — | GPL-3.0 (supposée identique au dépôt) | Oui en principe, à vérifier |

---

## 7. Sources directives dans tous les moteurs

**FDTD :**
- *Enceinte large bande ou ballon GLL* : soit une source multipolaire (harmoniques sphériques jusqu'à l'ordre L, synthétisées par des combinaisons de dérivées spatiales d'une gaussienne lissée ; voir Bilbao et Hamilton, « Directional sources in wave-based acoustic simulation », IEEE/ACM TASLP 27(2), p. 415-428, 2019), soit des **monopôles équivalents** ajustés par moindres carrés sur le ballon complexe .grain, bande par bande, puis convertis en filtres FIR par monopôle.
- *Sous 160 Hz*, la directivité d'un sub isolé est quasi omnidirectionnelle. **Chaque haut-parleur ou caisson est un monopôle séparé** : cardioïde, endfire et gradient se reconstituent par superposition avec les retards et polarités du DSP. Le comportement réel en champ proche du réseau est ainsi correct.
- *Line source proche* : une chaîne de monopôles ou de sources équivalentes par boîte, en champ proche dans la grille. Il faut h ≤ λ/10 à f_t, donc la FDTD ne peut pas résoudre les guides d'onde au-delà de quelques centaines de hertz. C'est un argument de plus pour un f_t bas et pour réinjecter le direct depuis Grappe.
- *TF/SF (total-field/scattered-field)* : utile pour injecter une onde plane, mais inutile ici.

**Géométrique.** Chaque rayon émis porte le gain du ballon dans sa direction, par bande. La phase sert aux sources images (direction source → image). Pour une line source, une source par boîte suffit au-delà de la distance de Fraunhofer de la boîte.

**Par source ou par récepteur :**
- *Par source* (recommandé pour Grappe) : une FDTD par enceinte, ou par groupe de subs à DSP lié, donne le champ en **tous les points** d'un coup. Idéal pour les cartes et l'exploration.
- *Par récepteur* (réciprocité, technique de Triton / Chaitanya et al. 2020) : une simulation depuis la position d'écoute permet de **déplacer les sources** librement. C'est utile pour « où placer les subs ? », mais limité à peu de points d'écoute.
- *Déplacer une enceinte* : recalcul de cette seule enceinte (secondes pour les subs, cf. §3.2) ou interpolation sur une grille de positions candidates.

---

## 8. Mode « j'explore la salle »

**Décomposition par bande :**

| Bande | Représentation | Échantillonnage spatial | Taille (estimée) |
|---|---|---|---|
| Grave (< f_t) | RIR FDTD en ambisonie d'ordre 1 (p et ∇p, déjà sur la grille), rééchantillonnée à fs ≈ 2,5·f_t | Δx ≤ λ_min/4 (0,34 m à 250 Hz) sur les zones d'audience, à une ou deux hauteurs d'oreille | Pour 4 000 m² d'audience à 250 Hz : ~34 000 points × 4 canaux × 3 000 échantillons × 2 octets (f16) ≈ **0,8 Go par enceinte** brut, environ 0,2–0,3 Go après zstd |
| Premières réflexions (< 80–100 ms) | **Recalcul exact** à chaque déplacement : sources images d'ordre 1–3, gains par bande, directions, retards fractionnaires | Aucun stockage | < 10 ms sur CPU pour ~1 000 faces (estimation) |
| Queue tardive | Paramétrique : enveloppe d'énergie par octave × direction (ordre 1–3), plus EDT/T par bande | Grille de 2–5 m | ~1–80 Ko par point, quelques dizaines de Mo par enceinte |

**Faire tenir 100 enceintes en mémoire :**
1. Garder les données par enceinte **sur disque**, mappées en mémoire.
2. Quand le DSP change, **recombiner par bus** (L, R, sub, front-fill...) sur GPU : Σ g_i * h_i sur tous les points. Cela prend des secondes et non des heures.
3. En lecture, ne garder en RAM que 3 à 8 bus. Le grave a besoin d'environ 0,2 Go compressé par bus.

**Interpolation :**
- Grave : interpolation trilinéaire temporelle directe, valide parce que Δx ≤ λ/4. La DTW (alignement temporel dynamique) n'est utile que pour les réflexions discrètes en haute fréquence, et on les recalcule plutôt que de les interpoler.
- Queue : interpolation des enveloppes, qui varient lentement.
- L'interpolation linéaire de RIR large bande crée des filtres en peigne : **à ne pas faire**.

**Rendu, compatible avec la convolution partitionnée existante :**
1. À chaque déplacement (clic, ou marche mise à jour à 20 Hz, soit 7,5 cm par pas à 1,5 m/s), on assemble une RIR par bus en ambisonie d'ordre 3 (16 canaux) : grave interpolé, réflexions exactes et queue synthétisée (bruit mis en forme par bande et par direction, à graine fixe pour rester déterministe).
2. On fait un **fondu enchaîné** de 20–50 ms entre deux jeux de convolveurs.
3. On décode l'ordre 3 vers le binaural avec la HRTF KU100 SADIE II (décodage magLS), ce qui rend le suivi de tête possible plus tard par simple rotation du champ.
4. Budget : blocs de 256 échantillons à 48 kHz (5,3 ms) ; RIR de 3 s, soit 144 000 points par canal ; 16 canaux × 3–8 bus = 48–128 convolutions longues en partitionnement non uniforme ; construction d'une nouvelle RIR en moins de 50 ms.

**Ce qu'il ne faut pas faire tout de suite :**
- Le codage paramétrique de Triton (Raghuvanshi et Snyder, « Parametric Wave Field Coding for Precomputed Sound Propagation », ACM TOG 33(4), 2014 : « entire game maps within 100MB of memory », avec un décodage de 100 µs par source) est conçu pour la perception et non pour la mesure, et il pose une question de brevets (§11).
- Les champs acoustiques neuronaux (NAF, 2022) relèvent de la recherche et ne sont pas déterministes.
- Les « common acoustical poles » et les modèles réduits peuvent compresser le grave plus tard (v3).

---

## 9. Mode rapide (secondes, sur site)

**Ce qu'on peut promettre honnêtement :**
- **Subs** : une FDTD GPU à f_max = 160–200 Hz (pour une précision correcte à 125 Hz) en 1–30 s, même pour 100 000 m³ (§3.2), avec obstacles et géométrie simplifiée. Fiable pour **la forme** des interférences, la réjection cardioïde in situ et les zones de creux, avec un niveau absolu à ±3–6 dB.
- **Petites salles rectangulaires** : modes analytiques et somme modale en moins de 1 s.
- **Premières réflexions** : sources images d'ordre 1–2 avec occlusion BVH, en temps réel. EASE 4e édition fait déjà jusqu'à l'ordre 20 en temps réel dans Acousteer ; c'est le niveau à atteindre.
- **RT** : Sabine et Eyring. Il faut l'afficher comme une « estimation statistique » à ±20 % au moins, car le champ des arénas n'est pas diffus (absorption très inégale, public et sol).
- **STI approché** : la méthode statistique de l'IEC 60268-16 (MTF à partir de T, du rapport direct/réverbéré et du bruit) donne une tendance. Le vrai STI se calcule sur la RIR du mode précis.

---

## 10. Indicateurs, validation et précision atteignable

**Indicateurs ISO 3382-1** : T20 et T30 (intégration de Schroeder), EDT, C50, C80, D50, Ts, G, LF et IACC (binaural), plus le STI selon l'IEC 60268-16. Les JND sont tirées de l'annexe A de l'ISO 3382-1, qui reprend Vorländer (1995) et Bork (2000) : 5 % pour EDT et T, 1 dB pour C80 et G, 0,05 pour D50, 10 ms pour Ts, 0,05 pour LF. La JND du STI, 0,03, vient de Bradley, Reich et Norcross (Applied Acoustics 58, 1999), et l'IEC 60268-16 (annexe F) procède par pas de 0,04, soit environ une JND ; la valeur de LF reste à revérifier dans la norme.

**Précision réellement atteinte (publié) :**
- Les round robins de la PTB (Vorländer 1995, Bork 2000 et 2005) évaluent la précision en nombre de JND. Trois logiciels y restent à 1–2 JND pour la plupart des paramètres, avec de grands écarts à 125 Hz.
- Round robin 2019 (Brinkmann et al., JASA 145, 2746) : dans le grave, le T simulé est surestimé en moyenne de 58 % (125 Hz) et de 35 % (250 Hz). Entre 500 Hz et 2 kHz, il n'y a pas de biais systématique, mais les écarts restent au-dessus de la JND dans la plupart des cas.
- **Conclusion** : même les leaders sont à plusieurs JND près. Le grave géométrique est le point faible connu, ce qui justifie l'investissement ondulatoire.

**Jeux de validation :**
- **BRAS** (TU Berlin / RWTH) : scènes de référence RS1–RS7 (réflexion, diffusion, diffraction, seat-dip), plus des salles complexes CR1–CR4 à incertitude plus élevée. Les données sont sous **CC BY-SA 4.0**, l'article sous CC BY-NC-ND. À télécharger par script, à ne pas copier dans le dépôt.
- Les **données d'entrée et de sortie RAVEN de BRAS** sont sous CC BY-NC-SA (non commerciale) : étude seulement.
- **Cas analytiques à automatiser** : modes d'une boîte rigide, sources images exactes en boîte rigide (Allen-Berkley 1979), demi-espace à impédance (onde plane et onde sphérique), dièdre BTM (EDtoolbox), sphère rigide (série modale), conservation discrète de l'énergie en FDTD.

---

## 11. Écosystème Rust et GPU (décembre 2026) et licences

**Rust et GPU :**

| Composant | Licence | Version | État et rôle dans Grappe |
|---|---|---|---|
| wgpu | MIT/Apache-2.0 | 30.x (31 annoncée avec les pipelines RT) | Calcul ✔. Ray query expérimentale (Metal depuis la 29). **Pas de f64 en WGSL**, d'où des noyaux en f32 |
| CubeCL | MIT/Apache-2.0 | 0.11.4 (novembre 2026), 0.12.0-pre.4 | Noyaux Rust multi-backend (wgpu, CUDA, HIP, CPU). f64 transcendantal sur Vulkan seulement en pré-version. Pré-1.0, API instable |
| rust-gpu | MIT OR Apache-2.0 (non confirmé dans le dépôt) | 0.11.0 (octobre 2026) | Nightly figée : à éviter pour un produit |
| cudarc | MIT/Apache-2.0 | 0.19.10 | NVIDIA seulement, accélérateur optionnel |
| rayon | MIT/Apache-2.0 | 1.12.0 | Parallélisme CPU ✔ |
| faer | MIT | 0.24.4 | Algèbre dense et creuse mature ✔ (FEM modale éventuelle) |
| nalgebra-sparse | Apache-2.0 | 0.12.0 | « early, but usable », peu de solveurs |
| parry3d(-f64) | Apache-2.0 | 0.31.1 | Géométrie, requêtes, f64 ✔ (API cassée souvent) |
| obvhs / bvh | MIT/Apache-2.0 / MIT | 0.4.0 / 0.13.0 | BVH CPU ✔ |
| sofar | MIT/Apache-2.0 | 0.3.0 | Lecture SOFA en Rust pur ✔ |
| bempp-rs | BSD-3-Clause | 0.2.0 (2024) | « early progress », semble à l'arrêt : étude seulement |

**Maillage et nettoyage :**
- **TetGen** est sous AGPL-3.0, donc **compatible avec Grappe**, contrairement à la plupart des projets.
- **fTetWild** est sous MPL-2.0, compatible.
- **Gmsh** est sous GPL-2.0-or-later avec exceptions, utilisable sous GPLv3 et combinable avec l'AGPL. Il est conseillé de le lancer comme processus externe, à cause de la lourdeur de la compilation C++.
- Avec la FDTD voxelisée, on **n'a pas besoin** de tétraèdres en v1 : une voxelisation robuste (test de parité par lancer de rayons, nombre d'enroulement généralisé) traite les maillages non étanches.

**Codes d'acoustique de salle réutilisables :**

| Code | Licence | Activité | Réutilisation dans Grappe (AGPL-3.0-or-later) |
|---|---|---|---|
| PFFDTD | MIT | Forks actifs en 2026 | **Oui** : portage des schémas, de l'ADE et de la correction d'escalier |
| pyroomacoustics | MIT | Active (v0.11.0) | Oui, et oracle de test externe |
| Steam Audio | Apache-2.0 | Active | Oui (Apache-2.0 est compatible avec GPLv3/AGPLv3) |
| EDtoolbox (Svensson) | « BSD » (variante non confirmée) ; anciennes versions GPL-3.0 | Faible | Oui pour l'algorithme BTM, et oracle de test |
| I-Simpa / SPPS | GPL-3.0-or-later | Moyenne | Oui (GPLv3 §13 permet la combinaison avec l'AGPLv3) |
| Pachyderm | GPL-3.0-or-later | Active (ORASE) | Oui |
| Wayverb | GPL-2.0 (le « or later » n'est pas confirmé) | Abandonné | **Seulement en étude** tant que « or later » n'est pas confirmé : la GPL-2.0-only est incompatible avec l'AGPLv3 |
| libParanumal / DG-FEM DTU | Non vérifié | Recherche | Étude |
| openPSTD, RAVEN, gpuRIR | Non vérifiées | — | Étude seulement en attendant vérification |

---

## 12. Brevets (signalement, sans avis juridique)

- **Microsoft, Project Triton** : la famille de brevets associée au « parametric wave field coding » (Raghuvanshi et Snyder) est probable, mais je ne l'ai **pas vérifiée** ici. Il faut éviter de reproduire le codage paramétrique de Triton sans recherche de liberté d'exploitation.
- **UNC (groupe Manocha / Lin)** : des brevets existent sur la propagation sonore interactive, par exemple US 9 398 393 (« Aural proxies and directionally-varying reverberation ») et US 10 248 744 (classification acoustique et optimisation de matériaux). La protection éventuelle de l'**ARD** (2009) n'a pas été vérifiée. Si elle existe, elle courrait jusqu'à environ 2029.
- Les méthodes classiques (FDTD, sources images, ray tracing, BTM) sont anciennes et largement publiées.

---

## 13. Architecture logicielle pour Grappe

**Nouveaux crates :**
- `grappe-scene` : import des maillages, nettoyage (soudure, retrait des faces dégénérées, simplification au λ/4 de f_t), attribution des matériaux, détection des fuites, BVH, voxelisation.
- `grappe-materials` : base, conversions α_Sabine → α_aléatoire → Z(ω), vector fitting, incertitudes, provenance et licence par entrée.
- `grappe-ga` : sources images phasées, ray tracing, diffusion, BTM/UTD, histogrammes d'énergie.
- `grappe-wave` : FDTD (CPU f64 de référence, GPU f32), ADE, sources multipolaires ou équivalentes, sondes.
- `grappe-gpu` : contexte wgpu, noyaux WGSL, tests de parité avec le CPU.
- `grappe-roomfield` : stockage, recombinaison par bus, interpolation, synthèse des RIR.
- `grappe-metrics` : ISO 3382, STI, intégration de Schroeder.
- `grappe-playback` est étendu à l'ambisonie d'ordre N, au fondu enchaîné et au décodage binaural.

**Structures de données (esquisse) :**
```rust
struct AcousticScene { faces: Vec<Face>, materials: Vec<MaterialId>, audience: Vec<AudienceZone>, bvh: Bvh, bounds: Aabb }
struct Face { tri: [u32; 3], material: MaterialId, scattering: Bands<f32>, kind: FaceKind /* Wall, Audience, Obstacle, Transparent */ }
struct Material { name: String, alpha_sabine: Bands<f64>, scattering: Bands<f64>, impedance: ImpedanceModel, uncertainty: Bands<f64>, provenance: Provenance /* source, licence */ }
enum ImpedanceModel { Rigid, Real(f64), PorousMiki { sigma: f64, d: f64, air_gap: f64 }, Panel { m: f64, d: f64, damping: f64 }, Rational { poles: Vec<Complex64>, residues: Vec<Complex64>, d: f64, e: f64 } }
struct SourceResponse { source: SpeakerId, lf: GridField /* fs_lf, FOA */, early: Option<ImageSourceSet>, late: EnvelopeGrid }
```

**Format `.grappefield`** : un manifeste JSON (version, hash de la scène, des matériaux et de la source, paramètres du solveur, fs, grille), puis des blocs binaires par tuile spatiale (f16 ou f32, compressés en zstd, mappables en mémoire). Grâce au hash, un fichier ne sert jamais pour une scène modifiée.

---

## 14. Feuille de route par étapes livrables

Chaque étape est utile seule. La difficulté est notée de 1 à 5.

| # | Étape | Diff. | Critère de réussite chiffré | Tests automatisés |
|---|---|---|---|---|
| 1 | **Scène acoustique + occlusion du direct** (BVH), ombres des balcons et poteaux | 2 | Visibilité correcte sur 10⁶ rayons, < 50 ms pour 50 000 points et 100 enceintes | Boîte ouverte, écran infini, comparaison avec parry |
| 2 | **Statistique + sources images phasées ordre 1–3** + Sabine/Eyring/STI statistique | 2 | RIR en boîte rigide identique à Allen-Berkley (erreur < 10⁻⁹ en f64) | Allen-Berkley, demi-espace à impédance (R(θ) analytique) |
| 3 | **Modes analytiques** (mode rapide en salle rectangulaire) | 1 | Fréquences propres exactes, somme modale comparée à la FDTD à ±0,5 dB sous 0,5 f_max | Boîte rigide |
| 4 | **FDTD CPU f64** (SRL, parois à impédance réelle) | 3 | Erreur de fréquence modale < 1 % à 10 PPW ; énergie conservée à 10⁻¹² (rigide) | Modes en boîte, conservation de l'énergie, réflexion en incidence normale |
| 5 | **FDTD GPU wgpu f32** + sources monopôles pour subs + ADE | 3 | Écart GPU/CPU < 0,1 dB jusqu'à f_max ; 100 000 m³ à 160 Hz en < 30 s sur un portable M-series | Parité CPU/GPU, BRAS RS1 (réflexion) |
| 6 | **Matériaux** : conversions, fitting Miki/panneau, vector fitting passif, incertitudes | 3 | α recalculé à ±0,02 du α cible par octave ; passivité Re(Z) ≥ 0 | Miki contre la littérature, tube de Kundt simulé |
| 7 | **Géométrique complet** (ray tracing + diffusion + énergie en voxels) + ISO 3382 | 3 | T30 dans une salle diffuse à ±5 % d'Eyring ; BRAS CR2 à ≤ 2 JND sur T et C80 (500 Hz–2 kHz) | Salle diffuse, BRAS RS2/RS3/CR2 |
| 8 | **Diffraction BTM ordre 1** | 3 | ±0,5 dB contre EDtoolbox sur un dièdre | BRAS RS5/RS6 |
| 9 | **Hybride** (filtres de raccord, calage par le direct) + auralisation d'une RIR statique en ambisonie d'ordre 3 → KU100 | 3 | Raccord sans marche > 1 dB dans l'octave de recouvrement | Boîte : hybride contre FDTD pleine bande sur un petit volume |
| 10 | **Mode exploration** (précalcul, `.grappefield`, recombinaison par bus, fondu enchaîné) | 4 | Mise à jour < 50 ms, sans clic audible, ≤ 1 Go de RAM pour 8 bus | Déterminisme bit à bit, interpolation contre calcul direct en un point hors grille (< 0,5 dB sous f_t) |
| 11 | FCC/interpolé, multi-résolution, seat-dip, public, réaction étendue | 4 | BRAS RS7 (seat-dip) reproduit à ±2 dB | BRAS RS7 |
| 12 | (Option) DG-FEM ou FVTD conforme | 5 | — | — |

Les étapes 1 à 3 donnent déjà plus que Soundvision en quelques semaines. Les étapes 4–5 apportent l'argument différenciant (les subs ondulatoires en local).

---

## 15. Formules clés (convention e^{+jωt}, propagation en e^{−jkx})

- **Équations** : ρ∂ₜv = −∇p et (1/ρc²)∂ₜp = −∇·v, soit ∂ₜₜp = c²∇²p.
- **FDTD SRL** : p_{n+1} = 2p_n − p_{n−1} + λ²·Σ_{6 voisins}(p_voisin − p_n), avec λ = cΔt/h ≤ **1/√3** (stabilité). FCC 13 points : stabilité jusqu'à λ ≤ 1/√2 (schéma de Hamilton, à vérifier lors de l'implémentation). En pratique, h = c/(PPW·f_max).
- **Impédance et réflexion (réaction locale)** : ζ = Z/(ρc), R(θ) = (ζcosθ − 1)/(ζcosθ + 1), α(θ) = 1 − |R|².
- **Formule de Paris** : α_rand = ∫₀^{π/2} α(θ)·sin2θ dθ ; elle vaut au plus 0,951 (pour ζ = 1,567).
- **Miki** (X = f/σ, σ en Pa·s/m²) : Z_c = ρc[1 + 0,0699X^{−0,632} − j0,107X^{−0,632}] et k = (ω/c)[1 + 0,109X^{−0,618} − j0,160X^{−0,618}]. Couche d'épaisseur d sur fond rigide : Z_s = −jZ_c·cot(kd).
- **Panneau résonant** : f₀ ≈ 60/√(m·d) (m en kg/m², d en m). Impédance masse-ressort-amortisseur : Z(ω) = R + jωM + 1/(jωC), passive si R ≥ 0.
- **ADE / vector fitting** : Y(s) = d + s·e + Σ_k r_k/(s − a_k), avec Re(a_k) < 0, paires conjuguées, et passivité Re Y(jω) ≥ 0 pour tout ω. Chaque pôle devient une variable auxiliaire locale par nœud de paroi.
- **Modes d'une boîte** : f_{nml} = (c/2)·√((n/L_x)² + (m/L_y)² + (l/L_z)²). Densité : N(f) ≈ (4π/3)V(f/c)³.
- **Statistique** : Sabine T = 0,161V/A ; Eyring T = 0,161V/(−S·ln(1−ᾱ) + 4mV) ; Schroeder f_S = 2000√(T/V).
- **Rayons** : N ≥ 4(ct)²/r².
- **Superposition** : p(x,t) = Σ_i (g_i * h_i)(x,t).

---

## 16. Risques, choses à ne PAS faire et limites honnêtes

**À ne pas faire :**
1. Commencer par la FEM fréquentielle ou la BEM pour la salle : solveurs indéfinis, coût par fréquence, bempp-rs immature.
2. Viser l'ondulatoire pleine bande : 25 Go et des heures à 1 kHz pour une aréna.
3. Utiliser directement des maillages SketchUp : il faut simplifier au λ/4 de f_t, sans quoi la voxelisation fuit ou explose.
4. Interpoler linéairement des RIR large bande.
5. Charger 100 enceintes × 50 000 points de RIR complètes en RAM.
6. Injecter des α de Sabine supérieurs à 1, ou des impédances non passives : la FDTD diverge.
7. Embarquer la base PTB, les données RAVEN-BRAS (NC) ou du code Wayverb sans vérification.
8. Promettre « ±1 dB ». Les leaders eux-mêmes sont à plusieurs JND près, et l'incertitude sur les matériaux domine (Pind et Jeong).
9. Dépendre de la ray query wgpu, encore expérimentale, sans repli CPU.
10. Perdre le déterminisme : utiliser des graines fixes, un ordre de réduction fixe sur GPU, et des tests de parité CPU/GPU tolérants mais bornés.

**Limites face aux leaders :**
- **EASE 5** : bases d'enceintes et de matériaux, intégration métier, AURA validé avec la RWTH, réflexions temps réel jusqu'à l'ordre 20. Grappe peut le dépasser sur le grave ondulatoire et la recombinaison DSP, pas sur l'écosystème.
- **Treble** : DG-FEM conforme aux géométries courbes, jusqu'à plusieurs kHz sur le cloud, avec une bibliothèque de validation BRAS publiée. Grappe restera plus bas en fréquence ondulatoire, mais local, ouvert et intégré au système de diffusion.
- **ODEON** : des décennies d'heuristiques de diffusion et de diffraction calibrées, et une communauté de consultants. Grappe partira de zéro sur la crédibilité et devra publier ses validations BRAS.

**Ce qui n'a pas pu être vérifié :** les temps publiés de la DG-FEM directement comparables ; les numéros des brevets Triton et ARD ; la licence exacte de Wayverb (« or later »), de libParanumal, d'openPSTD, de RAVEN et de gpuRIR ; la licence de redistribution de la base PTB ; la variante BSD d'EDtoolbox ; les JND exactes de LF et IACC ; les détails internes d'ArrayCalc. Les débits CPU/GPU du §3.2 sont des **estimations** fondées sur des ancrages publiés et non des mesures sur les machines cibles. Il faut les mesurer dès l'étape 5.
