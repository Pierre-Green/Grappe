//! Ce qu'un fichier contient, en quelques lignes : ses modèles, pour les reconnaître dans une
//! liste sans l'ouvrir.

use super::{BoxType, Gll};
use serde::{Deserialize, Serialize};

/// Les types de la bibliothèque (`src/lib/sources.ts`), dans le même ordre.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ModelKind {
    LineSource,
    Cca,
    PointSource,
    Subwoofer,
}

/// Une enceinte, toutes ses versions réunies : « K2 » pour K2 70, K2 90 et K2 110.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Model {
    pub name: String,
    pub kind: ModelKind,
    /// Combien de caisses du fichier la décrivent : ouvertures, préréglages, façons de la monter.
    pub versions: usize,
    /// Largeur, hauteur, profondeur de la moins encombrante : d'autres comptent leur accroche.
    pub size_mm: Option<[f64; 3]>,
    pub mass_kg: Option<f64>,
    /// À −6 dB, la plus large de ses versions.
    pub band_hz: [f64; 2],
    /// Ouvertures lues sur le ballon, de la plus serrée à la plus large. Aucune pour un sub ; pas
    /// de verticale pour une boîte de grappe, où c'est la grappe qui la fait.
    pub horizontal_deg: Option<[f64; 2]>,
    pub vertical_deg: Option<[f64; 2]>,
}

/// Une boîte à courbure constante ne se monte jamais droite.
const CCA_FROM_DEG: f64 = 5.0;

impl Gll {
    /// Ses angles, si c'est une boîte de grappe : elle s'accroche à une autre, et n'est pas un sub.
    pub fn hangs(&self, one: &BoxType, is_sub: bool) -> Option<Vec<f64>> {
        let splays = self.splays(one);
        // Des côtés droits et de grands angles : une enceinte ordinaire, montée par paire.
        let pairs = one.taper_deg() < 0.5 && splays.last().is_some_and(|s| *s > 10.0);
        (!is_sub && !pairs && !splays.is_empty()).then_some(splays)
    }

    /// Le rang des boîtes de grappe.
    pub fn arrays(&self) -> Vec<usize> {
        self.boxes.iter().enumerate()
            .filter(|(_, b)| b.size_m().is_some() && b.mass_kg.is_some() && self.is_sub(b).is_ok_and(|sub| self.hangs(b, sub).is_some()))
            .map(|(i, _)| i).collect()
    }

    /// Combien de cadres d'accroche portent une de ses boîtes.
    pub fn bumpers(&self) -> usize {
        let arrays = self.arrays();
        self.frames.iter().filter(|f| arrays.iter().any(|i| self.carries(f, &self.boxes[*i]))).count()
    }

    /// Ses modèles, rangés par type. Les caisses qui ne s'importent pas n'y sont pas.
    pub fn models(&self) -> Result<Vec<Model>, String> {
        let arrays = self.arrays();
        let mut out: Vec<(Model, Vec<&str>)> = Vec::new();
        for (i, one) in self.boxes.iter().enumerate().filter(|(_, b)| self.refusal(b).is_none()) {
            let sheet = self.convert(one, "", None)?.sheet;
            let kind = match self.hangs(one, sheet.is_sub).filter(|_| arrays.contains(&i)) {
                Some(splays) if splays[0] >= CCA_FROM_DEG => ModelKind::Cca,
                Some(_) => ModelKind::LineSource,
                None if sheet.is_sub => ModelKind::Subwoofer,
                None => ModelKind::PointSource,
            };
            let [wide, high] = sheet.coverage_deg.map(|v| Some([v, v]));
            let new = Model {
                name: one.name.clone(), kind, versions: 1,
                size_mm: one.size_m().map(|s| s.map(|v| (v * 1000.0).round())),
                mass_kg: one.mass_kg.map(|m| (m * 10.0).round() / 10.0),
                band_hz: sheet.band_hz.map(f64::round),
                horizontal_deg: wide.filter(|_| !sheet.is_sub),
                vertical_deg: high.filter(|_| kind == ModelKind::PointSource),
            };
            match out.iter_mut().find(|(m, _)| m.same_box(&new)) {
                Some((m, names)) => {
                    m.join(&new);
                    names.push(&one.name);
                }
                None => out.push((new, vec![&one.name])),
            }
        }
        let mut named: Vec<Model> = Vec::new();
        for (m, names) in out {
            let m = Model { name: shared(&names), ..m };
            // Avec et sans son cadre d'accroche, la masse change, pas le nom.
            match named.iter_mut().find(|n| n.kind == m.kind && n.name == m.name) {
                Some(known) => known.join(&m),
                None => named.push(m),
            }
        }
        named.sort_by_key(|m| m.kind);
        Ok(named)
    }
}

impl Model {
    /// La même caisse, tournée ou réglée autrement.
    fn same_box(&self, other: &Self) -> bool {
        self.kind == other.kind && self.mass_kg == other.mass_kg && family(&self.name) == family(&other.name)
    }

    fn join(&mut self, other: &Self) {
        let wider = |a: [f64; 2], b: [f64; 2]| [a[0].min(b[0]), a[1].max(b[1])];
        let bulk = |m: &Self| (m.mass_kg.unwrap_or(f64::INFINITY), m.size_mm.map_or(f64::INFINITY, |s| s.iter().product()));
        if bulk(other) < bulk(self) {
            (self.mass_kg, self.size_mm) = (other.mass_kg, other.size_mm);
        }
        self.versions += other.versions;
        self.band_hz = wider(self.band_hz, other.band_hz);
        self.horizontal_deg = self.horizontal_deg.zip(other.horizontal_deg).map(|(a, b)| wider(a, b));
        self.vertical_deg = self.vertical_deg.zip(other.vertical_deg).map(|(a, b)| wider(a, b));
    }
}

/// « KS28_100_C », « K2 70 », « E8-90x50 » : tout ce qui suit le premier mot peut être un réglage.
fn words(name: &str) -> Vec<&str> {
    let is_aim = |t: &str| t.split_once('x').is_some_and(|(h, v)| [h, v].iter().all(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())));
    let parts = name.split([' ', '_']).filter(|w| !w.is_empty());
    parts.flat_map(|w| match w.rsplit_once('-') {
        Some((start, end)) if !start.is_empty() && is_aim(end) => vec![start, end],
        _ => vec![w],
    }).collect()
}

fn family(name: &str) -> &str {
    words(name).first().copied().unwrap_or(name)
}

/// Le début commun à ces noms, mot par mot. Un seul nom reste entier.
fn shared(names: &[&str]) -> String {
    let all: Vec<Vec<&str>> = names.iter().map(|n| words(n)).collect();
    if names.iter().all(|n| *n == names[0]) {
        return names[0].trim().to_string();
    }
    let count = (0..all[0].len()).take_while(|i| all.iter().all(|w| w.get(*i) == all[0].get(*i))).count();
    all[0][..count].join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_share_the_start_of_their_name() {
        assert_eq!(shared(&["K2 70", "K2 110"]), "K2");
        assert_eq!(shared(&["KARA II 70", "KARA II 90L"]), "KARA II");
        assert_eq!(shared(&["KS28_100", "KS28_60_C_SR"]), "KS28");
        assert_eq!(shared(&["Point 12 (60 h x 90 v)"]), "Point 12 (60 h x 90 v)");
        assert_eq!(shared(&["KS28_60", "KS28_60"]), "KS28_60");
        assert_eq!(shared(&["E8-90x50", "E8-50x90"]), "E8");
        assert_eq!(shared(&["Q10-110x40"]), "Q10-110x40");
        assert_eq!((family("10S-D-110x55"), family("ULTRA-X20"), family("MM-4XP")), ("10S-D", "ULTRA-X20", "MM-4XP"));
    }

    #[test]
    fn a_joined_version_widens_the_ranges_and_keeps_the_bare_box() {
        let one = |size: f64, mass: f64, h: f64| Model {
            name: "J-SUB".into(), kind: ModelKind::PointSource, versions: 1, size_mm: Some([size; 3]), mass_kg: Some(mass),
            band_hz: [50.0, 100.0 * h], horizontal_deg: Some([h; 2]), vertical_deg: None,
        };
        let mut framed = one(600.0, 172.0, 90.0);
        framed.join(&one(500.0, 106.0, 60.0));
        assert_eq!((framed.versions, framed.mass_kg, framed.size_mm), (2, Some(106.0), Some([500.0; 3])));
        assert_eq!((framed.horizontal_deg, framed.band_hz), (Some([60.0, 90.0]), [50.0, 9000.0]));
    }
}
