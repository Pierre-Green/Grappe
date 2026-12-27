//! Quelles caisses d'un fichier se montent ensemble.

use super::{BoxType, Gll};

impl Gll {
    /// Les angles prévus quand `lower` pend directement sous `upper`, degrés. `None` : le fichier
    /// ne les monte pas ainsi.
    pub fn joint(&self, upper: &BoxType, lower: &BoxType) -> Option<Vec<f64>> {
        let link = self.links.iter().find(|l| l.upper == upper.detail && l.lower == lower.detail)?;
        // Un angle rentrant n'a pas de sens pour nos boîtes.
        let mut out: Vec<f64> = link.splays.iter().copied().filter(|s| (0.0..=60.0).contains(s)).collect();
        out.sort_by(f64::total_cmp);
        out.dedup();
        (!out.is_empty()).then_some(out)
    }

    /// Celles que des accouplements relient à `of`, de proche en proche, elle comprise. `among` :
    /// le rang des caisses à regarder.
    pub fn connected(&self, among: &[usize], of: usize) -> Vec<usize> {
        let mut out = vec![of];
        let mut next = 0;
        while let Some(from) = out.get(next).copied() {
            next += 1;
            let new: Vec<usize> = among.iter().copied().filter(|i| !out.contains(i) && (self.goes(from, *i) || self.goes(*i, from))).collect();
            out.extend(new);
        }
        out.sort_unstable();
        out
    }

    /// Les groupes de caisses interchangeables : chacune se monte au-dessus et en dessous de
    /// toutes les autres du groupe.
    pub fn systems(&self, among: &[usize]) -> Vec<Vec<usize>> {
        let mut out: Vec<Vec<usize>> = Vec::new();
        for i in among.iter().copied() {
            match out.iter_mut().find(|g| g.iter().all(|j| self.goes(i, *j) && self.goes(*j, i))) {
                Some(group) => group.push(i),
                None => out.push(vec![i]),
            }
        }
        out
    }

    fn goes(&self, upper: usize, lower: usize) -> bool {
        self.joint(&self.boxes[upper], &self.boxes[lower]).is_some()
    }
}
