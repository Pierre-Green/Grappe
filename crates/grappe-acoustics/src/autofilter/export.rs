//! Les fichiers à charger dans le processeur.

use super::super::scene::SoundScene;
use super::{FilterSet, LowFilter};

/// Un fichier à écrire : nom et contenu.
pub type ExportFile = (String, String);

/// Un FIR par canal d'ampli, un coefficient par ligne — le format texte que
/// lisent la plupart des processeurs —, plus une notice avec les retards.
pub fn export(
    scene: &SoundScene,
    filters: &FilterSet,
) -> Result<Vec<ExportFile>, String> {
    let settings = scene.autofilter;
    settings.check()?;
    let sample_rate_hz = settings.sample_rate_hz;
    let active = scene.tuned();
    let per = settings.boxes_per_channel;
    let timbre = filters.timbre(settings.fir_min_hz);
    // La même correction pour toutes les boîtes : leurs écarts, donc la
    // directivité, ne changent pas.
    let mut corrected = filters.clone();
    if let Some(t) = &timbre {
        for gains in corrected.arrays.iter_mut().flat_map(|a| &mut a.gains_db) {
            gains.iter_mut().zip(&t.fir_db).for_each(|(g, c)| *g += c);
        }
    }
    let mut files = Vec::new();
    let mut list = String::new();
    let mut delay = 0;
    let (mut ways, mut whole) = (false, false);
    for (n, tuned) in active.iter().enumerate() {
        let array = tuned.system;
        let boxes = array.sources.len();
        let name = array.name;
        let firs = corrected
            .firs(array.id, boxes, &settings)
            .ok_or_else(|| format!("« {name} » a changé depuis le calcul des filtres"))?;
        let filtered: Vec<usize> = (0..boxes).filter(|&i| tuned.filters(&array.sources[i])).collect();
        for shared in filtered.chunks(per) {
            let (first, last) = (shared[0], shared[shared.len() - 1]);
            let range = if tuned.alone {
                String::new()
            } else if shared.len() == 1 {
                format!("_boite-{:02}", first + 1)
            } else {
                format!("_boites-{:02}-{:02}", first + 1, last + 1)
            };
            // Le numéro évite que deux sources de même nom s'écrasent.
            let file = format!("{:02}_{}{range}.txt", n + 1, file_name(name));
            let fir = &firs[first];
            delay = fir.delay_samples();
            let guide = array.sources[first].is_guide();
            ways |= guide;
            whole |= !guide;
            list += &format!("{file}{}\n", if guide { "" } else { " (toute l'enceinte)" });
            // Toujours le nombre de coefficients demandé : certains processeurs l'exigent.
            let taps = fir.taps.iter().copied().chain(std::iter::repeat(0.0)).take(settings.taps);
            files.push((file, taps.map(|t| format!("{t:.12}\n")).collect()));
        }
    }
    if files.is_empty() {
        return Err("export FIR : aucune enceinte réglée par l'autofilter ne joue".into());
    }
    let common = timbre.map_or(String::new(), |t| {
        let rows: String = t
            .low
            .iter()
            .enumerate()
            .map(|(i, LowFilter { filter: p, octaves })| {
                let kind = match octaves {
                    Some(o) => format!("Cloche, Q {:.2} ({o:.2} octave a mi-gain)", p.q),
                    None => format!("Low shelf du 2e ordre (12 dB/oct), Q {:.2}", p.q),
                };
                let [b0, b1, b2, a1, a2] = p.biquad(sample_rate_hz);
                format!(
                    "{}. {kind}, {} Hz, {:+.1} dB\n   b0 {b0:.12}\n   b1 {b1:.12}\n   b2 {b2:.12}\n   a1 {a1:.12}\n   a2 {a2:.12}\n",
                    i + 1, p.frequency_hz, p.gain_db
                )
            })
            .collect();
        let rows = if rows.is_empty() { "Rien a regler.\n".into() } else { rows };
        format!(
            "\nTIMBRE DE LA TARGET : il est deja dans les FIR, au-dessus de {} Hz, pour une enceinte plate.\n\
             NIVEAU : les FIR sont baisses de {:.1} dB pour ne jamais amplifier.\n\
             Baisser d'autant toutes les voies sans FIR : grave des line sources et des CCA, subs, et enceintes\n\
             absentes de la liste.\n\
             \n\
             SOUS {} Hz : filtres IIR a mettre en serie sur l'entree de chaque enceinte de la liste, donc sur\n\
             toutes ses voies, en plus de cette baisse. Calcules a partir de 100 Hz.\n\
             Cloche : frequence au centre. Q defini par la largeur a la moitie du gain en dB (RBJ), le meme en\n\
             bosse et en creux. Si le processeur definit son Q autrement, regler la largeur en octaves.\n\
             Low shelf : gain du plateau dans le grave, frequence a mi-gain.\n\
             Coefficients a {sample_rate_hz} Hz, avec a0 = 1 :\n\
             y = b0.x + b1.x1 + b2.x2 - a1.y1 - a2.y2 (certains processeurs inversent le signe de a1 et a2).\n{rows}",
            settings.fir_min_hz, t.headroom_db, settings.fir_min_hz
        )
    });
    let mut load = String::new();
    if ways {
        load += "Line source, CCA : a charger sur la voie medium/aigu de chaque boite. Boite 1 = la plus haute.\n";
    }
    if whole {
        load += "Point source (toute l'enceinte) : a charger sur son entree, avant son raccord. Si ses voies sont\n\
                 amplifiees a part, charger le meme FIR sur chacune.\n";
    }
    let notice = format!(
        "FIR - projet : {}\n\n\
         Echantillonnage : {} Hz, {} coefficients, un par ligne.\n\
         {load}\n\
         RETARD : chaque FIR retarde de {delay} echantillons ({:.3} ms), le meme partout.\n\
         Ajouter ce retard aux voies sans FIR : le grave des line sources et des CCA, les subs, et les\n\
         enceintes absentes de la liste.\n\
         Charger aussi les FIR plats : ils gardent les boites en phase.\n\n\
         Filtres d'attenuation seulement. Ils ne contiennent ni la mise a plat de l'enceinte, ni le raccord.\n\
         Prediction provisoire : ecouter et mesurer a bas niveau avant usage.\n{common}\n{list}",
        scene.name,
        sample_rate_hz,
        settings.taps,
        delay as f64 / sample_rate_hz * 1000.0,
    );
    files.push(("LISEZMOI.txt".into(), notice));
    Ok(files)
}

/// Nom utilisable dans un fichier, sur tout système.
pub fn file_name(name: &str) -> String {
    let clean: String =
        name.chars().map(|c| if c.is_alphanumeric() || c == '-' { c } else { '-' }).collect();
    let clean = clean.trim_matches('-');
    if clean.is_empty() { "sans-nom".into() } else { clean.into() }
}
