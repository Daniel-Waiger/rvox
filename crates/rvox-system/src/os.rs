//! What the operating system tells. Each function gives "unknown" (`None`, an empty list) when
//! the system does not answer; none of them can fail or wait for the user.

#[cfg(windows)]
pub(crate) use windows_os::*;
#[cfg(not(windows))]
pub(crate) use other_os::*;

/// The name that the processor gives itself.
#[cfg(target_arch = "x86_64")]
pub(crate) fn processor() -> Option<String> {
    use std::arch::x86_64::__cpuid;
    if __cpuid(0x8000_0000).eax < 0x8000_0004 {
        return None;
    }
    let mut bytes = Vec::new();
    for leaf in 0x8000_0002..=0x8000_0004u32 {
        let r = __cpuid(leaf);
        for v in [r.eax, r.ebx, r.ecx, r.edx] {
            bytes.extend_from_slice(&v.to_le_bytes());
        }
    }
    let text = String::from_utf8_lossy(&bytes).replace('\0', " ");
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    (!text.is_empty()).then_some(text)
}

#[cfg(not(target_arch = "x86_64"))]
pub(crate) fn processor() -> Option<String> {
    None
}

#[cfg(windows)]
mod windows_os {
    use crate::{Display, Drive, DriveKind, Driver, Power};
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;
    use windows::Win32::Foundation::{CloseHandle, LPARAM, RECT};
    use windows::Win32::Graphics::Gdi::{
        DEVMODEW, ENUM_CURRENT_SETTINGS, EnumDisplayMonitors, EnumDisplaySettingsW, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO, MONITORINFOEXW,
    };
    use windows::Win32::Storage::FileSystem::{
        CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE, GetDiskFreeSpaceExW, GetDriveTypeW, GetVolumePathNameW, OPEN_EXISTING,
    };
    use windows::Win32::System::IO::DeviceIoControl;
    use windows::Win32::System::Ioctl::{
        DEVICE_SEEK_PENALTY_DESCRIPTOR, IOCTL_STORAGE_QUERY_PROPERTY, PropertyStandardQuery, STORAGE_PROPERTY_QUERY, StorageDeviceSeekPenaltyProperty,
    };
    use windows::Win32::System::Power::{GetSystemPowerStatus, PlatformRoleMobile, PlatformRoleSlate, POWER_PLATFORM_ROLE_V2, PowerDeterminePlatformRoleEx, SYSTEM_POWER_STATUS};
    use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
    use windows::Win32::System::SystemInformation::{
        GetLogicalProcessorInformationEx, GlobalMemoryStatusEx, MEMORYSTATUSEX, RelationProcessorCore, SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX,
    };
    use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
    use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_REMOTESESSION};
    use windows::core::{BOOL, PCWSTR};

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain([0]).collect()
    }

    fn text(w: &[u16]) -> String {
        String::from_utf16_lossy(&w[..w.iter().position(|&c| c == 0).unwrap_or(w.len())]).trim().to_string()
    }

    /// Total and free.
    pub(crate) fn memory() -> (Option<u64>, Option<u64>) {
        let mut s = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
        // SAFETY: `dwLength` says how large the structure is.
        match unsafe { GlobalMemoryStatusEx(&mut s) } {
            Ok(()) => (Some(s.ullTotalPhys), Some(s.ullAvailPhys)),
            Err(_) => (None, None),
        }
    }

    pub(crate) fn cores() -> Option<usize> {
        let mut bytes = 0u32;
        // SAFETY: the first call only asks for the size.
        let _ = unsafe { GetLogicalProcessorInformationEx(RelationProcessorCore, None, &mut bytes) };
        if bytes == 0 {
            return None;
        }
        // u64: the records are aligned to 8 bytes.
        let mut data = vec![0u64; (bytes as usize).div_ceil(8)];
        let start = data.as_mut_ptr().cast::<u8>();
        // SAFETY: the buffer has at least `bytes` bytes.
        unsafe { GetLogicalProcessorInformationEx(RelationProcessorCore, Some(start.cast::<SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX>()), &mut bytes) }.ok()?;
        let (mut at, mut n) = (0usize, 0usize);
        while at + 8 <= bytes as usize {
            // SAFETY: each record starts with its kind and its size (two u32); `at` stays inside.
            let size = unsafe { start.add(at + 4).cast::<u32>().read_unaligned() } as usize;
            if size == 0 {
                break;
            }
            n += 1;
            at += size;
        }
        (n > 0).then_some(n)
    }

    pub(crate) fn is_remote() -> bool {
        // SAFETY: takes a number only.
        unsafe { GetSystemMetrics(SM_REMOTESESSION) != 0 }
    }

    pub(crate) fn power() -> Power {
        let mut s = SYSTEM_POWER_STATUS::default();
        // SAFETY: writes the structure.
        match unsafe { GetSystemPowerStatus(&mut s) } {
            Ok(()) if s.ACLineStatus == 0 => Power::Battery,
            Ok(()) if s.ACLineStatus == 1 => Power::Mains,
            _ => Power::Unknown,
        }
    }

    /// By the role that the maker set. A battery alone is no proof: a server with an emergency
    /// power supply has one too.
    pub(crate) fn is_laptop() -> bool {
        // SAFETY: takes a number only.
        let role = unsafe { PowerDeterminePlatformRoleEx(POWER_PLATFORM_ROLE_V2) };
        role == PlatformRoleMobile || role == PlatformRoleSlate
    }

    unsafe extern "system" fn note_monitor(m: HMONITOR, _: HDC, _: *mut RECT, list: LPARAM) -> BOOL {
        // SAFETY: `list` is the vector that `displays` passes, alive during the call.
        let list = unsafe { &mut *(list.0 as *mut Vec<Display>) };
        let mut info = MONITORINFOEXW { monitorInfo: MONITORINFO { cbSize: size_of::<MONITORINFOEXW>() as u32, ..Default::default() }, ..Default::default() };
        // SAFETY: the size field says that this is the larger structure.
        if unsafe { GetMonitorInfoW(m, (&raw mut info).cast::<MONITORINFO>()) }.as_bool() {
            let r = info.monitorInfo.rcMonitor;
            let mut d = Display { width: (r.right - r.left).max(0) as u32, height: (r.bottom - r.top).max(0) as u32, ..Default::default() };
            let mut mode = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() };
            // SAFETY: the name ends with a zero, the structure has its size set.
            if unsafe { EnumDisplaySettingsW(PCWSTR(info.szDevice.as_ptr()), ENUM_CURRENT_SETTINGS, &mut mode) }.as_bool() {
                (d.width, d.height) = (mode.dmPelsWidth, mode.dmPelsHeight);
                // 0 and 1 stand for "the default of the hardware".
                d.refresh = (mode.dmDisplayFrequency > 1).then_some(mode.dmDisplayFrequency);
            }
            let (mut x, mut y) = (0, 0);
            // SAFETY: writes two numbers.
            if unsafe { GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut x, &mut y) }.is_ok() && x > 0 {
                d.scale = Some(x as f32 / 96.0);
            }
            list.push(d);
        }
        true.into()
    }

    pub(crate) fn displays() -> Vec<Display> {
        let mut list: Vec<Display> = Vec::new();
        // SAFETY: the callback runs only during the call, and gets the vector.
        let _ = unsafe { EnumDisplayMonitors(None, None, Some(note_monitor), LPARAM((&raw mut list) as isize)) };
        list
    }

    fn registry_text(key: &str, value: &str) -> Option<String> {
        let (key, value) = (wide(key), wide(value));
        let mut data = [0u16; 512];
        let mut bytes = size_of_val(&data) as u32;
        // SAFETY: the names end with a zero, the buffer and its size belong together.
        let r = unsafe {
            RegGetValueW(HKEY_LOCAL_MACHINE, PCWSTR(key.as_ptr()), PCWSTR(value.as_ptr()), RRF_RT_REG_SZ, None, Some(data.as_mut_ptr().cast::<c_void>()), Some(&mut bytes))
        };
        r.is_ok().then(|| text(&data)).filter(|t| !t.is_empty())
    }

    /// The display drivers that are installed, from the registry. (A driver can stay there after
    /// its card was taken out.)
    pub(crate) fn drivers() -> Vec<Driver> {
        const CLASS: &str = r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}";
        let mut list: Vec<Driver> = Vec::new();
        for i in 0..32 {
            let key = format!(r"{CLASS}\{i:04}");
            let (Some(card), Some(version)) = (registry_text(&key, "DriverDesc"), registry_text(&key, "DriverVersion")) else { continue };
            let d = Driver { card, version, date: registry_text(&key, "DriverDate").and_then(|d| date(&d)) };
            if !list.contains(&d) {
                list.push(d);
            }
        }
        list
    }

    /// "month-day-year" as year-month-day.
    fn date(s: &str) -> Option<String> {
        let mut p = s.split('-').map(|p| p.parse::<u32>().ok());
        let (m, d, y) = (p.next()??, p.next()??, p.next()??);
        Some(format!("{y:04}-{m:02}-{d:02}"))
    }

    pub(crate) fn drive(folder: &Path) -> Drive {
        let path: Vec<u16> = folder.as_os_str().encode_wide().chain([0]).collect();
        let mut out = Drive::default();
        let (mut free, mut total) = (0u64, 0u64);
        // SAFETY: the path ends with a zero; the call writes two numbers.
        if unsafe { GetDiskFreeSpaceExW(PCWSTR(path.as_ptr()), Some(&mut free), Some(&mut total), None) }.is_ok() {
            (out.free, out.total) = (Some(free), Some(total));
        }
        let mut root = [0u16; 512];
        // SAFETY: the buffer is passed as a slice.
        if unsafe { GetVolumePathNameW(PCWSTR(path.as_ptr()), &mut root) }.is_err() {
            return out;
        }
        const REMOTE: u32 = 4;
        const FIXED: u32 = 3;
        // SAFETY: `root` ends with a zero.
        let kind = unsafe { GetDriveTypeW(PCWSTR(root.as_ptr())) };
        let root = text(&root);
        if root.as_bytes().get(1) == Some(&b':') {
            out.name = root[..2].to_uppercase();
        }
        out.kind = match kind {
            REMOTE => DriveKind::Network,
            FIXED if !out.name.is_empty() => seek_penalty(&out.name),
            _ => DriveKind::Unknown,
        };
        out
    }

    /// Solid state or rotating, by what the driver of the disk says about the time to seek.
    fn seek_penalty(drive: &str) -> DriveKind {
        let name = wide(&format!(r"\\.\{drive}"));
        // SAFETY: no access rights are asked for (0), so nothing can be read or changed; the
        // name ends with a zero.
        let Ok(h) = (unsafe {
            CreateFileW(PCWSTR(name.as_ptr()), 0, FILE_SHARE_READ | FILE_SHARE_WRITE, None, OPEN_EXISTING, FILE_FLAGS_AND_ATTRIBUTES(0), None)
        }) else {
            return DriveKind::Unknown;
        };
        let query = STORAGE_PROPERTY_QUERY { PropertyId: StorageDeviceSeekPenaltyProperty, QueryType: PropertyStandardQuery, ..Default::default() };
        let mut answer = DEVICE_SEEK_PENALTY_DESCRIPTOR::default();
        let mut got = 0u32;
        // SAFETY: both structures live through the call and come with their sizes; the handle was
        // opened above and is closed once.
        let r = unsafe {
            let r = DeviceIoControl(
                h,
                IOCTL_STORAGE_QUERY_PROPERTY,
                Some((&raw const query).cast()),
                size_of_val(&query) as u32,
                Some((&raw mut answer).cast()),
                size_of_val(&answer) as u32,
                Some(&mut got),
                None,
            );
            let _ = CloseHandle(h);
            r
        };
        match r {
            Ok(()) if got as usize >= size_of_val(&answer) => {
                if answer.IncursSeekPenalty { DriveKind::Rotating } else { DriveKind::SolidState }
            }
            _ => DriveKind::Unknown,
        }
    }
}

#[cfg(not(windows))]
mod other_os {
    use crate::{Display, Drive, Driver, Power};
    use std::path::Path;

    /// Total and free, from `/proc/meminfo` where there is one.
    pub(crate) fn memory() -> (Option<u64>, Option<u64>) {
        let Ok(s) = std::fs::read_to_string("/proc/meminfo") else { return (None, None) };
        let of = |name: &str| s.lines().find(|l| l.starts_with(name))?.split_whitespace().nth(1)?.parse::<u64>().ok().map(|kb| kb * 1024);
        (of("MemTotal:"), of("MemAvailable:"))
    }

    pub(crate) fn cores() -> Option<usize> {
        let s = std::fs::read_to_string("/proc/cpuinfo").ok()?;
        let mut cores = std::collections::BTreeSet::new();
        let mut package = String::new();
        for l in s.lines() {
            if l.starts_with("physical id") {
                package = l.to_string();
            } else if l.starts_with("core id") {
                cores.insert(format!("{package} {l}"));
            }
        }
        (!cores.is_empty()).then_some(cores.len())
    }

    pub(crate) fn is_remote() -> bool {
        false
    }

    fn supplies() -> Vec<(String, String)> {
        let Ok(dir) = std::fs::read_dir("/sys/class/power_supply") else { return Vec::new() };
        let read = |p: std::path::PathBuf| std::fs::read_to_string(p).map(|s| s.trim().to_string()).unwrap_or_default();
        dir.flatten().map(|e| (read(e.path().join("type")), read(e.path().join("online")))).collect()
    }

    pub(crate) fn power() -> Power {
        match supplies().iter().find(|(kind, _)| kind == "Mains") {
            Some((_, on)) if on == "1" => Power::Mains,
            Some((_, on)) if on == "0" => Power::Battery,
            _ => Power::Unknown,
        }
    }

    pub(crate) fn is_laptop() -> bool {
        supplies().iter().any(|(kind, _)| kind == "Battery")
    }

    pub(crate) fn displays() -> Vec<Display> {
        Vec::new()
    }

    pub(crate) fn drivers() -> Vec<Driver> {
        Vec::new()
    }

    pub(crate) fn drive(_: &Path) -> Drive {
        Drive::default()
    }
}
