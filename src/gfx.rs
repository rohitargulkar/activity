//! Drawing with Direct2D and DirectWrite: the same on a window and into a picture, so that
//! tests see what the window shows.

use std::collections::HashMap;
use std::rc::Rc;

use windows::Win32::Foundation::{GENERIC_WRITE, HWND};
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, HICON, PrivateExtractIconsW};
use windows::core::{HSTRING, Interface, Result, w};
use windows_numerics::{Matrix3x2, Vector2};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ink(pub f32, pub f32, pub f32, pub f32);

impl Ink {
    pub const fn hex(v: u32) -> Ink {
        Ink((v >> 16 & 255) as f32 / 255.0, (v >> 8 & 255) as f32 / 255.0, (v & 255) as f32 / 255.0, 1.0)
    }

    pub const fn alpha(self, a: f32) -> Ink {
        Ink(self.0, self.1, self.2, a)
    }

    /// This colour, `by` of the way to another one.
    pub fn toward(self, to: Ink, by: f32) -> Ink {
        let mix = |a: f32, b: f32| a + (b - a) * by;
        Ink(mix(self.0, to.0), mix(self.1, to.1), mix(self.2, to.2), mix(self.3, to.3))
    }
}

/// A place in the window, in units of 1/96 inch.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

pub const fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect { x, y, w, h }
}

impl Rect {
    pub fn right(self) -> f32 {
        self.x + self.w
    }

    pub fn bottom(self) -> f32 {
        self.y + self.h
    }

    pub fn has(self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }

    pub fn inset(self, by: f32) -> Rect {
        rect(self.x + by, self.y + by, self.w - 2.0 * by, self.h - 2.0 * by)
    }

    fn raw(self) -> D2D_RECT_F {
        D2D_RECT_F { left: self.x, top: self.y, right: self.right(), bottom: self.bottom() }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Align {
    Left,
    Middle,
    Right,
}

/// Size and weight of text. Apple's guidelines give 13 for body text on a computer, 10 at least.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Font {
    size: u16,
    weight: u16,
}

pub const LARGE: Font = Font { size: 24, weight: 600 };
pub const TITLE: Font = Font { size: 17, weight: 600 };
pub const HEAD: Font = Font { size: 13, weight: 600 };
pub const BODY: Font = Font { size: 13, weight: 400 };
pub const SMALL: Font = Font { size: 11, weight: 400 };
pub const SMALL_HEAD: Font = Font { size: 11, weight: 600 };

pub struct Kit {
    draw: ID2D1Factory,
    write: IDWriteFactory,
    pictures: IWICImagingFactory,
}

impl Kit {
    pub fn new() -> Result<Rc<Kit>> {
        unsafe {
            Ok(Rc::new(Kit {
                draw: D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?,
                write: DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?,
                pictures: CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?,
            }))
        }
    }
}

type LayoutKey = (String, Font, i32, i32, Align, bool);

pub struct Canvas {
    pub target: ID2D1RenderTarget,
    kit: Rc<Kit>,
    brush: ID2D1SolidColorBrush,
    formats: HashMap<Font, IDWriteTextFormat>,
    /// Texts made ready to draw, with their size and the frame they were last needed in.
    layouts: HashMap<LayoutKey, (IDWriteTextLayout, f32, f32, u32)>,
    frame: u32,
    icons: HashMap<String, Option<ID2D1Bitmap>>,
    /// Icons read since the frame began. Reading one takes some milliseconds.
    read: usize,
    /// Whether an icon is still to be read, so another frame is needed.
    pub waiting: bool,
    /// Pixels per unit.
    scale: f32,
}

fn properties(kind: D2D1_RENDER_TARGET_TYPE, dpi: f32) -> D2D1_RENDER_TARGET_PROPERTIES {
    D2D1_RENDER_TARGET_PROPERTIES {
        r#type: kind,
        pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
        dpiX: dpi,
        dpiY: dpi,
        ..Default::default()
    }
}

/// A window to draw on. `software` draws without the graphics chip, which needs less memory.
pub fn on_window(kit: &Rc<Kit>, window: HWND, width: u32, height: u32, dpi: f32, software: bool) -> Result<(Canvas, ID2D1HwndRenderTarget)> {
    let kind = if software { D2D1_RENDER_TARGET_TYPE_SOFTWARE } else { D2D1_RENDER_TARGET_TYPE_DEFAULT };
    let mut wanted = properties(kind, dpi);
    wanted.pixelFormat.alphaMode = D2D1_ALPHA_MODE_IGNORE;
    let place = D2D1_HWND_RENDER_TARGET_PROPERTIES { hwnd: window, pixelSize: D2D_SIZE_U { width: width.max(1), height: height.max(1) }, presentOptions: D2D1_PRESENT_OPTIONS_RETAIN_CONTENTS };
    let target = unsafe { kit.draw.CreateHwndRenderTarget(&wanted, &place)? };
    Ok((Canvas::new(kit, target.cast()?)?, target))
}

/// A picture to draw into, and what is needed to save it.
pub fn on_picture(kit: &Rc<Kit>, width: u32, height: u32, dpi: f32) -> Result<(Canvas, IWICBitmap)> {
    unsafe {
        let bitmap = kit.pictures.CreateBitmap(width, height, &GUID_WICPixelFormat32bppPBGRA, WICBitmapCacheOnLoad)?;
        let target = kit.draw.CreateWicBitmapRenderTarget(&bitmap, &properties(D2D1_RENDER_TARGET_TYPE_SOFTWARE, dpi))?;
        Ok((Canvas::new(kit, target)?, bitmap))
    }
}

pub fn save(kit: &Kit, picture: &IWICBitmap, path: &str) -> Result<()> {
    unsafe {
        let stream = kit.pictures.CreateStream()?;
        stream.InitializeFromFilename(&HSTRING::from(path), GENERIC_WRITE.0)?;
        let encoder = kit.pictures.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
        encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
        let mut frame = None;
        encoder.CreateNewFrame(&mut frame, std::ptr::null_mut())?;
        let frame = frame.unwrap();
        frame.Initialize(None)?;
        frame.WriteSource(picture, std::ptr::null())?;
        frame.Commit()?;
        encoder.Commit()
    }
}

/// The picture's pixels as blue, green, red, alpha.
#[cfg(test)]
pub fn pixels(picture: &IWICBitmap, width: u32, height: u32) -> Vec<u8> {
    let mut found = vec![0u8; (width * height * 4) as usize];
    unsafe { picture.CopyPixels(std::ptr::null(), width * 4, &mut found).unwrap() };
    found
}

impl Canvas {
    fn new(kit: &Rc<Kit>, target: ID2D1RenderTarget) -> Result<Canvas> {
        unsafe {
            let (mut scale, mut same) = (96.0, 96.0);
            target.GetDpi(&mut scale, &mut same);
            let scale = scale / 96.0;
            let brush = target.CreateSolidColorBrush(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 1.0 }, None)?;
            // Letters without coloured edges, as on a Mac: they also stay clean on any background.
            target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            Ok(Canvas { target, kit: kit.clone(), brush, formats: HashMap::new(), layouts: HashMap::new(), frame: 0, icons: HashMap::new(), read: 0, waiting: false, scale })
        }
    }

    /// The same place with its edges on whole pixels. What is drawn over itself again and again
    /// needs that, or its edges get darker each time.
    pub fn snap(&self, r: Rect) -> Rect {
        let on = |v: f32| (v * self.scale).round() / self.scale;
        let (x, y) = (on(r.x), on(r.y));
        rect(x, y, on(r.right()) - x, on(r.bottom()) - y)
    }

    #[cfg(test)]
    pub fn layouts_forget(&mut self) {
        self.layouts.clear();
    }

    pub fn begin(&mut self) {
        self.read = 0;
        self.waiting = false;
        self.frame = self.frame.wrapping_add(1);
        if self.layouts.len() > 250 && self.frame % 16 == 0 {
            let frame = self.frame;
            self.layouts.retain(|_, (.., used)| frame.wrapping_sub(*used) < 40);
        }
        unsafe { self.target.BeginDraw() }
    }

    pub fn end(&mut self) -> Result<()> {
        unsafe { self.target.EndDraw(None, None) }
    }

    fn colour(&self, ink: Ink) -> &ID2D1SolidColorBrush {
        unsafe { self.brush.SetColor(&D2D1_COLOR_F { r: ink.0, g: ink.1, b: ink.2, a: ink.3 }) };
        &self.brush
    }

    pub fn fill(&self, r: Rect, ink: Ink) {
        unsafe { self.target.FillRectangle(&r.raw(), self.colour(ink)) }
    }

    pub fn round(&self, r: Rect, radius: f32, ink: Ink) {
        unsafe { self.target.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r.raw(), radiusX: radius, radiusY: radius }, self.colour(ink)) }
    }

    pub fn outline(&self, r: Rect, radius: f32, width: f32, ink: Ink) {
        // Drawn inside of `r`, so it never gets cut off.
        let r = r.inset(width / 2.0);
        unsafe { self.target.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r.raw(), radiusX: radius, radiusY: radius }, self.colour(ink), width, None) }
    }

    pub fn circle(&self, x: f32, y: f32, radius: f32, ink: Ink) {
        unsafe { self.target.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { x: x, y: y }, radiusX: radius, radiusY: radius }, self.colour(ink)) }
    }

    pub fn line(&self, from: (f32, f32), to: (f32, f32), width: f32, ink: Ink) {
        unsafe { self.target.DrawLine(Vector2 { x: from.0, y: from.1 }, Vector2 { x: to.0, y: to.1 }, self.colour(ink), width, None) }
    }

    /// Lines from point to point, with round corners.
    pub fn strokes(&self, points: &[(f32, f32)], width: f32, ink: Ink) {
        let look = D2D1_STROKE_STYLE_PROPERTIES { startCap: D2D1_CAP_STYLE_ROUND, endCap: D2D1_CAP_STYLE_ROUND, dashCap: D2D1_CAP_STYLE_ROUND, lineJoin: D2D1_LINE_JOIN_ROUND, miterLimit: 10.0, ..Default::default() };
        if let Some(path) = self.path(points, false) {
            unsafe {
                let style = self.kit.draw.CreateStrokeStyle(&look, None).ok();
                self.target.DrawGeometry(&path, self.colour(ink), width, style.as_ref());
            }
        }
    }

    pub fn path(&self, points: &[(f32, f32)], filled: bool) -> Option<ID2D1PathGeometry> {
        let (first, rest) = points.split_first()?;
        unsafe {
            let path = self.kit.draw.CreatePathGeometry().ok()?;
            let sink = path.Open().ok()?;
            sink.BeginFigure(Vector2 { x: first.0, y: first.1 }, if filled { D2D1_FIGURE_BEGIN_FILLED } else { D2D1_FIGURE_BEGIN_HOLLOW });
            let rest: Vec<Vector2> = rest.iter().map(|p| Vector2 { x: p.0, y: p.1 }).collect();
            sink.AddLines(&rest);
            sink.EndFigure(if filled { D2D1_FIGURE_END_CLOSED } else { D2D1_FIGURE_END_OPEN });
            sink.Close().ok()?;
            Some(path)
        }
    }

    pub fn fill_path(&self, path: &ID2D1PathGeometry, ink: Ink) {
        unsafe { self.target.FillGeometry(path, self.colour(ink), None) }
    }

    pub fn clip(&self, r: Rect) {
        unsafe { self.target.PushAxisAlignedClip(&r.raw(), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE) }
    }

    pub fn unclip(&self) {
        unsafe { self.target.PopAxisAlignedClip() }
    }

    /// Moves everything drawn from now on. `(0, 0)` ends that.
    pub fn shift(&self, x: f32, y: f32) {
        unsafe { self.target.SetTransform(&Matrix3x2 { m11: 1.0, m12: 0.0, m21: 0.0, m22: 1.0, m31: x, m32: y }) }
    }

    fn format(&mut self, font: Font) -> Option<IDWriteTextFormat> {
        if let Some(found) = self.formats.get(&font) {
            return Some(found.clone());
        }
        // Windows' own font has a version drawn for large sizes.
        let family = if font.size >= 20 { w!("Segoe UI Variable Display") } else { w!("Segoe UI Variable Text") };
        let made = unsafe { self.kit.write.CreateTextFormat(family, None, DWRITE_FONT_WEIGHT(font.weight as i32), DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, font.size as f32, w!("en-us")).ok()? };
        self.formats.insert(font, made.clone());
        Some(made)
    }

    fn layout(&mut self, text: &str, font: Font, w: f32, h: f32, align: Align, wrap: bool) -> Option<(IDWriteTextLayout, f32, f32)> {
        let key = (text.to_string(), font, (w * 4.0) as i32, (h * 4.0) as i32, align, wrap);
        if let Some((layout, w, h, used)) = self.layouts.get_mut(&key) {
            *used = self.frame;
            return Some((layout.clone(), *w, *h));
        }
        let format = self.format(font)?;
        let letters: Vec<u16> = text.encode_utf16().collect();
        let made = unsafe {
            let layout = self.kit.write.CreateTextLayout(&letters, &format, w.max(0.0), h.max(0.0)).ok()?;
            let _ = layout.SetTextAlignment(match align {
                Align::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
                Align::Middle => DWRITE_TEXT_ALIGNMENT_CENTER,
                Align::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
            });
            if wrap {
                let _ = layout.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP);
            } else {
                let _ = layout.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                let _ = layout.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                if let Ok(dots) = self.kit.write.CreateEllipsisTrimmingSign(&format) {
                    let _ = layout.SetTrimming(&DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, delimiter: 0, delimiterCount: 0 }, &dots);
                }
            }
            let mut size = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut size).ok()?;
            (layout, size.widthIncludingTrailingWhitespace, size.height)
        };
        self.layouts.insert(key, (made.0.clone(), made.1, made.2, self.frame));
        Some(made)
    }

    /// One line of text in the middle of `r`'s height, cut with dots if it is too long.
    pub fn text(&mut self, text: &str, r: Rect, font: Font, ink: Ink, align: Align) {
        if text.is_empty() || r.w <= 1.0 {
            return;
        }
        if let Some((layout, ..)) = self.layout(text, font, r.w, r.h, align, false) {
            unsafe { self.target.DrawTextLayout(Vector2 { x: r.x, y: r.y }, &layout, self.colour(ink), D2D1_DRAW_TEXT_OPTIONS_CLIP | D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT) }
        }
    }

    pub fn width(&mut self, text: &str, font: Font) -> f32 {
        self.layout(text, font, 4000.0, 40.0, Align::Left, false).map_or(0.0, |(_, w, _)| w)
    }

    /// Text over as many lines as it needs. Returns its height.
    pub fn paragraph(&mut self, text: &str, x: f32, y: f32, w: f32, font: Font, ink: Ink) -> f32 {
        let Some((layout, _, height)) = self.layout(text, font, w, 2000.0, Align::Left, true) else { return 0.0 };
        unsafe { self.target.DrawTextLayout(Vector2 { x: x, y: y }, &layout, self.colour(ink), D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT) };
        height
    }

    pub fn paragraph_height(&mut self, text: &str, w: f32, font: Font) -> f32 {
        self.layout(text, font, w, 2000.0, Align::Left, true).map_or(0.0, |(_, _, h)| h)
    }

    /// The icon of a program. Returns false if it has none, or it isn't read yet.
    pub fn icon(&mut self, path: &str, r: Rect, opacity: f32) -> bool {
        if path.is_empty() {
            return false;
        }
        if !self.icons.contains_key(path) {
            if self.read >= 3 {
                self.waiting = true;
                return false;
            }
            self.read += 1;
            let found = self.read_icon(path);
            self.icons.insert(path.to_string(), found);
        }
        let Some(Some(bitmap)) = self.icons.get(path) else { return false };
        unsafe { self.target.DrawBitmap(bitmap, Some(&r.raw()), opacity, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None) };
        true
    }

    fn read_icon(&self, path: &str) -> Option<ID2D1Bitmap> {
        let mut name = [0u16; 260];
        let letters: Vec<u16> = path.encode_utf16().collect();
        name.get_mut(..letters.len()).filter(|_| letters.len() < 260)?.copy_from_slice(&letters);
        unsafe {
            let mut icons = [HICON::default()];
            let found = PrivateExtractIconsW(&name, 0, 48, 48, Some(&mut icons), None, 0);
            if found == 0 || found == u32::MAX || icons[0].is_invalid() {
                return None;
            }
            let picture = self.kit.pictures.CreateBitmapFromHICON(icons[0]);
            let _ = DestroyIcon(icons[0]);
            let converted = self.kit.pictures.CreateFormatConverter().ok()?;
            converted.Initialize(&picture.ok()?, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom).ok()?;
            self.target.CreateBitmapFromWicBitmap(&converted, None).ok()
        }
    }
}
