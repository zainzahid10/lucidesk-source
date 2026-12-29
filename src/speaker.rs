//! A natural voice, spoken by sherpa-onnx: George (Kokoro), or any voice of Piper that lies
//! in the same folder, which is several times as quick. Windows itself says how a word sounds, so
//! names and numbers come out right without a dictionary.
use std::{
    ffi::{c_char, c_void, CString},
    io::{BufRead, Read, Write},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Child, ChildStdin, Command, Stdio},
    sync::{atomic::*, mpsc, Mutex},
    time::{Duration, Instant},
};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Media::{Audio::*, Speech::*},
        System::{Com::{StructuredStorage::CreateStreamOnHGlobal, *}, LibraryLoader::*},
    },
};

/// One word: where it stands in the text (in UTF-16 units), and its sounds with their stress.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Word {
    at: usize,
    long: usize,
    sounds: Vec<(u16, u16)>,
}

const WAVE: GUID = GUID::from_u128(0xc31adbae_527f_4ff5_a230_f62bb61ff70c);

/// How an English voice of Windows would say it. Nothing is played.
fn sounds(text: &str) -> Result<Vec<Word>> {
    unsafe {
        let category: ISpObjectTokenCategory = CoCreateInstance(&SpObjectTokenCategory, None, CLSCTX_ALL)?;
        category.SetId(SPCAT_VOICES, false)?;
        let mut english = None;
        category.EnumTokens(w!("Language=409"), PCWSTR::null())?.Next(1, &mut english, None)?;
        let voice: ISpVoice = CoCreateInstance(&SpVoice, None, CLSCTX_ALL)?;
        voice.SetVoice(&english.ok_or_else(Error::empty)?)?;
        let into: ISpStream = CoCreateInstance(&SpStream, None, CLSCTX_ALL)?;
        let format = WAVEFORMATEX { wFormatTag: WAVE_FORMAT_PCM as u16, nChannels: 1, nSamplesPerSec: 8000, nAvgBytesPerSec: 16000, nBlockAlign: 2, wBitsPerSample: 16, cbSize: 0 };
        into.SetBaseStream(&CreateStreamOnHGlobal(HGLOBAL::default(), true)?, &WAVE, &format)?;
        voice.SetOutput(&into, true)?;
        voice.SetRate(10)?;
        let wanted = 1u64 << SPEI_PHONEME.0 | 1 << SPEI_WORD_BOUNDARY.0 | 1 << 30 | 1 << 33;
        voice.SetInterest(wanted, wanted)?;
        voice.Speak(&HSTRING::from(text), SPF_IS_NOT_XML.0 as u32, None)?;
        let mut words: Vec<Word> = Vec::new();
        loop {
            let (mut events, mut got) = ([SPEVENT::default(); 64], 0);
            voice.GetEvents(64, events.as_mut_ptr(), &mut got)?;
            if got == 0 {
                return Ok(words);
            }
            for e in &events[..got as usize] {
                let kind = e._bitfield & 0xffff;
                if kind == SPEI_WORD_BOUNDARY.0 {
                    words.push(Word { at: e.lParam.0 as usize, long: e.wParam.0, sounds: vec![] });
                } else if kind == SPEI_PHONEME.0 {
                    if let Some(w) = words.last_mut() {
                        w.sounds.push((e.lParam.0 as u16, (e.lParam.0 >> 16) as u16));
                    }
                }
            }
        }
    }
}


/// The sounds of an American voice of Windows, by its numbers from 10 on.
const SOUND: [&str; 40] = ["aa", "ae", "ah", "ao", "aw", "ax", "ay", "b", "ch", "d", "dh", "eh", "er", "ey", "f", "g", "h", "ih", "iy", "jh", "k", "l", "m", "n", "ng", "ow", "oy", "p", "r", "s", "sh", "t", "th", "uh", "uw", "v", "w", "y", "z", "zh"];
const VOWELS: [&str; 16] = ["aa", "ae", "ah", "ao", "aw", "ax", "ay", "eh", "er", "ey", "ih", "iy", "ow", "oy", "uh", "uw"];
/// Words nobody leans on.
const LIGHT: [&str; 44] = ["a", "an", "the", "at", "in", "on", "of", "to", "for", "from", "by", "with", "and", "or", "but", "as", "is", "are", "was", "were", "be", "am", "it", "its", "it's", "i", "you", "your", "he", "she", "we", "they", "his", "her", "our", "their", "my", "me", "that", "than", "can", "will", "has", "have"];
/// Words with their weight on the second beat although the first one is full.
const LATE: [&str; 14] = ["percent", "today", "tonight", "tomorrow", "hello", "hotel", "event", "july", "myself", "yourself", "itself", "okay", "without", "outside"];

/// Which vowel of a word carries its weight.
fn weight(word: &str, sounds: &[&str]) -> Option<usize> {
    let word = word.to_lowercase();
    if sounds == ["ae", "n", "d"] {
        return None; // also the one inside of a number
    }
    let vowels: Vec<usize> = (0..sounds.len()).filter(|&i| VOWELS.contains(&sounds[i])).collect();
    if vowels.len() < 2 {
        return vowels.first().copied().filter(|_| !LIGHT.contains(&word.as_str()));
    }
    let full = |i: &&usize| sounds[**i] != "ax";
    if LATE.contains(&word.as_str()) {
        return Some(vowels[1]);
    }
    if ["tion", "tions", "sion", "sions", "ic", "ical", "ically"].iter().any(|e| word.ends_with(e)) {
        let after = if word.ends_with("ically") || word.ends_with("ical") { 3 } else { 2 };
        if let Some(i) = vowels.len().checked_sub(after) {
            return Some(vowels[i]);
        }
    }
    // re-peat, de-grees, be-cause, e-nough: a light beginning.
    if sounds[vowels[0]] == "ih" && ["de", "re", "be", "pre", "e"].iter().any(|b| word.starts_with(b)) && !["ax", "ih", "er"].contains(&sounds[vowels[1]]) {
        return Some(vowels[1]);
    }
    vowels.iter().find(full).or(vowels.first()).copied()
}

/// What Kokoro reads: the sounds of the text the way they are said in Britain.
fn phonemes(text: &str, words: &[Word]) -> String {
    let units: Vec<u16> = text.encode_utf16().collect();
    let part = |from: usize, to: usize| String::from_utf16_lossy(&units[from.min(units.len())..to.clamp(from.min(units.len()), units.len())]);
    // Every word with its letters, its sounds and what stands behind it.
    let all: Vec<(String, Vec<&str>, String)> = words
        .iter()
        .enumerate()
        .map(|(i, w)| {
            let end = w.at + w.long;
            let next = words.get(i + 1).map_or(units.len(), |n| n.at);
            let gap: String = part(end, next).chars().filter(|c| ",.?!;:—…".contains(*c)).take(1).collect();
            let sounds = w.sounds.iter().filter_map(|s| SOUND.get((s.0 as usize).checked_sub(10)?).copied()).collect();
            // "20 degrees" is one piece for Windows but two words: the last one is the last.
            let whole = part(w.at, end);
            let more = words.get(i + 1).is_some_and(|n| n.at < end);
            let word = if more { whole.split(' ').next() } else { whole.rsplit(' ').next() }.unwrap_or("").to_string();
            (word, sounds, gap)
        })
        .filter(|w: &(String, Vec<&str>, String)| !w.1.is_empty())
        .collect();
    let mut out = String::new();
    for (i, (word, sounds, gap)) in all.iter().enumerate() {
        let heavy = weight(word, sounds);
        let letters = word.to_lowercase();
        let vowel = |s: &str| VOWELS.contains(&s);
        // An r is heard only before a vowel, also before the one of the next word.
        let linked = gap.is_empty() && all.get(i + 1).is_some_and(|n| vowel(n.1[0]));
        for (k, s) in sounds.iter().enumerate() {
            let next = sounds.get(k + 1).copied();
            let r_next = next == Some("r");
            if heavy == Some(k) {
                out.push('ˈ');
            }
            out.push_str(match *s {
                "aa" if r_next => "ɑː",
                "aa" if letters.contains('o') || letters.contains("wa") || letters.contains("wha") => "ɒ",
                "aa" => "ɑː",
                "ae" => "a",
                "ah" => "ʌ",
                "ao" if r_next || ["au", "aw", "al", "ou"].iter().any(|l| letters.contains(l)) => "ɔː",
                "ao" => "ɒ",
                "aw" => "aʊ",
                "ax" => "ə",
                "ay" => "aɪ",
                "ch" => "tʃ",
                "dh" => "ð",
                "eh" if r_next => "eə",
                "eh" => "ɛ",
                "er" if heavy == Some(k) => "ɜː",
                "er" => "ə",
                "ey" => "eɪ",
                "g" => "ɡ",
                "ih" => "ɪ",
                "iy" if r_next => "ɪə",
                "iy" if heavy == Some(k) || k + 1 < sounds.len() => "iː",
                "iy" => "i",
                "jh" => "dʒ",
                "ng" => "ŋ",
                "ow" => "əʊ",
                "oy" => "ɔɪ",
                "r" if next.map_or(linked, vowel) => "ɹ",
                "r" => "",
                "sh" => "ʃ",
                "th" => "θ",
                "uh" if r_next => "ʊə",
                "uh" => "ʊ",
                "uw" => "uː",
                "y" => "j",
                "zh" => "ʒ",
                same => same,
            });
            if *s == "er" && next.map_or(linked, vowel) {
                out.push('ɹ');
            }
        }
        out.push_str(gap);
        out.push(' ');
    }
    out.trim_end().to_string()
}

// ---------------------------------------------------------------- the library, in a process of its own

// These follow sherpa-onnx/c-api/c-api.h of the exact version that Setup fetches.
type Text = *const c_char;

#[repr(C)]
struct Vits(Text, Text, Text, Text, f32, f32, f32, Text);
#[repr(C)]
struct Matcha(Text, Text, Text, Text, Text, f32, f32, Text);
#[repr(C)]
struct Kokoro {
    model: Text,
    voices: Text,
    tokens: Text,
    data_dir: Text,
    length_scale: f32,
    dict_dir: Text,
    lexicon: Text,
    lang: Text,
}
#[repr(C)]
struct Kitten(Text, Text, Text, Text, f32, Text);
#[repr(C)]
struct Zipvoice(Text, Text, Text, Text, Text, Text, f32, f32, f32, f32);
#[repr(C)]
struct Pocket(Text, Text, Text, Text, Text, Text, Text, i32);
#[repr(C)]
struct Supertonic(Text, Text, Text, Text, Text, Text, Text);

#[repr(C)]
struct Config {
    vits: Vits,
    num_threads: i32,
    debug: i32,
    provider: Text,
    matcha: Matcha,
    kokoro: Kokoro,
    kitten: Kitten,
    zipvoice: Zipvoice,
    pocket: Pocket,
    supertonic: Supertonic,
    rule_fsts: Text,
    max_num_sentences: i32,
    rule_fars: Text,
    silence_scale: f32,
}

#[repr(C)]
struct Say {
    silence_scale: f32,
    speed: f32,
    sid: i32,
    reference_audio: *const f32,
    reference_audio_len: i32,
    reference_sample_rate: i32,
    reference_text: Text,
    num_steps: i32,
    extra: Text,
    phoneme_codepoints: *const i32,
    phoneme_codepoints_lens: *const i32,
    phoneme_codepoints_num_sentences: i32,
    tokens: *const Text,
    tokens_lens: *const i32,
    tokens_num_sentences: i32,
}

#[repr(C)]
struct Audio {
    samples: *const f32,
    n: i32,
    sample_rate: i32,
}

type Create = unsafe extern "C" fn(*const Config) -> *const c_void;
type Generate = unsafe extern "C" fn(*const c_void, Text, *const Say, *const c_void, *const c_void) -> *const Audio;
type Free = unsafe extern "C" fn(*const Audio);

/// Who speaks.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Who {
    /// A voice of Piper
    Quick,
    /// A calm man from Britain, by Kokoro
    George,
    /// One of Windows
    Windows,
}

impl Who {
    pub const ALL: [Who; 3] = [Who::Quick, Who::George, Who::Windows];

    /// A voice of Piper brings a description of the same name along.
    fn model(self) -> Option<PathBuf> {
        if self != Who::Quick {
            return crate::ai::find(&folder(), "model.int8.onnx");
        }
        std::fs::read_dir(folder()).ok()?.flatten().filter_map(|d| std::fs::read_dir(d.path()).ok()).flatten().flatten().map(|f| f.path()).find(|f| f.extension().is_some_and(|x| x == "onnx") && f.with_extension("onnx.json").exists())
    }

    /// "en_GB-alan-medium.onnx" is Alan.
    pub fn name(self) -> String {
        let file = (self == Who::Quick).then(|| self.model()).flatten().and_then(|m| Some(m.file_stem()?.to_string_lossy().into_owned()));
        match self {
            Who::Quick => name_in(file.as_deref().unwrap_or("")),
            Who::George => "George".into(),
            Who::Windows => "The voice of Windows".into(),
        }
    }

    /// Its files are on this computer.
    pub fn here(self) -> bool {
        let beside = |f| self.model().is_some_and(|m| m.with_file_name(f).exists());
        self == Who::Windows || crate::ai::find(&folder(), "sherpa-onnx-c-api.dll").is_some_and(|l| l.with_file_name("onnxruntime.dll").exists()) && beside("tokens.txt") && (self == Who::Quick || beside("voices.bin"))
    }
}

fn name_in(file: &str) -> String {
    let name = file.split('-').nth(1).unwrap_or(file).replace('_', " ");
    let mut letters = name.chars();
    letters.next().map(|c| c.to_uppercase().collect::<String>() + letters.as_str()).unwrap_or_default()
}

struct Voice {
    tts: *const c_void,
    generate: Generate,
    free: Free,
    who: Who,
    /// Another speaker of Kokoro than George, for the film.
    #[cfg(test)]
    other: Option<i32>,
}

impl Voice {
    fn load(folder: &Path, who: Who) -> Option<Self> {
        unsafe {
            let library = crate::ai::find(folder, "sherpa-onnx-c-api.dll")?;
            let model = who.model()?;
            // Beside the library first: some Windows have an older onnxruntime of their own.
            let library = LoadLibraryExW(&HSTRING::from(library.as_path()), None, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_DEFAULT_DIRS).ok()?;
            let create: Create = std::mem::transmute(GetProcAddress(library, s!("SherpaOnnxCreateOfflineTts"))?);
            let generate: Generate = std::mem::transmute(GetProcAddress(library, s!("SherpaOnnxOfflineTtsGenerateWithConfig"))?);
            let free: Free = std::mem::transmute(GetProcAddress(library, s!("SherpaOnnxDestroyOfflineTtsGeneratedAudio"))?);
            // Short names from inside the folder: its own path may hold any letters.
            std::env::set_current_dir(model.parent()?).ok()?;
            let mut c: Config = std::mem::zeroed();
            let name = CString::new(model.file_name()?.to_string_lossy().as_bytes()).ok()?;
            if who == Who::Quick {
                // The numbers after the names are the usual ones of Piper.
                c.vits = Vits(name.as_ptr(), std::ptr::null(), c"tokens.txt".as_ptr(), std::ptr::null(), 0.667, 0.8, 1.0, std::ptr::null());
            } else {
                (c.kokoro.model, c.kokoro.voices, c.kokoro.tokens) = (name.as_ptr(), c"voices.bin".as_ptr(), c"tokens.txt".as_ptr());
                c.kokoro.length_scale = 1.0;
            }
            c.num_threads = std::env::var("LUCIDESK_THREADS").ok().and_then(|n| n.parse().ok()).unwrap_or((std::thread::available_parallelism().map_or(2, |n| n.get()) as i32 / 2).clamp(1, 4));
            c.provider = c"cpu".as_ptr();
            (c.max_num_sentences, c.silence_scale) = (1, 0.2);
            let tts = create(&c);
            (!tts.is_null()).then_some(Self { tts, generate, free, who, #[cfg(test)] other: None })
        }
    }

    fn say(&self, text: &str) -> Option<Vec<u8>> {
        self.say_sounds(&phonemes(text, &sounds(text).ok()?))
    }

    fn say_sounds(&self, sounds: &str) -> Option<Vec<u8>> {
        let codes: Vec<i32> = sounds.chars().map(|c| c as i32).collect();
        if codes.is_empty() {
            return None;
        }
        let long = codes.len() as i32;
        let empty = CString::default();
        unsafe {
            let mut how: Say = std::mem::zeroed();
            (how.silence_scale, how.speed, how.sid) = if self.who == Who::Quick { (0.2, 1.0, 0) } else { (0.2, 1.08, 9) };
            #[cfg(test)]
            if let Some(other) = self.other {
                (how.sid, how.speed) = (other, 1.0);
            }
            (how.phoneme_codepoints, how.phoneme_codepoints_lens, how.phoneme_codepoints_num_sentences) = (codes.as_ptr(), &long, 1);
            let made = (self.generate)(self.tts, empty.as_ptr(), &how, std::ptr::null(), std::ptr::null());
            let audio = made.as_ref()?;
            let sound = (audio.n > 0 && !audio.samples.is_null()).then(|| finish(std::slice::from_raw_parts(audio.samples, audio.n as usize), audio.sample_rate as u32));
            (self.free)(made);
            sound
        }
    }
}

/// Cut the silence at both ends, bring it to an even loudness, and make a sound file of it.
fn finish(samples: &[f32], rate: u32) -> Vec<u8> {
    let peak = samples.iter().fold(0f32, |m, s| m.max(s.abs())).max(1e-4);
    let loud = |s: &f32| s.abs() > peak * 0.015;
    let room = rate as usize / 25;
    let from = samples.iter().position(loud).unwrap_or(0).saturating_sub(room);
    let to = (samples.iter().rposition(loud).unwrap_or(0) + room * 2).min(samples.len());
    let gain = (0.8 / peak).min(4.0);
    let sound: Vec<i16> = samples[from..to].iter().map(|s| (s * gain * 32767.0) as i16).collect();
    crate::ai::wav_at(&sound, rate)
}

/// `lucidesk --speaker 0`: one sentence on every line in, its length and its sound out.
pub fn serve(who: Option<usize>) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    let Some(voice) = Voice::load(&folder(), Who::ALL[who.unwrap_or(0).min(1)]) else { return };
    let mut out = std::io::stdout().lock();
    for line in std::io::stdin().lock().lines().map_while(|l| l.ok()) {
        let sound = voice.say(&line).unwrap_or_default();
        if out.write_all(&(sound.len() as u32).to_le_bytes()).and_then(|_| out.write_all(&sound)).and_then(|_| out.flush()).is_err() {
            return;
        }
    }
}

// ---------------------------------------------------------------- our side of it

struct Speaker {
    child: Child,
    to: ChildStdin,
    from: mpsc::Receiver<Vec<u8>>,
    used: Instant,
}

impl Drop for Speaker {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

static SPEAKER: Mutex<Option<Speaker>> = Mutex::new(None);
/// How often it failed since it last worked. After three the voice of Windows is used.
static FAILED: AtomicU32 = AtomicU32::new(0);
/// It holds 200 to 400 MB of memory, so it does not stay for ever.
const STAYS: Duration = Duration::from_secs(600);
/// Short things said lately, to say them again at once: (voice, words, sound).
static LATELY: Mutex<Vec<(String, String, Vec<u8>)>> = Mutex::new(Vec::new());

fn folder() -> PathBuf {
    crate::ai::room().join("speaker")
}

/// A place in `Who::ALL`: the voice somebody wants.
static CHOSEN: AtomicUsize = AtomicUsize::new(0);

pub fn choose(who: usize) {
    CHOSEN.store(who.min(2), Ordering::Relaxed);
    FAILED.store(0, Ordering::Relaxed);
    std::thread::spawn(|| *SPEAKER.lock().unwrap() = None); // it may still be busy
}

pub fn chosen() -> usize {
    CHOSEN.load(Ordering::Relaxed)
}

/// The one that speaks now: the next in the row when the chosen one is not here.
pub fn who() -> Who {
    Who::ALL.into_iter().skip(chosen()).find(|w| w.here()).unwrap_or(Who::Windows)
}

fn wanted() -> bool {
    FAILED.load(Ordering::Relaxed) < 3 && who() != Who::Windows
}

fn start() -> Option<Speaker> {
    let mut child = Command::new(std::env::current_exe().ok()?).args(["--speaker", &(who() as usize).to_string()]).creation_flags(0x08000000).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    crate::ai::tie(&child);
    let (to, mut out) = (child.stdin.take()?, child.stdout.take()?);
    let (send, from) = mpsc::channel();
    std::thread::spawn(move || {
        let mut size = [0u8; 4];
        while out.read_exact(&mut size).is_ok() {
            let mut sound = vec![0u8; (u32::from_le_bytes(size) as usize).min(64 << 20)];
            if out.read_exact(&mut sound).is_err() || send.send(sound).is_err() {
                return;
            }
        }
    });
    std::thread::spawn(|| loop {
        std::thread::sleep(Duration::from_secs(30));
        let mut s = SPEAKER.lock().unwrap();
        if s.as_ref().is_none_or(|s| s.used.elapsed() > STAYS) {
            *s = None;
            return;
        }
    });
    Some(Speaker { child, to, from, used: Instant::now() })
}

/// Have it ready: loading takes a second.
pub fn warm() {
    if wanted() {
        std::thread::spawn(|| {
            let mut s = SPEAKER.lock().unwrap();
            if s.as_mut().is_none_or(|s| s.child.try_wait().ok().flatten().is_some()) {
                *s = start();
            }
        });
    }
}

/// The sound of one sentence, or nothing when this voice is not here or cannot say it.
pub fn sound(sentence: &str) -> Option<Vec<u8>> {
    if !wanted() {
        return None;
    }
    let line: String = sentence.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    let name = who().name();
    if let Some(s) = LATELY.lock().unwrap().iter().find(|l| l.0 == name && l.1 == line) {
        return Some(s.2.clone());
    }
    let mut kept = SPEAKER.lock().unwrap();
    if kept.as_mut().is_none_or(|s| s.child.try_wait().ok().flatten().is_some()) {
        *kept = start();
    }
    let made = kept.as_mut().and_then(|s| {
        writeln!(s.to, "{line}").ok()?;
        let sound = s.from.recv_timeout(Duration::from_secs(25)).ok()?;
        s.used = Instant::now();
        Some(sound)
    });
    match made {
        Some(sound) => {
            FAILED.store(0, Ordering::Relaxed);
            if line.len() < 50 && sound.len() > 100 {
                let mut lately = LATELY.lock().unwrap();
                if lately.len() >= 24 {
                    lately.remove(0);
                }
                lately.push((name, line, sound.clone()));
            }
            Some(sound).filter(|s| s.len() > 100)
        }
        None => {
            FAILED.fetch_add(1, Ordering::Relaxed);
            *kept = None;
            None
        }
    }
}

/// Where the sound of a sentence that is always the same is kept, so it comes at once.
fn kept(text: &str) -> PathBuf {
    let name: String = text.chars().filter(|c| c.is_ascii_alphanumeric()).take(40).collect();
    folder().join(format!("{name}-{}.wav", who().name()))
}

pub fn ready_made(text: &str) -> Option<Vec<u8>> {
    if !wanted() {
        return None;
    }
    std::fs::read(kept(text)).ok().filter(|s| s.len() > 1000 && s.starts_with(b"RIFF"))
}

/// Make the sentences that are always the same, once.
pub fn prepare(all: &'static [&'static str]) {
    std::thread::spawn(move || {
        for text in all {
            if ready_made(text).is_none() {
                let Some(sound) = sound(text) else { return };
                let _ = std::fs::write(kept(text), sound);
            }
        }
    });
}

/// Sentences, so the first is heard while the next is still being made.
pub fn sentences(text: &str) -> Vec<String> {
    let mut all: Vec<String> = vec![];
    let mut now = String::new();
    for word in text.split_whitespace() {
        if !now.is_empty() {
            now.push(' ');
        }
        now.push_str(word);
        let ends = word.ends_with(['.', '?', '!', ';', ':']) && !["Mr.", "Mrs.", "Ms.", "Dr.", "St.", "No.", "vs.", "e.g.", "i.e."].contains(&word);
        if (ends && now.len() > 11) || now.len() > 260 {
            all.push(std::mem::take(&mut now));
        }
    }
    if !now.is_empty() {
        all.push(now);
    }
    all
}
/// For the film: George, or another voice of Kokoro by its number.
#[cfg(test)]
pub fn film(all: &[(i32, &str)]) -> Vec<Vec<u8>> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    let mut voice = Voice::load(&folder(), Who::George).expect("the film needs Kokoro");
    all.iter().map(|(sid, text)| {
        voice.other = (*sid != 9).then_some(*sid);
        // Written as sounds already, for a voice that is not from Britain
        text.strip_prefix('/').map_or_else(|| voice.say(text), |s| voice.say_sounds(s)).unwrap()
    }).collect()
}

/// For the tests of the ears: words of any language, written as sounds.
#[cfg(test)]
pub fn spoken_sounds(all: &[&str]) -> Vec<Vec<u8>> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    let voice = Voice::load(&folder(), Who::Quick).or_else(|| Voice::load(&folder(), Who::George)).expect("no voice here");
    all.iter().map(|s| voice.say_sounds(s).unwrap()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_british_way() {
        let word = |at, long, s: &[&str]| Word { at, long, sounds: s.iter().map(|s| (SOUND.iter().position(|x| x == s).unwrap() as u16 + 10, 0)).collect() };
        // "20 degrees in Karachi, clear sky."
        let all = [word(0, 10, &["t", "w", "eh", "n", "t", "iy"]), word(3, 7, &["d", "ih", "g", "r", "iy", "z"]), word(11, 2, &["ih", "n"]), word(14, 7, &["k", "ax", "r", "aa", "ch", "iy"]), word(23, 5, &["k", "l", "iy", "r"]), word(29, 3, &["s", "k", "ay"])];
        assert_eq!(phonemes("20 degrees in Karachi, clear sky.", &all), "twˈɛnti dɪɡɹˈiːz ɪn kəɹˈɑːtʃi, klˈɪə skˈaɪ.");
        // The r of "your" is heard only before a vowel.
        assert_eq!(phonemes("your apps", &[word(0, 4, &["y", "ao", "r"]), word(5, 4, &["ae", "p", "s"])]), "jɔːɹ ˈaps");
        assert_eq!(phonemes("your, apps", &[word(0, 4, &["y", "ao", "r"]), word(6, 4, &["ae", "p", "s"])]), "jɔː, ˈaps");
    }

    #[test]
    fn a_voice_has_a_name() {
        assert_eq!((name_in("en_GB-alan-medium").as_str(), name_in("en_GB-northern_english_male-medium").as_str(), name_in("x").as_str()), ("Alan", "Northern english male", "X"));
    }

    #[test]
    fn one_sentence_at_a_time() {
        assert_eq!(sentences("It is warm. The wind comes from the west, at 12.5 km/h. Dr. Khan agrees!"), ["It is warm. The wind comes from the west, at 12.5 km/h.", "Dr. Khan agrees!"]);
        assert_eq!(sentences("  Tokyo. "), ["Tokyo."]);
        assert!(sentences("").is_empty());
    }

    /// Makes real sounds in the folder LUCIDESK_SAY, only when that is set.
    #[test]
    fn the_real_voice_speaks() {
        let Some(into) = std::env::var_os("LUCIDESK_SAY") else { return };
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let began = Instant::now();
        let who = Who::ALL[std::env::var("LUCIDESK_VOICE").ok().and_then(|n| n.parse().ok()).unwrap_or(0)];
        let voice = Voice::load(&folder(), who).unwrap();
        println!("loaded in {:?}", began.elapsed());
        for (i, t) in ["At your service. What do you need?", "Very well.", "20 degrees in Karachi, clear sky.", "Tokyo.", "The Burj Khalifa is the tallest building in the world, at 828 metres.", "I have opened Chrome.", "Your timer for 10 minutes is running.", "The battery is at 85 percent."].iter().enumerate() {
            let began = Instant::now();
            let sound = voice.say(t).unwrap();
            println!("{:?} for {:.1} s: {t}  {}", began.elapsed(), (sound.len() - 44) as f32 / 48000.0, phonemes(t, &sounds(t).unwrap()));
            std::fs::write(Path::new(&into).join(format!("say{i}.wav")), sound).unwrap();
        }
    }

    #[test]
    fn windows_knows_the_sounds() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        for t in ["At your service. What do you need?", "20 degrees in Karachi, clear sky.", "The Burj Khalifa is 828 metres tall, about.", "I have opened Chrome; the doctor's paper is on your desktop!"] {
            let units: Vec<u16> = t.encode_utf16().collect();
            let began = std::time::Instant::now();
            let all = sounds(t).unwrap();
            println!("{t}  {:?}", began.elapsed());
            for w in all {
                println!("   {:<12} {:?}", String::from_utf16_lossy(&units[w.at..(w.at + w.long).min(units.len())]), w.sounds);
            }
        }
    }
}
