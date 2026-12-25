//! Pictures in and out of memory: icons, files, bitmaps.
use rancor_core::Rect;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Premultiplied BGRA.
#[derive(Clone, PartialEq)]
pub struct Pixels {
    pub w: u32,
    pub h: u32,
    pub bgra: Vec<u8>,
}
impl Pixels {
    /// Is this a small icon in the middle of a thin frame? Windows makes such of icons it has in no larger size.
    pub fn framed(&self) -> bool {
        let (w, h) = (self.w as usize, self.h as usize);
        if w < 64 || h < 64 {
            return false;
        }
        let seen = |x: usize, y: usize| self.bgra[(y * w + x) * 4 + 3] > 40;
        // How much of the ring this far inside the edge can be seen.
        let ring = |d: usize| {
            let all = 2 * (w - 2 * d) + 2 * (h - 2 * d);
            let n = (d..w - d).map(|x| seen(x, d) as usize + seen(x, h - 1 - d) as usize).sum::<usize>() + (d..h - d).map(|y| seen(d, y) as usize + seen(w - 1 - d, y) as usize).sum::<usize>();
            n * 100 / all
        };
        (0..4).any(|d| ring(d) > 90) && (6..10).all(|d| ring(d) == 0)
    }
}
impl std::fmt::Debug for Pixels {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}x{}", self.w, self.h)
    }
}

impl Pixels {
    pub fn rgba(&self) -> Vec<u8> {
        self.bgra.as_chunks::<4>().0.iter().flat_map(|p| [p[2], p[1], p[0], p[3]]).collect()
    }
    /// Shrink by averaging; used for colour extraction and blurring.
    pub fn shrink(&self, w: u32, h: u32) -> Pixels {
        let (w, h) = (w.clamp(1, self.w.max(1)), h.clamp(1, self.h.max(1)));
        let mut out = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            let (y0, y1) = (y * self.h / h, ((y + 1) * self.h / h).max(y * self.h / h + 1));
            for x in 0..w {
                let (x0, x1) = (x * self.w / w, ((x + 1) * self.w / w).max(x * self.w / w + 1));
                let mut s = [0u32; 4];
                for yy in y0..y1 {
                    for p in self.bgra[((yy * self.w + x0) * 4) as usize..((yy * self.w + x1) * 4) as usize].as_chunks::<4>().0 {
                        for i in 0..4 {
                            s[i] += p[i] as u32;
                        }
                    }
                }
                let n = (y1 - y0) * (x1 - x0);
                out.extend(s.map(|v| (v / n) as u8));
            }
        }
        Pixels { w, h, bgra: out }
    }
    /// The part in this box, as far as there is one.
    pub fn cut(&self, r: Rect) -> Pixels {
        let r = rancor_core::snap::whole(r, (self.w as f32, self.h as f32));
        let (x, y, w, h) = (r.x as usize, r.y as usize, r.w as usize, r.h as usize);
        let bgra = (y..y + h).flat_map(|row| &self.bgra[(row * self.w as usize + x) * 4..][..w * 4]).copied().collect();
        Pixels { w: w as u32, h: h as u32, bgra }
    }
    /// Twice as large, soft between the pixels.
    pub fn doubled(&self) -> Pixels {
        let (w, h) = (self.w as usize, self.h as usize);
        let from = self.bgra.as_chunks::<4>().0;
        // Halfway between a pixel and the next one, the last being its own neighbour.
        let mid = |a: [u8; 4], b: [u8; 4]| std::array::from_fn(|i| (a[i] as u16 + b[i] as u16).div_ceil(2) as u8);
        let wide: Vec<[u8; 4]> = from.chunks(w.max(1)).flat_map(|row| (0..w).flat_map(move |x| [row[x], mid(row[x], row[(x + 1).min(w - 1)])])).collect();
        let row = |y: usize| &wide[y * w * 2..][..w * 2];
        let mut out = Vec::with_capacity(self.bgra.len() * 4);
        for y in 0..h {
            out.extend_from_slice(row(y).as_flattened());
            out.extend(row(y).iter().zip(row((y + 1).min(h - 1))).flat_map(|(a, b)| mid(*a, *b)));
        }
        Pixels { w: self.w * 2, h: self.h * 2, bgra: out }
    }
    /// Cut off its corners.
    pub fn round(&mut self, q: f32) {
        let (w, h) = (self.w as usize, self.h as usize);
        let n = (q.ceil() as usize).min(w / 2).min(h / 2);
        for y in 0..n {
            for x in 0..n {
                // How much of the pixel is inside, by how far its middle is from the edge.
                let d = (q - x as f32 - 0.5).hypot(q - y as f32 - 0.5);
                let a = (q - d + 0.5).clamp(0.0, 1.0);
                for (cx, cy) in [(x, y), (w - 1 - x, y), (x, h - 1 - y), (w - 1 - x, h - 1 - y)] {
                    self.bgra[(cy * w + cx) * 4..][..4].iter_mut().for_each(|v| *v = (*v as f32 * a).round() as u8);
                }
            }
        }
    }
    /// Three box passes: close to a Gaussian and fast.
    pub fn blur(&mut self, radius: usize) {
        let (w, h) = (self.w as usize, self.h as usize);
        if w == 0 || h == 0 || radius == 0 {
            return;
        }
        let mut tmp = vec![0u8; self.bgra.len()];
        let pass = |src: &[u8], dst: &mut [u8], n: usize, lines: usize, step: usize, line: usize| {
            for l in 0..lines {
                let at = |i: isize| l * line + (i.clamp(0, n as isize - 1) as usize) * step;
                for c in 0..4 {
                    let r = radius as isize;
                    let mut sum: u32 = (-r..=r).map(|i| src[at(i) + c] as u32).sum();
                    for i in 0..n as isize {
                        dst[at(i) + c] = (sum / (2 * r as u32 + 1)) as u8;
                        sum = sum + src[at(i + r + 1) + c] as u32 - src[at(i - r) + c] as u32;
                    }
                }
            }
        };
        for _ in 0..3 {
            pass(&self.bgra, &mut tmp, w, h, 4, w * 4);
            pass(&tmp, &mut self.bgra, h, w, w * 4, 4);
        }
    }
}

pub(crate) fn wic() -> Result<IWICImagingFactory> {
    unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
}
fn copy_out(f: &IWICImagingFactory, src: &IWICBitmapSource, max: u32) -> Result<Pixels> {
    unsafe {
        let (mut w, mut h) = (0, 0);
        src.GetSize(&mut w, &mut h)?;
        if w == 0 || h == 0 {
            return Err(E_FAIL.into());
        }
        let mut src = src.clone();
        if max > 0 && w.max(h) > max {
            let k = max as f64 / w.max(h) as f64;
            (w, h) = (((w as f64 * k) as u32).max(1), ((h as f64 * k) as u32).max(1));
            let s = f.CreateBitmapScaler()?;
            s.Initialize(&src, w, h, WICBitmapInterpolationModeFant)?;
            src = s.cast()?;
        }
        let c = f.CreateFormatConverter()?;
        c.Initialize(&src, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
        let mut bgra = vec![0u8; w as usize * h as usize * 4];
        c.CopyPixels(std::ptr::null(), w * 4, &mut bgra)?;
        Ok(Pixels { w, h, bgra })
    }
}
/// Decode a picture file, scaled down so that its longer side is at most `max` (0: as it is).
pub fn load(path: &str, max: u32) -> Result<Pixels> {
    unsafe {
        let f = wic()?;
        let d = f.CreateDecoderFromFilename(&HSTRING::from(path), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)?;
        // Icon files hold several sizes; take the biggest.
        let mut best: Option<(u32, IWICBitmapFrameDecode)> = None;
        for i in 0..d.GetFrameCount()?.min(16) {
            let fr = d.GetFrame(i)?;
            let (mut w, mut h) = (0, 0);
            fr.GetSize(&mut w, &mut h)?;
            if best.as_ref().is_none_or(|b| w > b.0) {
                best = Some((w, fr));
            }
        }
        let (_, fr) = best.ok_or(Error::from(E_FAIL))?;
        Ok(turned(copy_out(&f, &fr.cast()?, max)?, orientation(&fr)))
    }
}
/// How the camera was held, as photos say it: 1 to 8.
fn orientation(fr: &IWICBitmapFrameDecode) -> u16 {
    unsafe {
        let Ok(q) = fr.GetMetadataQueryReader() else { return 1 };
        for name in [w!("/app1/ifd/{ushort=274}"), w!("/ifd/{ushort=274}")] {
            let mut v = windows::Win32::System::Com::StructuredStorage::PROPVARIANT::default();
            if q.GetMetadataByName(name, &mut v).is_ok() {
                return u16::try_from(&v).unwrap_or(1);
            }
        }
        1
    }
}
fn turned(p: Pixels, how: u16) -> Pixels {
    if !(2..=8).contains(&how) {
        return p;
    }
    let (w, h) = (p.w as usize, p.h as usize);
    let (nw, nh) = if how >= 5 { (h, w) } else { (w, h) };
    let from = p.bgra.as_chunks::<4>().0;
    let mut out = Vec::with_capacity(p.bgra.len());
    for y in 0..nh {
        for x in 0..nw {
            let (a, b) = match how {
                2 => (w - 1 - x, y),
                3 => (w - 1 - x, h - 1 - y),
                4 => (x, h - 1 - y),
                5 => (y, x),
                6 => (y, h - 1 - x),
                7 => (w - 1 - y, h - 1 - x),
                _ => (w - 1 - y, x),
            };
            out.extend_from_slice(&from[b * w + a]);
        }
    }
    Pixels { w: nw as u32, h: nh as u32, bgra: out }
}
/// How big a picture is, without taking it apart.
pub fn size(path: &str) -> Result<(u32, u32)> {
    unsafe {
        let d = wic()?.CreateDecoderFromFilename(&HSTRING::from(path), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)?;
        let fr = d.GetFrame(0)?;
        let (mut w, mut h) = (0, 0);
        fr.GetSize(&mut w, &mut h)?;
        Ok(if orientation(&fr) >= 5 { (h, w) } else { (w, h) })
    }
}
pub fn decode(bytes: &[u8], max: u32) -> Result<Pixels> {
    unsafe {
        let f = wic()?;
        let s = f.CreateStream()?;
        s.InitializeFromMemory(bytes)?;
        let d = f.CreateDecoderFromStream(&s, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?;
        copy_out(&f, &d.GetFrame(0)?.cast()?, max)
    }
}
pub fn save_png(path: &std::path::Path, p: &Pixels) -> Result<()> {
    write(path, p, GUID_ContainerFormatPng, GUID_WICPixelFormat32bppBGRA)
}
/// The kinds of files `save` knows.
pub fn savable(ext: &str) -> bool {
    matches!(ext.to_ascii_lowercase().as_str(), "png" | "jpg" | "jpeg" | "bmp")
}
/// As its name says what it is.
pub fn save(path: &std::path::Path, p: &Pixels) -> Result<()> {
    match path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase().as_str() {
        "png" => save_png(path, p),
        e @ ("jpg" | "jpeg" | "bmp") => {
            // These know nothing of transparency: it becomes white paper.
            let mut p = p.clone();
            for q in p.bgra.as_chunks_mut::<4>().0 {
                let rest = 255 - q[3];
                *q = [q[0].saturating_add(rest), q[1].saturating_add(rest), q[2].saturating_add(rest), 255];
            }
            write(path, &p, if e == "bmp" { GUID_ContainerFormatBmp } else { GUID_ContainerFormatJpeg }, GUID_WICPixelFormat24bppBGR)
        }
        _ => Err(E_INVALIDARG.into()),
    }
}
fn write(path: &std::path::Path, p: &Pixels, container: GUID, format: GUID) -> Result<()> {
    unsafe {
        let f = wic()?;
        let bmp = f.CreateBitmapFromMemory(p.w, p.h, &GUID_WICPixelFormat32bppPBGRA, p.w * 4, &p.bgra)?;
        let c = f.CreateFormatConverter()?;
        c.Initialize(&bmp, &format, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
        let s = f.CreateStream()?;
        s.InitializeFromFilename(&HSTRING::from(path.as_os_str()), GENERIC_WRITE.0)?;
        let e = f.CreateEncoder(&container, std::ptr::null())?;
        e.Initialize(&s, WICBitmapEncoderNoCache)?;
        let (mut fr, mut how) = (None, None);
        e.CreateNewFrame(&mut fr, &mut how)?;
        let fr = fr.ok_or(Error::from(E_FAIL))?;
        if let Some(how) = how.as_ref().filter(|_| container == GUID_ContainerFormatJpeg) {
            let name = StructuredStorage::PROPBAG2 { pstrName: PWSTR(w!("ImageQuality").as_ptr() as _), ..Default::default() };
            how.Write(1, &name, &windows::Win32::System::Variant::VARIANT::from(0.93f32))?;
        }
        fr.Initialize(how.as_ref())?;
        fr.SetSize(p.w, p.h)?;
        let mut fmt = format;
        fr.SetPixelFormat(&mut fmt)?;
        fr.WriteSource(&c, std::ptr::null())?;
        fr.Commit()?;
        e.Commit()
    }
}

/// Pixels of a GDI bitmap. Frees nothing.
pub fn from_hbitmap(b: HBITMAP) -> Option<Pixels> {
    unsafe {
        let mut m = BITMAP::default();
        if GetObjectW(b.into(), size_of::<BITMAP>() as i32, Some(&mut m as *mut _ as _)) == 0 || m.bmWidth <= 0 || m.bmHeight == 0 {
            return None;
        }
        let (w, h) = (m.bmWidth, m.bmHeight.abs());
        let mut bi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() },
            ..Default::default()
        };
        let mut bgra = vec![0u8; w as usize * h as usize * 4];
        let dc = GetDC(None);
        let n = GetDIBits(dc, b, 0, h as u32, Some(bgra.as_mut_ptr() as _), &mut bi, DIB_RGB_COLORS);
        ReleaseDC(None, dc);
        (n != 0).then_some(Pixels { w: w as u32, h: h as u32, bgra })
    }
}
fn premultiply(p: &mut Pixels) {
    for q in p.bgra.as_chunks_mut::<4>().0 {
        let a = q[3] as u32;
        for c in &mut q[..3] {
            *c = (*c as u32 * a / 255) as u8;
        }
    }
}
pub fn from_hicon(icon: HICON) -> Option<Pixels> {
    unsafe {
        let mut i = ICONINFO::default();
        GetIconInfo(icon, &mut i).ok()?;
        let color = (!i.hbmColor.is_invalid()).then(|| from_hbitmap(i.hbmColor)).flatten();
        let mask = from_hbitmap(i.hbmMask);
        let _ = DeleteObject(i.hbmColor.into());
        let _ = DeleteObject(i.hbmMask.into());
        let mut p = color?;
        if p.bgra.as_chunks::<4>().0.iter().all(|q| q[3] == 0) {
            // An old icon without alpha: the mask says what is transparent.
            let m = mask?;
            for (q, m) in p.bgra.as_chunks_mut::<4>().0.iter_mut().zip(m.bgra.as_chunks::<4>().0) {
                q[3] = if m[0] == 0 { 255 } else { 0 };
            }
        }
        premultiply(&mut p);
        Some(p)
    }
}
/// Trim transparent margins, so icons from different sources end up the same size.
pub fn trim(p: Pixels) -> Pixels {
    let (w, h) = (p.w as usize, p.h as usize);
    let on = |x: usize, y: usize| p.bgra[(y * w + x) * 4 + 3] > 12;
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
    for y in 0..h {
        for x in 0..w {
            if on(x, y) {
                (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x + 1), y1.max(y + 1));
            }
        }
    }
    if x1 <= x0 {
        return p;
    }
    // Keep it square and centred.
    let s = (x1 - x0).max(y1 - y0);
    if s * 100 >= w.max(h) * 92 {
        return p;
    }
    let (cx, cy) = (x0 + x1, y0 + y1);
    let mut out = vec![0u8; s * s * 4];
    for y in 0..s {
        for x in 0..s {
            let (sx, sy) = ((cx + 2 * x) as isize - s as isize, (cy + 2 * y) as isize - s as isize);
            let (sx, sy) = (sx / 2, sy / 2);
            if sx >= 0 && sy >= 0 && (sx as usize) < w && (sy as usize) < h {
                let i = (sy as usize * w + sx as usize) * 4;
                out[(y * s + x) * 4..][..4].copy_from_slice(&p.bgra[i..i + 4]);
            }
        }
    }
    Pixels { w: s as u32, h: s as u32, bgra: out }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_frame_around_a_small_icon_is_noticed() {
        let make = |f: fn(u32, u32) -> bool| Pixels { w: 100, h: 100, bgra: (0..10000).flat_map(|i| [0, 0, 0, if f(i % 100, i / 100) { 255 } else { 0 }]).collect() };
        assert!(make(|x, y| {
            let e = x.min(y).min(99 - x).min(99 - y);
            !(2..=30).contains(&e)
        })
        .framed());
        assert!(!make(|_, _| true).framed() && !make(|x, y| x.min(y).min(99 - x).min(99 - y) > 30).framed());
    }
    #[test]
    fn trimming_keeps_the_drawing() {
        let mut p = Pixels { w: 32, h: 32, bgra: vec![0; 32 * 32 * 4] };
        for y in 12..20 {
            for x in 8..24 {
                p.bgra[(y * 32 + x) * 4 + 3] = 255;
            }
        }
        let t = trim(p);
        assert_eq!((t.w, t.h), (16, 16));
        assert_eq!(t.bgra.as_chunks::<4>().0.iter().filter(|q| q[3] == 255).count(), 8 * 16);
    }
    #[test]
    fn a_part_and_its_corners() {
        let p = Pixels { w: 20, h: 10, bgra: (0..200u8).flat_map(|i| [i, i, i, 255]).collect() };
        let mut c = p.cut(Rect { x: 15.0, y: 8.0, w: 50.0, h: 50.0 });
        assert_eq!((c.w, c.h, c.bgra[0], c.bgra[c.bgra.len() - 4]), (5, 2, 175, 199));
        c.round(1.0);
        assert!(c.bgra[3] < 255 && c.bgra[3] > 128 && c.bgra[7] == 255);
        let d = p.doubled();
        assert_eq!((d.w, d.h, d.bgra.len()), (40, 20, 3200));
        assert_eq!((d.bgra[0], d.bgra[4], d.bgra[8], d.bgra[80 * 4]), (0, 1, 1, 20));
    }
    #[test]
    fn every_kind_can_be_read_again() {
        unsafe { _ = CoInitializeEx(None, COINIT_MULTITHREADED) };
        let p = Pixels { w: 32, h: 16, bgra: (0..512).flat_map(|i| if i % 32 < 16 { [200, 100, 50, 255] } else { [0; 4] }).collect() };
        for ext in ["png", "jpg", "bmp"] {
            let path = std::env::temp_dir().join(format!("rancor-test-{}.{ext}", std::process::id()));
            save(&path, &p).unwrap();
            let q = load(&path.to_string_lossy(), 0).unwrap();
            std::fs::remove_file(&path).unwrap();
            assert_eq!((q.w, q.h), (32, 16));
            // A solid pixel, and one that was transparent.
            assert!(q.bgra[..3].iter().zip([200, 100, 50]).all(|(a, b)| a.abs_diff(b) < 6), "{ext}");
            assert_eq!(q.bgra[31 * 4 + 3], if ext == "png" { 0 } else { 255 }, "{ext}");
        }
        assert!(savable("JPG") && !savable("webp"));
    }
    #[test]
    fn blur_keeps_brightness() {
        let mut p = Pixels { w: 40, h: 20, bgra: vec![100; 40 * 20 * 4] };
        p.blur(6);
        assert!(p.bgra.iter().all(|v| *v == 100));
        assert_eq!(p.shrink(4, 4).bgra, vec![100; 64]);
    }
}
