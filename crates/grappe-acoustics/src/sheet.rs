//! Ce qu'une fiche dit du rayonnement d'une enceinte. Données de fabricant ou relevé
//! d'identification : rien n'est calculé ici.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CabinetKind {
    /// Rayonne dans un cône : front-fill, rappel, retour, délai.
    PointSource,
    /// Supposé omnidirectionnel : la boîte est petite devant la longueur d'onde.
    Subwoofer,
}

/// Nature du front rayonné par le guide d'onde. Ce n'est pas un détail de
/// fiche technique : c'est elle qui décide des critères WST applicables.
/// Angler deux fronts **plans** ouvre entre eux une zone sans énergie, que le
/// critère 5 du papier borne. Un guide à courbure constante rayonne déjà un
/// secteur qui se juxtapose à celui de son voisin : cette zone n'existe pas, et
/// lui appliquer le critère 5 répondrait à une autre question que celle posée.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum WaveguideFront {
    /// Front plan (guide isophase, type DOSC).
    #[default]
    Isophase,
    /// Front à courbure constante, rayonnant le secteur `directivity_vertical`.
    ConstantCurvature,
}

/// Niveau au bord du secteur qui donne un raccord plat entre deux guides
/// voisins : les deux contributions s'y somment, soit +6 dB.
fn default_level_at_half_coverage_db() -> f64 {
    -6.0
}

/// Ce qu'on a réellement relevé du guide, par identification d'un modèle
/// d'ouverture sur des polaires simulées ou mesurées. Optionnel : un modèle
/// d'enceinte reste utilisable sans, avec les seules valeurs de fiche.
///
/// Les trois champs ne se lisent pas de la même façon selon le front :
/// - front **plan**, `acoustic_mouth_height_mm` est le `D` équivalent qui pilote
///   le critère 5, et `wavefront_radius_m` (très grand) sert seulement à chiffrer
///   la planéité résiduelle ;
/// - front **courbé**, `acoustic_mouth_height_mm` et `wavefront_radius_m` sont
///   corrélés par l'ajustement : pris isolément aucun des deux n'a de sens, seul
///   leur rapport `D/R` — le secteur — est bien déterminé. Le `D` identifié n'est
///   alors **pas** une hauteur de bouche et ne doit jamais servir d'ARF.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GuideMeasurement {
    /// `D` équivalent identifié, mm.
    pub acoustic_mouth_height_mm: f64,
    /// Rayon du front identifié, m. `None` = front strictement plan.
    pub wavefront_radius_m: Option<f64>,
    /// Niveau au bord du secteur en fonction de la fréquence : `(Hz, dB)`
    /// relatifs à l'axe, relevés à la moitié de l'ouverture du guide. Alimente
    /// la bosse au raccord fréquence par fréquence, au lieu d'une valeur unique.
    pub edge_level_db: Vec<(f64, f64)>,
}

/// Descriptif acoustique d'une enceinte. Aucun calcul de **rigging** n'en
/// dépend —
/// mais les critères WST s'y appuient entièrement : le front, la bouche du
/// guide et son secteur sont des propriétés de l'enceinte, pas des réglages
/// d'outil.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpeakerAcousticsModel {
    /// Limite basse d'une enceinte à guide, Hz : −6 dB, puis 24 dB par octave. Une pente
    /// supposée, faute de mesure. 0 : inconnue, rien n'est coupé. Une enceinte sans guide
    /// a sa bande utile (`direct`).
    pub fs: f64,
    pub directivity_horizontal: f64,
    /// Ouverture verticale d'une caisse seule, degrés. Pour un guide à courbure
    /// constante c'est le secteur θ qu'il rayonne, donc le splay maximal
    /// exploitable. 0 pour un front isophase : la ligne n'ouvre alors que par
    /// le splay mécanique.
    pub directivity_vertical: f64,
    /// Nature du front rayonné.
    pub wg_front: WaveguideFront,
    /// Hauteur de bouche du guide, mm — le `D` des critères WST, dont dérive
    /// l'ARF. Distincte de la hauteur de caisse : c'est la part réellement
    /// occupée par la source. 0 = non renseignée.
    pub wg_output_height: f64,
    /// Niveau du guide à la moitié de son secteur (dB, négatif), relevé en
    /// simulation ou en mesure. −6 dB donne un raccord plat entre deux caisses
    /// voisines. Sans objet pour un front isophase.
    pub wg_level_at_half_coverage_db: f64,
    /// Secteur encore rayonné par un guide **isophase**, degrés. 0 = front
    /// parfaitement plan. Ce n'est pas une coquetterie : c'est lui qui décale
    /// l'angle de raccord vers une caisse à guide courbé, par tangence des deux
    /// fronts. Sans objet pour un front courbé, dont le secteur est
    /// `directivity_vertical`.
    pub wg_isophase_sector_deg: f64,
    /// Relevé d'identification du guide, quand il existe. Il prime sur les
    /// valeurs de fiche pour ce qu'il renseigne.
    pub guide_measurement: Option<GuideMeasurement>,
    /// Raccord sous lequel jouent les haut-parleurs de grave et non le guide, Hz.
    /// Ils sont tenus pour omnidirectionnels. `None` : le guide sur toute la bande.
    #[serde(default)]
    pub omni_below_hz: Option<f64>,
    /// Enceinte sans guide : sub ou point source qui se vole. `None` : un guide,
    /// donc une line source ou une courbure constante selon `wg_front`.
    #[serde(default)]
    pub direct: Option<DirectRadiation>,
}

/// Rayonnement d'une enceinte sans guide. Les ouvertures d'une point source sont
/// `directivity_horizontal` et `directivity_vertical`, à −6 dB.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DirectRadiation {
    pub kind: CabinetKind,
    /// Bande utile, Hz : filtres du 4e ordre à ces deux fréquences (−6 dB).
    pub band_hz: [f64; 2],
}

// `Default` écrit à la main plutôt que dérivé : le niveau au demi-secteur vaut
// −6 dB, celui qui donne un raccord plat.
impl Default for SpeakerAcousticsModel {
    fn default() -> Self {
        Self {
            fs: 0.0,
            directivity_horizontal: 0.0,
            directivity_vertical: 0.0,
            wg_front: WaveguideFront::default(),
            wg_output_height: 0.0,
            wg_level_at_half_coverage_db: default_level_at_half_coverage_db(),
            wg_isophase_sector_deg: 0.0,
            guide_measurement: None,
            omni_below_hz: None,
            direct: None,
        }
    }
}

impl SpeakerAcousticsModel {
    /// Refuse ce qui n'a pas de sens. Une fiche incomplète passe : c'est la prédiction
    /// qui dit ce qui lui manque.
    pub fn check(&self) -> Result<(), String> {
        let within = |what: &str, value: f64, low: f64, high: f64| {
            let ok = (low..=high).contains(&value);
            ok.then_some(()).ok_or_else(|| format!("{what} : {value} n'est pas entre {low} et {high}"))
        };
        let a = self;
        for (what, v) in [("ouverture horizontale", a.directivity_horizontal), ("ouverture verticale", a.directivity_vertical)] {
            within(what, v, 0.0, 360.0)?;
        }
        within("hauteur de bouche", a.wg_output_height, 0.0, 5000.0)?;
        if let Some(d) = &a.direct {
            let [low, high] = d.band_hz;
            within("bande utile", low, 10.0, 24_000.0)?;
            within("bande utile", high, low + 1.0, 24_000.0)?;
        }
        Ok(())
    }
}
