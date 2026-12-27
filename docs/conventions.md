# Conventions de Grappe

Version 0.1, à valider. Une fois validé, ce document fait foi : le code, les fichiers et
les tests le suivent. Un changement demande une nouvelle version du format Grain.

## 1. Unités

| Où | Règle |
| --- | --- |
| Fichiers | m, kg, N, s, Hz, Pa, V. L'unité est dans le nom du champ : `mass_kg`, `position_m` |
| Angles | degrés dans les fichiers, radians dans le code |
| Exceptions | température en °C (`temperature_c`), humidité relative en % (`humidity_pct`) |
| Contraintes mécaniques | Pa dans les fichiers ; `grappe-rigging` travaille en MPa et en mm |

**Passage au solveur.** `grappe-rigging` calcule en mm. Multiplier des mètres par 1000 ne
redonne pas toujours le même nombre : sur les 127 cotes, masses et angles distincts des
pièces livrées, 23 changent d'un bit. L'adaptateur arrondit donc au nanomètre :
`mm = round(m × 10⁹) / 10⁶`. Les 127 valeurs reviennent alors exactement, et les efforts
peuvent rester identiques au bit près. La même règle sert pour MPa et Pa.

## 2. Repère d'un élément

Main droite. **X vers l'avant, Y vers la gauche, Z vers le haut.** « Gauche » s'entend
pour l'enceinte elle-même, quand on regarde dans le sens où elle rayonne.

L'origine est choisie par l'auteur du fichier et décrite dans `origin_note`. Pour la
SA303 : le centre de la caisse, comme dans le solveur. La salle a le même repère, sol à
`z = 0`.

Orientation : quaternion `[w, x, y, z]` normalisé, qui fait passer du repère de l'objet au
repère de son parent. `q` et `−q` sont la même orientation ; on écrit celui où `w ≥ 0`. Un
quaternion dont la norme s'écarte de 1 de plus de 10⁻⁶ est refusé.

### Correspondance avec `grappe-rigging`

Le solveur est plan, en mm : x vers l'arrière, y vers le haut, origine au centre de la caisse.

| Grappe | `grappe-rigging` |
| --- | --- |
| X | −x / 1000 |
| Y | 0 : le solveur ne connaît que le plan de symétrie |
| Z | y / 1000 |
| rotation de +θ autour de Y | φ = +θ |

L'adaptateur refuse un élément dont une interface sort du plan Y = 0. Il ne projette pas
en silence.

Les angles d'effort `…AngleDeg` du solveur ont une troisième convention : 0° vers le bas,
90° vers l'avant, 180° vers le haut, 270° vers l'arrière. L'adaptateur rend des vecteurs en
newtons et ne transmet jamais ces angles.

## 3. Splay

**Positif : la boîte du bas pique vers le bas** par rapport à celle du dessus. C'est une
rotation de +θ autour de Y : `[cos θ/2, 0, sin θ/2, 0]`.

Vérifié dans le code : `build_cluster` ajoute le splay à φ, et φ positif fait monter
l'arrière. `grappe-rigging` suit donc déjà cette convention, **aucune conversion de signe**.
L'audit de septembre 2026 donne la même lecture (§1.3).

Azimut positif vers la gauche. Inclinaison positive nez vers le bas, comme le splay.
L'élévation d'une direction d'écoute, elle, est positive vers le haut.

## 4. Directions autour d'une source

Une direction de ballon se donne par deux angles, dans le repère de la source :

- `polar_deg`, de 0 à 180 : angle hors axe. 0 devant, 180 derrière. C'est le *parallèle*.
- `roll_deg`, de 0 inclus à 360 exclu : rotation autour de l'axe X. 0 à gauche, 90 au-dessus,
  180 à droite, 270 en dessous. C'est le *méridien*.

```
x = cos(polar)      y = sin(polar) · cos(roll)      z = sin(polar) · sin(roll)
```

C'est la convention `plateau` / `roll` des relevés actuels : pas de conversion.
L'interface montre toujours « horizontal » et « vertical ».

À vérifier avant d'écrire l'import `IR[mmm][ppp]` : où AFMG place le méridien 0 et dans quel
sens il tourne. Je n'ai pas trouvé de source publique qui le dise. L'import demandera la
convention tant qu'un export réel ne l'aura pas confirmée.

## 5. Temps, phase et pression

Convention temporelle `e^(+jωt)` :

- propagation sur r : `e^(−jkr) / r`, avec `k = 2πf / c` ;
- un retard τ multiplie par `e^(−jωτ)` ;
- transformée directe `X(f) = Σ x(t) e^(−jωt)`, celle de NumPy et de `rustfft`.

Le moteur actuel suit déjà cette convention (`source.rs`, `measure/impulse.rs`). Un import
dont la phase suit `e^(−jωt)` doit être conjugué ; le fichier garde la trace de ce choix.
À vérifier sur les exports VACS existants.

**Pression de référence.** Un ballon contient une fonction de transfert complexe en Pa/V,
ramenée à 1 m et à 1 V **aux bornes du haut-parleur**. Pression et tension sont efficaces.
Niveau : `20·log10(|p| / 20 µPa)`.

### Ce que contient exactement un ballon

Avec `P(d, f)` la pression mesurée au micro, `V` la tension aux bornes, `r` la distance
entre le micro et le **centre de rotation**, et `τ` le délai retiré (`removed_delay_s`) :

```
B(d, f) = P(d, f) / V · (r / 1 m) · e^(+jωτ)
```

`τ` est unique pour tout le ballon. On n'aligne jamais chaque direction séparément : cela
effacerait la position de la source. Le moteur remet le délai exact :

```
H(d, f) = B(d, f) · e^(+jω(r/c − τ))      c à la température de la mesure
p(point) = V · H · e^(−jkR) / R            R depuis le centre de rotation
```

L'absorption de l'air pendant la mesure est retirée dans une couche de correction, jamais
dans le brut.

**L'origine de phase est le centre de rotation, pas le haut-parleur.** Un haut-parleur
décentré de 0,425 m et tourné autour du centre de la caisse a déjà ce décalage dans sa
phase. Ajouter la position en plus le compterait deux fois. Pour ramener le ballon à la
position `position_m` de la source, avec Δ = position − centre de rotation :

```
B_source(d, f) = B(d, f) · e^(−jk d·Δ)                     (micro à l'infini)
```

À distance finie, on utilise la distance réelle micro–source et on corrige aussi la
direction. Le test « ballon d'un monopôle décalé » vérifie ce point.

## 6. Interpolation d'un ballon

1. Ramener le ballon à la position de la source (§5) : la phase varie alors lentement.
2. Interpoler l'amplitude et la phase déroulée, ou les parties réelle et imaginaire, sur la
   sphère. Jamais une phase repliée.
3. Remettre la propagation.

Un pas angulaire δ (radians) n'est acceptable que si la phase tourne de moins de π entre
deux directions voisines : `k · |Δ restant| · δ < π`, avec une marge. Le moteur le vérifie
et signale les fréquences où le ballon est trop grossier.

## 7. Champ lointain

Un ballon ne vaut qu'au-delà d'environ `2D² / λ`, D étant la plus grande dimension
rayonnante. Pour un guide de 464 mm de haut, la cote actuelle de la SA303 :

| Fréquence | Champ lointain à partir de | Premier zéro du lobe vertical |
| --- | --- | --- |
| 1 kHz | 1,3 m | 48° |
| 4 kHz | 5,0 m | 10,7° |
| 8 kHz | 10 m | 5,3° |
| 16 kHz | 20 m | 2,6° |

Deux conséquences, à garder en tête pour la phase 2 :

- les premiers rangs sont plus près que ça : un ballon seul y est faux dans l'aigu ;
- une mesure faite à 4 m, par exemple, n'est pas en champ lointain au-dessus de 3,2 kHz environ.

## 8. Air

Célérité `343,2 · √(T / 293,15 K)` m/s et absorption selon ISO 9613-1, déjà dans le code
et comparées aux tables de la norme. Une mesure note aussi la pression atmosphérique,
qui entre dans l'absorption.

## 9. Inconnu

`null` veut dire « on ne sait pas ». Un champ absent se lit comme `null`, et
`grain validate` le signale. Une valeur inconnue :

- ne vaut jamais zéro, « aucun » ou « conforme » ;
- donne `non vérifié` si un calcul de rigging en dépend ;
- se distingue de l'absence : « pas de filtre passif » s'écrit `{"kind": "none"}`, un passif
  pas encore mesuré s'écrit `null`.

## 10. Calcul

`f64` partout ; ballons stockés en `complex64`. Deux exécutions sur la même machine
donnent les mêmes octets. D'une machine à l'autre, on compare à 10⁻⁹ près en relatif.
