//! The microphone and the voice. Sound is kept in memory only, and only while somebody speaks.
use std::{
    sync::{atomic::*, mpsc, Mutex},
    time::{Duration, Instant},
};
use windows::{
    core::*,
    Media::SpeechSynthesis::*,
    Storage::Streams::*,
    Win32::{
        Foundation::*,
        Media::Audio::*,
        System::Com::*,
        Devices::FunctionDiscovery::PKEY_Device_FriendlyName,
        UI::WindowsAndMessaging::PostMessageW,
    },
};

pub const RATE: usize = 16000;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Listen {
    /// The microphone is closed.
    No,
    /// One sentence, after the button or the keys.
    Once,
    /// Every sentence, to find the name in it.
    Always,
}

pub enum Sound {
    Sentence(Vec<i16>, bool),
    /// It may be over: somebody can begin to listen to it already.
    Perhaps(Vec<i16>),
    /// Nobody said anything.
    Silence,
    Trouble(String),
}

pub static SOUNDS: Mutex<Vec<Sound>> = Mutex::new(Vec::new());
/// How loud it is at the microphone, 0 to 1000.
pub static LEVEL: AtomicU32 = AtomicU32::new(0);
/// This computer played something aloud during the last sentence.
pub static PLAYING: AtomicBool = AtomicBool::new(false);
/// While our own voice speaks, the microphone does not count.
static SPEAKING: AtomicBool = AtomicBool::new(false);

/// Finds sentences in sound: louder than the room begins one, a pause ends it.
pub struct Cutter {
    room: f32,
    loud: usize,
    quiet: usize,
    /// How many quiet pieces end a sentence.
    pause: usize,
    speaking: bool,
    kept: Vec<i16>,
}

const PIECE: usize = RATE / 50; // 20 ms

impl Default for Cutter {
    fn default() -> Self {
        Self { room: 0.004, loud: 0, quiet: 0, pause: 40, speaking: false, kept: vec![] }
    }
}

pub fn level(piece: &[i16]) -> f32 {
    (piece.iter().map(|s| (*s as f32 / 32768.0).powi(2)).sum::<f32>() / piece.len().max(1) as f32).sqrt()
}

impl Cutter {
    /// One more piece of 20 ms. Gives a whole sentence when it has just ended.
    pub fn hear(&mut self, piece: &[i16]) -> Option<Vec<i16>> {
        let now = level(piece);
        let is_loud = now > (self.room * 3.0).max(0.009);
        // The room is learned quickly when it gets quieter and slowly when it gets louder.
        if !self.speaking {
            self.room += (now - self.room) * if now < self.room { 0.2 } else { 0.01 };
        }
        self.kept.extend_from_slice(piece);
        if is_loud {
            (self.loud, self.quiet) = (self.loud + 1, 0);
        } else {
            self.quiet += 1;
            if self.quiet > 6 {
                self.loud = 0;
            }
        }
        if !self.speaking {
            if self.loud >= 5 {
                self.speaking = true;
            } else if self.kept.len() > RATE * 2 / 5 {
                // Keep a little from before, or the first letter is lost.
                self.kept.drain(..self.kept.len() - RATE * 2 / 5);
            }
            return None;
        }
        if self.quiet >= self.pause || self.kept.len() > RATE * 14 {
            (self.speaking, self.loud, self.quiet) = (false, 0, 0);
            let all = std::mem::take(&mut self.kept);
            return (all.len() > RATE * 8 / 10).then_some(all);
        }
        None
    }

    /// The sentence so far, once, a quarter of a second after the last word.
    pub fn perhaps(&self) -> Option<Vec<i16>> {
        (self.speaking && self.quiet == 13 && self.kept.len() > RATE * 8 / 10).then(|| self.kept.clone())
    }

    /// In a talk the answer comes sooner than in a room where somebody tells a story.
    fn talk(how: Listen) -> Self {
        Self { pause: if how == Listen::Once { 32 } else { 40 }, ..Default::default() }
    }

    pub fn busy(&self) -> bool {
        self.speaking
    }
}

struct Mic {
    client: IAudioClient,
    capture: IAudioCaptureClient,
    raw: bool,
}

impl Mic {
    /// `raw` is the sound as it is. Cleaning it up keeps Windows busy the whole time, so that
    /// is only done while somebody talks to us.
    fn open(raw: bool) -> Result<Self> {
        unsafe {
            let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let client: IAudioClient = all.GetDefaultAudioEndpoint(eCapture, eConsole)?.Activate(CLSCTX_ALL, None)?;
            if let Ok(c) = client.cast::<IAudioClient2>() {
                let _ = c.SetClientProperties(&AudioClientProperties { cbSize: size_of::<AudioClientProperties>() as u32, eCategory: if raw { AudioCategory_Other } else { AudioCategory_Speech }, Options: if raw { AUDCLNT_STREAMOPTIONS_RAW } else { AUDCLNT_STREAMOPTIONS_NONE }, ..Default::default() });
            }
            let format = WAVEFORMATEX { wFormatTag: WAVE_FORMAT_PCM as u16, nChannels: 1, nSamplesPerSec: RATE as u32, nAvgBytesPerSec: RATE as u32 * 2, nBlockAlign: 2, wBitsPerSample: 16, cbSize: 0 };
            client.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, 5_000_000, 0, &format, None)?;
            let capture = client.GetService()?;
            client.Start()?;
            Ok(Self { client, capture, raw })
        }
    }

    fn read(&self, into: &mut Vec<i16>) -> Result<()> {
        unsafe {
            while self.capture.GetNextPacketSize()? > 0 {
                let (mut data, mut frames, mut flags) = (std::ptr::null_mut(), 0, 0);
                self.capture.GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
                if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || data.is_null() {
                    into.extend(std::iter::repeat_n(0, frames as usize));
                } else {
                    into.extend_from_slice(std::slice::from_raw_parts(data as *const i16, frames as usize));
                }
                self.capture.ReleaseBuffer(frames)?;
            }
        }
        Ok(())
    }
}

impl Drop for Mic {
    fn drop(&mut self) {
        unsafe {
            let _ = self.client.Stop();
        }
    }
}

pub fn start(window: isize, message: u32) -> mpsc::Sender<Listen> {
    let (send, orders) = mpsc::channel();
    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let tell = |s: Sound| {
            SOUNDS.lock().unwrap().push(s);
            unsafe {
                let _ = PostMessageW(HWND(window as _), message, WPARAM(2), LPARAM(0));
            }
        };
        let mut how = Listen::No;
        let mut mic: Option<Mic> = None;
        let speaker = crate::system::meter().ok();
        let mut heard_ourselves = 0;
        let (mut cutter, mut fresh, mut began) = (Cutter::default(), Vec::new(), Instant::now());
        loop {
            let order = if how == Listen::No { orders.recv().map(Some).map_err(|_| ()) } else { match orders.recv_timeout(Duration::from_millis(if how == Listen::Once || cutter.busy() { 40 } else if crate::system::lean() { 250 } else { 120 })) { Ok(o) => Ok(Some(o)), Err(mpsc::RecvTimeoutError::Timeout) => Ok(None), Err(_) => Err(()) } };
            match order {
                Err(()) => return,
                Ok(Some(o)) => {
                    how = o;
                    (cutter, began) = (Cutter::talk(how), Instant::now());
                    fresh.clear();
                    if how == Listen::No {
                        mic = None;
                        LEVEL.store(0, Ordering::Relaxed);
                        continue;
                    }
                }
                Ok(None) => {}
            }
            if mic.as_ref().is_some_and(|m| m.raw != (how == Listen::Always)) {
                mic = None;
            }
            if mic.is_none() {
                match Mic::open(how == Listen::Always) {
                    Ok(m) => mic = Some(m),
                    Err(e) => {
                        how = Listen::No;
                        tell(Sound::Trouble(if e.code() == E_ACCESSDENIED { "Windows does not allow the microphone. See Settings, Privacy, Microphone.".into() } else { "I cannot find a microphone".into() }));
                        continue;
                    }
                }
            }
            if mic.as_ref().is_some_and(|m| m.read(&mut fresh).is_err()) {
                mic = None; // unplugged: try the next one
                std::thread::sleep(Duration::from_millis(500));
                continue;
            }
            if SPEAKING.load(Ordering::Relaxed) {
                fresh.clear();
                cutter = Cutter::talk(how);
                began = Instant::now();
                continue;
            }
            // The microphone hears a film on this computer too.
            let aloud = speaker.as_ref().and_then(|m| unsafe { m.GetPeakValue() }.ok()).is_some_and(|p| p > 0.02);
            heard_ourselves = if aloud { 12 } else { (heard_ourselves - 1).max(0) };
            PLAYING.store(heard_ourselves > 0, Ordering::Relaxed);
            let whole = fresh.len() / PIECE * PIECE;
            for piece in fresh[..whole].chunks(PIECE) {
                LEVEL.store((level(piece) * 6000.0).min(1000.0) as u32, Ordering::Relaxed);
                if let Some(sentence) = cutter.hear(piece) {
                    tell(Sound::Sentence(sentence, how == Listen::Always));
                    if how == Listen::Once {
                        how = Listen::No;
                        break;
                    }
                } else if let Some(sound) = cutter.perhaps().filter(|_| how == Listen::Once) {
                    tell(Sound::Perhaps(sound));
                }
            }
            fresh.drain(..whole.min(fresh.len()));
            if how == Listen::Once && !cutter.busy() && began.elapsed().as_secs() >= 7 {
                how = Listen::No;
                tell(Sound::Silence);
            }
            if how == Listen::No {
                mic = None;
                LEVEL.store(0, Ordering::Relaxed);
            }
        }
    });
    send
}

/// Read a whole stream, at most `most` bytes of it.
pub fn read_all(stream: &impl Interface, most: u64) -> Result<Vec<u8>> {
    let stream: IRandomAccessStream = stream.cast()?;
    let size = stream.Size()?.min(most) as u32;
    let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0)?)?;
    let size = reader.LoadAsync(size)?.get()?;
    let mut data = vec![0u8; size as usize];
    reader.ReadBytes(&mut data)?;
    Ok(data)
}

/// Which language of a voice fits the letters.
fn language(text: &str) -> &'static [&'static str] {
    let count = |from: char, to: char| text.chars().filter(|c| (from..=to).contains(c)).count();
    if count('\u{900}', '\u{97f}') > 2 {
        &["hi", "ur"]
    } else if count('\u{600}', '\u{6ff}') > 2 {
        &["ur", "ar", "fa"]
    } else {
        &["en"]
    }
}

/// Whether a voice for these letters is installed.
pub fn can_say(text: &str) -> bool {
    let all = voices();
    language(text).iter().any(|l| all.iter().any(|v| v.to_lowercase().starts_with(l)))
}

/// The languages Windows can speak here.
pub fn voices() -> Vec<String> {
    let mut all: Vec<String> = SpeechSynthesizer::AllVoices().map(|v| v.into_iter().filter_map(|v| Some(v.Language().ok()?.to_string())).collect()).unwrap_or_default();
    all.sort();
    all.dedup();
    all
}

/// The name of the microphone that would be used. It is not opened.
pub fn microphone() -> Option<String> {
    unsafe {
        let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        let about = all.GetDefaultAudioEndpoint(eCapture, eConsole).ok()?.OpenPropertyStore(STGM_READ).ok()?;
        Some(about.GetValue(&PKEY_Device_FriendlyName).ok()?.to_string())
    }
}

pub fn speech(text: &str) -> Result<Vec<u8>> {
    let voice = SpeechSynthesizer::new()?;
    let all = SpeechSynthesizer::AllVoices()?;
    // A calm man from Britain when he is there, else the best that is.
    let liking = |v: &VoiceInformation| {
        let name = v.DisplayName().map(|n| n.to_string()).unwrap_or_default();
        ["George", "Ryan", "Mark", "David"].iter().position(|n| name.contains(n)).unwrap_or(9)
    };
    let mut found = None;
    for l in language(text) {
        found = found.or_else(|| (&all).into_iter().filter(|v| v.Language().is_ok_and(|x| x.to_string().starts_with(l))).min_by_key(liking));
    }
    // A voice that cannot read these letters would only make noise.
    voice.SetVoice(&found.ok_or_else(Error::empty)?)?;
    // A little lower and quicker sounds less like a machine that reads. Not every voice can.
    if let Ok(o) = voice.Options() {
        let _ = (o.SetAudioPitch(0.92), o.SetSpeakingRate(1.08), o.SetAppendedSilence(SpeechAppendedSilence::Min), o.SetPunctuationSilence(SpeechPunctuationSilence::Min));
    }
    read_all(&voice.SynthesizeTextToStreamAsync(&HSTRING::from(text))?.get()?, 64 << 20)
}

/// Say it aloud, on threads of its own: with the natural voice when it is here and the words
/// are in Latin letters, else with one of Windows. `message` tells when it begins (3) and
/// when it is over (4).
pub fn say(text: String, window: isize, message: u32) {
    let (send, parts) = mpsc::channel();
    let empty = text.is_empty();
    let _ = send.send(text);
    say_parts(parts, empty, window, message);
}

/// The same for an answer that is still being made: it goes on until nobody can add to it.
pub fn say_parts(parts: mpsc::Receiver<String>, empty: bool, window: isize, message: u32) {
    static TURN: AtomicU32 = AtomicU32::new(0);
    static PLAYED: Mutex<Vec<u8>> = Mutex::new(Vec::new());
    let turn = TURN.fetch_add(1, Ordering::SeqCst) + 1;
    let current = move || TURN.load(Ordering::SeqCst) == turn;
    unsafe {
        let _ = PlaySoundW(None, None, SND_FLAGS(0)); // stop what was being said
    }
    SPEAKING.store(false, Ordering::Relaxed);
    let post = move |what: usize| unsafe {
        let _ = PostMessageW(HWND(window as _), message, WPARAM(what), LPARAM(0));
    };
    if empty {
        return post(4);
    }
    let (send, sounds) = mpsc::sync_channel::<Vec<u8>>(3);
    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        for text in parts {
            if !current() {
                return;
            }
            if language(&text)[0] != "en" {
                let _ = send.send(speech(&text).unwrap_or_default());
                continue;
            }
            if let Some(sound) = crate::speaker::ready_made(&text) {
                let _ = send.send(sound);
                continue;
            }
            let all = crate::speaker::sentences(&text);
            for (i, sentence) in all.iter().enumerate() {
                if !current() {
                    return;
                }
                // Without it, Windows says the rest in one go.
                let made = crate::speaker::sound(sentence);
                let last = made.is_none();
                if send.send(made.unwrap_or_else(|| speech(&all[i..].join(" ")).unwrap_or_default())).is_err() {
                    return;
                }
                if last {
                    break;
                }
            }
        }
    });
    std::thread::spawn(move || {
        let mut began = false;
        for sound in sounds {
            if !current() {
                return;
            }
            if sound.len() < 100 {
                continue;
            }
            let rate = u32::from_le_bytes([sound[28], sound[29], sound[30], sound[31]]).max(1);
            let long = Duration::from_secs_f32((sound.len() - 44) as f32 / rate as f32 + 0.15);
            {
                let mut played = PLAYED.lock().unwrap();
                if !current() {
                    return;
                }
                unsafe {
                    let _ = PlaySoundW(None, None, SND_FLAGS(0)); // nothing reads the old one any more
                }
                *played = sound;
                SPEAKING.store(true, Ordering::Relaxed);
                unsafe {
                    let _ = PlaySoundW(PCWSTR(played.as_ptr().cast()), None, SND_MEMORY | SND_ASYNC | SND_NODEFAULT);
                }
            }
            if !std::mem::replace(&mut began, true) {
                post(3);
            }
            std::thread::sleep(long);
        }
        if current() {
            SPEAKING.store(false, Ordering::Relaxed);
            post(4);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(ms: usize, loud: f32) -> Vec<i16> {
        (0..RATE * ms / 1000).map(|i| ((i as f32 * 0.18).sin() * loud * 32000.0) as i16 + (i * 7919 % 41) as i16 - 20).collect()
    }

    /// Opens the real microphone for two seconds, only when LUCIDESK_MIC is set. What it hears
    /// is measured and dropped, never kept.
    #[test]
    fn the_real_microphone_opens() {
        if std::env::var("LUCIDESK_MIC").is_err() {
            return;
        }
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        if let Some(s) = std::env::var("LUCIDESK_MIC").ok().and_then(|n| n.parse::<u64>().ok()).filter(|n| *n > 2) {
            // Long enough to see in the Task Manager what an open microphone costs.
            let mic = Mic::open(std::env::var("LUCIDESK_RAW").is_ok()).unwrap();
            let (mut all, began) = (Vec::new(), Instant::now());
            while began.elapsed().as_secs() < s {
                std::thread::sleep(Duration::from_millis(120));
                mic.read(&mut all).unwrap();
            }
            return;
        }
        let mic = Mic::open(true).unwrap();
        let (mut all, began) = (Vec::new(), Instant::now());
        while began.elapsed().as_secs() < 2 {
            std::thread::sleep(Duration::from_millis(40));
            mic.read(&mut all).unwrap();
        }
        println!("{:?}: {:.2} s of sound, level {:.5}", microphone(), all.len() as f32 / RATE as f32, level(&all));
        assert!(all.len() > RATE * 3 / 2);
    }

    #[test]
    fn cuts_sentences_at_pauses() {
        let mut c = Cutter::default();
        let sound: Vec<i16> = [tone(1500, 0.0), tone(700, 0.2), tone(300, 0.0), tone(500, 0.2), tone(1500, 0.0), tone(60, 0.3), tone(1500, 0.0), tone(900, 0.1), tone(1500, 0.0)].concat();
        let found: Vec<usize> = sound.chunks_exact(PIECE).filter_map(|p| c.hear(p)).map(|s| s.len() * 1000 / RATE).collect();
        // A short pause does not cut, and a click is no sentence.
        assert_eq!(found.len(), 2, "{found:?}");
        assert!((1900..2900).contains(&found[0]) && (1300..2300).contains(&found[1]), "{found:?}");
        // Noise that never stops still ends some time.
        let mut c = Cutter::default();
        assert!(tone(20000, 0.2).chunks_exact(PIECE).filter_map(|p| c.hear(p)).all(|s| s.len() <= RATE * 14 + PIECE));
    }

    /// Says a sentence through the real loudspeaker, only when LUCIDESK_SPEAK is set, and
    /// measures what arrives there.
    #[test]
    fn the_real_speaker_speaks() {
        use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;
        if std::env::var("LUCIDESK_SPEAK").is_err() {
            return;
        }
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).unwrap();
            let meter: IAudioMeterInformation = all.GetDefaultAudioEndpoint(eRender, eMultimedia).unwrap().Activate(CLSCTX_ALL, None).unwrap();
            let peak = |ms: u64| {
                let (mut most, began) = (0f32, Instant::now());
                while began.elapsed() < Duration::from_millis(ms) {
                    most = most.max(meter.GetPeakValue().unwrap());
                    std::thread::sleep(Duration::from_millis(20));
                }
                most
            };
            let before = peak(500);
            say("Hello! What can I do for you?".into(), 0, 0);
            let (during, began) = (peak(2500), SPEAKING.load(Ordering::Relaxed));
            std::thread::sleep(Duration::from_millis(2500));
            println!("speaker: {before:.4} before, {during:.4} while speaking, still speaking after 2.5 s: {began}");
            assert!(during > 0.02 && !SPEAKING.load(Ordering::Relaxed));
        }
    }

    /// Makes the sound but does not play it.
    #[test]
    fn windows_has_a_voice() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let sound = speech("Hello, I am here.").unwrap();
        assert!(&sound[..4] == b"RIFF" && sound.len() > 20000);
        assert_eq!((language("salam"), language("یہ کیا ہے")[0], language("यह क्या है")[0]), (&["en"][..], "ur", "hi"));
        for v in SpeechSynthesizer::AllVoices().unwrap() {
            println!("{} {}", v.DisplayName().unwrap(), v.Language().unwrap());
        }
    }
}
