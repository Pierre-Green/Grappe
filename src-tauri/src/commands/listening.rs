//! Le mode écoute : un lecteur à la fois, tenu par la fenêtre qui l'a ouvert en dernier.
//!
//! Chaque lecteur porte un numéro. Un ordre pour un lecteur remplacé ou fermé est ignoré :
//! l'interface n'a pas à attendre qu'un calcul en cours finisse pour passer à autre chose.

use super::acoustics::with_sound_scene;
use crate::equipment;
use crate::player::Player;
use grappe_acoustics::{FilterSet, Output};
use grappe_core::scene::Scene;
use grappe_core::sound::decode;
use grappe_playback::{Mix, Room, Track};
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex, MutexGuard};
use tauri::{AppHandle, Emitter, State};

#[derive(Default)]
pub struct Listener(Mutex<Current>);

#[derive(Default)]
struct Current {
    last: u32,
    player: Option<Player>,
}

impl Listener {
    fn lock(&self) -> MutexGuard<'_, Current> {
        self.0.lock().unwrap()
    }

    /// Agit sur ce lecteur, s'il est encore là.
    fn with<T>(&self, id: u32, run: impl FnOnce(&Player) -> T) -> Option<T> {
        let current = self.lock();
        current.player.as_ref().filter(|_| current.last == id).map(run)
    }
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct PlayerStatus {
    player: u32,
    limited: bool,
    error: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerMix {
    playing: bool,
    original: bool,
    leveled: bool,
    volume_db: f64,
}

/// Ouvre un lecteur muet, à la place du précédent. Rend son numéro.
#[tauri::command(async)]
pub fn open_player(app: AppHandle, listener: State<Listener>) -> Result<u32, String> {
    let mut current = listener.lock();
    current.player = None;
    current.last += 1;
    let id = current.last;
    let report = move |s: crate::player::Status| {
        let _ = app.emit("player-status", PlayerStatus { player: id, limited: s.limited, error: s.error });
    };
    current.player = Some(Player::open(report)?);
    Ok(id)
}

/// Dans le fil principal, comme `set_player_mix` : les ordres restent dans l'ordre.
#[tauri::command]
pub fn close_player(listener: State<Listener>, player: u32) {
    let mut current = listener.lock();
    if current.last == player {
        current.player = None;
    }
}

#[tauri::command]
pub fn set_player_mix(listener: State<Listener>, player: u32, mix: PlayerMix) {
    let PlayerMix { playing, original, leveled, volume_db } = mix;
    listener.with(player, |p| p.set_mix(Mix { playing, original, leveled, volume_db: volume_db.min(0.0) }));
}

/// Reprend le morceau à cet instant, s.
#[tauri::command]
pub fn seek_player(listener: State<Listener>, player: u32, seconds: f64) {
    listener.with(player, |p| p.seek(seconds));
}

/// Où en est le morceau, s.
#[tauri::command]
pub fn get_player_position(listener: State<Listener>, player: u32) -> Option<f64> {
    listener.with(player, Player::position_s)
}

/// Joue ce son de la bibliothèque ou du projet, en boucle. `None` : aucun.
#[tauri::command(async)]
pub fn set_player_sound(app: AppHandle, listener: State<Listener>, player: u32, id: Option<String>) -> Result<(), String> {
    let track = id.map(|id| {
        let bytes = equipment::get(&app, &id)?.ok_or("ce morceau n'est pas sur cet ordinateur : ajoute son fichier pour l'écouter")?;
        let sound = decode(bytes)?;
        Ok::<_, String>(Arc::new(Track { sample_rate_hz: sound.sample_rate_hz, tracks: sound.tracks }))
    });
    // Illisible : le précédent s'arrête aussi, il ne porte plus le bon nom.
    let (track, result) = match track.transpose() {
        Ok(track) => (track, Ok(())),
        Err(e) => (None, Err(e)),
    };
    listener.with(player, |p| p.set_track(track));
    result
}

/// Écoute depuis ce point `[x, y, z]`, m, au casque ou sur haut-parleurs. Rend son niveau par rapport à la moyenne du
/// public, dB. Sans point, la salle se tait.
#[tauri::command(async)]
pub fn set_player_place(
    app: AppHandle,
    listener: State<Listener>,
    player: u32,
    scene: Scene,
    point: Option<[f64; 3]>,
    output: Output,
    filters: Option<FilterSet>,
) -> Result<Option<f64>, String> {
    let Some(rate) = listener.with(player, |p| p.sample_rate_hz) else { return Ok(None) };
    let heard = point.map(|point| {
        with_sound_scene(&app, &scene, |sound| grappe_acoustics::listen(sound, point.into(), output, filters.as_ref(), rate))
    });
    let (heard, result) = match heard.transpose() {
        Ok(heard) => (heard, Ok(())),
        Err(e) => (None, Err(e)),
    };
    let level = heard.as_ref().map(|h| h.relative_db);
    let room = heard.map(|h| {
        let ears: Vec<_> = h.channels.into_iter().map(|c| c.ears).collect();
        Arc::new(Room::new(&ears, h.relative_db))
    });
    listener.with(player, |p| p.set_room(room));
    result.map(|()| level)
}
