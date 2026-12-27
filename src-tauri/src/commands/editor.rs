//! Les fenêtres d'édition, une par pièce, et ce que donne la pièce telle qu'éditée.

use crate::persistence::{self, EntityKind};
use crate::speaker_files::with_subject;
use grappe_rigging::bumper::{
    bar_fits, bar_outline, bumper_fits, BarFit, BumperBarModel, BumperFit, BumperModel,
};
use grappe_loudspeaker::check_id;
use grappe_core::speaker::{rigging, SpeakerModel};
use grappe_rigging::speaker::{fit_rear_bar, geometry_report, neighbours, Neighbour, SpeakerGeometryReport};
use serde::Serialize;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

/// Un nom de fenêtre n'admet pas le point.
fn label(kind: EntityKind, id: &str) -> Option<String> {
    let family = match kind {
        EntityKind::Speakers | EntityKind::Cabinets => "speaker",
        EntityKind::Bumpers => "bumper",
        EntityKind::BumperBars => "bar",
        _ => return None,
    };
    Some(format!("{family}-{}", id.replace('.', ":")))
}

pub fn find(app: &AppHandle, kind: EntityKind, id: &str) -> Option<WebviewWindow> {
    app.get_webview_window(&label(kind, id)?)
}

/// Ouvre l'éditeur dans sa propre fenêtre : la rouvrir la ramène devant.
///
/// `async` : créer une fenêtre depuis une commande synchrone bloque sous Windows.
#[tauri::command]
pub async fn open_editor(app: AppHandle, kind: EntityKind, id: String) -> Result<(), String> {
    check_id(&id)?;
    let label = label(kind, &id).ok_or("cette pièce n'a pas d'éditeur")?;
    if let Some(window) = app.get_webview_window(&label) {
        let _ = window.unminimize();
        return window.set_focus().map_err(|e| e.to_string());
    }
    let (page, name) = match kind {
        EntityKind::Bumpers => ("bumper", persistence::load::<BumperModel>(&app, &id)?.name),
        EntityKind::BumperBars => ("bar", persistence::load::<BumperBarModel>(&app, &id)?.name),
        _ => ("speaker", with_subject(&app, &id, |s| Ok(s.name().to_string()))?),
    };
    WebviewWindowBuilder::new(&app, label, WebviewUrl::App(format!("index.html#/{page}/{id}").into()))
        .title(name)
        .inner_size(1400.0, 900.0)
        .min_inner_size(1000.0, 640.0)
        .build()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// La bibliothèque, avec la pièce éditée à la place de celle qui est rangée.
fn with_edited<T: persistence::Entity + Clone>(app: &AppHandle, edited: &T) -> Result<Vec<T>, String> {
    let mut all = persistence::list::<T>(app)?;
    all.retain(|x| x.id() != edited.id());
    all.push(edited.clone());
    Ok(all)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpeakerSheet {
    report: Option<SpeakerGeometryReport>,
    /// Les cotes ne ferment pas : aucune grappe ne se calcule avec cette enceinte.
    problem: Option<String>,
    neighbours: Vec<Neighbour>,
    bumpers: Vec<BumperFit>,
}

#[tauri::command(async)]
pub fn describe_speaker_sheet(app: AppHandle, speaker: SpeakerModel) -> Result<SpeakerSheet, String> {
    speaker.check()?;
    let report = geometry_report(&speaker.mechanical);
    Ok(SpeakerSheet {
        problem: report.as_ref().err().map(|e| e.to_string()),
        report: report.ok(),
        neighbours: neighbours(&speaker.rigging(), &rigging(&with_edited(&app, &speaker)?)),
        bumpers: bumper_fits(&persistence::list(&app)?, &[speaker.rigging()]),
    })
}

/// L'enceinte, sa barre arrière replacée en face des trous du caisson.
#[tauri::command]
pub fn refit_rear_bar(mut speaker: SpeakerModel) -> Result<SpeakerModel, String> {
    speaker.check()?;
    fit_rear_bar(&mut speaker.mechanical);
    Ok(speaker)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BumperSheet {
    fits: Vec<BumperFit>,
    bars: Vec<BarFit>,
}

#[tauri::command(async)]
pub fn describe_bumper(app: AppHandle, bumper: BumperModel) -> Result<BumperSheet, String> {
    bumper.check()?;
    let bumper = [bumper];
    Ok(BumperSheet {
        fits: bumper_fits(&bumper, &rigging(&persistence::list(&app)?)),
        bars: bar_fits(&bumper, &persistence::list(&app)?),
    })
}

/// Ces bumpers sur cette enceinte : ceux qui s'y accrochent, et ceux dont les trous tombent à côté.
#[tauri::command]
pub fn check_bumpers(speaker: SpeakerModel, bumpers: Vec<BumperModel>) -> Vec<BumperFit> {
    bumper_fits(&bumpers, &[speaker.rigging()])
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BarSheet {
    outline: Vec<[f64; 2]>,
    /// Cette barre sur chaque bumper.
    fits: Vec<BarFit>,
}

#[tauri::command(async)]
pub fn describe_bumper_bar(app: AppHandle, bar: BumperBarModel) -> Result<BarSheet, String> {
    bar.check()?;
    let mut fits = bar_fits(&persistence::list(&app)?, &with_edited(&app, &bar)?);
    fits.retain(|f| f.bar_id == bar.id);
    Ok(BarSheet { outline: bar_outline(&bar), fits })
}
