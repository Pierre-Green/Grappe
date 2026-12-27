//! Description d'une enceinte riggable (brief §3), scindée en deux : la partie
//! mécanique (`SpeakerMechanicalModel` — dimensions, masse, CG, charnière,
//! couronne perçée), seule à entrer dans le calcul de rigging, et la partie
//! acoustique (`SpeakerAcousticsModel`), purement descriptive.
//!
//! Chaque modèle est une enceinte à part entière (SA303-ISOPHASE, SA303-CCA,
//! renfort de grave, line source plus petite, ...) : pas de variantes d'un
//! même châssis, car deux enceintes du même chantier peuvent différer par la
//! masse, le CG ou le perçage. Ce qui les relie, c'est
//! `compatible_below` : la liste de ce qui peut être accroché **directement
//! sous** cette enceinte, par compartiment. Une grappe peut donc mélanger
//! librement des modèles différents tant que chaque jonction est déclarée.
//!
//! `#[serde(flatten)]` sur `mechanical` : le JSON reste plat (mêmes clés
//! `depth`, `height`, `hinge`, ... au premier niveau).

use super::geometry::CrownRow;
use crate::attachment::Attachments;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Hinge {
    pub x: f64,
    pub y: f64,
    /// Distance verticale centre à centre entre deux caissons au splay 0. Elle
    /// vaut `2*y + entraxe de bielle` : c'est de là qu'est dérivée la longueur
    /// de la bielle avant.
    pub joint_separation: f64,
    /// Recul du trou de charnière depuis la face avant (`e_perp` de la table
    /// 3.9 EN 1993-1-8, perpendiculaire à l'effort). À ne pas confondre avec la
    /// distance au bord dans l'axe de l'effort : les intervertir décale le trou
    /// de 4 mm et fausse toute la couronne (brief §1).
    pub edge_perp: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Crown {
    pub radius: f64,
    pub delta: f64,
    pub splay0_angle: f64,
    /// Splays percés sur la rangée **intérieure**, en retrait de `delta`.
    /// Tout splay absent de cette liste est sur la rangée extérieure.
    ///
    /// Déclaré, jamais déduit. La règle précédente lisait la parité du splay
    /// arrondi : elle tombait juste sur la SA303 par coïncidence, mais rien ne
    /// garantissait qu'un perçage suive la parité, et un splay non entier —
    /// 10,5° par exemple — y était rangé par un arrondi que personne n'avait
    /// choisi. Le perçage est une donnée de l'enceinte, il se lit sur son plan.
    pub inner_splays: Vec<f64>,
}

impl Crown {
    /// Rangée percée pour ce splay. Tolérance de comparaison : les splays sont
    /// des trous percés, pas des réels libres — un 10,5 saisi ne doit jamais
    /// rater un 10,5 déclaré pour cause d'arrondi de représentation.
    pub fn row_at(&self, splay_deg: f64) -> CrownRow {
        if self
            .inner_splays
            .iter()
            .any(|s| (s - splay_deg).abs() < 1e-9)
        {
            CrownRow::Int
        } else {
            CrownRow::Ext
        }
    }
}

/// Plage de splay recommandée pour une jonction donnée, en degrés. Hors de
/// cette plage, la jonction reste **mécaniquement valable** : elle est
/// seulement signalée comme non optimale acoustiquement (brief : ce n'est
/// jamais une erreur, c'est un conseil de calage).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SplayRange {
    pub min_deg: f64,
    pub max_deg: f64,
}

impl SplayRange {
    /// Valeur unique recommandée (ex. « 10° entre ISOPHASE et CCA »).
    pub fn exactly(deg: f64) -> Self {
        Self {
            min_deg: deg,
            max_deg: deg,
        }
    }

    pub fn contains(&self, splay_deg: f64) -> bool {
        // Tolérance : les splays sont des trous percés, pas des réels libres —
        // un 10.0 saisi ne doit jamais rater un 10.0 recommandé pour cause
        // d'arrondi de représentation.
        splay_deg >= self.min_deg - 1e-9 && splay_deg <= self.max_deg + 1e-9
    }
}

/// Ce qui peut être accroché **directement sous** une enceinte donnée, et à
/// quel splay c'est acoustiquement recommandé. La relation est déclarée dans
/// un seul sens (vers le bas) : une jonction est une paire ordonnée
/// haut → bas, donc une seule déclaration par paire — impossible d'avoir deux
/// déclarations qui se contredisent. « Ce qui peut aller au-dessus » se déduit
/// en balayant les modèles qui déclarent celui-ci dans leur `compatible_below`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BelowCompatibility {
    /// Modèle de l'enceinte du dessous.
    pub speaker_model_id: String,
    /// Assemblage autorisé en grappe suspendue.
    pub flown: bool,
    /// Assemblage autorisé en stack.
    pub stacked: bool,
    /// Splay recommandé pour cette jonction. `None` : pas d'avis acoustique,
    /// la jonction n'est jamais signalée comme non optimale.
    pub recommended_splay: Option<SplayRange>,
}

/// Position d'un trou de la paire dans le repère du caisson qui la porte,
/// donnée en polaire depuis `ht` (le trou de charnière avant-haut).
///
/// Polaire et non cartésien parce que c'est ainsi que le perçage est coté :
/// l'ancrage et la couronne sont sur des arcs, et c'est leur rayon qui est la
/// grandeur de fabrication. Le verrou, lui, n'est **plus** sur le cercle de
/// 680 — il est au bout de l'axe de barre, à 710,845 — donc chaque trou porte
/// son propre rayon et il n'existe plus de rayon commun à supposer.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PolarHole {
    pub radius: f64,
    pub angle_deg: f64,
}

/// Un trou de la barre, dans le repère de la barre : abscisse depuis le petit
/// bout (côté verrou) et déport latéral, positif vers l'**avant** du caisson.
///
/// Deux coordonnées et non une seule : `crown_inner` est déporté de 19,4 mm de l'axe.
/// Une abscisse seule le placerait sur l'axe et perdrait le bras de levier
/// transversal — donc le moment qu'il introduit sur les splays impairs.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct BarHole(pub [f64; 2]);

impl BarHole {
    pub fn along(&self) -> f64 {
        self.0[0]
    }
    pub fn lateral(&self) -> f64 {
        self.0[1]
    }
    pub fn as_vec(&self) -> crate::vector::Vec2 {
        crate::vector::Vec2::new(self.0[0], self.0[1])
    }
}

/// Les quatre trous de la barre arrière, repère barre.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BarHoles {
    /// Petit bout de la barre. C'est le trou le **plus loin** de la couronne,
    /// donc celui où le moment de flexion est nul.
    pub latch: BarHole,
    /// Premier pion rencontré depuis la couronne : c'est lui qui voit le
    /// moment maximal.
    pub anchor: BarHole,
    /// Trou de la couronne intérieure. Déporté latéralement : l'effort de couronne
    /// n'y est pas sur l'axe. Les fichiers gardent son nom d'origine, `up660`.
    #[serde(rename = "up660")]
    pub crown_inner: BarHole,
    /// Trou de la couronne extérieure, sur l'axe. C'est lui qui définit l'axe de la
    /// barre avec l'ancrage. `up680` dans les fichiers.
    #[serde(rename = "up680")]
    pub crown_outer: BarHole,
}

/// Barre arrière, la pièce qui relie la couronne du caisson du haut à la paire
/// ancrage/verrou du caisson du bas. Goupillée en un point en haut
/// (articulation, moment nul) et en **deux** points en bas (encastrement) :
/// elle travaille donc en flexion, ce qu'aucun élément à deux forces ne fait.
///
/// **Orientation.** Toutes les abscisses sont mesurées depuis le **petit bout**,
/// celui du verrou. L'ordre le long de la barre est : verrou, ancrage,
/// couronne.
///
/// **Largeur variable.** Le profil n'est plus deux paliers et une marche mais
/// une ligne brisée : 40 mm sur les 30 premiers millimètres, pente rectiligne
/// jusqu'à 70 mm à l'abscisse 100, puis 70 jusqu'au bout. C'est ce qui a motivé
/// le passage d'une vérification aux seuls trous à un balayage continu : sur une
/// pente, la section critique n'a aucune raison de tomber sur un trou.
///
/// **L'élargissement est entièrement vers l'avant.** Le bord arrière est une
/// droite parallèle à l'axe des trous sur toute la longueur, à `rear_edge_offset`
/// de celui-ci. C'est cette droite qui doit rester devant la face arrière du
/// caisson.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RearBar {
    pub thickness: f64,
    pub length: f64,
    /// Profil de largeur, `[abscisse, largeur]` croissant en abscisse.
    /// Interpolation linéaire entre points, palier au-delà du dernier.
    pub width_profile: Vec<[f64; 2]>,
    /// Distance de l'axe des trous au bord **arrière**, constante sur toute la
    /// longueur puisque ce bord est rectiligne.
    pub rear_edge_offset: f64,
    /// Diamètre de perçage `d0` (goupille + jeu), pas le diamètre de goupille :
    /// c'est lui qui retire de la matière au calcul de section nette.
    pub hole_diameter: f64,
    pub holes: BarHoles,
    /// Masse de la pièce, kg. Descriptif : n'entre dans aucun calcul d'effort.
    pub mass_kg: f64,
    /// Limite d'élasticité, MPa.
    pub yield_strength: f64,
    /// Résistance à la rupture, MPa.
    pub ultimate_strength: f64,
}

impl RearBar {
    /// Largeur à l'abscisse donnée, par interpolation linéaire du profil.
    /// Hors du profil, la largeur du point le plus proche — une barre ne se
    /// termine pas en pointe parce qu'on a dépassé sa cotation.
    pub fn width_at(&self, x: f64) -> f64 {
        let p = &self.width_profile;
        match p.first() {
            None => 0.0,
            Some(first) if x <= first[0] => first[1],
            Some(_) => {
                for w in p.windows(2) {
                    let (a, b) = (w[0], w[1]);
                    if x <= b[0] {
                        let span = b[0] - a[0];
                        // Deux points à la même abscisse : une marche franche.
                        // On prend la valeur d'après, la plus étroite des deux
                        // n'ayant aucune raison de gouverner ici.
                        if span.abs() < f64::EPSILON {
                            return b[1];
                        }
                        return a[1] + (b[1] - a[1]) * (x - a[0]) / span;
                    }
                }
                p[p.len() - 1][1]
            }
        }
    }

    /// Distance de l'axe des trous au bord **avant** à cette abscisse. Le bord
    /// arrière étant fixe, tout l'élargissement va vers l'avant.
    pub fn front_edge_at(&self, x: f64) -> f64 {
        self.width_at(x) - self.rear_edge_offset
    }

    /// Trou de barre correspondant à la rangée de couronne utilisée.
    pub fn crown_hole(&self, row: CrownRow) -> BarHole {
        match row {
            CrownRow::Int => self.holes.crown_inner,
            CrownRow::Ext => self.holes.crown_outer,
        }
    }

    /// Distance du centre d'un trou au bord le plus proche, perpendiculairement
    /// à l'axe.
    pub fn edge_distance_at(&self, hole: BarHole) -> f64 {
        let front = self.front_edge_at(hole.along());
        (front - hole.lateral()).min(hole.lateral() + self.rear_edge_offset)
    }

    /// Aire brute à une abscisse.
    pub fn area_at(&self, x: f64) -> f64 {
        self.thickness * self.width_at(x)
    }

    /// Module de flexion brut à une abscisse.
    pub fn modulus_at(&self, x: f64) -> f64 {
        self.thickness * self.width_at(x).powi(2) / 6.0
    }

    /// Aire nette au droit d'un trou.
    pub fn net_area_at(&self, x: f64) -> f64 {
        self.thickness * (self.width_at(x) - self.hole_diameter)
    }

    /// Module de flexion net au droit d'un trou, **quelle que soit sa position**
    /// dans la largeur. Retirer de la matière hors de la fibre neutre déplace le
    /// centroïde : les deux fibres extrêmes n'ont alors plus le même module, et
    /// c'est la plus petite qui gouverne.
    ///
    /// À déport nul, l'expression retombe sur `t(w³ − d0³)/(6w)` — le trou
    /// traité comme une fente sur la fibre neutre, et non `t(w − d0)²/6` qui
    /// vaudrait pour un trou en fibre extrême et surestimerait d'un facteur 2.
    pub fn net_modulus_at(&self, hole: BarHole) -> f64 {
        let t = self.thickness;
        let d = self.hole_diameter;
        let back = self.rear_edge_offset;
        let front = self.front_edge_at(hole.along());
        let w = front + back;

        // Section pleine, repérée depuis l'axe des trous.
        let a_full = t * w;
        let c_full = (front - back) / 2.0;
        let i_full = t * w.powi(3) / 12.0 + a_full * c_full.powi(2);
        // Le trou, assimilé à une fente de largeur `d`.
        let a_hole = t * d;
        let c_hole = hole.lateral();
        let i_hole = t * d.powi(3) / 12.0 + a_hole * c_hole.powi(2);

        let a_net = a_full - a_hole;
        let c_net = (a_full * c_full - a_hole * c_hole) / a_net;
        let i_net = (i_full - i_hole) - a_net * c_net.powi(2);
        let v = (front - c_net).abs().max((c_net + back).abs());
        i_net / v
    }
}

/// Goupilles d'assemblage, mm et MPa.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PinSpec {
    pub diameter: f64,
    pub ultimate: f64,
    /// Part de section qui reste, une fois l'alésage du plongeur retiré.
    pub net_section: f64,
}

/// Tôles que ces goupilles traversent, mm et MPa.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlateSpec {
    pub flank_thickness: f64,
    /// La pièce prise entre les flancs : barre arrière ou bielle.
    pub bar_thickness: f64,
    pub ultimate: f64,
}

/// Goupilles et tôles d'une enceinte. Des données de fabricant : elles voyagent avec sa
/// fiche, et aucune enceinte n'emprunte celles d'une autre.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RiggingHardware {
    pub pin: PinSpec,
    pub plate: PlateSpec,
}

/// Tout ce qui entre dans le calcul de rigging (brief §3) : c'est à partir de
/// ces seuls champs que `super::geometry::SpeakerGeometry` dérive tous les
/// trous et bras de levier.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpeakerMechanicalModel {
    pub depth: f64,
    pub height: f64,
    pub total_vertical_angle: f64,
    pub mass_kg: f64,
    pub cg: [f64; 2],
    pub hinge: Hinge,
    pub crown: Crown,
    /// Verrou et ancrage, en polaire depuis `ht`. Ils remplacent les
    /// `crown.anchor_angle` / `crown.latch_angle` de l'ancien modèle, qui
    /// supposaient les deux trous sur le même cercle de 680 — ce n'est plus le
    /// cas du verrou.
    pub latch: PolarHole,
    pub anchor: PolarHole,
    /// Entraxe ancrage-verrou, mm. Paramètre pilote du dessin : c'est lui qui
    /// fixe la longueur de barre et le bras du couple qui reprend le moment.
    pub latch_offset: f64,
    pub splay_grid: Vec<f64>,
    pub frame_hole_splay: f64,
    /// Abscisse de la face **arrière** du caisson, repère enceinte. Cotée
    /// séparément de `depth` : la cote du modèle est 351 et non `depth/2`, et
    /// c'est elle que le bord arrière de la barre ne doit pas franchir.
    pub rear_face_x: f64,
    pub rear_bar: RearBar,
    /// `None` tant que personne ne les a données : les charges restent alors non vérifiées.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hardware: Option<RiggingHardware>,
}

/// Une enceinte telle que la voit la statique : ce qui la tient, ce qu'elle pèse, et ce
/// qui se monte dessous. Rien de ce qu'elle rayonne.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RiggedSpeaker {
    pub id: String,
    pub name: String,
    #[serde(flatten)]
    pub mechanical: SpeakerMechanicalModel,
    /// Enceintes accrochables directement sous celle-ci (voir `BelowCompatibility`).
    pub compatible_below: Vec<BelowCompatibility>,
    /// Ce que la pièce présente en haut et en bas (voir `attachment`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attachments: Option<Attachments>,
    /// Cotes de départ, jamais relues sur la vraie pièce.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub to_confirm: bool,
}

impl RiggedSpeaker {
    /// Déclaration de jonction vers l'enceinte du dessous, si elle existe.
    pub fn below(&self, lower_speaker_model_id: &str) -> Option<&BelowCompatibility> {
        self.compatible_below
            .iter()
            .find(|c| c.speaker_model_id == lower_speaker_model_id)
    }

    /// Peut-on monter `lower` directement dessous ? `Some` porte le splay
    /// recommandé, s'il y en a un de déclaré pour cette paire.
    pub fn accept_below(&self, lower: &Self, flown: bool) -> Option<Option<SplayRange>> {
        if let Some(pair) = self.below(&lower.id) {
            return pair.allows(flown).then_some(pair.recommended_splay);
        }
        let (mine, theirs) = (self.attachments.as_ref()?, lower.attachments.as_ref()?);
        mine.accept_below(theirs, flown).then_some(None)
    }
}

impl BelowCompatibility {
    /// La jonction est-elle autorisée dans ce compartiment ?
    pub fn allows(&self, flown: bool) -> bool {
        if flown {
            self.flown
        } else {
            self.stacked
        }
    }
}
