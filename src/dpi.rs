// Urusan jendela Windows yang tidak ditangani Slint: maju ke depan, dan ukuran tetap 1180 x 726 (logis) saat digeser antar
// monitor beda skala.
// Bagian ukuran bisa dihapus setelah Slint memakai winit >= 0.31 (rust-windowing/winit#4041).
use crate::AppWindow;
use slint::ComponentHandle;
use slint::winit_030::{EventResult, WinitWindowAccessor, winit};
use std::cell::Cell;
use std::time::Duration;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::{HWND_NOTOPMOST, HWND_TOPMOST, SetForegroundWindow, SetWindowPos, SWP_NOMOVE, SWP_NOSIZE, WINDOWPOS, WM_DPICHANGED, WM_WINDOWPOSCHANGING};
use winit::event::WindowEvent as E;
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};

const SIZE: (f32, f32) = (1180.0, 726.0); // sama dengan AppWindow di ui/app.slint

thread_local! {
    // Rect saran Windows selama winit menangani WM_DPICHANGED
    static SARAN: Cell<Option<RECT>> = const { Cell::new(None) };
}

// winit 0.30 memasang rect hitungannya sendiri saat WM_DPICHANGED. Rect itu bisa masih di monitor lama, Windows lalu
// mengubah DPI lagi di tengah handler, dan ukuran diskalakan dua kali. Arahkan SetWindowPos-nya ke rect saran Windows.
unsafe extern "system" fn subclass(h: HWND, m: u32, wp: WPARAM, lp: LPARAM, _id: usize, _data: usize) -> LRESULT {
    match m {
        WM_DPICHANGED if lp != 0 => {
            // lParam menunjuk RECT saran yang valid selama pesan ini
            let luar = SARAN.replace(Some(unsafe { *(lp as *const RECT) }));
            let hasil = unsafe { DefSubclassProc(h, m, wp, lp) };
            SARAN.set(luar); // perubahan bersarang mengembalikan rect milik yang luar
            hasil
        }
        WM_WINDOWPOSCHANGING if lp != 0 => {
            if let Some(r) = SARAN.get() {
                // lParam menunjuk WINDOWPOS yang memang boleh diubah selama pesan ini
                let pos = unsafe { &mut *(lp as *mut WINDOWPOS) };
                (pos.x, pos.y, pos.cx, pos.cy) = (r.left, r.top, r.right - r.left, r.bottom - r.top);
                pos.flags &= !(SWP_NOMOVE | SWP_NOSIZE);
            }
            unsafe { DefSubclassProc(h, m, wp, lp) }
        }
        _ => unsafe { DefSubclassProc(h, m, wp, lp) },
    }
}

// Jendela yang sudah terbuka tapi tertutup jendela lain tidak ikut maju hanya karena show(). Windows bisa menolak
// SetForegroundWindow; dinaikkan sebentar ke paling atas supaya tetap terlihat.
pub fn to_front(ui: &AppWindow) {
    ui.window().with_winit_window(|w| if let Ok(RawWindowHandle::Win32(h)) = w.window_handle().map(|x| x.as_raw()) {
        let (h, flags) = (h.hwnd.get() as HWND, SWP_NOMOVE | SWP_NOSIZE);
        unsafe {
            SetWindowPos(h, HWND_TOPMOST, 0, 0, 0, 0, flags);
            SetWindowPos(h, HWND_NOTOPMOST, 0, 0, 0, 0, flags);
            SetForegroundWindow(h);
        }
    });
}

pub fn keep_size(ui: &AppWindow) {
    let weak = ui.as_weak();
    let mut hooked = false;
    ui.window().on_winit_window_event(move |win, ev| {
        // HWND belum ada tepat setelah show(), jadi dipasang di event pertama
        if !hooked {
            hooked = true;
            win.with_winit_window(|w| if let Ok(RawWindowHandle::Win32(h)) = w.window_handle().map(|x| x.as_raw()) {
                // HWND milik jendela ini di thread ini; subclass hilang bersama jendelanya
                let ok = unsafe { SetWindowSubclass(h.hwnd.get() as HWND, Some(subclass), 1, 0) };
                debug_assert!(ok != 0, "subclass DPI gagal dipasang");
            });
        }
        // Slint meminta ukuran fisik lama setelah skala berubah: kembalikan setelah ia selesai
        if matches!(ev, E::ScaleFactorChanged { .. } | E::Resized(_)) {
            let weak = weak.clone();
            slint::Timer::single_shot(Duration::from_millis(50), move || {
                let Some(ui) = weak.upgrade() else { return };
                let k = ui.window().scale_factor();
                ui.window().with_winit_window(|w| {
                    let (mau, ada) = (((SIZE.0 * k).round() as u32, (SIZE.1 * k).round() as u32), w.inner_size());
                    // 0 = sedang dikecilkan ke taskbar; beda 1 px = pembulatan
                    if ada.width > 0 && (ada.width.abs_diff(mau.0) > 1 || ada.height.abs_diff(mau.1) > 1) {
                        let _ = w.request_inner_size(winit::dpi::PhysicalSize::new(mau.0, mau.1));
                    }
                });
            });
        }
        EventResult::Propagate
    });
}
