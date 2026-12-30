//! A pretend app for tests on the hidden desktop. "pretend.exe stubborn" doesn't close when asked, as an app that wants to save first.
//! "burn" and "leak" have no window: one keeps a core busy, the other takes 20 MB more each second. Both end by themselves.
#![windows_subsystem = "windows"]
use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

unsafe extern "system" fn answer(window: HWND, message: u32, a: WPARAM, b: LPARAM) -> LRESULT {
    unsafe {
        match message {
            WM_CLOSE if std::env::args().any(|a| a == "stubborn") => {
                let _ = SetWindowTextW(window, w!("Save changes? - Pretend"));
                LRESULT(0)
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                LRESULT(0)
            }
            _ => DefWindowProcW(window, message, a, b),
        }
    }
}

fn main() {
    let (wants, start) = (|what: &str| std::env::args().any(|a| a == what), std::time::Instant::now());
    if wants("burn") {
        let block = std::hint::black_box(vec![1u8; 90 << 20]);
        while start.elapsed().as_secs() < 150 {
            std::hint::black_box(&block);
        }
        return;
    }
    if wants("leak") {
        let mut blocks = vec![vec![1u8; 500 << 20]];
        for _ in 0..90 {
            std::thread::sleep(std::time::Duration::from_secs(1));
            blocks.push(vec![1u8; 20 << 20]);
        }
        std::hint::black_box(&blocks);
        return;
    }
    unsafe {
        let module = GetModuleHandleW(None).unwrap();
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(answer), hInstance: module.into(), lpszClassName: w!("Pretend"), ..Default::default() });
        // Enough memory to be a line of its own in the list.
        let block = std::hint::black_box(vec![1u8; 90 << 20]);
        CreateWindowExW(WINDOW_EX_STYLE(0), w!("Pretend"), w!("A letter - Pretend"), WS_OVERLAPPEDWINDOW | WS_VISIBLE, 10, 10, 300, 200, None, None, Some(module.into()), None).unwrap();
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            DispatchMessageW(&m);
        }
        std::hint::black_box(&block);
    }
}
