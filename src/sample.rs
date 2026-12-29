//! What Windows says about every process: one call for all of them, which needs no
//! administrator rights and takes about two milliseconds.

use std::collections::HashMap;
use std::ffi::c_void;

use windows::Win32::Foundation::{CloseHandle, FILETIME, HANDLE};
use windows::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
use windows::Win32::System::Diagnostics::Debug::ReadProcessMemory;
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::SystemInformation::{GetSystemTimeAsFileTime, GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::{
    GetSystemTimes, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_VM_READ, QueryFullProcessImageNameW,
};
use windows::core::{HSTRING, PWSTR};

#[link(name = "ntdll", kind = "raw-dylib")]
unsafe extern "system" {
    fn NtQuerySystemInformation(class: u32, into: *mut c_void, len: u32, needed: *mut u32) -> i32;
    fn NtQueryInformationProcess(process: HANDLE, class: u32, into: *mut c_void, len: u32, needed: *mut u32) -> i32;
}

/// One process at one moment.
#[derive(Clone, Debug, Default)]
pub struct Process {
    pub pid: u32,
    pub parent: u32,
    pub exe: String,
    /// When it started, in Windows' 100 ns units. With `pid` this names one process for good:
    /// Windows gives the numbers of ended processes to new ones.
    pub created: i64,
    /// Processor time used so far, in 100 ns units, all cores together.
    pub cpu: i64,
    /// Memory only this process uses.
    pub private: u64,
    /// Memory it uses, shared parts included.
    pub working: u64,
}

pub type Key = (u32, i64);

impl Process {
    pub fn key(&self) -> Key {
        (self.pid, self.created)
    }
}

/// What stays the same for as long as a process runs.
#[derive(Clone, Debug, Default)]
pub struct Details {
    pub path: String,
    pub command: String,
    pub description: String,
    pub company: String,
}

/// The parts of Windows' SYSTEM_PROCESS_INFORMATION used here, by their place in it (64-bit).
mod at {
    pub const NEXT: usize = 0;
    pub const PRIVATE: usize = 8;
    pub const CREATED: usize = 32;
    pub const USER: usize = 40;
    pub const KERNEL: usize = 48;
    pub const NAME: usize = 56;
    pub const PID: usize = 80;
    pub const PARENT: usize = 88;
    pub const WORKING: usize = 144;
    pub const SIZE: usize = 256;
}

/// Every process now. `buffer` is kept between calls so that it is made only once.
pub fn processes(buffer: &mut Vec<u64>) -> Vec<Process> {
    const ALL_PROCESSES: u32 = 5;
    if buffer.is_empty() {
        buffer.resize(128 * 1024, 0);
    }
    for _ in 0..6 {
        let mut needed = 0;
        let status = unsafe {
            NtQuerySystemInformation(ALL_PROCESSES, buffer.as_mut_ptr().cast(), (buffer.len() * 8) as u32, &mut needed)
        };
        if status >= 0 {
            return read(buffer, needed as usize);
        }
        buffer.resize((needed as usize / 8 + 16 * 1024).max(buffer.len() * 2), 0);
    }
    Vec::new()
}

fn read(buffer: &[u64], len: usize) -> Vec<Process> {
    let bytes = unsafe { std::slice::from_raw_parts(buffer.as_ptr().cast::<u8>(), len.min(buffer.len() * 8)) };
    let mut found = Vec::with_capacity(512);
    let mut start = 0;
    while start + at::SIZE <= bytes.len() {
        let u64_at = |o: usize| u64::from_le_bytes(bytes[start + o..start + o + 8].try_into().unwrap());
        let u32_at = |o: usize| u32::from_le_bytes(bytes[start + o..start + o + 4].try_into().unwrap());
        let name_len = u16::from_le_bytes([bytes[start + at::NAME], bytes[start + at::NAME + 1]]) as usize / 2;
        let name = u64_at(at::NAME + 8) as *const u16;
        let exe = if name.is_null() || name_len == 0 {
            String::new()
        } else {
            String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(name, name_len) })
        };
        found.push(Process {
            pid: u64_at(at::PID) as u32,
            parent: u64_at(at::PARENT) as u32,
            exe,
            created: u64_at(at::CREATED) as i64,
            cpu: (u64_at(at::USER) + u64_at(at::KERNEL)) as i64,
            private: u64_at(at::PRIVATE),
            working: u64_at(at::WORKING),
        });
        match u32_at(at::NEXT) {
            0 => break,
            next => start += next as usize,
        }
    }
    found
}

/// Path, command line and the names in the program's file. Asked for once per process.
pub fn details(pid: u32, files: &mut HashMap<String, (String, String)>) -> Details {
    let mut found = Details::default();
    unsafe {
        let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return found;
        };
        let mut path = [0u16; 1024];
        let mut len = path.len() as u32;
        if QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &mut len).is_ok() {
            found.path = String::from_utf16_lossy(&path[..len as usize]);
        }
        const COMMAND_LINE: u32 = 60;
        let mut text = vec![0u64; 8 * 1024];
        let mut needed = 0;
        if NtQueryInformationProcess(process, COMMAND_LINE, text.as_mut_ptr().cast(), (text.len() * 8) as u32, &mut needed) >= 0 {
            let len = (text[0] & 0xFFFF) as usize / 2;
            let start = text[1] as *const u16;
            if !start.is_null() {
                found.command = String::from_utf16_lossy(std::slice::from_raw_parts(start, len));
            }
        }
        let _ = CloseHandle(process);
    }
    if !found.path.is_empty() {
        let (description, company) =
            files.entry(found.path.clone()).or_insert_with(|| names_in_file(&found.path).unwrap_or_default());
        found.description = description.clone();
        found.company = company.clone();
    }
    found
}

/// The Claude chat a program was started for, by the mark that Claude leaves in what it starts.
/// Only this one value is looked for. The rest of what is read is thrown away.
pub fn chat_of(pid: u32) -> Option<String> {
    // Where these things are in a 64-bit process: its block, the parameters, the values.
    const PARAMETERS: usize = 0x20;
    const VALUES: usize = 0x80;
    const SIZE: usize = 0x3F0;
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ, false, pid).ok()?;
        let read = |from: usize| {
            let mut value = 0usize;
            ReadProcessMemory(process, from as *const c_void, (&raw mut value).cast(), 8, None).ok().map(|_| value)
        };
        let found = (|| {
            let mut basic = [0usize; 6];
            let mut needed = 0;
            if NtQueryInformationProcess(process, 0, basic.as_mut_ptr().cast(), size_of_val(&basic) as u32, &mut needed) < 0 {
                return None;
            }
            let parameters = read(basic[1] + PARAMETERS)?;
            let (values, size) = (read(parameters + VALUES)?, read(parameters + SIZE)?.min(256 * 1024));
            let mut text = vec![0u16; size / 2];
            ReadProcessMemory(process, values as *const c_void, text.as_mut_ptr().cast(), text.len() * 2, None).ok()?;
            mark_in(&text)
        })();
        let _ = CloseHandle(process);
        found
    }
}

fn mark_in(values: &[u16]) -> Option<String> {
    let name: Vec<u16> = "CLAUDE_CODE_SESSION_ID=".encode_utf16().collect();
    values.split(|c| *c == 0).find_map(|v| v.strip_prefix(name.as_slice())).map(String::from_utf16_lossy).filter(|v| !v.is_empty())
}

/// The description and the company a program's file gives.
fn names_in_file(path: &str) -> Option<(String, String)> {
    unsafe {
        let path = HSTRING::from(path);
        let size = GetFileVersionInfoSizeW(&path, None);
        if size == 0 {
            return None;
        }
        let mut data = vec![0u8; size as usize];
        GetFileVersionInfoW(&path, None, size, data.as_mut_ptr().cast()).ok()?;
        let mut value = std::ptr::null_mut();
        let mut len = 0;
        let table = HSTRING::from("\\VarFileInfo\\Translation");
        if !VerQueryValueW(data.as_ptr().cast(), &table, &mut value, &mut len).as_bool() || len < 4 {
            return None;
        }
        let [language, page] = *value.cast::<[u16; 2]>();
        let text = |name: &str| {
            let mut value = std::ptr::null_mut();
            let mut len = 0;
            let key = HSTRING::from(format!("\\StringFileInfo\\{language:04x}{page:04x}\\{name}"));
            if !VerQueryValueW(data.as_ptr().cast(), &key, &mut value, &mut len).as_bool() || len == 0 {
                return String::new();
            }
            let text = std::slice::from_raw_parts(value.cast::<u16>(), len as usize);
            String::from_utf16_lossy(text).trim_matches(['\0', ' ']).to_string()
        };
        Some((text("FileDescription"), text("CompanyName")))
    }
}

/// Memory of the whole PC, in bytes.
#[derive(Clone, Copy, Debug, Default)]
pub struct Memory {
    pub total: u64,
    pub free: u64,
}

pub fn memory() -> Memory {
    let mut status = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    unsafe {
        let _ = GlobalMemoryStatusEx(&mut status);
    }
    Memory { total: status.ullTotalPhys, free: status.ullAvailPhys }
}

/// Processor time of the whole PC since it started, in 100 ns units: (doing nothing, all).
pub fn processor() -> (u64, u64) {
    let (mut idle, mut kernel, mut user) = Default::default();
    unsafe {
        let _ = GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user));
    }
    // Windows counts doing nothing as part of the kernel's time.
    (join(idle), join(kernel) + join(user))
}

pub fn now() -> i64 {
    join(unsafe { GetSystemTimeAsFileTime() }) as i64
}

fn join(t: FILETIME) -> u64 {
    (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64
}

/// Whether the PC runs on its battery, and how full that is in percent if it has one.
pub fn battery() -> (bool, Option<u8>) {
    let mut status = SYSTEM_POWER_STATUS::default();
    unsafe {
        let _ = GetSystemPowerStatus(&mut status);
    }
    (status.ACLineStatus == 0, (status.BatteryLifePercent <= 100).then_some(status.BatteryLifePercent))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_itself_with_true_numbers() {
        let mut buffer = Vec::new();
        let all = processes(&mut buffer);
        assert!(all.len() > 30, "only {} processes", all.len());
        let me = all.iter().find(|p| p.pid == std::process::id()).expect("this test isn't in the list");
        assert!(me.exe.to_lowercase().starts_with("activity"), "{}", me.exe);
        assert!(me.private > 200_000 && me.private < 500_000_000, "{}", me.private);
        assert!(me.created > 0 && me.created <= now());
        let more = details(me.pid, &mut HashMap::new());
        assert!(more.path.to_lowercase().ends_with(&me.exe.to_lowercase()), "{}", more.path);
        assert!(!more.command.is_empty());
    }

    #[test]
    fn memory_grows_by_what_is_taken() {
        let mut buffer = Vec::new();
        let mine = |b: &mut Vec<u64>| processes(b).into_iter().find(|p| p.pid == std::process::id()).unwrap().private;
        let before = mine(&mut buffer);
        let block = vec![7u8; 512 << 20];
        let after = mine(&mut buffer);
        assert_eq!(block[block.len() / 2], 7);
        let grown = (after.saturating_sub(before)) >> 20;
        // Other tests take some at the same time.
        assert!((500..620).contains(&grown), "512 MB taken, {grown} MB seen");
    }

    #[test]
    fn processor_time_is_counted() {
        let mut buffer = Vec::new();
        let mine = |b: &mut Vec<u64>| processes(b).into_iter().find(|p| p.pid == std::process::id()).unwrap().cpu;
        let before = mine(&mut buffer);
        let start = std::time::Instant::now();
        let mut n = 0u64;
        while start.elapsed().as_millis() < 300 {
            n = n.wrapping_mul(31).wrapping_add(7);
        }
        std::hint::black_box(n);
        let used = (mine(&mut buffer) - before) / 10_000;
        // Other tests run at the same time in this process, so it can be more.
        assert!(used >= 150, "300 ms of work, {used} ms seen");
    }

    #[test]
    fn finds_the_mark_of_a_chat() {
        use std::os::windows::process::CommandExt;
        let start = |mark: Option<&str>| {
            let mut c = std::process::Command::new("ping");
            c.args(["-n", "30", "127.0.0.1"]).stdout(std::process::Stdio::null()).creation_flags(0x0800_0000).env_remove("CLAUDE_CODE_SESSION_ID");
            if let Some(m) = mark {
                c.env("CLAUDE_CODE_SESSION_ID", m);
            }
            c.spawn().unwrap()
        };
        for mark in [Some("1234-abcd"), None] {
            let mut child = start(mark);
            // The values are there a moment after the process is.
            let found = (0..50).find_map(|_| { std::thread::sleep(std::time::Duration::from_millis(if mark.is_some() { 20 } else { 2 })); chat_of(child.id()) });
            child.kill().unwrap();
            child.wait().unwrap();
            assert_eq!(found.as_deref(), mark);
        }
    }

    #[test]
    fn a_program_file_tells_its_names() {
        let (description, company) = names_in_file(r"C:\Windows\explorer.exe").unwrap();
        assert_eq!(description, "Windows Explorer");
        assert!(company.contains("Microsoft"));
    }

    #[test]
    fn whole_pc_numbers_make_sense() {
        let m = memory();
        assert!(m.total > 1 << 30 && m.free < m.total);
        let (idle, all) = processor();
        assert!(all > idle);
    }
}
