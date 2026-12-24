//! Puts what Chromium drew for a see-through view on its window without it ever passing through the
//! processor: the frame stays in a texture on the graphics card, and DirectComposition shows it, with
//! its transparency, over Windows' glass. Copying each frame through memory instead (to hand a
//! layered window its pixels) made scrolling stutter at high refresh rates.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};
use windows::core::{Interface, Result};
use windows::Win32::Foundation::{E_FAIL, HANDLE, HMODULE, HWND};
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE, D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_UNKNOWN, D3D_DRIVER_TYPE_WARP};
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Device, ID3D11Device1, ID3D11DeviceContext, ID3D11Texture2D, D3D11_BOX, D3D11_CPU_ACCESS_READ,
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_MAPPED_SUBRESOURCE, D3D11_MAP_READ, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC,
    D3D11_USAGE_STAGING,
};
use windows::Win32::Graphics::DirectComposition::{DCompositionCreateDevice, IDCompositionDevice, IDCompositionTarget, IDCompositionVisual};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, IDXGIAdapter, IDXGIDevice, IDXGIFactory1, IDXGIFactory2, IDXGISwapChain1, DXGI_ERROR_WAS_STILL_DRAWING,
    DXGI_PRESENT_DO_NOT_WAIT, DXGI_SCALING_STRETCH, DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_CHAIN_FLAG, DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
    DXGI_USAGE_RENDER_TARGET_OUTPUT,
};

/// The part of a frame to show: left, top, width, height.
pub(crate) type Part = (i32, i32, i32, i32);

/// The picture's buffers: the one on screen, and two so that frames can queue.
const BUFFERS: u32 = 3;

/// Shows the buffer at the screen's next refresh, queued behind any not shown yet, so two frames that
/// arrive close together are shown one refresh apart rather than one of them never. It never waits:
/// with the queue full, this frame takes the place of the ones waiting. False when even that could not
/// be done, and the frame is not going to be shown.
fn present(chain: &IDXGISwapChain1) -> Result<bool> {
    let mut result = unsafe { chain.Present(1, DXGI_PRESENT_DO_NOT_WAIT) };
    if result == DXGI_ERROR_WAS_STILL_DRAWING {
        result = unsafe { chain.Present(0, DXGI_PRESENT_DO_NOT_WAIT) };
        if result == DXGI_ERROR_WAS_STILL_DRAWING {
            return Ok(false);
        }
    }
    result.ok().map(|()| true)
}

/// The graphics card as this program uses it. Made on the first frame.
struct Card {
    device: ID3D11Device1,
    context: ID3D11DeviceContext,
    composition: IDCompositionDevice,
}

thread_local! {
    static CARD: RefCell<Option<Rc<Card>>> = const { RefCell::new(None) };
    /// The last failure. Frames are left out for a second after one, so that something that keeps
    /// failing does not have the graphics device made again at every frame.
    static FAILED: Cell<Option<Instant>> = const { Cell::new(None) };
}

fn resting() -> bool {
    FAILED.get().is_some_and(|at| at.elapsed() < Duration::from_secs(1))
}

fn device_on(adapter: Option<&IDXGIAdapter>, kind: D3D_DRIVER_TYPE) -> Result<Card> {
    let mut device: Option<ID3D11Device> = None;
    let mut context: Option<ID3D11DeviceContext> = None;
    unsafe {
        D3D11CreateDevice(adapter, kind, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut device), None, Some(&mut context))?;
    }
    let (Some(device), Some(context)) = (device, context) else { return Err(E_FAIL.into()) };
    let device: ID3D11Device1 = device.cast()?;
    let dxgi: IDXGIDevice = device.cast()?;
    let composition: IDCompositionDevice = unsafe { DCompositionCreateDevice(&dxgi)? };
    Ok(Card { device, context, composition })
}

fn card() -> Result<Rc<Card>> {
    if let Some(card) = CARD.with_borrow(Clone::clone) {
        return Ok(card);
    }
    // Windows' own software renderer stands in where there is no usable graphics card.
    let card = Rc::new(device_on(None, D3D_DRIVER_TYPE_HARDWARE).or_else(|_| device_on(None, D3D_DRIVER_TYPE_WARP))?);
    CARD.set(Some(card.clone()));
    Ok(card)
}

/// The frame Chromium left in a shared texture. On a PC with two graphics cards, the one Chromium
/// drew on is found the first time.
fn open(handle: HANDLE) -> Result<(Rc<Card>, ID3D11Texture2D)> {
    let card = card()?;
    let error = match unsafe { card.device.OpenSharedResource1::<ID3D11Texture2D>(handle) } {
        Ok(texture) => return Ok((card, texture)),
        Err(error) => error,
    };
    let factory: IDXGIFactory1 = unsafe { CreateDXGIFactory1()? };
    for index in 0.. {
        let Ok(adapter) = (unsafe { factory.EnumAdapters1(index) }) else { break };
        let Ok(other) = device_on(Some(&adapter.cast()?), D3D_DRIVER_TYPE_UNKNOWN) else { continue };
        if let Ok(texture) = unsafe { other.device.OpenSharedResource1::<ID3D11Texture2D>(handle) } {
            let other = Rc::new(other);
            CARD.set(Some(other.clone()));
            return Ok((other, texture));
        }
    }
    Err(error)
}

fn description(texture: &ID3D11Texture2D) -> D3D11_TEXTURE2D_DESC {
    let mut description = D3D11_TEXTURE2D_DESC::default();
    unsafe { texture.GetDesc(&mut description) };
    description
}

/// The part of a texture as a box, kept inside it. None when nothing of it is left.
fn inside(description: &D3D11_TEXTURE2D_DESC, (left, top, width, height): Part) -> Option<D3D11_BOX> {
    let (left, top) = (left.max(0) as u32, top.max(0) as u32);
    let right = description.Width.min(left.saturating_add(width.max(0) as u32));
    let bottom = description.Height.min(top.saturating_add(height.max(0) as u32));
    (right > left && bottom > top).then_some(D3D11_BOX { left, top, front: 0, right, bottom, back: 1 })
}

/// One see-through view's picture on its window.
pub(crate) struct Screen {
    card: Rc<Card>,
    _target: IDCompositionTarget,
    visual: IDCompositionVisual,
    chain: Option<(IDXGISwapChain1, u32, u32, DXGI_FORMAT)>,
}

impl Screen {
    fn new(card: Rc<Card>, window: HWND) -> Result<Screen> {
        let target = unsafe { card.composition.CreateTargetForHwnd(window, true)? };
        let visual = unsafe { card.composition.CreateVisual()? };
        unsafe { target.SetRoot(&visual)? };
        Ok(Screen { card, _target: target, visual, chain: None })
    }

    /// Takes the picture off the window.
    pub(crate) fn clear(self) {
        unsafe {
            let _ = self.visual.SetContent(None::<&windows::core::IUnknown>);
            let _ = self.card.composition.Commit();
        }
    }

    /// The buffers for a picture of this size and kind, made or resized as needed.
    fn chain(&mut self, width: u32, height: u32, format: DXGI_FORMAT) -> Result<IDXGISwapChain1> {
        if let Some((chain, w, h, f)) = &mut self.chain {
            if *f == format {
                if (*w, *h) != (width, height) {
                    unsafe { chain.ResizeBuffers(BUFFERS, width, height, format, DXGI_SWAP_CHAIN_FLAG(0))? };
                    (*w, *h) = (width, height);
                }
                return Ok(chain.clone());
            }
        }
        let dxgi: IDXGIDevice = self.card.device.cast()?;
        let factory: IDXGIFactory2 = unsafe { dxgi.GetAdapter()?.GetParent()? };
        let description = DXGI_SWAP_CHAIN_DESC1 {
            Width: width,
            Height: height,
            Format: format,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: BUFFERS,
            Scaling: DXGI_SCALING_STRETCH,
            SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
            AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
            ..Default::default()
        };
        let chain = unsafe { factory.CreateSwapChainForComposition(&self.card.device, &description, None)? };
        unsafe {
            self.visual.SetContent(&chain)?;
            self.card.composition.Commit()?;
        }
        self.chain = Some((chain.clone(), width, height, format));
        Ok(chain)
    }

    fn copy(&mut self, source: &ID3D11Texture2D, part: Part) -> Result<bool> {
        let description = description(source);
        let Some(area) = inside(&description, part) else { return Ok(true) };
        let chain = self.chain(area.right - area.left, area.bottom - area.top, description.Format)?;
        unsafe {
            let back: ID3D11Texture2D = chain.GetBuffer(0)?;
            self.card.context.CopySubresourceRegion(&back, 0, 0, 0, 0, source, 0, Some(&area));
        }
        present(&chain)
    }

    fn upload(&mut self, pixels: &[u32], width: u32, height: u32) -> Result<bool> {
        let chain = self.chain(width, height, DXGI_FORMAT_B8G8R8A8_UNORM)?;
        unsafe {
            let back: ID3D11Texture2D = chain.GetBuffer(0)?;
            self.card.context.UpdateSubresource(&back, 0, None, pixels.as_ptr().cast(), width * 4, 0);
        }
        present(&chain)
    }
}

/// The screen for `window` on `card`, made when there is none yet (or the graphics card changed).
fn screen<'a>(slot: &'a mut Option<Screen>, card: &Rc<Card>, window: HWND) -> Result<&'a mut Screen> {
    if !slot.as_ref().is_some_and(|screen| Rc::ptr_eq(&screen.card, card)) {
        // The old one first: a window takes one at a time.
        *slot = None;
        *slot = Some(Screen::new(card.clone(), window)?);
    }
    slot.as_mut().ok_or_else(|| E_FAIL.into())
}

/// After a failure (a driver update, the card reset) everything is made again, in a second.
fn forget(slot: &mut Option<Screen>) {
    *slot = None;
    CARD.set(None);
    FAILED.set(Some(Instant::now()));
}

/// How long to wait before asking again for a frame that did not reach the screen, in milliseconds:
/// when the queue was too full to take it, and after a failure (longer than the rest that follows one).
const BUSY_WAIT_MS: i64 = 50;
const FAILED_WAIT_MS: i64 = 1100;

/// None once the frame is on screen; otherwise how long to wait before asking for it again.
fn outcome(slot: &mut Option<Screen>, done: Result<bool>) -> Option<i64> {
    match done {
        Ok(true) => None,
        Ok(false) => Some(BUSY_WAIT_MS),
        Err(_) => {
            forget(slot);
            Some(FAILED_WAIT_MS)
        }
    }
}

/// Shows a frame Chromium left on the graphics card. Gives back what `outcome` says.
pub(crate) fn show_shared(slot: &mut Option<Screen>, window: HWND, handle: HANDLE, part: Part) -> Option<i64> {
    if resting() {
        return Some(FAILED_WAIT_MS);
    }
    let done = open(handle).and_then(|(card, texture)| screen(slot, &card, window)?.copy(&texture, part));
    outcome(slot, done)
}

/// Shows a frame Chromium drew in memory: what it does when the graphics card is not used for drawing.
pub(crate) fn show_pixels(slot: &mut Option<Screen>, window: HWND, pixels: &[u32], width: i32, height: i32) -> Option<i64> {
    if width <= 0 || height <= 0 || pixels.len() < width as usize * height as usize {
        return None;
    }
    if resting() {
        return Some(FAILED_WAIT_MS);
    }
    let done = card().and_then(|card| screen(slot, &card, window)?.upload(pixels, width as u32, height as u32));
    outcome(slot, done)
}

/// A shared frame copied into memory, for the drop-down list's own window: its pixels and size.
pub(crate) fn read_shared(handle: HANDLE, part: Part) -> Option<(Vec<u32>, i32, i32)> {
    let (card, source) = open(handle).ok()?;
    let mut description = description(&source);
    let area = inside(&description, part)?;
    let (width, height) = (area.right - area.left, area.bottom - area.top);
    (description.Width, description.Height, description.Usage) = (width, height, D3D11_USAGE_STAGING);
    (description.BindFlags, description.MiscFlags, description.CPUAccessFlags) = (0, 0, D3D11_CPU_ACCESS_READ.0 as u32);
    let mut staging = None;
    let mut pixels = vec![0u32; width as usize * height as usize];
    unsafe {
        card.device.CreateTexture2D(&description, None, Some(&mut staging)).ok()?;
        let staging = staging?;
        card.context.CopySubresourceRegion(&staging, 0, 0, 0, 0, &source, 0, Some(&area));
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        card.context.Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped)).ok()?;
        for (row, out) in pixels.chunks_exact_mut(width as usize).enumerate() {
            let from = mapped.pData.cast::<u8>().add(row * mapped.RowPitch as usize).cast::<u32>();
            out.copy_from_slice(std::slice::from_raw_parts(from, width as usize));
        }
        card.context.Unmap(&staging, 0);
    }
    Some((pixels, width as i32, height as i32))
}
