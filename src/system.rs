//! Sound, light, radios, network, music and load of this computer. It has its own thread:
//! some of these answers take Windows a while.
use crate::canvas::Image;
use std::{
    sync::atomic::{AtomicBool, Ordering},
    sync::{mpsc, Mutex},
    time::{Duration, Instant},
};
use windows::{
    core::*,
    Devices::Radios::*,
    Foundation::Collections::IVectorView,
    Media::Control::*,
    Networking::Connectivity::NetworkInformation,
    Storage::Streams::*,
    Win32::{
        Foundation::*,
        Graphics::Imaging::*,
        Media::Audio::{Endpoints::*, *},
        NetworkManagement::WiFi::*,
        Storage::FileSystem::*,
        System::{Com::*, Power::*, SystemInformation::*, Threading::*, IO::DeviceIoControl},
        UI::WindowsAndMessaging::PostMessageW,
    },
};

#[derive(Clone, Default, PartialEq, Debug)]
pub struct Media {
    pub title: String,
    pub artist: String,
    pub playing: bool,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Net {
    pub name: String,
    /// 0 to 100
    pub signal: u32,
    /// Windows already has its password.
    pub known: bool,
    pub connected: bool,
}

/// What is known right now. Things this computer does not have are `None`.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Now {
    pub volume: Option<f32>,
    pub muted: bool,
    pub light: Option<f32>,
    pub wifi: Option<bool>,
    pub bluetooth: Option<bool>,
    /// The name of the network the internet comes from.
    pub network: Option<String>,
    /// The networks around, or why they are not known.
    pub nets: Option<std::result::Result<Vec<Net>, String>>,
    pub battery: Option<Battery>,
    pub cpu: f32,
    pub memory: f32,
    pub media: Option<Media>,
    /// Counts the pictures of the music, so a new one is noticed.
    pub art: u32,
    pub note: Option<String>,
}

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Battery {
    pub percent: u8,
    pub charging: bool,
    /// Seconds left, when Windows can tell.
    pub left: Option<u32>,
}

impl Now {
    /// All radios are off.
    pub fn airplane(&self) -> bool {
        (self.wifi.is_some() || self.bluetooth.is_some()) && self.wifi != Some(true) && self.bluetooth != Some(true)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Order {
    Volume(f32),
    Mute(bool),
    Light(f32),
    Wifi(bool),
    Bluetooth(bool),
    Airplane(bool),
    Previous,
    Play,
    Next,
    Connect(String),
    /// The panel is open and wants to know more, or it was closed.
    Watch(bool),
}

pub static NOW: Mutex<Option<Now>> = Mutex::new(None);
pub static ART: Mutex<Option<Image>> = Mutex::new(None);

pub fn start(window: isize, message: u32) -> mpsc::Sender<Order> {
    let (send, orders) = mpsc::channel();
    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let mut s = System::default();
        let mut watch = false;
        loop {
            let now = s.look(watch);
            let mut known = NOW.lock().unwrap();
            if known.as_ref() != Some(&now) {
                *known = Some(now);
                drop(known);
                unsafe {
                    let _ = PostMessageW(HWND(window as _), message, WPARAM(0), LPARAM(0));
                }
            } else {
                drop(known);
            }
            let first = match orders.recv_timeout(Duration::from_millis(if watch { 700 } else if lean() { 5000 } else { 2000 })) {
                Ok(o) => Some(o),
                Err(mpsc::RecvTimeoutError::Timeout) => None,
                Err(_) => return,
            };
            // While a slider is dragged only the newest place matters.
            let mut all: Vec<Order> = first.into_iter().chain(orders.try_iter()).collect();
            let mut i = 0;
            while i < all.len() {
                let later = all[i + 1..].iter().any(|o| matches!((&all[i], o), (Order::Volume(_), Order::Volume(_)) | (Order::Light(_), Order::Light(_))));
                if later {
                    all.remove(i);
                } else {
                    i += 1;
                }
            }
            for o in all {
                match o {
                    Order::Watch(on) => {
                        watch = on;
                        s.slow = None;
                        s.note = None;
                    }
                    o => {
                        s.note = s.obey(&o).err();
                        s.slow = None;
                    }
                }
            }
        }
    });
    send
}

#[derive(Default)]
struct System {
    slow: Option<(Instant, Slow)>,
    load: Option<(u64, u64)>,
    before_airplane: (bool, bool),
    song: String,
    art: u32,
    note: Option<String>,
}

/// Asked less often.
#[derive(Clone, Default)]
struct Slow {
    wifi: Option<bool>,
    bluetooth: Option<bool>,
    network: Option<String>,
    nets: Option<std::result::Result<Vec<Net>, String>>,
    light: Option<f32>,
}

type Said = std::result::Result<(), String>;

impl System {
    fn look(&mut self, watch: bool) -> Now {
        let old = self.slow.as_ref().is_none_or(|s| s.0.elapsed() > Duration::from_secs(if watch { 3 } else { 15 }));
        if old {
            let nets = watch.then(networks);
            self.slow = Some((Instant::now(), Slow { wifi: radio(RadioKind::WiFi), bluetooth: radio(RadioKind::Bluetooth), network: network(), nets, light: light() }));
        }
        let slow = self.slow.as_ref().map(|s| s.1.clone()).unwrap_or_default();
        let (volume, muted) = volume().and_then(|v| unsafe { Ok((Some(v.GetMasterVolumeLevelScalar()?), v.GetMute()?.as_bool())) }).unwrap_or_default();
        let media = self.media();
        Now { volume, muted, light: slow.light, wifi: slow.wifi, bluetooth: slow.bluetooth, network: slow.network, nets: slow.nets, battery: battery(), cpu: self.cpu(), memory: memory(), media, art: self.art, note: self.note.clone() }
    }

    fn cpu(&mut self) -> f32 {
        let (mut idle, mut kernel, mut user) = Default::default();
        if unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) }.is_err() {
            return 0.0;
        }
        let whole = |t: FILETIME| (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64;
        let now = (whole(idle), whole(kernel) + whole(user)); // kernel time includes idle time
        let was = self.load.replace(now).unwrap_or((0, 0));
        let all = now.1.saturating_sub(was.1).max(1);
        (1.0 - now.0.saturating_sub(was.0) as f32 / all as f32).clamp(0.0, 1.0)
    }

    fn media(&mut self) -> Option<Media> {
        let session = session().ok()?;
        let about = session.TryGetMediaPropertiesAsync().ok()?.get().ok()?;
        let playing = session.GetPlaybackInfo().and_then(|i| i.PlaybackStatus()).is_ok_and(|s| s == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing);
        let media = Media { title: about.Title().ok()?.to_string(), artist: about.Artist().unwrap_or_default().to_string(), playing };
        if media.title.is_empty() {
            return None;
        }
        let song = format!("{}\n{}", media.title, media.artist);
        if song != self.song {
            let art = about.Thumbnail().and_then(|t| art(&t));
            // The picture can come a moment after the title: ask again next time.
            if art.is_ok() {
                self.song = song;
            }
            *ART.lock().unwrap() = art.ok();
            self.art += 1;
        }
        Some(media)
    }

    fn obey(&mut self, o: &Order) -> Said {
        let said = |e: Error| e.message().to_string();
        unsafe {
            match o {
                Order::Volume(v) => volume().and_then(|e| {
                    e.SetMasterVolumeLevelScalar(v.clamp(0.0, 1.0), std::ptr::null())?;
                    if *v > 0.0 { e.SetMute(false, std::ptr::null()) } else { Ok(()) }
                }).map_err(said),
                Order::Mute(on) => volume().and_then(|e| e.SetMute(*on, std::ptr::null())).map_err(said),
                Order::Light(v) => set_light(*v).map_err(said),
                Order::Wifi(on) => switch(RadioKind::WiFi, *on),
                Order::Bluetooth(on) => switch(RadioKind::Bluetooth, *on),
                Order::Airplane(true) => {
                    self.before_airplane = (radio(RadioKind::WiFi) == Some(true), radio(RadioKind::Bluetooth) == Some(true));
                    let wifi = if radio(RadioKind::WiFi).is_some() { switch(RadioKind::WiFi, false) } else { Ok(()) };
                    let blue = if radio(RadioKind::Bluetooth).is_some() { switch(RadioKind::Bluetooth, false) } else { Ok(()) };
                    wifi.and(blue)
                }
                Order::Airplane(false) => {
                    // What was on before comes back; Wi-Fi when that is not known.
                    let (wifi, blue) = match self.before_airplane {
                        (false, false) => (true, false),
                        both => both,
                    };
                    let a = if wifi { switch(RadioKind::WiFi, true) } else { Ok(()) };
                    let b = if blue { switch(RadioKind::Bluetooth, true) } else { Ok(()) };
                    a.and(b)
                }
                Order::Previous => session().and_then(|s| s.TrySkipPreviousAsync()?.get()).map(drop).map_err(said),
                Order::Play => session().and_then(|s| s.TryTogglePlayPauseAsync()?.get()).map(drop).map_err(said),
                Order::Next => session().and_then(|s| s.TrySkipNextAsync()?.get()).map(drop).map_err(said),
                Order::Connect(name) => connect(name),
                Order::Watch(_) => Ok(()),
            }
        }
    }
}

fn session() -> Result<GlobalSystemMediaTransportControlsSession> {
    GlobalSystemMediaTransportControlsSessionManager::RequestAsync()?.get()?.GetCurrentSession()
}

fn speakers() -> Result<IMMDevice> {
    unsafe { CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL)?.GetDefaultAudioEndpoint(eRender, eMultimedia) }
}

fn volume() -> Result<IAudioEndpointVolume> {
    unsafe { speakers()?.Activate(CLSCTX_ALL, None) }
}

/// Tells how loud it is this very moment.
pub fn meter() -> Result<IAudioMeterInformation> {
    unsafe { speakers()?.Activate(CLSCTX_ALL, None) }
}

fn radios() -> Result<IVectorView<Radio>> {
    Radio::GetRadiosAsync()?.get()
}

fn radio(kind: RadioKind) -> Option<bool> {
    let states: Vec<RadioState> = radios().ok()?.into_iter().filter(|r| r.Kind() == Ok(kind)).filter_map(|r| r.State().ok()).collect();
    (!states.is_empty()).then(|| states.contains(&RadioState::On))
}

fn switch(kind: RadioKind, on: bool) -> Said {
    let done = || -> Result<bool> {
        let allowed = Radio::RequestAccessAsync()?.get()? == RadioAccessStatus::Allowed;
        let mut any = false;
        for r in radios()?.into_iter().filter(|r| r.Kind() == Ok(kind)) {
            any |= r.SetStateAsync(if on { RadioState::On } else { RadioState::Off })?.get()? == RadioAccessStatus::Allowed;
        }
        Ok(allowed && any)
    };
    match done() {
        Ok(true) => Ok(()),
        _ => Err("Windows does not allow apps to switch this. See Settings, Privacy, Radios.".into()),
    }
}

fn network() -> Option<String> {
    NetworkInformation::GetInternetConnectionProfile().ok()?.ProfileName().ok().map(|n| n.to_string()).filter(|n| !n.is_empty())
}

struct Wlan(HANDLE);

impl Wlan {
    fn open() -> std::result::Result<(Self, GUID), String> {
        unsafe {
            let (mut handle, mut version) = (HANDLE::default(), 0);
            if WlanOpenHandle(2, None, &mut version, &mut handle) != 0 {
                return Err("This computer has no Wi-Fi".into());
            }
            let wlan = Self(handle);
            let mut list = std::ptr::null_mut();
            if WlanEnumInterfaces(handle, None, &mut list) != 0 || list.is_null() {
                return Err("This computer has no Wi-Fi".into());
            }
            let first = ((*list).dwNumberOfItems > 0).then(|| (*list).InterfaceInfo[0].InterfaceGuid);
            WlanFreeMemory(list.cast());
            first.map(|g| (wlan, g)).ok_or("This computer has no Wi-Fi".into())
        }
    }
}

impl Drop for Wlan {
    fn drop(&mut self) {
        unsafe {
            WlanCloseHandle(self.0, None);
        }
    }
}

fn networks() -> std::result::Result<Vec<Net>, String> {
    let (wlan, card) = Wlan::open()?;
    let mut nets: Vec<Net> = Vec::new();
    unsafe {
        let mut list = std::ptr::null_mut();
        match WIN32_ERROR(WlanGetAvailableNetworkList(wlan.0, &card, 0, None, &mut list)) {
            ERROR_SUCCESS => {}
            ERROR_ACCESS_DENIED => return Err("Windows shows networks only when location is on".into()),
            _ => return Err("Wi-Fi is off".into()),
        }
        for n in std::slice::from_raw_parts((*list).Network.as_ptr(), (*list).dwNumberOfItems as usize) {
            let len = (n.dot11Ssid.uSSIDLength as usize).min(32);
            let name = String::from_utf8_lossy(&n.dot11Ssid.ucSSID[..len]).into_owned();
            if name.is_empty() {
                continue;
            }
            let net = Net { name, signal: n.wlanSignalQuality.min(100), known: n.dwFlags & WLAN_AVAILABLE_NETWORK_HAS_PROFILE != 0, connected: n.dwFlags & WLAN_AVAILABLE_NETWORK_CONNECTED != 0 };
            // The same network can be listed with and without its profile.
            match nets.iter_mut().find(|o| o.name == net.name) {
                Some(o) => {
                    o.known |= net.known;
                    o.connected |= net.connected;
                    o.signal = o.signal.max(net.signal);
                }
                None => nets.push(net),
            }
        }
        WlanFreeMemory(list.cast());
    }
    sort(&mut nets);
    Ok(nets)
}

fn sort(nets: &mut [Net]) {
    nets.sort_by_key(|n| (!n.connected, !n.known, 100 - n.signal));
}

/// Only to a network whose password Windows already has; its profile has the same name.
fn connect(name: &str) -> Said {
    let (wlan, card) = Wlan::open()?;
    let profile = HSTRING::from(name);
    let how = WLAN_CONNECTION_PARAMETERS { wlanConnectionMode: wlan_connection_mode_profile, strProfile: PCWSTR(profile.as_ptr()), dot11BssType: dot11_BSS_type_any, ..Default::default() };
    match unsafe { WlanConnect(wlan.0, &card, &how, None) } {
        0 => Ok(()),
        _ => Err(format!("Windows could not connect to {name}")),
    }
}

/// On battery, or saving it: whatever only looks nice does less.
static LEAN: AtomicBool = AtomicBool::new(false);

/// `--lean`: as if it always ran on battery.
pub static ALWAYS_LEAN: AtomicBool = AtomicBool::new(false);

pub fn lean() -> bool {
    LEAN.load(Ordering::Relaxed)
}

fn battery() -> Option<Battery> {
    let mut p = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut p) }.ok()?;
    LEAN.store(ALWAYS_LEAN.load(Ordering::Relaxed) || p.ACLineStatus == 0 || p.SystemStatusFlag == 1, Ordering::Relaxed);
    let there = p.BatteryFlag & 128 == 0 && p.BatteryLifePercent <= 100;
    there.then_some(Battery { percent: p.BatteryLifePercent, charging: p.ACLineStatus == 1, left: (p.ACLineStatus != 1 && p.BatteryLifeTime != u32::MAX).then_some(p.BatteryLifeTime / 60 * 60) })
}

fn memory() -> f32 {
    let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    unsafe {
        let _ = GlobalMemoryStatusEx(&mut m);
    }
    m.dwMemoryLoad as f32 / 100.0
}

const IOCTL_LEVELS: u32 = 0x230494;
const IOCTL_READ: u32 = 0x230498;
const IOCTL_SET: u32 = 0x23049c;

/// The built-in screen. Monitors on a cable have no such switch here.
fn screen<T>(f: impl FnOnce(HANDLE) -> Result<T>) -> Result<T> {
    unsafe {
        let lcd = CreateFileW(w!(r"\\.\LCD"), GENERIC_READ.0 | GENERIC_WRITE.0, FILE_SHARE_READ | FILE_SHARE_WRITE, None, OPEN_EXISTING, Default::default(), None)?;
        let done = f(lcd);
        let _ = CloseHandle(lcd);
        done
    }
}

fn levels(lcd: HANDLE) -> Result<Vec<u8>> {
    let (mut levels, mut n) = ([0u8; 256], 0);
    unsafe { DeviceIoControl(lcd, IOCTL_LEVELS, None, 0, Some(levels.as_mut_ptr().cast()), 256, Some(&mut n), None)? };
    if n == 0 { Err(E_FAIL.into()) } else { Ok(levels[..n as usize].to_vec()) }
}

fn light() -> Option<f32> {
    screen(|lcd| {
        let most = levels(lcd)?.into_iter().max().unwrap_or(100).max(1);
        let (mut now, mut n) = ([0u8; 3], 0); // which power it runs on, then the level for each
        unsafe { DeviceIoControl(lcd, IOCTL_READ, None, 0, Some(now.as_mut_ptr().cast()), 3, Some(&mut n), None)? };
        Ok(if now[0] == 2 { now[2] } else { now[1] } as f32 / most as f32)
    })
    .ok()
}

fn set_light(to: f32) -> Result<()> {
    screen(|lcd| {
        let levels = levels(lcd)?;
        let most = levels.iter().copied().max().unwrap_or(100) as f32;
        let level = levels.into_iter().min_by_key(|l| ((*l as f32 - to.clamp(0.02, 1.0) * most) * 10.0).abs() as i32).unwrap_or(100);
        let set = [3u8, level, level];
        unsafe { DeviceIoControl(lcd, IOCTL_SET, Some(set.as_ptr().cast()), 3, None, 0, None, None) }
    })
}

/// The cover of the music, at most 160 pixels large.
fn art(from: &IRandomAccessStreamReference) -> Result<Image> {
    let data = crate::voice::read_all(&from.OpenReadAsync()?.get()?, 8 << 20)?;
    unsafe {
        let factory: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let memory = factory.CreateStream()?;
        memory.InitializeFromMemory(&data)?;
        let frame = factory.CreateDecoderFromStream(&memory, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?.GetFrame(0)?;
        let (mut w, mut h) = (0, 0);
        frame.GetSize(&mut w, &mut h)?;
        let most = w.max(h).max(1);
        let (nw, nh) = ((w * 160 / most).max(1), (h * 160 / most).max(1));
        let small = factory.CreateBitmapScaler()?;
        small.Initialize(&frame, nw, nh, WICBitmapInterpolationModeFant)?;
        let plain = WICConvertBitmapSource(&GUID_WICPixelFormat32bppPBGRA, &small)?;
        let mut bytes = vec![0u8; (nw * nh * 4) as usize];
        plain.CopyPixels(std::ptr::null(), nw * 4, &mut bytes)?;
        Ok(Image { width: nw as i32, height: nh as i32, pixels: bytes.as_chunks().0.iter().map(|p| u32::from_le_bytes(*p)).collect() })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Only looks and sets what is already set, so nothing changes on this computer.
    #[test]
    fn reads_this_computer() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let mut s = System::default();
        s.look(true);
        std::thread::sleep(Duration::from_millis(200));
        let now = s.look(true);
        println!("volume {:?} light {:?} wifi {:?} bluetooth {:?} battery {:?} cpu {:.2} memory {:.2} network {} nets {:?} media {} art {}", now.volume, now.light, now.wifi, now.bluetooth, now.battery, now.cpu, now.memory, now.network.is_some(), now.nets.as_ref().map(|n| n.as_ref().map(|n| n.len())), now.media.is_some(), ART.lock().unwrap().is_some());
        assert!((0.0..=1.0).contains(&now.cpu) && now.memory > 0.01);
        if let Some(v) = now.volume.filter(|_| !now.muted) {
            s.obey(&Order::Volume(v)).unwrap();
            assert!((s.look(true).volume.unwrap() - v).abs() < 0.011);
        }
        if let Some(l) = now.light {
            s.obey(&Order::Light(l)).unwrap();
            assert!((light().unwrap() - l).abs() < 0.03);
        }
    }

    #[test]
    fn the_network_in_use_comes_first() {
        let n = |name: &str, signal, known, connected| Net { name: name.into(), signal, known, connected };
        let mut nets = vec![n("strong", 99, false, false), n("home", 40, true, false), n("now", 10, true, true), n("office", 80, true, false)];
        sort(&mut nets);
        assert_eq!(nets.iter().map(|n| n.name.as_str()).collect::<Vec<_>>(), ["now", "office", "home", "strong"]);
        assert!(Now { wifi: Some(false), bluetooth: None, ..Default::default() }.airplane());
        assert!(!Now::default().airplane());
    }
}
