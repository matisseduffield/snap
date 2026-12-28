//! Gets the dots of a part of the desktop, many times a second.
//! Windows' desktop duplication does it on the graphics card and says when nothing changed. Where that isn't possible it's done the way of a shot.

use super::*;
use windows::{
    Win32::{
        Foundation::HMODULE,
        Graphics::{
            Direct3D::D3D_DRIVER_TYPE_UNKNOWN,
            Direct3D11::*,
            Dxgi::{Common::*, *},
        },
    },
    core::{Error, Interface, Result as Done},
};

/// One screen's part of the area, given by the graphics card it's on.
struct Fast {
    context: ID3D11DeviceContext,
    from: IDXGIOutputDuplication,
    /// Memory that the processor can read.
    copy: ID3D11Texture2D,
    /// Where on the screen it's taken from, and where it goes in the area.
    cut: D3D11_BOX,
    to: Box2,
    /// The screen on the desktop.
    screen: Box2,
    /// Whether the pointer is something of its own. If it isn't it's on the picture already. Not known before it moves.
    apart: Option<bool>,
}

impl Fast {
    /// All that's needed for the area. An error if even one part of it can't be had this way.
    fn open(area: Box2) -> Done<Vec<Self>> {
        let mut all = Vec::new();
        // For trying out the other way.
        if std::env::var_os("SNAP_FILM_SLOW").is_some() {
            return Err(Error::empty());
        }
        unsafe {
            let cards: IDXGIFactory1 = CreateDXGIFactory1()?;
            for card in (0..).map_while(|at| cards.EnumAdapters1(at).ok()) {
                for output in (0..).map_while(|at| card.EnumOutputs(at).ok()) {
                    let about = output.GetDesc()?;
                    let place = about.DesktopCoordinates;
                    let screen = Box2::new(place.left, place.top, place.right, place.bottom);
                    let part = screen.meet(area);
                    if about.AttachedToDesktop.as_bool() && !part.is_empty() {
                        all.push(Self::one(&card, &output.cast()?, screen, part, area)?);
                    }
                }
            }
        }
        let wanted: i64 = screens().iter().map(|screen| screen.meet(area)).filter(|part| !part.is_empty()).map(size).sum();
        if all.is_empty() || all.iter().map(|one| size(one.to)).sum::<i64>() != wanted {
            return Err(Error::empty());
        }
        Ok(all)
    }

    unsafe fn one(card: &IDXGIAdapter1, output: &IDXGIOutput1, screen: Box2, part: Box2, area: Box2) -> Done<Self> {
        unsafe {
            let (mut device, mut context) = (None, None);
            D3D11CreateDevice(card, D3D_DRIVER_TYPE_UNKNOWN, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut device), None, Some(&mut context))?;
            let (device, context): (ID3D11Device, ID3D11DeviceContext) = (device.ok_or_else(Error::empty)?, context.ok_or_else(Error::empty)?);
            let from = output.DuplicateOutput(&device)?;
            let about = from.GetDesc();
            // A turned screen is given unturned, and one that Windows makes bigger may have another size. That's left to the other way.
            let straight = about.Rotation == DXGI_MODE_ROTATION_IDENTITY || about.Rotation == DXGI_MODE_ROTATION_UNSPECIFIED;
            if !straight || (about.ModeDesc.Width as i32, about.ModeDesc.Height as i32) != (screen.wide(), screen.high()) || about.ModeDesc.Width == 0 {
                return Err(Error::empty());
            }
            let kind = D3D11_TEXTURE2D_DESC {
                Width: part.wide() as u32,
                Height: part.high() as u32,
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Usage: D3D11_USAGE_STAGING,
                BindFlags: 0,
                CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                MiscFlags: 0,
            };
            let mut copy = None;
            device.CreateTexture2D(&kind, None, Some(&mut copy))?;
            let cut = part.moved(-screen.left, -screen.top);
            let cut = D3D11_BOX { left: cut.left as u32, top: cut.top as u32, front: 0, right: cut.right as u32, bottom: cut.bottom as u32, back: 1 };
            Ok(Self { context, from, copy: copy.ok_or_else(Error::empty)?, cut, to: part.moved(-area.left, -area.top), screen, apart: None })
        }
    }

    /// Puts what's new into the dots of the area, which is `wide`. False if nothing is.
    fn read(&mut self, dots: &mut [u8], wide: usize) -> Done<bool> {
        unsafe {
            let (mut about, mut found) = (DXGI_OUTDUPL_FRAME_INFO::default(), None);
            match self.from.AcquireNextFrame(0, &mut about, &mut found) {
                Err(e) if e.code() == DXGI_ERROR_WAIT_TIMEOUT => return Ok(false),
                Err(e) => return Err(e),
                Ok(()) => {}
            }
            if about.LastMouseUpdateTime != 0 {
                self.apart = Some(about.PointerPosition.Visible.as_bool());
            }
            // Only the pointer moved.
            let new = about.LastPresentTime != 0;
            let copied = match found {
                Some(found) if new => self.take(&found),
                _ => Ok(()),
            };
            self.from.ReleaseFrame()?;
            copied?;
            if !new {
                return Ok(false);
            }
            let mut there = D3D11_MAPPED_SUBRESOURCE::default();
            self.context.Map(&self.copy, 0, D3D11_MAP_READ, 0, Some(&mut there))?;
            let row = self.to.wide() as usize * 4;
            for line in 0..self.to.high() as usize {
                let from = std::slice::from_raw_parts(there.pData.cast::<u8>().add(line * there.RowPitch as usize), row);
                let at = ((self.to.top as usize + line) * wide + self.to.left as usize) * 4;
                dots[at..at + row].copy_from_slice(from);
            }
            self.context.Unmap(&self.copy, 0);
            Ok(true)
        }
    }

    unsafe fn take(&self, found: &IDXGIResource) -> Done<()> {
        unsafe {
            let picture: ID3D11Texture2D = found.cast()?;
            let mut kind = D3D11_TEXTURE2D_DESC::default();
            picture.GetDesc(&mut kind);
            if kind.Format != DXGI_FORMAT_B8G8R8A8_UNORM || kind.Width < self.cut.right || kind.Height < self.cut.bottom {
                return Err(Error::empty());
            }
            self.context.CopySubresourceRegion(&self.copy, 0, 0, 0, 0, &picture, 0, Some(&self.cut));
            Ok(())
        }
    }
}

fn size(area: Box2) -> i64 {
    i64::from(area.wide()) * i64::from(area.high())
}

/// A picture in memory that Windows can draw on.
struct Sheet { memory: HDC, bitmap: HBITMAP, before: HGDIOBJ, bits: *mut u8, size: Box2 }

impl Sheet {
    fn new(wide: i32, high: i32) -> Option<Self> {
        unsafe {
            let screen = GetDC(null_mut());
            let memory = CreateCompatibleDC(screen);
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: wide, biHeight: -high, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB, ..std::mem::zeroed() };
            let mut bits = null_mut();
            let bitmap = CreateDIBSection(screen, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            ReleaseDC(null_mut(), screen);
            if memory.is_null() || bitmap.is_null() || bits.is_null() {
                DeleteObject(bitmap);
                DeleteDC(memory);
                return None;
            }
            let before = SelectObject(memory, bitmap);
            Some(Self { memory, bitmap, before, bits: bits.cast(), size: Box2::new(0, 0, wide, high) })
        }
    }

    fn dots(&mut self) -> &mut [u8] {
        unsafe {
            GdiFlush();
            std::slice::from_raw_parts_mut(self.bits, size(self.size) as usize * 4)
        }
    }

    /// Fills itself with what's on the desktop from there on.
    fn shoot(&mut self, left: i32, top: i32) -> bool {
        unsafe {
            let screen = GetDC(null_mut());
            // Without CAPTUREBLT, which makes the pointer flicker. The windows it was once for are on the picture anyway.
            let went = !screen.is_null() && BitBlt(self.memory, 0, 0, self.size.wide(), self.size.high(), screen, left, top, SRCCOPY) != 0;
            ReleaseDC(null_mut(), screen);
            went
        }
    }
}

impl Drop for Sheet {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.memory, self.before);
            DeleteObject(self.bitmap);
            DeleteDC(self.memory);
        }
    }
}

/// The pointer: which one, and where. Nothing while it's hidden.
pub(super) fn pointer() -> Option<(isize, i32, i32)> {
    unsafe {
        let mut now: CURSORINFO = std::mem::zeroed();
        now.cbSize = size_of::<CURSORINFO>() as u32;
        (GetCursorInfo(&mut now) != 0 && now.flags == CURSOR_SHOWING).then_some((now.hCursor as isize, now.ptScreenPos.x, now.ptScreenPos.y))
    }
}

/// How long it waits before it tries the fast way again after losing it.
const AGAIN: Duration = Duration::from_millis(250);

pub(super) struct Screen {
    area: Box2,
    dots: Vec<u8>,
    fast: Vec<Fast>,
    slow: Option<Sheet>,
    /// When the fast way was lost, and how often it couldn't be had again since.
    lost: Option<(Duration, u32)>,
    /// The fast way has worked, so it's worth waiting for.
    worked: bool,
    screens: Vec<Box2>,
    looked: Duration,
    /// For drawing the pointer: a small piece of the picture around it.
    small: Option<Sheet>,
}

impl Screen {
    pub fn open(area: Box2) -> Result<Self, String> {
        let fast = Fast::open(area).unwrap_or_default();
        let worked = !fast.is_empty();
        let mut new = Self { area, dots: vec![0; size(area) as usize * 4], fast, slow: None, lost: None, worked, screens: screens(), looked: now(), small: Sheet::new(384, 384) };
        // The fast way only tells what changes, so the beginning is shot in any case.
        if new.shoot().is_none() && !worked {
            return Err("The screen can’t be read right now".into());
        }
        Ok(new)
    }

    pub fn dots(&self) -> &[u8] {
        &self.dots
    }

    pub fn screens(&self) -> &[Box2] {
        &self.screens
    }

    /// The slow way. Tells whether anything's new, or nothing if Windows didn't let it.
    fn shoot(&mut self) -> Option<bool> {
        if self.slow.is_none() {
            self.slow = Sheet::new(self.area.wide(), self.area.high());
        }
        let sheet = self.slow.as_mut()?;
        if !sheet.shoot(self.area.left, self.area.top) {
            return None;
        }
        let dots = sheet.dots();
        let new = *dots != *self.dots;
        if new {
            self.dots.copy_from_slice(dots);
        }
        Some(new)
    }

    /// Gets what's new. False if nothing is.
    pub fn look(&mut self) -> bool {
        let now = now();
        if now.saturating_sub(self.looked) > Duration::from_secs(1) {
            self.looked = now;
            let screens = screens();
            if screens != self.screens && !screens.is_empty() {
                self.screens = screens;
                self.fast.clear();
                self.lost = Some((now.saturating_sub(AGAIN), 0));
            }
        }
        if self.fast.is_empty() {
            let (since, times) = self.lost.unwrap_or_default();
            // A screen that was locked or that changes its size comes back. It's waited for longer and longer.
            let wait = AGAIN * (1 << times.min(5));
            if self.lost.is_some() && now.saturating_sub(since) >= wait {
                match Fast::open(self.area) {
                    Ok(fast) => (self.fast, self.lost, self.worked) = (fast, None, true),
                    Err(_) => self.lost = Some((now, times + 1)),
                }
                if !self.fast.is_empty() {
                    // It begins with whatever is there by now.
                    self.dots.fill(0);
                    self.shoot();
                    self.slow = None;
                    return true;
                }
            }
            return self.shoot() == Some(true);
        }
        let wide = self.area.wide() as usize;
        let mut new = false;
        for one in &mut self.fast {
            match one.read(&mut self.dots, wide) {
                Ok(some) => new |= some,
                Err(_) => {
                    self.lost = self.worked.then_some((now, 0));
                    self.fast.clear();
                    break;
                }
            }
        }
        new
    }

    /// Whether the pointer still has to be drawn there.
    pub fn draws(&self, x: i32, y: i32) -> bool {
        self.fast.iter().find(|one| one.screen.holds(x, y)).is_none_or(|one| one.apart != Some(false))
    }

    /// Draws the pointer on a frame of the area. Windows does it itself, as some pointers turn what's under them around.
    pub fn draw(&mut self, dots: &mut [u8], (x, y): (i32, i32)) {
        let Some(small) = &mut self.small else { return };
        // The biggest pointers are 256 dots, and the point of most is near their top left.
        let around = Box2::new(x - 128, y - 128, x + 256, y + 256);
        let part = around.meet(self.area);
        if part.is_empty() {
            return;
        }
        let long = part.wide() as usize * 4;
        let place = |line: i32| {
            let on = ((line - self.area.top) as usize * self.area.wide() as usize + (part.left - self.area.left) as usize) * 4;
            let off = ((line - around.top) as usize * around.wide() as usize + (part.left - around.left) as usize) * 4;
            (on..on + long, off..off + long)
        };
        let there = small.dots();
        for (on, off) in (part.top..part.bottom).map(place) {
            there[off].copy_from_slice(&dots[on]);
        }
        unsafe { draw_pointer(small.memory, around) };
        let there = small.dots();
        for (on, off) in (part.top..part.bottom).map(place) {
            dots[on].copy_from_slice(&there[off]);
        }
    }
}
