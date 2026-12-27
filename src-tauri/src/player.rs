//! Le lecteur : un fil calcule le son (`grappe-playback`) un peu en avance, la carte son
//! ne fait que le prendre. Un calcul en retard de quelques millisecondes ne s'entend pas.
//!
//! La sortie est celle du système. Sur Mac, elle suit un casque qu'on branche.

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{Device, ErrorKind, FromSample, SampleFormat, SizedSample, Stream, StreamConfig};
use grappe_acoustics::listening::LEAD_S;
use grappe_playback::{Engine, Frame, Mix, Room, Track, BLOCK};
use rtrb::{Consumer, Producer, RingBuffer};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{channel, sync_channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Avance du calcul sur la carte son, s.
const AHEAD_S: f64 = 0.06;
/// Le témoin tient : une crête passe trop vite pour se voir.
const SHOWN: Duration = Duration::from_secs(2);
/// Fréquences pour lesquelles une réponse se calcule.
const RATES: std::ops::RangeInclusive<u32> = 44_100..=192_000;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Status {
    /// Le limiteur a travaillé il y a peu.
    pub limited: bool,
    /// La sortie est perdue : ce lecteur ne jouera plus.
    pub error: Option<String>,
}

enum Order {
    Track(Option<Arc<Track>>),
    Room(Option<Arc<Room>>),
    Mix(Mix),
    Seek(f64),
}

/// Le lâcher arrête le son, en fondu.
pub struct Player {
    orders: Sender<Order>,
    pub sample_rate_hz: u32,
    /// Où en est le morceau, s : les bits d'un `f64`.
    position: Arc<AtomicU64>,
}

impl Player {
    /// Ouvre la sortie par défaut, en silence. `report` reçoit chaque changement d'état.
    pub fn open(report: impl Fn(Status) + Send + 'static) -> Result<Self, String> {
        let (orders, inbox) = channel();
        let position = Arc::new(AtomicU64::new(0));
        let told = position.clone();
        let (opened, answer) = sync_channel(1);
        std::thread::Builder::new()
            .name("lecture".into())
            .spawn(move || {
                // Le flux reste dans le fil qui l'a ouvert.
                let fault = Arc::new(Mutex::new(None));
                match output(&fault) {
                    Ok((stream, rate, ring)) => {
                        let _ = opened.send(Ok(rate));
                        run(Engine::new(rate, LEAD_S), &inbox, ring, &fault, &told, &report);
                        drop(stream);
                    }
                    Err(e) => drop(opened.send(Err(e))),
                }
            })
            .map_err(|e| e.to_string())?;
        let sample_rate_hz = answer.recv().map_err(|_| "la carte son ne répond pas")??;
        Ok(Self { orders, sample_rate_hz, position })
    }

    // Un fil arrêté l'a déjà dit par `report`.
    pub fn set_track(&self, track: Option<Arc<Track>>) {
        let _ = self.orders.send(Order::Track(track));
    }
    pub fn set_room(&self, room: Option<Arc<Room>>) {
        let _ = self.orders.send(Order::Room(room));
    }
    pub fn seek(&self, seconds: f64) {
        let _ = self.orders.send(Order::Seek(seconds));
    }
    pub fn position_s(&self) -> f64 {
        f64::from_bits(self.position.load(Ordering::Relaxed))
    }
    pub fn set_mix(&self, mix: Mix) {
        let _ = self.orders.send(Order::Mix(mix));
    }
}

fn run(
    mut engine: Engine,
    inbox: &Receiver<Order>,
    mut ring: Producer<Frame>,
    fault: &Mutex<Option<String>>,
    position: &AtomicU64,
    report: &dyn Fn(Status),
) {
    let mut told = Status::default();
    let mut limited_at: Option<Instant> = None;
    let mut mix = None;
    let mut closing = false;
    loop {
        // Tout ce qui attend, puis une courte sieste si la réserve est pleine.
        let nap = if ring.slots() < BLOCK { Duration::from_millis(3) } else { Duration::ZERO };
        match if closing { std::thread::sleep(nap); Err(RecvTimeoutError::Timeout) } else { inbox.recv_timeout(nap) } {
            Ok(Order::Track(track)) => { engine.set_track(track); continue; }
            Ok(Order::Room(room)) => { engine.set_room(room); continue; }
            Ok(Order::Mix(new)) => { engine.set_mix(new); mix = Some(new); continue; }
            Ok(Order::Seek(seconds)) => { engine.seek(seconds); continue; }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => {
                closing = true;
                if let Some(mix) = mix {
                    engine.set_mix(Mix { playing: false, ..mix });
                }
            }
        }
        if let Some(e) = fault.lock().unwrap().take() {
            return report(Status { limited: false, error: Some(e) });
        }
        if closing && engine.is_still() {
            // Le fondu est encore dans la réserve et dans la carte.
            return std::thread::sleep(Duration::from_secs_f64(2.0 * AHEAD_S));
        }
        if ring.slots() >= BLOCK {
            let mut block = [[0.0; 2]; BLOCK];
            engine.render(&mut block);
            block.into_iter().for_each(|frame| ring.push(frame).expect("la place est comptée"));
        }
        position.store(engine.position_s().to_bits(), Ordering::Relaxed);
        if engine.is_limiting() {
            limited_at = Some(Instant::now());
        }
        let status = Status { limited: limited_at.is_some_and(|t| t.elapsed() < SHOWN), error: None };
        if status != told {
            report(status.clone());
            told = status;
        }
    }
}

type Output = (Stream, u32, Producer<Frame>);

fn output(fault: &Arc<Mutex<Option<String>>>) -> Result<Output, String> {
    let text = |e: cpal::Error| format!("sortie son : {e}");
    let device = cpal::default_host().default_output_device().ok_or("aucune sortie son")?;
    let config = device.default_output_config().map_err(text)?;
    let rate = config.sample_rate();
    if !RATES.contains(&rate) {
        return Err(format!("la sortie son est réglée à {rate} Hz : il faut au moins 44 100 Hz"));
    }
    let (ring, taken) = RingBuffer::new((AHEAD_S * f64::from(rate)) as usize + BLOCK);
    let setup = config.config();
    let stream = match config.sample_format() {
        SampleFormat::F32 => start::<f32>(&device, setup, taken, fault),
        SampleFormat::I32 => start::<i32>(&device, setup, taken, fault),
        SampleFormat::I16 => start::<i16>(&device, setup, taken, fault),
        other => return Err(format!("format de sortie non pris en charge : {other}")),
    };
    Ok((stream.map_err(text)?, rate, ring))
}

fn start<T: SizedSample + FromSample<f32>>(
    device: &Device,
    config: StreamConfig,
    mut ring: Consumer<Frame>,
    fault: &Arc<Mutex<Option<String>>>,
) -> Result<Stream, cpal::Error> {
    let width = config.channels as usize;
    let fill = move |data: &mut [T], _: &cpal::OutputCallbackInfo| {
        for out in data.chunks_mut(width) {
            let [left, right] = ring.pop().unwrap_or_default();
            // Les deux premières voies ; une sortie mono reçoit les deux oreilles.
            let ears = if width == 1 { [0.5 * (left + right), 0.0] } else { [left, right] };
            let ears = ears.into_iter().chain(std::iter::repeat(0.0));
            out.iter_mut().zip(ears).for_each(|(o, v)| *o = T::from_sample(v));
        }
    };
    let fault = fault.clone();
    let failed = move |e: cpal::Error| {
        let passing = [ErrorKind::DeviceChanged, ErrorKind::RealtimeDenied, ErrorKind::Xrun];
        if !passing.contains(&e.kind()) {
            fault.lock().unwrap().get_or_insert_with(|| format!("la sortie son s'est arrêtée ({e}) : relance l'écoute"));
        }
    };
    let stream = device.build_output_stream(config, fill, failed, None)?;
    stream.play()?;
    Ok(stream)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Demande une vraie carte son, et n'y joue que du silence.
    #[test]
    #[ignore]
    fn the_card_takes_what_is_computed() {
        let fault = Arc::new(Mutex::new(None));
        let (stream, rate, mut ring) = output(&fault).unwrap();
        let start = Instant::now();
        let mut pushed = 0;
        while start.elapsed() < Duration::from_secs(1) {
            while ring.push([0.0; 2]).is_ok() {
                pushed += 1;
            }
            std::thread::sleep(Duration::from_millis(3));
        }
        drop(stream);
        let seconds = pushed as f64 / f64::from(rate);
        assert!((0.9..1.3).contains(&seconds), "{seconds} s prises en une seconde");
        assert_eq!(*fault.lock().unwrap(), None);

        // Et le lecteur entier s'ouvre, se règle et se ferme.
        let (told, heard) = channel();
        let player = Player::open(move |s| told.send(s).unwrap()).unwrap();
        player.set_track(Some(Arc::new(Track { sample_rate_hz: 44_100, tracks: vec![vec![0.0; 88_200]] })));
        player.set_mix(Mix { playing: true, original: true, leveled: false, volume_db: -60.0 });
        std::thread::sleep(Duration::from_millis(300));
        player.set_mix(Mix { playing: false, original: true, leveled: false, volume_db: -60.0 });
        player.seek(1.5);
        std::thread::sleep(Duration::from_millis(200));
        assert!((player.position_s() - 1.5).abs() < 0.1, "{} s", player.position_s());
        drop(player);
        // Le fil rend `report` en s'arrêtant : le canal se ferme sans rien avoir dit.
        assert_eq!(heard.recv_timeout(Duration::from_secs(2)), Err(RecvTimeoutError::Disconnected));
    }
}
