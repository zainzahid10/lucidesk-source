//! The graphics card: pictures, shaders and see-through windows to draw on.
use crate::canvas::Color;
use std::{ffi::c_void, rc::Rc};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Graphics::{Direct3D::Fxc::*, Direct3D::*, Direct3D11::*, DirectComposition::*, Dxgi::Common::*, Dxgi::*},
    },
};

const SHADERS: &str = include_str!("shaders.hlsl");
pub const DEPTH: f32 = 1400.0;

/// What one draw needs to know. The same layout as in the shader file.
#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct Quad {
    pub pos: [f32; 4],
    pub size: [f32; 4],
    pub look: [f32; 4],
    pub view: [f32; 4],
    pub more: [f32; 4],
    pub from: [f32; 4],
    pub aura: [[f32; 4]; 3],
}

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Card,
    Space,
    Shards,
    Dust,
    Pulse,
    World,
}

pub struct Gpu {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    composition: IDCompositionDevice,
    factory: IDXGIFactory2,
    shaders: Vec<(ID3D11VertexShader, ID3D11PixelShader)>,
    constants: ID3D11Buffer,
    /// There is no graphics card: the processor does its work.
    pub soft: bool,
}

pub struct Texture {
    view: ID3D11ShaderResourceView,
}

impl Gpu {
    pub fn new() -> Result<Rc<Self>> {
        unsafe {
            let (mut device, mut context) = (None, None);
            let make = |kind, device: &mut Option<ID3D11Device>, context: &mut Option<ID3D11DeviceContext>| D3D11CreateDevice(None, kind, None, D3D11_CREATE_DEVICE_BGRA_SUPPORT, Some(&[D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_10_1, D3D_FEATURE_LEVEL_10_0]), D3D11_SDK_VERSION, Some(device), None, Some(context));
            let hard = std::env::var_os("LUCIDESK_NO_CARD").is_none() && make(D3D_DRIVER_TYPE_HARDWARE, &mut device, &mut context).is_ok();
            if !hard {
                make(D3D_DRIVER_TYPE_WARP, &mut device, &mut context)?;
            }
            let (device, context) = (device.ok_or(E_FAIL)?, context.ok_or(E_FAIL)?);
            let dxgi: IDXGIDevice1 = device.cast()?;
            // Windows may offer its own slow card as a real one, for example in a virtual machine.
            let soft = !hard || dxgi.GetAdapter().and_then(|a| a.GetDesc()).is_ok_and(|d| (d.VendorId, d.DeviceId) == (0x1414, 0x8c));
            let _ = dxgi.SetMaximumFrameLatency(1);
            let factory: IDXGIFactory2 = dxgi.GetAdapter()?.GetParent()?;
            let composition: IDCompositionDevice = DCompositionCreateDevice(&dxgi)?;
            let mut shaders = Vec::new();
            for (vb, pb) in compiled().as_ref().map_err(Clone::clone)? {
                let (mut vs, mut ps) = (None, None);
                device.CreateVertexShader(vb, None, Some(&mut vs))?;
                device.CreatePixelShader(pb, None, Some(&mut ps))?;
                shaders.push((vs.ok_or(E_FAIL)?, ps.ok_or(E_FAIL)?));
            }
            let mut constants = None;
            let about = D3D11_BUFFER_DESC { ByteWidth: size_of::<Quad>() as u32, Usage: D3D11_USAGE_DEFAULT, BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32, ..Default::default() };
            device.CreateBuffer(&about, None, Some(&mut constants))?;
            let constants = constants.ok_or(E_FAIL)?;

            let mut sampler = None;
            let about = D3D11_SAMPLER_DESC { Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR, AddressU: D3D11_TEXTURE_ADDRESS_CLAMP, AddressV: D3D11_TEXTURE_ADDRESS_CLAMP, AddressW: D3D11_TEXTURE_ADDRESS_CLAMP, MaxLOD: 16.0, ..Default::default() };
            device.CreateSamplerState(&about, Some(&mut sampler))?;
            let mut blend = None;
            let mut about = D3D11_BLEND_DESC::default();
            about.RenderTarget[0] = D3D11_RENDER_TARGET_BLEND_DESC {
                BlendEnable: TRUE,
                SrcBlend: D3D11_BLEND_ONE,
                DestBlend: D3D11_BLEND_INV_SRC_ALPHA,
                BlendOp: D3D11_BLEND_OP_ADD,
                SrcBlendAlpha: D3D11_BLEND_ONE,
                DestBlendAlpha: D3D11_BLEND_INV_SRC_ALPHA,
                BlendOpAlpha: D3D11_BLEND_OP_ADD,
                RenderTargetWriteMask: D3D11_COLOR_WRITE_ENABLE_ALL.0 as u8,
            };
            device.CreateBlendState(&about, Some(&mut blend))?;
            let mut raster = None;
            device.CreateRasterizerState(&D3D11_RASTERIZER_DESC { FillMode: D3D11_FILL_SOLID, CullMode: D3D11_CULL_NONE, ..Default::default() }, Some(&mut raster))?;

            // Nothing else uses this card context, so all of this is set once.
            context.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            context.VSSetConstantBuffers(0, Some(&[Some(constants.clone())]));
            context.PSSetConstantBuffers(0, Some(&[Some(constants.clone())]));
            context.PSSetSamplers(0, Some(&[sampler]));
            context.OMSetBlendState(blend.as_ref(), None, u32::MAX);
            context.RSSetState(raster.as_ref());
            Ok(Rc::new(Self { device, context, composition, factory, shaders, constants, soft }))
        }
    }

    /// `soft` also makes smaller copies, for pictures that are shown small or blurred.
    pub fn texture(&self, width: i32, height: i32, pixels: &[u32], soft: bool) -> Result<Texture> {
        if width < 1 || height < 1 || width > 16384 || height > 16384 || pixels.len() < (width * height) as usize {
            return Err(E_INVALIDARG.into());
        }
        unsafe {
            let mut texture = None;
            let about = D3D11_TEXTURE2D_DESC {
                Width: width as u32,
                Height: height as u32,
                MipLevels: if soft { 0 } else { 1 },
                ArraySize: 1,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Usage: D3D11_USAGE_DEFAULT,
                BindFlags: (D3D11_BIND_SHADER_RESOURCE.0 | if soft { D3D11_BIND_RENDER_TARGET.0 } else { 0 }) as u32,
                MiscFlags: if soft { D3D11_RESOURCE_MISC_GENERATE_MIPS.0 as u32 } else { 0 },
                ..Default::default()
            };
            self.device.CreateTexture2D(&about, None, Some(&mut texture))?;
            let texture = texture.ok_or(E_FAIL)?;
            self.context.UpdateSubresource(&texture, 0, None, pixels.as_ptr().cast(), width as u32 * 4, 0);
            let mut view = None;
            self.device.CreateShaderResourceView(&texture, None, Some(&mut view))?;
            let view = view.ok_or(E_FAIL)?;
            if soft {
                self.context.GenerateMips(&view);
            }
            Ok(Texture { view })
        }
    }

    pub fn draw(&self, kind: Kind, q: &Quad, texture: Option<&Texture>) {
        unsafe {
            let (vs, ps) = &self.shaders[kind as usize];
            self.context.UpdateSubresource(&self.constants, 0, None, (q as *const Quad).cast(), 0, 0);
            self.context.VSSetShader(vs, None);
            self.context.PSSetShader(ps, None);
            self.context.PSSetShaderResources(0, Some(&[texture.map(|t| t.view.clone())]));
            let cells = if matches!(kind, Kind::Shards | Kind::Dust) { (q.more[0] * q.more[1]) as u32 } else { 1 };
            self.context.DrawInstanced(6, cells, 0, 0);
        }
    }
}

/// In the order of `Kind`.
const NAMES: [(PCSTR, PCSTR); 6] = [(s!("vsCard"), s!("psCard")), (s!("vsFull"), s!("psSpace")), (s!("vsShard"), s!("psShard")), (s!("vsDust"), s!("psDust")), (s!("vsFull"), s!("psPulse")), (s!("vsFull"), s!("psWorld"))];

/// For corners and for pixels
type Pair = (Vec<u8>, Vec<u8>);

/// The shaders, compiled once and all at the same time. Called early on a thread of its own,
/// this is done before the first of them is needed.
pub fn compiled() -> &'static Result<Vec<Pair>> {
    static ALL: std::sync::OnceLock<Result<Vec<Pair>>> = std::sync::OnceLock::new();
    ALL.get_or_init(|| {
        let one = |entry: usize, vertex: bool| unsafe {
            let (v, p) = NAMES[entry];
            compile(if vertex { v } else { p }, if vertex { s!("vs_4_0") } else { s!("ps_4_0") }).map(|b| bytes(&b).to_vec())
        };
        std::thread::scope(|s| {
            let all: Vec<_> = (0..NAMES.len()).map(|i| (s.spawn(move || one(i, true)), s.spawn(move || one(i, false)))).collect();
            all.into_iter().map(|(v, p)| Ok((v.join().map_err(|_| E_FAIL)??, p.join().map_err(|_| E_FAIL)??))).collect()
        })
    })
}

fn compile(entry: PCSTR, target: PCSTR) -> Result<ID3DBlob> {
    unsafe {
        let (mut code, mut said) = (None, None);
        let done = D3DCompile(SHADERS.as_ptr().cast::<c_void>(), SHADERS.len(), None, None, None, entry, target, D3DCOMPILE_OPTIMIZATION_LEVEL1, 0, &mut code, Some(&mut said));
        if let Err(e) = done {
            let text = said.map(|s: ID3DBlob| String::from_utf8_lossy(bytes(&s)).into_owned()).unwrap_or_default();
            return Err(Error::new(e.code(), text));
        }
        code.ok_or(E_FAIL.into())
    }
}

unsafe fn bytes(b: &ID3DBlob) -> &[u8] {
    std::slice::from_raw_parts(b.GetBufferPointer().cast(), b.GetBufferSize())
}

/// A picture the card draws itself, to show it larger afterwards.
pub struct Sketch {
    target: ID3D11RenderTargetView,
    pub picture: Texture,
    pub width: i32,
    pub height: i32,
}

impl Sketch {
    pub fn new(gpu: &Gpu, width: i32, height: i32) -> Result<Self> {
        unsafe {
            let about = D3D11_TEXTURE2D_DESC { Width: width as u32, Height: height as u32, MipLevels: 1, ArraySize: 1, Format: DXGI_FORMAT_B8G8R8A8_UNORM, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, Usage: D3D11_USAGE_DEFAULT, BindFlags: (D3D11_BIND_SHADER_RESOURCE.0 | D3D11_BIND_RENDER_TARGET.0) as u32, ..Default::default() };
            let (mut texture, mut target, mut view) = (None, None, None);
            gpu.device.CreateTexture2D(&about, None, Some(&mut texture))?;
            let texture = texture.ok_or(E_FAIL)?;
            gpu.device.CreateRenderTargetView(&texture, None, Some(&mut target))?;
            gpu.device.CreateShaderResourceView(&texture, None, Some(&mut view))?;
            Ok(Self { target: target.ok_or(E_FAIL)?, picture: Texture { view: view.ok_or(E_FAIL)? }, width, height })
        }
    }

    /// What is drawn from now on lands in the sketch, until a stage begins.
    pub fn begin(&self, gpu: &Gpu) {
        unsafe {
            gpu.context.PSSetShaderResources(0, Some(&[None]));
            gpu.context.OMSetRenderTargets(Some(&[Some(self.target.clone())]), None);
            gpu.context.RSSetViewports(Some(&[D3D11_VIEWPORT { Width: self.width as f32, Height: self.height as f32, MaxDepth: 1.0, ..Default::default() }]));
        }
    }
}

impl Gpu {
    /// How long the card works on something, in milliseconds. It waits for the card, so this
    /// is for measuring once and not for every frame.
    pub fn time(&self, draw: impl Fn()) -> Option<f32> {
        unsafe {
            let ask = |what| {
                let mut q = None;
                self.device.CreateQuery(&D3D11_QUERY_DESC { Query: what, MiscFlags: 0 }, Some(&mut q)).ok()?;
                q
            };
            let (clock, from, to): (ID3D11Query, ID3D11Query, ID3D11Query) = (ask(D3D11_QUERY_TIMESTAMP_DISJOINT)?, ask(D3D11_QUERY_TIMESTAMP)?, ask(D3D11_QUERY_TIMESTAMP)?);
            draw(); // the first time also sets things up
            self.context.Begin(&clock);
            self.context.End(&from);
            draw();
            self.context.End(&to);
            self.context.End(&clock);
            let began = std::time::Instant::now();
            let get = |q: &ID3D11Query, into: *mut c_void, size: usize| loop {
                // "Not yet" is a success for Windows, so the value itself tells.
                if self.context.GetData(q, Some(into), size as u32, 0).is_err() || began.elapsed().as_millis() > 400 {
                    return false;
                }
                if (0..size / 8).any(|i| *(into as *const u64).add(i) != 0) {
                    return true;
                }
                std::thread::sleep(std::time::Duration::from_micros(200));
            };
            let (mut rate, mut a, mut b) = (D3D11_QUERY_DATA_TIMESTAMP_DISJOINT::default(), 0u64, 0u64);
            let ok = get(&clock, (&mut rate as *mut D3D11_QUERY_DATA_TIMESTAMP_DISJOINT).cast(), 16) && get(&from, (&mut a as *mut u64).cast(), 8) && get(&to, (&mut b as *mut u64).cast(), 8);
            (ok && rate.Frequency > 0 && !rate.Disjoint.as_bool()).then(|| (b.saturating_sub(a) as f64 * 1000.0 / rate.Frequency as f64) as f32)
        }
    }
}

/// The slow picture behind everything. How fast this card is decides how finely it is drawn,
/// so that a small laptop moves as smoothly as a large computer.
#[derive(Default)]
pub struct Backdrop {
    sketch: Option<Sketch>,
    /// Of the full size
    pub fine: f32,
    /// The card is so slow that the picture had better stand still.
    pub still: bool,
    shown: Option<Quad>,
}

impl Backdrop {
    /// Milliseconds that one frame of it may take
    const MOST: f32 = 3.5;

    /// For a picture that is drawn only once.
    pub fn finest() -> Self {
        Self { fine: 1.0, ..Default::default() }
    }

    /// Draw it, before the stage begins.
    pub fn prepare(&mut self, gpu: &Gpu, kind: Kind, q: &Quad) {
        let (w, h) = (q.view[0], q.view[1]);
        let part = |fine: f32| ((w * fine).ceil().max(16.0) as i32, (h * fine).ceil().max(16.0) as i32);
        let whole = Quad { size: [q.size[0], q.size[1], 0.0, 1.0], ..*q };
        if self.fine == 0.0 {
            let small = part(0.25);
            let time = Sketch::new(gpu, small.0, small.1).ok().and_then(|s| gpu.time(|| {
                s.begin(gpu);
                gpu.draw(kind, &whole, None);
            }));
            let all = time.unwrap_or(f32::MAX) * 16.0;
            self.fine = [1.0, 0.8, 0.65, 0.5, 0.35].into_iter().find(|f| all * f * f <= Self::MOST).unwrap_or(0.25);
            self.still = gpu.soft || all * self.fine * self.fine > 3.0 * Self::MOST;
        }
        let size = part(self.fine);
        if self.sketch.as_ref().is_none_or(|s| (s.width, s.height) != size) {
            (self.sketch, self.shown) = (Sketch::new(gpu, size.0, size.1).ok(), None);
        }
        let Some(sketch) = &self.sketch else { return };
        // The same picture need not be drawn twice.
        if self.shown.is_none_or(|s| (s.from, s.more, s.aura, s.view) != (whole.from, whole.more, whole.aura, whole.view)) {
            sketch.begin(gpu);
            gpu.draw(kind, &Quad { more: [q.more[0], q.more[1], 1.0 / self.fine, 0.0], ..whole }, None);
            self.shown = Some(whole);
        }
    }

    /// Lay it on the stage.
    pub fn show(&self, gpu: &Gpu, q: &Quad) {
        let (w, h) = (q.view[0], q.view[1]);
        gpu.draw(Kind::Card, &Quad { pos: [w / 2.0, h / 2.0, 0.0, 0.0], size: [w, h, 0.0, q.size[3]], look: [0.0; 4], more: [0.0; 4], ..*q }, self.sketch.as_ref().map(|s| &s.picture));
    }
}

/// A window the card draws on, see-through wherever nothing is drawn.
pub struct Stage {
    pub gpu: Rc<Gpu>,
    chain: IDXGISwapChain1,
    target: ID3D11RenderTargetView,
    _shown: (IDCompositionTarget, IDCompositionVisual),
    pub width: i32,
    pub height: i32,
}

impl Stage {
    pub fn new(gpu: &Rc<Gpu>, window: HWND, width: i32, height: i32) -> Result<Self> {
        unsafe {
            let about = DXGI_SWAP_CHAIN_DESC1 {
                Width: width as u32,
                Height: height as u32,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                Scaling: DXGI_SCALING_STRETCH,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
                ..Default::default()
            };
            let chain = gpu.factory.CreateSwapChainForComposition(&gpu.device, &about, None)?;
            let buffer: ID3D11Texture2D = chain.GetBuffer(0)?;
            let mut target = None;
            gpu.device.CreateRenderTargetView(&buffer, None, Some(&mut target))?;
            let on = gpu.composition.CreateTargetForHwnd(window, true)?;
            let visual = gpu.composition.CreateVisual()?;
            visual.SetContent(&chain)?;
            on.SetRoot(&visual)?;
            gpu.composition.Commit()?;
            Ok(Self { gpu: gpu.clone(), chain, target: target.ok_or(E_FAIL)?, _shown: (on, visual), width, height })
        }
    }

    pub fn begin(&self) {
        unsafe {
            let c = &self.gpu.context;
            c.OMSetRenderTargets(Some(&[Some(self.target.clone())]), None);
            c.RSSetViewports(Some(&[D3D11_VIEWPORT { Width: self.width as f32, Height: self.height as f32, MaxDepth: 1.0, ..Default::default() }]));
            c.ClearRenderTargetView(&self.target, &[0.0; 4]);
        }
    }

    /// Show the frame. It waits for the screen when `wait` is set.
    pub fn end(&self, wait: bool) -> Result<()> {
        self.show(wait as u32)
    }

    /// The same, waiting for this many refreshes of the screen.
    pub fn show(&self, refreshes: u32) -> Result<()> {
        unsafe { self.chain.Present(refreshes, DXGI_PRESENT(0)).ok() }
    }

    /// The finished frame as a picture.
    pub fn read(&self) -> Result<Vec<u32>> {
        unsafe {
            let from: ID3D11Texture2D = self.chain.GetBuffer(0)?;
            let mut about = D3D11_TEXTURE2D_DESC::default();
            from.GetDesc(&mut about);
            (about.Usage, about.BindFlags, about.CPUAccessFlags, about.MiscFlags) = (D3D11_USAGE_STAGING, 0, D3D11_CPU_ACCESS_READ.0 as u32, 0);
            let mut copy = None;
            self.gpu.device.CreateTexture2D(&about, None, Some(&mut copy))?;
            let copy = copy.ok_or(E_FAIL)?;
            self.gpu.context.CopyResource(&copy, &from);
            let mut map = D3D11_MAPPED_SUBRESOURCE::default();
            self.gpu.context.Map(&copy, 0, D3D11_MAP_READ, 0, Some(&mut map))?;
            let pixels = (0..self.height as usize).flat_map(|y| std::slice::from_raw_parts((map.pData as *const u8).add(y * map.RowPitch as usize) as *const u32, self.width as usize).to_vec()).collect();
            self.gpu.context.Unmap(&copy, 0);
            Ok(pixels)
        }
    }
}

pub fn aura(colors: [Color; 3]) -> [[f32; 4]; 3] {
    colors.map(|c| [(c >> 16 & 255) as f32 / 255.0, (c >> 8 & 255) as f32 / 255.0, (c & 255) as f32 / 255.0, 1.0])
}

/// Where a point in space lands on the screen, and how large things are there.
pub fn project(x: f32, y: f32, z: f32, vanish: (f32, f32)) -> (f32, f32, f32) {
    let w = (1.0 + z / DEPTH).max(0.05);
    (vanish.0 + (x - vanish.0) / w, vanish.1 + (y - vanish.1) / w, 1.0 / w)
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use windows::Win32::{System::LibraryLoader::GetModuleHandleW, UI::WindowsAndMessaging::*};

    /// A window that is never shown, to draw into.
    pub fn hidden() -> HWND {
        unsafe { CreateWindowExW(WS_EX_NOREDIRECTIONBITMAP, w!("STATIC"), w!(""), WS_POPUP, 0, 0, 64, 64, None, None, GetModuleHandleW(None).unwrap(), None).unwrap() }
    }

    /// Keep a picture when LUCIDESK_DUMP names a folder.
    pub fn keep(name: &str, w: i32, h: i32, pixels: &[u32]) {
        if let Ok(folder) = std::env::var("LUCIDESK_DUMP") {
            std::fs::write(format!("{folder}/{name}-{w}x{h}.raw"), pixels.iter().flat_map(|p| p.to_le_bytes()).collect::<Vec<_>>()).unwrap();
        }
    }

    /// Prints how long the card needs, when LUCIDESK_SPEED is set.
    #[test]
    fn how_fast_it_draws() {
        if std::env::var("LUCIDESK_SPEED").is_err() {
            return;
        }
        let began = std::time::Instant::now();
        let gpu = Gpu::new().unwrap();
        println!("card ready after {:.0} ms, soft: {}", began.elapsed().as_secs_f32() * 1000.0, gpu.soft);
        for (kind, name) in [(Kind::World, "wallpaper"), (Kind::Space, "space")] {
            for (w, h) in [(1920.0, 1080.0), (4480.0, 1440.0), (3840.0, 2160.0)] {
                let q = Quad { size: [w, h, 0.0, 1.0], view: [w, h, w / 2.0, h / 2.0], from: [w / 2.0, h / 2.0, 3.0, h], aura: aura([0xff5533, 0xff33aa, 0x5533ff]), ..Default::default() };
                let s = Sketch::new(&gpu, w as i32, h as i32).unwrap();
                let all = gpu.time(|| { s.begin(&gpu); gpu.draw(kind, &q, None); });
                let mut b = Backdrop::default();
                b.prepare(&gpu, kind, &q);
                let now = gpu.time(|| {
                    let mut b2 = Backdrop { fine: b.fine, still: b.still, sketch: None, shown: None };
                    b2.prepare(&gpu, kind, &q);
                    s.begin(&gpu);
                    b2.show(&gpu, &q);
                });
                println!("{name} {w}x{h}: {all:.1?} ms whole; at {} {now:.1?} ms, still: {}", b.fine, b.still);
            }
        }
    }

    #[test]
    fn a_flat_card_is_exact_to_the_pixel() {
        let gpu = Rc::new(Gpu::new().unwrap());
        let stage = Stage::new(&gpu, hidden(), 64, 64).unwrap();
        let pixels: Vec<u32> = (0..64 * 64).map(|i| 0xff000000 | (i * 37) & 0xffffff).collect();
        let picture = gpu.texture(64, 64, &pixels, true).unwrap();
        stage.begin();
        gpu.draw(Kind::Card, &Quad { pos: [32.0, 32.0, 0.0, 0.0], size: [64.0, 64.0, 0.0, 1.0], view: [64.0, 64.0, 32.0, 32.0], aura: aura([0xff0000; 3]), ..Default::default() }, Some(&picture));
        let seen = stage.read().unwrap();
        let wrong = seen.iter().zip(&pixels).filter(|(a, b)| (0..32).step_by(8).any(|s| ((**a >> s & 255) as i32 - (**b >> s & 255) as i32).abs() > 1)).count();
        assert_eq!(wrong, 0);
    }
}
