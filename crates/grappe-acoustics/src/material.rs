//! Ce dont sont faits les obstacles : leur matière, et leur surface.
//!
//! **La matière** dit ce que le son devient en traversant : densité et vitesse du son d'un
//! solide, résistance au passage de l'air d'un poreux. L'épaisseur n'en fait pas partie : c'est
//! le volume qui la donne, et elle peut y changer d'un endroit à l'autre.
//!
//! **La surface** dit ce qui n'est pas renvoyé (absorption) et ce qui repart de travers
//! (diffusion), par octave, comme les tables. L'absorption compte aussi ce qui traverse : vu de
//! la salle, c'est perdu.
//!
//! Traversée (`Matter::wall`) : onde plane de face, mur infini, air des deux côtés. Un vrai mur
//! laisse passer davantage, par ses joints, ses bords et les incidences rasantes.

use realfft::num_complex::Complex64;
use serde::{Deserialize, Serialize};
use std::f64::consts::TAU;

/// Octaves des tables d'absorption. Au-delà, la valeur du bord est gardée.
pub const SURFACE_BANDS_HZ: [f64; 6] = [125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0];
/// Octaves où l'on montre ce qui traverse.
const WALL_BANDS_HZ: [f64; 9] = [31.5, 63.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0];
/// Fréquences moyennées en énergie dans chaque octave : une plaque épaisse y résonne.
const LINES_PER_BAND: usize = 9;

/// L'air à 20 °C.
const AIR_SPEED: f64 = 343.2;
pub(crate) const AIR_DENSITY: f64 = 1.204;
const AIR_GAMMA: f64 = 1.4;
const AIR_PRANDTL: f64 = 0.71;
const AIR_IMPEDANCE: f64 = AIR_DENSITY * AIR_SPEED;

pub const THICKNESS_MM: std::ops::RangeInclusive<f64> = 0.1..=20_000.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MaterialFamily {
    Masonry,
    Wood,
    Metal,
    Glass,
    Membrane,
    Absorber,
    Ground,
    Audience,
    Other,
}

/// D'où viennent les chiffres de la surface.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Basis {
    Measured,
    /// Ordre de grandeur usuel des tables.
    Usual,
    /// Supposé, ou déduit d'un calcul.
    Estimated,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Nature {
    Solid {
        /// Vitesse du son dans la matière, m/s.
        sound_speed_m_s: f64,
        /// Part de l'énergie perdue par oscillation.
        loss_factor: f64,
    },
    Porous {
        /// Résistance au passage de l'air, Pa·s/m².
        flow_resistivity: f64,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Matter {
    pub density_kg_m3: f64,
    /// Épaisseur courante, proposée pour la paroi d'un objet creux, mm.
    pub thickness_mm: f64,
    #[serde(flatten)]
    pub nature: Nature,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Material {
    pub id: String,
    pub name: String,
    pub family: MaterialFamily,
    /// `None` : inconnue. Rien ne dit alors ce qui traverse.
    pub matter: Option<Matter>,
    /// De 0 à 1, aux fréquences de `SURFACE_BANDS_HZ`.
    pub absorption: [f64; SURFACE_BANDS_HZ.len()],
    pub scattering: [f64; SURFACE_BANDS_HZ.len()],
    pub basis: Basis,
    /// Source des chiffres, et ce qu'il faut en savoir.
    #[serde(default)]
    pub note: String,
}

/// Une paroi d'une épaisseur donnée.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Wall {
    pub mass_kg_m2: f64,
    pub bands_hz: Vec<f64>,
    /// Ce que le son perd en la traversant, dB.
    pub through_db: Vec<f64>,
}

impl Matter {
    pub fn check(&self) -> Result<(), String> {
        let nature = match self.nature {
            Nature::Solid { sound_speed_m_s, loss_factor } => {
                (50.0..=15_000.0).contains(&sound_speed_m_s) && (0.0..=1.0).contains(&loss_factor)
            }
            Nature::Porous { flow_resistivity } => (100.0..=1e8).contains(&flow_resistivity),
        };
        let ok = nature && (1.0..=25_000.0).contains(&self.density_kg_m3) && THICKNESS_MM.contains(&self.thickness_mm);
        ok.then_some(()).ok_or_else(|| {
            "matière hors domaine : densité 1 à 25 000 kg/m³, épaisseur 0,1 mm à 20 m, vitesse du son 50 à 15 000 m/s, pertes 0 à 1, résistance à l'air 100 à 10⁸ Pa·s/m²".into()
        })
    }

    /// Impédance rapportée à celle de l'air, et nombre d'onde, rad/m.
    fn medium(&self, f: f64) -> (Complex64, Complex64) {
        match self.nature {
            Nature::Solid { sound_speed_m_s, loss_factor } => {
                // Raideur complexe : la vitesse en est la racine.
                let speed = sound_speed_m_s * Complex64::new(1.0, loss_factor).sqrt();
                (self.density_kg_m3 * speed / AIR_IMPEDANCE, TAU * f / speed)
            }
            // Relaxation (Wilson, 1993), pores droits et matière presque toute en air. Juste aussi
            // dans le grave, où la loi de Miki, calée sur des mesures, sort de son domaine.
            Nature::Porous { flow_resistivity } => {
                let slow = |time_s: f64| Complex64::new(1.0, TAU * f * time_s).sqrt().inv();
                let viscous_s = 2.0 * AIR_DENSITY / flow_resistivity;
                let fluid = (1.0 - slow(viscous_s)).inv();
                let stiffness = (1.0 + (AIR_GAMMA - 1.0) * slow(AIR_PRANDTL * viscous_s)).inv();
                // Trame souple (Panneton, 2007) : légère, elle bouge avec l'air au lieu de le
                // freiner. Densité et raideur sont rapportées à l'air.
                let whole = self.density_kg_m3 / AIR_DENSITY + 1.0;
                let density = (whole * fluid - 1.0) / (fluid + whole - 2.0);
                ((density * stiffness).sqrt(), TAU * f / AIR_SPEED * (density / stiffness).sqrt())
            }
        }
    }

    /// Impédance d'une matière sans fond, rapportée à celle de l'air, en `e^(+jωt)`.
    pub fn impedance(&self, f: f64) -> Complex64 {
        self.medium(f).0
    }

    /// Part de la pression qui traverse, à une fréquence.
    pub fn transmission(&self, thickness_m: f64, f: f64) -> Complex64 {
        let (z, k) = self.medium(f);
        let turn = k * thickness_m;
        // Une couche si épaisse qu'il n'en sort rien ferait déborder le sinus.
        if turn.im < -300.0 {
            return Complex64::new(0.0, 0.0);
        }
        2.0 / (2.0 * turn.cos() + Complex64::i() * (z + z.inv()) * turn.sin())
    }

    pub fn wall(&self, thickness_mm: f64) -> Result<Wall, String> {
        self.check()?;
        if !THICKNESS_MM.contains(&thickness_mm) {
            return Err("épaisseur hors domaine : 0,1 mm à 20 m".into());
        }
        let thickness_m = thickness_mm / 1000.0;
        let lost = |center: f64| {
            let line = |i: usize| center * 2f64.powf((i as f64 + 0.5) / LINES_PER_BAND as f64 - 0.5);
            let energy: f64 = (0..LINES_PER_BAND).map(|i| self.transmission(thickness_m, line(i)).norm_sqr()).sum();
            // Borné : l'infini ne s'écrit pas en JSON. `max` : jamais de −0.
            (-10.0 * (energy / LINES_PER_BAND as f64).max(1e-20).log10()).max(0.0)
        };
        Ok(Wall {
            mass_kg_m2: self.density_kg_m3 * thickness_m,
            bands_hz: WALL_BANDS_HZ.to_vec(),
            through_db: WALL_BANDS_HZ.map(lost).to_vec(),
        })
    }
}

impl Material {
    pub fn check(&self) -> Result<(), String> {
        let named = |e: String| format!("matériau « {} » : {e}", self.name);
        self.matter.as_ref().map_or(Ok(()), Matter::check).map_err(named)?;
        let shares = self.absorption.iter().chain(&self.scattering).all(|v| (0.0..=1.0).contains(v));
        shares.then_some(()).ok_or_else(|| named("absorption et diffusion vont de 0 à 1".into()))
    }
}
