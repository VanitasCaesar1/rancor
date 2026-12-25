//! Pages of PDF files, drawn by Windows itself.
use crate::image::Pixels;
use crate::util::thread;
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};
use windows::core::*;
use windows::Data::Pdf::*;
use windows::Storage::StorageFile;
use windows::Storage::Streams::*;
use windows::Win32::Foundation::{E_FAIL, HMODULE};
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_WARP;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::System::WinRT::Pdf::*;

/// Width and height of a page, in units of the interface.
pub type Size = (f32, f32);
pub enum Said {
    /// It is open, and this is how big its pages are.
    Pages(Vec<Size>),
    Page(usize, Pixels),
    /// Damaged, or locked with a password.
    Closed,
}

/// An open document. Pages are drawn on a thread of their own, the last one asked for first.
pub struct Pdf {
    ask: Sender<()>,
    want: Arc<Mutex<Vec<(usize, u32)>>>,
}
impl Pdf {
    pub fn open(path: &str, say: impl Fn(Said) + Send + 'static) -> Pdf {
        let (ask, asked) = channel();
        let want = Arc::new(Mutex::new(Vec::<(usize, u32)>::new()));
        let mine = want.clone();
        let path = HSTRING::from(path);
        thread("pdf", move || {
            let open = || -> Result<(PdfDocument, Vec<Size>)> {
                // A copy in memory, or nobody could save or delete the file while it is looked at.
                let small = std::fs::metadata(path.to_os_string()).is_ok_and(|m| m.len() < 256 << 20);
                let d = if small {
                    let s = InMemoryRandomAccessStream::new()?;
                    let w = DataWriter::CreateDataWriter(&s.GetOutputStreamAt(0)?)?;
                    w.WriteBytes(&std::fs::read(path.to_os_string()).map_err(|_| Error::from(E_FAIL))?)?;
                    w.StoreAsync()?.join()?;
                    w.DetachStream()?;
                    PdfDocument::LoadFromStreamAsync(&s)?.join()?
                } else {
                    PdfDocument::LoadFromFileAsync(&StorageFile::GetFileFromPathAsync(&path)?.join()?)?.join()?
                };
                let size = |i| -> Result<Size> {
                    let s = d.GetPage(i)?.Size()?;
                    Ok((s.Width, s.Height))
                };
                let v = (0..d.PageCount()?).map(size).collect::<Result<Vec<_>>>()?;
                Ok((d, v))
            };
            let (Ok((d, sizes)), Ok(easel)) = (open(), Easel::new()) else { return say(Said::Closed) };
            say(Said::Pages(sizes));
            while asked.recv().is_ok() {
                // What was asked for last is what is being looked at.
                let next = mine.lock().unwrap().pop();
                if let Some((i, w)) = next {
                    if let Ok(p) = easel.draw(&d, i as u32, w) {
                        say(Said::Page(i, p));
                    }
                }
            }
        });
        Pdf { ask, want }
    }
    /// Draw a page `w` pixels wide.
    pub fn page(&self, i: usize, w: u32) {
        self.want.lock().unwrap().push((i, w));
        let _ = self.ask.send(());
    }
    /// Nobody waits any more for what has not been drawn yet.
    pub fn forget(&self) {
        self.want.lock().unwrap().clear();
    }
}
/// Pages are drawn by the processor, into memory. Left to itself Windows wakes the graphics card
/// for this, whose driver takes some 200 MB and stays for as long as the program does.
struct Easel {
    dc: ID2D1DeviceContext,
    pages: IPdfRendererNative,
}
impl Easel {
    fn new() -> Result<Easel> {
        unsafe {
            let mut d = None;
            D3D11CreateDevice(None, D3D_DRIVER_TYPE_WARP, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut d), None, None)?;
            let d: IDXGIDevice = d.ok_or(E_FAIL)?.cast()?;
            let f: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_MULTI_THREADED, None)?;
            let dc = f.CreateDevice(&d)?.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            Ok(Easel { dc, pages: PdfCreateRenderer(&d)? })
        }
    }
    fn draw(&self, d: &PdfDocument, i: u32, w: u32) -> Result<Pixels> {
        let page = d.GetPage(i)?;
        page.PreparePageAsync()?.join()?;
        let s = page.Size()?;
        let h = ((w as f32 * s.Height / s.Width).round() as u32).clamp(1, 16_000);
        unsafe {
            let format = D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED };
            let mut o = D2D1_BITMAP_PROPERTIES1 { pixelFormat: format, dpiX: 96.0, dpiY: 96.0, bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET, ..Default::default() };
            let size = D2D_SIZE_U { width: w, height: h };
            let target = self.dc.CreateBitmap(size, None, 0, &o)?;
            o.bitmapOptions = D2D1_BITMAP_OPTIONS_CPU_READ | D2D1_BITMAP_OPTIONS_CANNOT_DRAW;
            let read = self.dc.CreateBitmap(size, None, 0, &o)?;
            let white = D2D_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 1.0 };
            let how = PDF_RENDER_PARAMS { DestinationWidth: w, DestinationHeight: h, BackgroundColor: white, IgnoreHighContrast: true, ..Default::default() };
            self.dc.SetTarget(&target);
            self.dc.BeginDraw();
            self.dc.Clear(Some(&D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 1.0 }));
            let r = self.pages.RenderPageToDeviceContext(&page, &self.dc, Some(&how));
            let e = self.dc.EndDraw(None, None);
            self.dc.SetTarget(None);
            r.and(e)?;
            read.CopyFromBitmap(None, &target, None)?;
            let m = read.Map(D2D1_MAP_OPTIONS_READ)?;
            let mut bgra = Vec::with_capacity((w * h * 4) as usize);
            for y in 0..h as usize {
                bgra.extend_from_slice(std::slice::from_raw_parts(m.bits.add(y * m.pitch as usize), w as usize * 4));
            }
            read.Unmap()?;
            bgra.as_chunks_mut::<4>().0.iter_mut().for_each(|q| q[3] = 255);
            Ok(Pixels { w, h, bgra })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    /// One page of 200 by 100 points with a black square in its lower left corner.
    fn small() -> Vec<u8> {
        let parts = [
            "<</Type/Catalog/Pages 2 0 R>>".to_string(),
            "<</Type/Pages/Kids[3 0 R]/Count 1>>".into(),
            "<</Type/Page/Parent 2 0 R/MediaBox[0 0 200 100]/Contents 4 0 R/Resources<<>>>>".into(),
            "<</Length 14>>stream\n0 0 50 50 re f\nendstream".into(),
        ];
        let mut s = "%PDF-1.4\n".to_string();
        let mut at = vec![];
        for (i, p) in parts.iter().enumerate() {
            at.push(s.len());
            s += &format!("{} 0 obj{p}endobj\n", i + 1);
        }
        let x = s.len();
        s += "xref\n0 5\n0000000000 65535 f \n";
        at.iter().for_each(|a| s += &format!("{a:010} 00000 n \n"));
        s += &format!("trailer<</Size 5/Root 1 0 R>>\nstartxref\n{x}\n%%EOF");
        s.into_bytes()
    }
    #[test]
    fn a_page_is_drawn() {
        let f = std::env::temp_dir().join(format!("rancor-{}.pdf", std::process::id()));
        std::fs::write(&f, small()).unwrap();
        let (tx, rx) = channel();
        let d = Pdf::open(&f.to_string_lossy(), move |s| {
            let _ = tx.send(s);
        });
        let next = || rx.recv_timeout(Duration::from_secs(20)).unwrap();
        let Said::Pages(v) = next() else { panic!() };
        assert_eq!(v.len(), 1);
        assert!((v[0].0 / v[0].1 - 2.0).abs() < 0.01);
        d.page(0, 400);
        let Said::Page(0, p) = next() else { panic!() };
        assert_eq!((p.w, p.h), (400, 200));
        let at = |x: usize, y: usize| p.bgra[(y * 400 + x) * 4];
        assert!(at(20, 180) < 10 && at(300, 20) > 245);
        // It can be written to while it is open.
        std::fs::write(&f, "no document").unwrap();
        let (tx, rx) = channel();
        let _d = Pdf::open(&f.to_string_lossy(), move |s| {
            let _ = tx.send(s);
        });
        assert!(matches!(rx.recv_timeout(Duration::from_secs(20)).unwrap(), Said::Closed));
        std::fs::remove_file(&f).unwrap();
    }
}
