//! Diagnostic: decode an MP4 with the Windows decoder and report the colour
//! statistics of a few frames (are greys really neutral?).
//! Usage: mp4_probe <file.mp4>

#[cfg(not(windows))]
fn main() {
    eprintln!("mp4_probe needs Windows");
}

#[cfg(windows)]
fn main() {
    use windows::Win32::Media::MediaFoundation::*;
    use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
    use windows::core::HSTRING;
    let path = std::env::args().nth(1).expect("usage: mp4_probe <file.mp4>");
    // SAFETY: straightforward Media Foundation calls; the locked buffer is
    // only read within its reported length.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        MFStartup(MF_VERSION, MFSTARTUP_FULL).unwrap();
        let reader = MFCreateSourceReaderFromURL(&HSTRING::from(path.as_str()), None).expect("open");
        let stream = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
        let native = reader.GetNativeMediaType(stream, 0).unwrap();
        let g = |k| native.GetUINT32(k).map(|v| v.to_string()).unwrap_or_else(|_| "unset".into());
        println!(
            "native type: matrix {} range {} primaries {} transfer {} bitrate {}",
            g(&MF_MT_YUV_MATRIX),
            g(&MF_MT_VIDEO_NOMINAL_RANGE),
            g(&MF_MT_VIDEO_PRIMARIES),
            g(&MF_MT_TRANSFER_FUNCTION),
            g(&MF_MT_AVG_BITRATE)
        );
        let t = MFCreateMediaType().unwrap();
        t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video).unwrap();
        t.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_NV12).unwrap();
        reader.SetCurrentMediaType(stream, None, &t).unwrap();
        let cur = reader.GetCurrentMediaType(stream).unwrap();
        let size = cur.GetUINT64(&MF_MT_FRAME_SIZE).unwrap();
        let (w, h) = ((size >> 32) as usize, (size & 0xffff_ffff) as usize);
        let stride = cur.GetUINT32(&MF_MT_DEFAULT_STRIDE).map(|s| s as i32 as usize).unwrap_or(w);
        println!("decoded {w}x{h}, stride {stride}");
        let mut n = 0u32;
        loop {
            let (mut flags, mut sample) = (0u32, None);
            reader.ReadSample(stream, 0, None, Some(&mut flags), None, Some(&mut sample)).unwrap();
            if let Some(s) = sample {
                if n.is_multiple_of(30) && n < 150 {
                    let buf = s.ConvertToContiguousBuffer().unwrap();
                    let (mut ptr, mut len) = (std::ptr::null_mut(), 0u32);
                    buf.Lock(&mut ptr, None, Some(&mut len)).unwrap();
                    let d = std::slice::from_raw_parts(ptr, len as usize);
                    // Chroma plane starts after `stride * plane_height`; derive the plane height from the length.
                    let plane_h = d.len() * 2 / 3 / stride;
                    let (mut su, mut sv, mut c) = (0u64, 0u64, 0u64);
                    let (mut hu, mut hv) = ([0u64; 256], [0u64; 256]);
                    let (mut bu, mut bv, mut bc) = (0u64, 0u64, 0u64); // chroma under bright luma
                    for cy in 0..h / 2 {
                        for cx in 0..w / 2 {
                            let i = stride * plane_h + cy * stride + cx * 2;
                            let (u, v) = (d[i], d[i + 1]);
                            su += u as u64;
                            sv += v as u64;
                            c += 1;
                            hu[u as usize] += 1;
                            hv[v as usize] += 1;
                            if d[cy * 2 * stride + cx * 2] > 100 {
                                bu += u as u64;
                                bv += v as u64;
                                bc += 1;
                            }
                        }
                    }
                    let top = |h: &[u64; 256]| {
                        let mut v: Vec<(usize, u64)> = h.iter().copied().enumerate().filter(|x| x.1 > 0).collect();
                        v.sort_by_key(|x| std::cmp::Reverse(x.1));
                        v.iter().take(4).map(|(k, n)| format!("{k}:{:.1}%", *n as f64 * 100.0 / c as f64)).collect::<Vec<_>>().join(" ")
                    };
                    println!(
                        "frame {n:4}: mean U {:.2} V {:.2} | bright areas U {:.2} V {:.2} ({} px) | U values {} | V values {}",
                        su as f64 / c as f64,
                        sv as f64 / c as f64,
                        bu as f64 / bc.max(1) as f64,
                        bv as f64 / bc.max(1) as f64,
                        bc,
                        top(&hu),
                        top(&hv)
                    );
                    buf.Unlock().unwrap();
                }
                n += 1;
            }
            if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                break;
            }
        }
        println!("{n} frames");
    }
}
