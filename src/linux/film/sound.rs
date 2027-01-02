//! What the computer plays and what the microphone hears, in time with the frames.

use super::*;
use crate::film::tones::{Mixer, Pair, RATE, Track, lasts, pairs};
use popup::hear::Ear;

/// The sound comes this much later than the frames, as devices give it in pieces.
const LATE: Duration = Duration::from_millis(200);

/// What one of them heard, and when the last of it was.
type Bit = (Vec<Pair>, Duration);

/// Listens to one for as long as anyone wants to know. Opened again if it goes away.
fn sit(mic: bool, send: &mpsc::Sender<Bit>, over: &AtomicBool) {
    while !over.load(Relaxed) {
        if let Some(mut ear) = Ear::open("Snap", mic) {
            let mut bit = vec![[0.0; 2]; RATE as usize / 50];
            while let Some(late) = ear.next(&mut bit) {
                if over.load(Relaxed) || send.send((bit.clone(), now().saturating_sub(late.min(Duration::from_secs(1))))).is_err() {
                    return;
                }
            }
        }
        std::thread::sleep(Duration::from_millis(300));
    }
}

/// Listens until the recording is over. Whatever goes wrong here is silence, never the end of it.
pub(super) fn listen(shared: &Shared, sound: bool, mic: bool, send: &mpsc::Sender<Say>) {
    let over = Arc::new(AtomicBool::new(false));
    let mut ears: Vec<(bool, mpsc::Receiver<Bit>, bool)> = [(sound, false), (mic, true)].into_iter().filter(|(on, _)| *on).map(|(_, mic)| {
        let (tell, heard) = mpsc::channel();
        let over = over.clone();
        // It may hang in there for a little, so nobody waits for its end.
        std::thread::spawn(move || sit(mic, &tell, &over));
        (mic, heard, false)
    }).collect();
    let mut mixer = Mixer { tracks: ears.iter().map(|_| Track::new(RATE, 0)).collect(), at: 0 };
    let pass = |mixer: &mut Mixer, to: u64| {
        // In pieces of a second at most.
        while mixer.at < to {
            let at = mixer.at;
            if send.send(Say::Sound(mixer.take(to.min(at + u64::from(RATE))), lasts(at))).is_err() {
                return;
            }
        }
    };
    loop {
        for ((mic, heard, ever), track) in ears.iter_mut().zip(&mut mixer.tracks) {
            while let Ok((mut bit, end)) = heard.try_recv() {
                *ever = true;
                if shared.mute[usize::from(*mic)].load(Relaxed) {
                    bit.fill([0.0; 2]);
                }
                let mut clock = lock(&shared.clock);
                clock.look(now());
                // What's from before the start or from a pause is left out.
                if let Some(at) = clock.at(end.saturating_sub(lasts(bit.len() as u64))) {
                    track.put(Some(at.as_secs_f64() * f64::from(RATE)), &bit);
                }
            }
        }
        if shared.thrown.load(Relaxed) {
            break;
        }
        if let Some((long, when)) = *lock(&shared.ended) {
            if now().saturating_sub(when) >= LATE {
                pass(&mut mixer, pairs(long));
                lock(&shared.but).extend(ears.iter().filter(|(_, _, ever)| !ever).map(|(mic, ..)| if *mic { "There was no microphone, so it isn’t on it." } else { "What the computer plays couldn’t be heard, so it isn’t on it." }));
                break;
            }
        } else {
            let long = lock(&shared.clock).so_far(now());
            pass(&mut mixer, pairs(long.saturating_sub(LATE)));
        }
        std::thread::sleep(Duration::from_millis(15));
    }
    over.store(true, Relaxed);
}
