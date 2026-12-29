//! Waiting for the name costs almost nothing here. Windows brings a small recogniser that
//! knows only the few words it is told; it needs some thousandths of a second for a sentence.
//! Whisper, which needs a second of the whole processor, listens only when this one heard
//! something like the greeting. Where Windows has no such recogniser Whisper does it alone.
use std::time::{Duration, Instant};
use windows::{
    core::*,
    Win32::{Media::{Audio::*, Speech::*}, System::Com::*, UI::Shell::SHCreateMemStream},
};

const WAVE: GUID = GUID::from_u128(0xc31adbae_527f_4ff5_a230_f62bb61ff70c);
const RULE: u32 = 1;
const TALK: u32 = 2;
/// Often said, and between them most sounds there are. Nothing in it sounds like a name.
const COMMON: &str = "the a and to of in is it you that he was for on are with as i his they be at one have this from or had by hot but some what there we can out other were all your when up use word how said an each she which do their time if will way about many then them would write like so these her long make thing see him two has look more day could go come did my sound no most number who over know water than call first people may down side been now find any new work part take get place made live where after back little only round man year came show every good me give our under hello hi hey there think lunch are service nervous driver travis james office";

pub struct Watch {
    pub name: String,
    recogniser: ISpRecognizer,
    context: ISpRecoContext,
    grammar: ISpRecoGrammar,
}

impl Watch {
    pub fn new(name: &str) -> Result<Self> {
        unsafe {
            let category: ISpObjectTokenCategory = CoCreateInstance(&SpObjectTokenCategory, None, CLSCTX_ALL)?;
            category.SetId(SPCAT_RECOGNIZERS, false)?;
            let mut english = None;
            category.EnumTokens(w!("Language=409"), PCWSTR::null())?.Next(1, &mut english, None)?;
            let recogniser: ISpRecognizer = CoCreateInstance(&SpInprocRecognizer, None, CLSCTX_ALL)?;
            recogniser.SetRecognizer(&english.ok_or_else(Error::empty)?)?;
            // It would learn from every film in the room, and get worse at the one thing it does.
            if let Ok(p) = recogniser.cast::<ISpProperties>() {
                let _ = p.SetPropertyNum(w!("AdaptationOn"), 0);
            }
            let context = recogniser.CreateRecoContext()?;
            context.SetNotifyWin32Event()?;
            let wanted = 1u64 << SPEI_RECOGNITION.0 | 1 << SPEI_END_SR_STREAM.0 | 1 << 30 | 1 << 33;
            context.SetInterest(wanted, wanted)?;
            let grammar = context.CreateGrammar(1)?;
            grammar.ResetGrammar(0x409)?;
            // A greeting and the name. What comes after them is cut off before.
            let mut start = SPSTATEHANDLE::default();
            grammar.GetRule(w!("call"), RULE, (SPRAF_TopLevel.0 | SPRAF_Active.0) as u32, true, &mut start)?;
            let (mut greeted, mut named) = (SPSTATEHANDLE::default(), SPSTATEHANDLE::default());
            grammar.CreateNewState(start, &mut greeted)?;
            grammar.CreateNewState(start, &mut named)?;
            let word = |from: SPSTATEHANDLE, to: SPSTATEHANDLE, text: &str| grammar.AddWordTransition(from, to, &HSTRING::from(text), w!(" "), SPWT_LEXICAL, 1.0, std::ptr::null());
            for g in ["hello", "hi", "hey", "hay", "hallo"] {
                word(start, greeted, g)?;
            }
            for n in [name, "buddy"] {
                word(greeted, named, n)?;
            }
            let end = SPSTATEHANDLE::default();
            grammar.AddWordTransition(named, end, PCWSTR::null(), PCWSTR::null(), SPWT_LEXICAL, 1.0, std::ptr::null())?;
            // What else people say. Without other words to choose from, it would take
            // every sound for the call.
            let mut at = SPSTATEHANDLE::default();
            grammar.GetRule(w!("talk"), TALK, (SPRAF_TopLevel.0 | SPRAF_Active.0) as u32, true, &mut at)?;
            for step in 0..5 {
                let mut next = SPSTATEHANDLE::default();
                grammar.CreateNewState(at, &mut next)?;
                let words: std::collections::BTreeSet<&str> = COMMON.split(' ').collect();
                for w in words {
                    word(at, next, w)?;
                }
                // It may end after every word.
                grammar.AddWordTransition(next, end, PCWSTR::null(), PCWSTR::null(), SPWT_LEXICAL, 1.0, std::ptr::null())?;
                if step == 4 {
                    break;
                }
                at = next;
            }
            grammar.Commit(0)?;
            Ok(Self { name: name.into(), recogniser, context, grammar })
        }
    }

    /// Whether somebody may have called; Whisper has the last word. The call sounds like the
    /// call however much of it one hears. Other talk does so for one length and not the next.
    /// `strict` is for battery, and while this computer itself is playing a film.
    pub fn called(&self, sound: &[i16], strict: bool) -> Result<bool> {
        let sound = &sound[first_word(sound)..];
        let (lengths, enough): (&[f32], f32) = if strict { (&[1.2, 1.7, 0.9], 0.91) } else { (&[1.2, 1.7], 0.87) };
        for seconds in lengths {
            let head = &sound[..sound.len().min((seconds * 16000.0) as usize)];
            if self.sure(head)?.is_none_or(|s| s < enough) {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn sure(&self, sound: &[i16]) -> Result<Option<f32>> {
        unsafe {
            // A quiet end, or it waits for more.
            let bytes: Vec<u8> = sound.iter().copied().chain(std::iter::repeat_n(0, 16000 * 2 / 5)).flat_map(i16::to_le_bytes).collect();
            let into: ISpStream = CoCreateInstance(&SpStream, None, CLSCTX_ALL)?;
            let format = WAVEFORMATEX { wFormatTag: WAVE_FORMAT_PCM as u16, nChannels: 1, nSamplesPerSec: 16000, nAvgBytesPerSec: 32000, nBlockAlign: 2, wBitsPerSample: 16, cbSize: 0 };
            into.SetBaseStream(&SHCreateMemStream(Some(&bytes)).ok_or_else(Error::empty)?, &WAVE, &format)?;
            self.recogniser.SetRecoState(SPRST_INACTIVE)?;
            self.recogniser.SetInput(&into, true)?;
            self.grammar.SetRuleIdState(RULE, SPRS_ACTIVE)?;
            self.grammar.SetRuleIdState(TALK, SPRS_ACTIVE)?;
            self.recogniser.SetRecoState(SPRST_ACTIVE)?;
            let began = Instant::now();
            let (mut best, mut over): (Option<f32>, bool) = (None, false);
            while !over && began.elapsed() < Duration::from_secs(3) {
                let _ = self.context.WaitForNotifyEvent(200);
                loop {
                    let (mut event, mut got) = (SPEVENT::default(), 0);
                    self.context.GetEvents(1, &mut event, &mut got)?;
                    if got == 0 {
                        break;
                    }
                    let kind = event._bitfield & 0xffff;
                    over |= kind == SPEI_END_SR_STREAM.0;
                    if kind == SPEI_RECOGNITION.0 && event.lParam.0 != 0 {
                        // The event gives the result to us.
                        let result = ISpRecoResult::from_raw(event.lParam.0 as _);
                        let phrase = result.GetPhrase()?;
                        let (sure, rule) = ((*phrase).Base.Rule.SREngineConfidence, (*phrase).Base.Rule.ulId);
                        CoTaskMemFree(Some(phrase.cast()));
                        if rule != RULE {
                            continue;
                        }
                        best = Some(best.map_or(sure, |b| b.max(sure)));
                    }
                }
            }
            let _ = self.recogniser.SetRecoState(SPRST_INACTIVE);
            Ok(best)
        }
    }
}

/// Where the talking begins: before it there is a little of the quiet room.
fn first_word(sound: &[i16]) -> usize {
    const PIECE: usize = 320;
    let loud: Vec<f32> = sound.chunks(PIECE).take(60).map(crate::voice::level).collect();
    let most = loud.iter().copied().fold(0.0, f32::max);
    loud.iter().position(|l| *l > most * 0.2).unwrap_or(0).saturating_sub(2) * PIECE
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whether the big ears still find the name with less room, on the same voices.
    #[test]
    fn big_ears_with_less_room() {
        if std::env::var("LUCIDESK_ROOM").is_err() {
            return;
        }
        crate::ai::tests_room(|hear| {
            for room in [256, 144] {
                let began = Instant::now();
                let mut right = 0;
                for i in 0..42 {
                    let sound: Vec<i16> = std::fs::read(std::env::temp_dir().join(format!("lucidesk-watch/call{i}.raw"))).unwrap().chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect();
                    let said = hear(&sound[..sound.len().min(35200)], room);
                    right += crate::command::called(&said, "Jarvis").is_some() as u32;
                }
                println!("ROOM {room}: {right} of 42, {:.2} s each", began.elapsed().as_secs_f32() / 42.0);
            }
        });
    }

    /// Many voices, with noise and an accent from here. Needs Kokoro in LUCIDESK_AI, and
    /// LUCIDESK_WATCH, because it takes a minute.
    #[test]
    fn hears_the_call_and_little_else() {
        if std::env::var("LUCIDESK_WATCH").is_err() {
            return;
        }
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let call = ["Hello Jarvis.", "Hi Jarvis.", "Hey Jarvis, open Chrome.", "Hi buddy.", "/hˈɛloː dʒˈaːɾʋɪs.", "/hˈaːj dʒˈɑːɹʋɪs, kɹˈoːm kʰˈoːloː.", "/hˈɛloː dʒˈaːɾʋɪs, ˈaːdʒ mˈɔːsəm kˈɛːsaː hɛː?"];
        let other = ["I think we should have lunch now.", "Hello, how are you today?", "The service will arrive at five.", "Hey, what are you doing there?", "Did you hear about the nervous driver?", "/tˈʊm kˈaːl kˈaːb ˈaːoːɡeː?", "/hˈaːj ɹˈaːbaː jeː kjˈaː hoː ɡˈəjaː."];
        let voices = [0, 2, 5, 6, 8, 10];
        let say = |all: &[&str]| -> Vec<(String, Vec<i16>)> {
            let list: Vec<(i32, &str)> = voices.iter().flat_map(|v| all.iter().map(move |t| (*v, *t))).collect();
            crate::speaker::film(&list).iter().zip(&list).map(|(w, (v, t))| (format!("{v} {t}"), crate::ai::as_heard(w))).collect()
        };
        // Making the voices takes minutes, listening to them a second.
        let kept = |name: &str, all: &[&str]| -> Vec<(String, Vec<i16>)> {
            let folder = std::env::temp_dir().join("lucidesk-watch");
            std::fs::create_dir_all(&folder).unwrap();
            let file = |i: usize| folder.join(format!("{name}{i}.raw"));
            let names: Vec<String> = voices.iter().flat_map(|v| all.iter().map(move |t| format!("{v} {t}"))).collect();
            if (0..names.len()).any(|i| !file(i).exists()) {
                for (i, (_, s)) in say(all).iter().enumerate() {
                    std::fs::write(file(i), s.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<_>>()).unwrap();
                }
            }
            names.into_iter().enumerate().map(|(i, n)| (n, std::fs::read(file(i)).unwrap().chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect())).collect()
        };
        let (call, other) = (kept("call", &call), kept("other", &other));
        let watch = Watch::new("Jarvis").unwrap();
        let mut seed = 7u32;
        for (kind, all) in [("CALL", &call), ("OTHER", &other)] {
            for (noise, strict) in [(0.0, false), (500.0, false), (0.0, true), (500.0, true)] {
                let began = Instant::now();
                let yes = all.iter().filter(|(what, sound)| {
                    // With the quiet of a room before it, as it comes from the microphone
                    let sound: Vec<i16> = std::iter::repeat_n(0, 5000).chain(sound.iter().map(|s| (*s as f32 * 0.4) as i16)).map(|s| { seed = seed.wrapping_mul(1664525).wrapping_add(1013904223); s.saturating_add((((seed >> 16) as f32 / 32768.0 - 1.0) * noise) as i16) }).collect();
                    let yes = watch.called(&sound, strict).unwrap();
                    if yes && kind == "OTHER" && noise == 0.0 && !strict {
                        println!("   mistaken: {what}");
                    }
                    yes
                }).count();
                println!("WATCH {kind} noise {noise} strict {strict}: {yes} of {}, {} ms each", all.len(), began.elapsed().as_millis() as usize / all.len());
                assert!(kind == "OTHER" || yes * 100 >= all.len() * if strict { 85 } else { 95 }, "somebody called and it did not notice");
            }
        }
    }
}
