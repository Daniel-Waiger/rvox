//! MP4 (H.264) movie writer using the encoder built into Windows
//! (Media Foundation). No third-party codec is shipped with RVox.

use rvox_core::{Error, Frame, Result};
use std::path::{Path, PathBuf};

/// Result of a finished MP4 file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mp4Info {
    pub frames: u32,
    pub bytes: u64,
}

/// Largest frame the Windows H.264 encoder accepts (level 5.1).
pub const MP4_MAX_WIDTH: u32 = 4096;
pub const MP4_MAX_HEIGHT: u32 = 2304;

/// Target bitrate in bits per second for a frame size, rate and quality 1..=100.
pub fn mp4_bitrate(width: u32, height: u32, fps: f32, quality: u8) -> u32 {
    // About 0.2 bits per pixel at quality 90; renders are mostly smooth or dark.
    let q = quality.clamp(1, 100) as f64 / 90.0;
    let bits = width as f64 * height as f64 * fps.clamp(1.0, 240.0) as f64 * 0.2 * q * q;
    bits.clamp(500_000.0, 120_000_000.0) as u32
}

/// Convert 8-bit sRGB RGBA (row 0 on top) to NV12 (`w * h` luma bytes, then
/// `w * h / 2` interleaved U,V bytes), limited range. `w` and `h` must be even
/// and are the top-left part of a frame that is `src_w` pixels wide.
pub(crate) fn rgba_to_nv12(rgba: &[u8], src_w: usize, w: usize, h: usize, bt709: bool, out: &mut [u8]) {
    // Fixed-point coefficients (x256) for limited-range Y'CbCr.
    // The chroma rows each sum to zero, so every neutral grey gets U = V = 128.
    let (yr, yg, yb, ur, ug, ub, vr, vg, vb) =
        if bt709 { (47, 157, 16, -26, -86, 112, 112, -102, -10) } else { (66, 129, 25, -38, -74, 112, 112, -94, -18) };
    let (luma, chroma) = out.split_at_mut(w * h);
    for y in 0..h {
        let row = &rgba[y * src_w * 4..(y * src_w + w) * 4];
        for (o, p) in luma[y * w..(y + 1) * w].iter_mut().zip(row.as_chunks::<4>().0) {
            let (r, g, b) = (p[0] as i32, p[1] as i32, p[2] as i32);
            *o = (16 + ((yr * r + yg * g + yb * b + 128) >> 8)).clamp(0, 255) as u8;
        }
    }
    for cy in 0..h / 2 {
        let r0 = &rgba[(2 * cy) * src_w * 4..];
        let r1 = &rgba[(2 * cy + 1) * src_w * 4..];
        let crow = &mut chroma[cy * w..(cy + 1) * w];
        for cx in 0..w / 2 {
            let i = cx * 8;
            let sum = |c: usize| (r0[i + c] as i32 + r0[i + 4 + c] as i32 + r1[i + c] as i32 + r1[i + 4 + c] as i32 + 2) >> 2;
            let (r, g, b) = (sum(0), sum(1), sum(2));
            crow[2 * cx] = (128 + ((ur * r + ug * g + ub * b + 128) >> 8)).clamp(0, 255) as u8;
            crow[2 * cx + 1] = (128 + ((vr * r + vg * g + vb * b + 128) >> 8)).clamp(0, 255) as u8;
        }
    }
}

fn check_size(width: u32, height: u32) -> Result<(u32, u32)> {
    let (w, h) = (width & !1, height & !1);
    if w < 16 || h < 16 {
        return Err(Error::invalid(format!("MP4 frames must be at least 16x16 pixels, got {width}x{height}")));
    }
    if w > MP4_MAX_WIDTH || h > MP4_MAX_HEIGHT {
        return Err(Error::unsupported(format!(
            "MP4 (H.264) movies are limited to {MP4_MAX_WIDTH}x{MP4_MAX_HEIGHT} pixels, got {width}x{height}; \
             choose a smaller size or export an image sequence"
        )));
    }
    Ok((w, h))
}

/// Writes an `.mp4` file with one H.264 video stream (no audio).
///
/// Odd frame sizes are cropped to even (last column/row dropped). Every
/// frame must have the size given to [`Mp4Writer::create`].
pub struct Mp4Writer {
    path: PathBuf,
    width: u32,
    height: u32,
    frames: u32,
    nv12: Vec<u8>,
    #[cfg(windows)]
    inner: Option<mf::Sink>,
}

impl Mp4Writer {
    /// True when this build can write MP4 files (Windows only).
    pub fn supported() -> bool {
        cfg!(windows)
    }

    /// Create the file and start the encoder. `quality` is 1..=100.
    pub fn create(path: &Path, width: u32, height: u32, fps: f32, quality: u8) -> Result<Self> {
        let (w, h) = check_size(width, height)?;
        if !(fps.is_finite() && fps > 0.0) {
            return Err(Error::invalid(format!("invalid frame rate {fps}")));
        }
        if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
            std::fs::create_dir_all(dir).map_err(|e| Error::io(dir, e))?;
        }
        #[cfg(windows)]
        {
            let inner = mf::Sink::create(path, w, h, fps, mp4_bitrate(w, h, fps, quality))?;
            Ok(Self { path: path.to_path_buf(), width, height, frames: 0, nv12: vec![0; (w * h * 3 / 2) as usize], inner: Some(inner) })
        }
        #[cfg(not(windows))]
        {
            let _ = (w, h, quality);
            Err(Error::unsupported("MP4 export needs the Windows video encoder; export an AVI or an image sequence instead"))
        }
    }

    /// Append one frame.
    pub fn write_frame(&mut self, frame: &Frame) -> Result<()> {
        if frame.rgba.len() != frame.width as usize * frame.height as usize * 4 {
            return Err(Error::invalid("frame buffer does not match its size"));
        }
        if (frame.width, frame.height) != (self.width, self.height) {
            return Err(Error::invalid(format!(
                "frame is {}x{} but the movie is {}x{}",
                frame.width, frame.height, self.width, self.height
            )));
        }
        #[cfg(windows)]
        {
            let (w, h) = ((self.width & !1) as usize, (self.height & !1) as usize);
            let sink = self.inner.as_mut().ok_or_else(|| Error::other("MP4 writer already finished"))?;
            rgba_to_nv12(&frame.rgba, self.width as usize, w, h, sink.bt709, &mut self.nv12);
            sink.write(&self.nv12, self.frames)?;
            self.frames += 1;
            Ok(())
        }
        #[cfg(not(windows))]
        Err(Error::unsupported("MP4 export is only available on Windows"))
    }

    /// Finish the file and return its frame count and size.
    pub fn finish(mut self) -> Result<Mp4Info> {
        #[cfg(windows)]
        if let Some(sink) = self.inner.take() {
            sink.finish()?;
        }
        let bytes = std::fs::metadata(&self.path).map_err(|e| Error::io(&self.path, e))?.len();
        Ok(Mp4Info { frames: self.frames, bytes })
    }
}

impl Drop for Mp4Writer {
    fn drop(&mut self) {
        #[cfg(windows)]
        if let Some(sink) = self.inner.take() {
            let _ = sink.finish();
        }
    }
}

#[cfg(windows)]
pub(crate) mod mf {
    use rvox_core::{Error, Result};
    use std::path::Path;
    use windows::Win32::Media::MediaFoundation::*;
    use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
    use windows::core::{GUID, HSTRING};

    fn mf_err(what: &str, e: windows::core::Error) -> Error {
        Error::other(format!(
            "{what} failed: {} (0x{:08X}). MP4 export uses the Windows video encoder; if it is missing on this \
             machine, export an AVI or an image sequence instead.",
            e.message(),
            e.code().0 as u32
        ))
    }

    /// Balances `MFStartup` / `MFShutdown`.
    pub(crate) struct Session;

    impl Session {
        pub fn start() -> Result<Self> {
            // SAFETY: plain COM / Media Foundation initialisation calls. A
            // thread that is already initialised in another apartment mode
            // returns an error we can ignore: Media Foundation works in both.
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                MFStartup(MF_VERSION, MFSTARTUP_FULL).map_err(|e| mf_err("starting Media Foundation", e))?;
            }
            Ok(Session)
        }
    }

    impl Drop for Session {
        fn drop(&mut self) {
            // SAFETY: paired with the successful MFStartup in `start`.
            unsafe {
                let _ = MFShutdown();
            }
        }
    }

    pub(crate) fn pack(hi: u32, lo: u32) -> u64 {
        ((hi as u64) << 32) | lo as u64
    }

    /// A video media type with the fields shared by input and output.
    pub(crate) unsafe fn video_type(subtype: &GUID, w: u32, h: u32, rate: (u32, u32), bt709: bool) -> windows::core::Result<IMFMediaType> {
        unsafe {
            let t = MFCreateMediaType()?;
            t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            t.SetGUID(&MF_MT_SUBTYPE, subtype)?;
            t.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
            t.SetUINT64(&MF_MT_FRAME_SIZE, pack(w, h))?;
            t.SetUINT64(&MF_MT_FRAME_RATE, pack(rate.0, rate.1))?;
            t.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pack(1, 1))?;
            t.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0 as u32)?;
            let matrix = if bt709 { MFVideoTransferMatrix_BT709 } else { MFVideoTransferMatrix_BT601 };
            t.SetUINT32(&MF_MT_YUV_MATRIX, matrix.0 as u32)?;
            Ok(t)
        }
    }

    pub(crate) struct Sink {
        writer: IMFSinkWriter,
        stream: u32,
        w: u32,
        h: u32,
        /// Frame duration in 100 ns units.
        frame_100ns: f64,
        pub bt709: bool,
        // Dropped last, after the writer.
        _session: Session,
    }

    impl Sink {
        pub fn create(path: &Path, w: u32, h: u32, fps: f32, bitrate: u32) -> Result<Self> {
            let session = Session::start()?;
            let bt709 = w >= 1280 || h >= 720;
            let rate = ((fps as f64 * 1000.0).round().max(1.0) as u32, 1000u32);
            // SAFETY: Media Foundation calls with valid, live COM objects; all
            // pointers passed are to locals that outlive the calls.
            let (writer, stream) = unsafe {
                let url = HSTRING::from(path.as_os_str());
                let writer =
                    MFCreateSinkWriterFromURL(&url, None, None).map_err(|e| mf_err("creating the MP4 file", e))?;
                let out = video_type(&MFVideoFormat_H264, w, h, rate, bt709).map_err(|e| mf_err("describing the MP4 video", e))?;
                out.SetUINT32(&MF_MT_AVG_BITRATE, bitrate).map_err(|e| mf_err("setting the bitrate", e))?;
                let stream = writer.AddStream(&out).map_err(|e| mf_err("adding the H.264 video stream", e))?;
                let input = video_type(&MFVideoFormat_NV12, w, h, rate, bt709).map_err(|e| mf_err("describing the frames", e))?;
                writer.SetInputMediaType(stream, &input, None).map_err(|e| mf_err("starting the H.264 encoder", e))?;
                writer.BeginWriting().map_err(|e| mf_err("starting the H.264 encoder", e))?;
                (writer, stream)
            };
            Ok(Self { writer, stream, w, h, frame_100ns: 10_000_000.0 / fps as f64, bt709, _session: session })
        }

        pub fn write(&mut self, nv12: &[u8], index: u32) -> Result<()> {
            let len = (self.w * self.h * 3 / 2) as usize;
            if nv12.len() != len {
                return Err(Error::other("internal error: NV12 buffer size mismatch"));
            }
            // SAFETY: `ptr` is the locked buffer of at least `len` bytes (we
            // created it with that capacity) and is unlocked before use.
            unsafe {
                let buf = MFCreateMemoryBuffer(len as u32).map_err(|e| mf_err("allocating a video frame", e))?;
                let mut ptr = std::ptr::null_mut();
                buf.Lock(&mut ptr, None, None).map_err(|e| mf_err("locking a video frame", e))?;
                std::ptr::copy_nonoverlapping(nv12.as_ptr(), ptr, len);
                buf.Unlock().map_err(|e| mf_err("unlocking a video frame", e))?;
                buf.SetCurrentLength(len as u32).map_err(|e| mf_err("sizing a video frame", e))?;
                let sample = MFCreateSample().map_err(|e| mf_err("creating a video sample", e))?;
                sample.AddBuffer(&buf).map_err(|e| mf_err("filling a video sample", e))?;
                let t0 = (index as f64 * self.frame_100ns).round() as i64;
                let t1 = ((index as f64 + 1.0) * self.frame_100ns).round() as i64;
                sample.SetSampleTime(t0).map_err(|e| mf_err("timing a video sample", e))?;
                sample.SetSampleDuration(t1 - t0).map_err(|e| mf_err("timing a video sample", e))?;
                self.writer.WriteSample(self.stream, &sample).map_err(|e| mf_err("encoding a video frame", e))?;
            }
            Ok(())
        }

        pub fn finish(self) -> Result<()> {
            // SAFETY: finalising a live sink writer.
            unsafe { self.writer.Finalize().map_err(|e| mf_err("finishing the MP4 file", e)) }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Top half white, bottom half pure red, with a black column that moves.
    fn test_frame(w: u32, h: u32, i: u32) -> Frame {
        let mut f = Frame::filled(w, h, [255, 255, 255, 255]);
        for y in 0..h {
            for x in 0..w {
                if y >= h / 2 {
                    f.set_pixel(x, y, [255, 0, 0, 255]);
                }
                if x / 16 == i % (w / 16) {
                    f.set_pixel(x, y, [0, 0, 0, 255]);
                }
            }
        }
        f
    }

    #[test]
    fn nv12_conversion_values() {
        // 2x2 white, 2x2 red side by side (4x2 frame).
        let mut rgba = Vec::new();
        for _ in 0..2 {
            rgba.extend_from_slice(&[255, 255, 255, 255, 255, 255, 255, 255, 255, 0, 0, 255, 255, 0, 0, 255]);
        }
        let mut out = vec![0u8; 4 * 2 * 3 / 2];
        rgba_to_nv12(&rgba, 4, 4, 2, false, &mut out);
        assert!((out[0] as i32 - 235).abs() <= 1, "white luma {}", out[0]);
        assert!((out[2] as i32 - 81).abs() <= 2, "red luma (BT.601) {}", out[2]);
        // Chroma: white is neutral, red has high V.
        assert!((out[8] as i32 - 128).abs() <= 1 && (out[9] as i32 - 128).abs() <= 1);
        assert!((out[10] as i32 - 90).abs() <= 2 && (out[11] as i32 - 240).abs() <= 2, "{:?}", &out[8..]);
        // Cropping an odd-width source reads only the left part of each row.
        let mut odd = vec![0u8; 2 * 2 * 3 / 2];
        let src: Vec<u8> = (0..2).flat_map(|_| [255u8, 255, 255, 255, 255, 255, 255, 255, 0, 0, 0, 255]).collect();
        rgba_to_nv12(&src, 3, 2, 2, true, &mut odd);
        assert!(odd[..4].iter().all(|&y| (y as i32 - 235).abs() <= 1));
    }

    #[test]
    fn greys_stay_neutral_in_both_matrices() {
        for bt709 in [false, true] {
            for v in 0..=255u8 {
                let rgba: Vec<u8> = (0..4).flat_map(|_| [v, v, v, 255]).collect();
                let mut out = vec![0u8; 2 * 2 * 3 / 2];
                rgba_to_nv12(&rgba, 2, 2, 2, bt709, &mut out);
                assert_eq!((out[4], out[5]), (128, 128), "grey {v}, bt709 {bt709}");
                let want = 16.0 + v as f32 * 219.0 / 255.0;
                assert!((out[0] as f32 - want).abs() <= 1.5, "luma of grey {v}: {} vs {want}", out[0]);
            }
        }
    }

    #[test]
    fn bitrate_and_size_rules() {
        assert!(mp4_bitrate(1920, 1080, 30.0, 90) > 8_000_000);
        assert!(mp4_bitrate(1920, 1080, 30.0, 50) < mp4_bitrate(1920, 1080, 30.0, 90));
        assert_eq!(mp4_bitrate(16, 16, 1.0, 1), 500_000);
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("x.mp4");
        assert!(Mp4Writer::create(&p, 8, 8, 30.0, 90).is_err());
        assert!(Mp4Writer::create(&p, 8000, 8000, 30.0, 90).is_err());
        assert!(Mp4Writer::create(&p, 320, 240, f32::NAN, 90).is_err());
    }

    #[cfg(windows)]
    #[test]
    fn mp4_round_trips_through_the_windows_decoder() {
        use windows::Win32::Media::MediaFoundation::*;
        use windows::core::HSTRING;

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sub dir").join("clip.mp4");
        let (w, h, n) = (321u32, 241u32, 24u32); // odd size: cropped to 320x240
        let mut mw = match Mp4Writer::create(&path, w, h, 24.0, 90) {
            Ok(m) => m,
            Err(e) => {
                eprintln!("skipping: no usable H.264 encoder on this machine: {e}");
                return;
            }
        };
        assert!(mw.write_frame(&Frame::filled(64, 64, [0, 0, 0, 255])).is_err(), "wrong size is rejected");
        for i in 0..n {
            mw.write_frame(&test_frame(w, h, i)).unwrap();
        }
        let info = mw.finish().unwrap();
        assert_eq!(info.frames, n);
        assert!(info.bytes > 2_000, "file is only {} bytes", info.bytes);
        let head = std::fs::read(&path).unwrap();
        assert_eq!(&head[4..8], b"ftyp", "MP4 files start with an ftyp box");

        // Decode it back with Media Foundation and inspect the pixels.
        let _s = mf::Session::start().unwrap();
        // SAFETY: Media Foundation calls on live objects; locked buffer is
        // only read within its reported length.
        unsafe {
            let reader = MFCreateSourceReaderFromURL(&HSTRING::from(path.as_os_str()), None).unwrap();
            let stream = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
            let t = MFCreateMediaType().unwrap();
            t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video).unwrap();
            t.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_NV12).unwrap();
            reader.SetCurrentMediaType(stream, None, &t).unwrap();
            let cur = reader.GetCurrentMediaType(stream).unwrap();
            let size = cur.GetUINT64(&MF_MT_FRAME_SIZE).unwrap();
            let (dw, dh) = ((size >> 32) as usize, (size & 0xffff_ffff) as usize);
            assert_eq!((dw, dh), (320, 240), "decoded size");
            let stride = cur.GetUINT32(&MF_MT_DEFAULT_STRIDE).map(|s| s as i32 as usize).unwrap_or(dw);
            let mut decoded = 0u32;
            let mut last_time = -1i64;
            loop {
                let (mut flags, mut time, mut sample) = (0u32, 0i64, None);
                reader.ReadSample(stream, 0, None, Some(&mut flags), Some(&mut time), Some(&mut sample)).unwrap();
                if let Some(s) = sample {
                    assert!(time > last_time, "timestamps increase");
                    last_time = time;
                    let buf = s.ConvertToContiguousBuffer().unwrap();
                    let (mut ptr, mut len) = (std::ptr::null_mut(), 0u32);
                    buf.Lock(&mut ptr, None, Some(&mut len)).unwrap();
                    let data = std::slice::from_raw_parts(ptr, len as usize);
                    let luma = |x: usize, y: usize| data[y * stride + x] as i32;
                    // Black bar position of this frame, then a clean column next to it.
                    let bar = (decoded % (320 / 16)) as usize * 16 + 8;
                    let clean = (bar + 40) % 320;
                    assert!(luma(clean, 20) > 200, "top is white (frame {decoded}): {}", luma(clean, 20));
                    assert!((luma(clean, 220) - 81).abs() < 30, "bottom is red (frame {decoded}): {}", luma(clean, 220));
                    assert!(luma(bar, 20) < 60, "black bar where expected (frame {decoded}): {}", luma(bar, 20));
                    if data.len() >= stride * dh * 3 / 2 {
                        let c = stride * dh + (200 / 2) * stride + (clean / 2) * 2;
                        assert!(data[c + 1] > 190, "red has high V: {}", data[c + 1]);
                    }
                    buf.Unlock().unwrap();
                    decoded += 1;
                }
                if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                    break;
                }
            }
            assert_eq!(decoded, n, "every frame decodes");
            let dur = (last_time as f64 / 1e7) * 24.0;
            assert!((dur - (n - 1) as f64).abs() < 1.0, "last frame starts at about {} frames, got {dur}", n - 1);
        }
    }
}
