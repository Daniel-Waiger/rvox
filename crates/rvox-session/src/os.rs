//! The few things of the operating system that the run log needs and that `std` does not give:
//! the offset of local time, the memory, the version of Windows, raw call-stack addresses and a
//! handler for Windows structured exceptions (access violation, stack overflow and the like).

/// What the header of a run log says about the computer.
#[derive(Clone, Debug, Default)]
pub struct Machine {
    pub os: String,
    pub memory_bytes: Option<u64>,
}

pub fn machine() -> Machine {
    Machine { os: os_name(), memory_bytes: total_memory() }
}

#[cfg(windows)]
pub use windows::{end_process, install_exception_handler, local_offset_millis, stack_addresses, total_memory};
#[cfg(windows)]
use windows::os_name;

#[cfg(not(windows))]
mod other {
    pub fn local_offset_millis() -> i64 {
        0
    }
    pub fn total_memory() -> Option<u64> {
        let s = std::fs::read_to_string("/proc/meminfo").ok()?;
        let line = s.lines().find(|l| l.starts_with("MemTotal:"))?;
        let kb: u64 = line.split_whitespace().nth(1)?.parse().ok()?;
        Some(kb * 1024)
    }
    pub(super) fn os_name() -> String {
        format!("{} {}", std::env::consts::OS, std::env::consts::ARCH)
    }
    /// End this process at once.
    pub fn end_process(code: i32) -> ! {
        std::process::exit(code)
    }

    pub fn stack_addresses() -> Vec<String> {
        Vec::new()
    }
    pub fn install_exception_handler(_log: &std::fs::File) {}
}
#[cfg(not(windows))]
pub use other::{end_process, install_exception_handler, local_offset_millis, stack_addresses, total_memory};
#[cfg(not(windows))]
use other::os_name;

#[cfg(windows)]
mod windows {
    use std::ffi::c_void;
    use std::os::windows::io::AsRawHandle;
    use std::sync::atomic::{AtomicPtr, AtomicUsize, Ordering};

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct SystemTime {
        year: u16,
        month: u16,
        day_of_week: u16,
        day: u16,
        hour: u16,
        minute: u16,
        second: u16,
        millis: u16,
    }

    #[repr(C)]
    struct MemoryStatusEx {
        length: u32,
        load: u32,
        total_phys: u64,
        rest: [u64; 6],
    }

    #[repr(C)]
    struct OsVersionInfo {
        size: u32,
        major: u32,
        minor: u32,
        build: u32,
        platform: u32,
        csd: [u16; 128],
    }

    #[repr(C)]
    struct ExceptionRecord {
        code: u32,
        flags: u32,
        next: *const ExceptionRecord,
        address: *const c_void,
    }

    #[repr(C)]
    struct ExceptionPointers {
        record: *const ExceptionRecord,
        context: *const c_void,
    }

    type Filter = unsafe extern "system" fn(*const ExceptionPointers) -> i32;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetLocalTime(t: *mut SystemTime);
        fn GetSystemTime(t: *mut SystemTime);
        fn GlobalMemoryStatusEx(s: *mut MemoryStatusEx) -> i32;
        fn GetModuleHandleW(name: *const u16) -> *const u8;
        fn GetModuleHandleExW(flags: u32, address: *const c_void, module: *mut *const u8) -> i32;
        fn GetModuleFileNameW(module: *const u8, name: *mut u16, size: u32) -> u32;
        fn SetUnhandledExceptionFilter(f: Option<Filter>) -> Option<Filter>;
        fn SetThreadStackGuarantee(bytes: *mut u32) -> i32;
        fn WriteFile(h: *mut c_void, data: *const u8, len: u32, written: *mut u32, overlapped: *mut c_void) -> i32;
        fn FlushFileBuffers(h: *mut c_void) -> i32;
        fn GetCurrentProcess() -> *mut c_void;
        fn TerminateProcess(h: *mut c_void, code: u32) -> i32;
    }

    #[link(name = "ntdll")]
    unsafe extern "system" {
        fn RtlGetVersion(v: *mut OsVersionInfo) -> i32;
        fn RtlCaptureStackBackTrace(skip: u32, count: u32, frames: *mut *const c_void, hash: *mut u32) -> u16;
    }

    /// End this process at once. The ordinary way out runs the code of every library first, and
    /// that can wait for the thread that hangs.
    pub fn end_process(code: i32) -> ! {
        // SAFETY: `GetCurrentProcess` gives a constant that stands for this process and needs no
        // closing; `TerminateProcess` takes no pointer.
        unsafe { TerminateProcess(GetCurrentProcess(), code as u32) };
        std::process::exit(code)
    }

    pub fn local_offset_millis() -> i64 {
        let (mut local, mut utc) = (SystemTime::default(), SystemTime::default());
        // SAFETY: both calls only write the structure they get.
        unsafe {
            GetLocalTime(&mut local);
            GetSystemTime(&mut utc);
        }
        let minutes = |t: &SystemTime| {
            let day = i64::from(t.day);
            day * 1440 + i64::from(t.hour) * 60 + i64::from(t.minute)
        };
        let mut diff = minutes(&local) - minutes(&utc);
        // Another day of the month on the two sides of midnight: one of them is the day 1.
        if diff > 14 * 60 {
            diff -= (i64::from(local.day.max(utc.day))) * 1440;
        } else if diff < -14 * 60 {
            diff += (i64::from(local.day.max(utc.day))) * 1440;
        }
        // Time zones are whole quarters of an hour.
        ((diff as f64 / 15.0).round() as i64) * 15 * 60_000
    }

    pub fn total_memory() -> Option<u64> {
        let mut s = MemoryStatusEx { length: std::mem::size_of::<MemoryStatusEx>() as u32, load: 0, total_phys: 0, rest: [0; 6] };
        // SAFETY: `length` says how large the structure is.
        (unsafe { GlobalMemoryStatusEx(&mut s) } != 0).then_some(s.total_phys)
    }

    pub(super) fn os_name() -> String {
        // SAFETY: a zeroed structure with its size set is what the call expects.
        let mut v: OsVersionInfo = unsafe { std::mem::zeroed() };
        v.size = std::mem::size_of::<OsVersionInfo>() as u32;
        if unsafe { RtlGetVersion(&mut v) } != 0 {
            return format!("windows {}", std::env::consts::ARCH);
        }
        format!("Windows {}.{}.{} {}", v.major, v.minor, v.build, std::env::consts::ARCH)
    }

    /// The call stack of this thread as `module+0xoffset`, one string for each frame. The
    /// offsets let a developer find the functions with the symbol file of the same build.
    pub fn stack_addresses() -> Vec<String> {
        let mut frames = [std::ptr::null::<c_void>(); 62];
        // SAFETY: the array holds as many entries as the call may write.
        let n = unsafe { RtlCaptureStackBackTrace(0, frames.len() as u32, frames.as_mut_ptr(), std::ptr::null_mut()) };
        frames[..usize::from(n)].iter().map(|&a| module_offset(a)).collect()
    }

    fn module_offset(address: *const c_void) -> String {
        let mut module: *const u8 = std::ptr::null();
        // FROM_ADDRESS | UNCHANGED_REFCOUNT
        // SAFETY: the call only writes `module`.
        if unsafe { GetModuleHandleExW(4 | 2, address, &mut module) } == 0 {
            return format!("{address:p}");
        }
        let mut name = [0u16; 512];
        // SAFETY: the buffer and its length belong together.
        let n = unsafe { GetModuleFileNameW(module, name.as_mut_ptr(), name.len() as u32) } as usize;
        let full = String::from_utf16_lossy(&name[..n.min(name.len())]);
        let short = full.rsplit(['\\', '/']).next().unwrap_or("?");
        format!("{short}+0x{:x}", (address as usize).wrapping_sub(module as usize))
    }

    // ------------------------------------------------------------ structured exceptions

    static HANDLE: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
    static BASE: AtomicUsize = AtomicUsize::new(0);
    static SIZE: AtomicUsize = AtomicUsize::new(0);

    /// A line in a buffer on the stack: the handler must not allocate.
    struct Line {
        buf: [u8; 200],
        len: usize,
    }

    impl Line {
        fn text(&mut self, s: &[u8]) {
            let n = s.len().min(self.buf.len() - self.len);
            self.buf[self.len..self.len + n].copy_from_slice(&s[..n]);
            self.len += n;
        }
        fn hex(&mut self, v: u64, digits: usize) {
            self.text(b"0x");
            let used = (64 - v.leading_zeros() as usize).div_ceil(4).max(digits);
            for i in (0..used).rev() {
                self.text(&[b"0123456789ABCDEF"[((v >> (i * 4)) & 15) as usize]]);
            }
        }
        fn number(&mut self, v: u16, digits: u32) {
            for i in (0..digits).rev() {
                self.text(&[b'0' + ((v / 10u16.pow(i)) % 10) as u8]);
            }
        }
    }

    unsafe extern "system" fn filter(info: *const ExceptionPointers) -> i32 {
        const CONTINUE_SEARCH: i32 = 0;
        let h = HANDLE.load(Ordering::Relaxed);
        if h.is_null() || info.is_null() {
            return CONTINUE_SEARCH;
        }
        // SAFETY: the system hands over a valid structure.
        let record = unsafe { (*info).record };
        if record.is_null() {
            return CONTINUE_SEARCH;
        }
        let (code, address) = unsafe { ((*record).code, (*record).address as usize) };
        let mut t = SystemTime::default();
        // SAFETY: writes the structure.
        unsafe { GetLocalTime(&mut t) };
        let mut l = Line { buf: [0; 200], len: 0 };
        l.number(t.year, 4);
        l.text(b"-");
        l.number(t.month, 2);
        l.text(b"-");
        l.number(t.day, 2);
        l.text(b" ");
        l.number(t.hour, 2);
        l.text(b":");
        l.number(t.minute, 2);
        l.text(b":");
        l.number(t.second, 2);
        l.text(b".");
        l.number(t.millis, 3);
        l.text(b" CRASH Windows exception ");
        l.hex(u64::from(code), 8);
        l.text(match code {
            0xC000_0005 => b" (access violation)",
            0xC000_00FD => b" (stack overflow)",
            0xC000_001D => b" (illegal instruction)",
            0xC000_0094 => b" (division by zero)",
            0xC000_0006 => b" (in-page error: the disk or the network did not deliver)",
            _ => b"",
        });
        l.text(b" at ");
        let base = BASE.load(Ordering::Relaxed);
        if address >= base && address - base < SIZE.load(Ordering::Relaxed) {
            l.text(b"rvox.exe+");
            l.hex((address - base) as u64, 1);
        } else {
            l.hex(address as u64, 1);
        }
        l.text(b"\r\n");
        let mut written = 0;
        // SAFETY: the handle is the open run log; the buffer lives through the calls.
        unsafe {
            WriteFile(h, l.buf.as_ptr(), l.len as u32, &mut written, std::ptr::null_mut());
            FlushFileBuffers(h);
        }
        // The system then does what it does without us (error report, end of the program).
        CONTINUE_SEARCH
    }

    /// Write one line to `log` when the program ends with a Windows exception. `log` must stay
    /// open as long as the program runs. A stack overflow is reported for the calling thread
    /// (it keeps a reserve of the stack for this); other threads have no reserve.
    pub fn install_exception_handler(log: &std::fs::File) {
        HANDLE.store(log.as_raw_handle(), Ordering::Relaxed);
        // SAFETY: the handle of the program itself; its headers give the size of the image.
        unsafe {
            let base = GetModuleHandleW(std::ptr::null());
            if !base.is_null() {
                let pe = base.add(0x3c).cast::<u32>().read_unaligned() as usize;
                let size = base.add(pe + 24 + 56).cast::<u32>().read_unaligned() as usize;
                BASE.store(base as usize, Ordering::Relaxed);
                SIZE.store(size, Ordering::Relaxed);
            }
            let mut reserve = 64 * 1024u32;
            SetThreadStackGuarantee(&mut reserve);
            SetUnhandledExceptionFilter(Some(filter));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_machine_is_described() {
        let m = machine();
        assert!(!m.os.is_empty());
        assert!(m.memory_bytes.is_some_and(|b| b > 1 << 28), "{m:?}");
        let off = local_offset_millis();
        assert!(off.abs() <= 14 * 3_600_000 && off % 900_000 == 0, "{off}");
    }
}
