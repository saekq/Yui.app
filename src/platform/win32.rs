//! Win32 + WGL backend.
//!
//! Every system DLL except kernel32 is loaded at runtime with LoadLibraryW /
//! GetProcAddress, so Yui links with both the MSVC and GNU Rust toolchains without
//! any import libraries. Window messages are queued by the window procedure and
//! delivered to the app from the main loop, so the app is never re-entered (modal
//! dialogs, live resizing).

#![allow(non_snake_case, non_camel_case_types, clippy::upper_case_acronyms, dead_code, clippy::missing_safety_doc)]

use super::*;
use std::cell::Cell;
use std::ffi::c_void;
use std::time::Instant;

type HANDLE = *mut c_void;
type HWND = HANDLE;
type HDC = HANDLE;
type HGLRC = HANDLE;
type HMODULE = HANDLE;
type HINSTANCE = HANDLE;
type HCURSOR = HANDLE;
type HICON = HANDLE;
type HBRUSH = HANDLE;
type HMENU = HANDLE;
type HGLOBAL = HANDLE;
type HDROP = HANDLE;
type HWAVEIN = HANDLE;
type HWAVEOUT = HANDLE;
type WPARAM = usize;
type LPARAM = isize;
type LRESULT = isize;
type BOOL = i32;
type UINT = u32;
type DWORD = u32;
type ATOM = u16;
type WNDPROC = unsafe extern "system" fn(HWND, UINT, WPARAM, LPARAM) -> LRESULT;
type HHOOK = HANDLE;
type HOOKPROC = unsafe extern "system" fn(i32, WPARAM, LPARAM) -> LRESULT;

#[repr(C)]
struct WNDCLASSEXW {
    cbSize: UINT,
    style: UINT,
    lpfnWndProc: WNDPROC,
    cbClsExtra: i32,
    cbWndExtra: i32,
    hInstance: HINSTANCE,
    hIcon: HICON,
    hCursor: HCURSOR,
    hbrBackground: HBRUSH,
    lpszMenuName: *const u16,
    lpszClassName: *const u16,
    hIconSm: HICON,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct POINT {
    x: i32,
    y: i32,
}

#[repr(C)]
struct MSG {
    hwnd: HWND,
    message: UINT,
    wParam: WPARAM,
    lParam: LPARAM,
    time: DWORD,
    pt: POINT,
    lPrivate: DWORD,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct RECT {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[repr(C)]
#[derive(Default)]
struct PIXELFORMATDESCRIPTOR {
    nSize: u16,
    nVersion: u16,
    dwFlags: u32,
    iPixelType: u8,
    cColorBits: u8,
    cRedBits: u8,
    cRedShift: u8,
    cGreenBits: u8,
    cGreenShift: u8,
    cBlueBits: u8,
    cBlueShift: u8,
    cAlphaBits: u8,
    cAlphaShift: u8,
    cAccumBits: u8,
    cAccumRedBits: u8,
    cAccumGreenBits: u8,
    cAccumBlueBits: u8,
    cAccumAlphaBits: u8,
    cDepthBits: u8,
    cStencilBits: u8,
    cAuxBuffers: u8,
    iLayerType: u8,
    bReserved: u8,
    dwLayerMask: u32,
    dwVisibleMask: u32,
    dwDamageMask: u32,
}

#[repr(C)]
struct TRACKMOUSEEVENT {
    cbSize: DWORD,
    dwFlags: DWORD,
    hwndTrack: HWND,
    dwHoverTime: DWORD,
}

#[repr(C)]
struct MINMAXINFO {
    ptReserved: POINT,
    ptMaxSize: POINT,
    ptMaxPosition: POINT,
    ptMinTrackSize: POINT,
    ptMaxTrackSize: POINT,
}

#[repr(C)]
struct WAVEFORMATEX {
    wFormatTag: u16,
    nChannels: u16,
    nSamplesPerSec: u32,
    nAvgBytesPerSec: u32,
    nBlockAlign: u16,
    wBitsPerSample: u16,
    cbSize: u16,
}

#[repr(C)]
struct WAVEHDR {
    lpData: *mut u8,
    dwBufferLength: DWORD,
    dwBytesRecorded: DWORD,
    dwUser: usize,
    dwFlags: DWORD,
    dwLoops: DWORD,
    lpNext: *mut WAVEHDR,
    reserved: usize,
}

#[repr(C)]
struct OPENFILENAMEW {
    lStructSize: DWORD,
    hwndOwner: HWND,
    hInstance: HINSTANCE,
    lpstrFilter: *const u16,
    lpstrCustomFilter: *mut u16,
    nMaxCustFilter: DWORD,
    nFilterIndex: DWORD,
    lpstrFile: *mut u16,
    nMaxFile: DWORD,
    lpstrFileTitle: *mut u16,
    nMaxFileTitle: DWORD,
    lpstrInitialDir: *const u16,
    lpstrTitle: *const u16,
    Flags: DWORD,
    nFileOffset: u16,
    nFileExtension: u16,
    lpstrDefExt: *const u16,
    lCustData: LPARAM,
    lpfnHook: *mut c_void,
    lpTemplateName: *const u16,
    pvReserved: *mut c_void,
    dwReserved: DWORD,
    FlagsEx: DWORD,
}

#[repr(C)]
struct GdiplusStartupInput {
    GdiplusVersion: u32,
    DebugEventCallback: *mut c_void,
    SuppressBackgroundThread: BOOL,
    SuppressExternalCodecs: BOOL,
}

#[repr(C)]
struct GpRect {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

#[repr(C)]
struct BitmapData {
    Width: u32,
    Height: u32,
    Stride: i32,
    PixelFormat: i32,
    Scan0: *mut u8,
    Reserved: usize,
}

#[repr(C)]
struct BITMAPINFOHEADER {
    biSize: u32,
    biWidth: i32,
    biHeight: i32,
    biPlanes: u16,
    biBitCount: u16,
    biCompression: u32,
    biSizeImage: u32,
    biXPelsPerMeter: i32,
    biYPelsPerMeter: i32,
    biClrUsed: u32,
    biClrImportant: u32,
}

// kernel32 is always linked by std, on both toolchains.
#[cfg_attr(windows, link(name = "kernel32"))]
extern "system" {
    fn LoadLibraryW(name: *const u16) -> HMODULE;
    fn GetProcAddress(m: HMODULE, name: *const u8) -> *const c_void;
    fn GetModuleHandleW(name: *const u16) -> HMODULE;
    fn GlobalAlloc(flags: UINT, bytes: usize) -> HGLOBAL;
    fn GlobalLock(h: HGLOBAL) -> *mut c_void;
    fn GlobalUnlock(h: HGLOBAL) -> BOOL;
    fn GlobalFree(h: HGLOBAL) -> HGLOBAL;
    fn GlobalSize(h: HGLOBAL) -> usize;
    fn OpenProcess(access: DWORD, inherit: BOOL, pid: DWORD) -> HANDLE;
    fn QueryFullProcessImageNameW(p: HANDLE, flags: DWORD, name: *mut u16, size: *mut DWORD) -> BOOL;
    fn CloseHandle(h: HANDLE) -> BOOL;
    fn GetUserDefaultLocaleName(name: *mut u16, len: i32) -> i32;
}

macro_rules! winapi {
    ($name:ident, $dll:literal { $( $f:ident : fn($($a:ty),*) $(-> $r:ty)? ;)* } optional { $( $of:ident : fn($($oa:ty),*) $(-> $or:ty)? ;)* }) => {
        struct $name {
            $( $f: unsafe extern "system" fn($($a),*) $(-> $r)?, )*
            $( $of: Option<unsafe extern "system" fn($($oa),*) $(-> $or)?>, )*
        }
        impl $name {
            unsafe fn load() -> Result<Self, String> {
                let lib = LoadLibraryW(wide($dll).as_ptr());
                if lib.is_null() {
                    return Err(format!("could not load {}", $dll));
                }
                Ok($name {
                    $( $f: {
                        let p = GetProcAddress(lib, concat!(stringify!($f), "\0").as_ptr());
                        if p.is_null() { return Err(format!("{} is missing {}", $dll, stringify!($f))); }
                        std::mem::transmute::<*const c_void, unsafe extern "system" fn($($a),*) $(-> $r)?>(p)
                    }, )*
                    $( $of: {
                        let p = GetProcAddress(lib, concat!(stringify!($of), "\0").as_ptr());
                        if p.is_null() { None } else { Some(std::mem::transmute::<*const c_void, unsafe extern "system" fn($($oa),*) $(-> $or)?>(p)) }
                    }, )*
                })
            }
        }
    };
}

type MONITORENUMPROC = unsafe extern "system" fn(HANDLE, HDC, *mut RECT, LPARAM) -> BOOL;

winapi!(User32, "user32.dll" {
    RegisterClassExW: fn(*const WNDCLASSEXW) -> ATOM;
    CreateWindowExW: fn(DWORD, *const u16, *const u16, DWORD, i32, i32, i32, i32, HWND, HMENU, HINSTANCE, *mut c_void) -> HWND;
    DefWindowProcW: fn(HWND, UINT, WPARAM, LPARAM) -> LRESULT;
    DestroyWindow: fn(HWND) -> BOOL;
    ShowWindow: fn(HWND, i32) -> BOOL;
    PeekMessageW: fn(*mut MSG, HWND, UINT, UINT, UINT) -> BOOL;
    TranslateMessage: fn(*const MSG) -> BOOL;
    DispatchMessageW: fn(*const MSG) -> LRESULT;
    PostQuitMessage: fn(i32);
    MsgWaitForMultipleObjects: fn(DWORD, *const HANDLE, BOOL, DWORD, DWORD) -> DWORD;
    LoadCursorW: fn(HINSTANCE, *const u16) -> HCURSOR;
    SetCursor: fn(HCURSOR) -> HCURSOR;
    GetClientRect: fn(HWND, *mut RECT) -> BOOL;
    GetDC: fn(HWND) -> HDC;
    ReleaseDC: fn(HWND, HDC) -> i32;
    ValidateRect: fn(HWND, *const RECT) -> BOOL;
    SetWindowPos: fn(HWND, HWND, i32, i32, i32, i32, UINT) -> BOOL;
    SetWindowTextW: fn(HWND, *const u16) -> BOOL;
    AdjustWindowRectEx: fn(*mut RECT, DWORD, BOOL, DWORD) -> BOOL;
    SystemParametersInfoW: fn(UINT, UINT, *mut c_void, UINT) -> BOOL;
    SetCapture: fn(HWND) -> HWND;
    ReleaseCapture: fn() -> BOOL;
    TrackMouseEvent: fn(*mut TRACKMOUSEEVENT) -> BOOL;
    GetKeyState: fn(i32) -> i16;
    OpenClipboard: fn(HWND) -> BOOL;
    CloseClipboard: fn() -> BOOL;
    EmptyClipboard: fn() -> BOOL;
    GetClipboardData: fn(UINT) -> HANDLE;
    SetClipboardData: fn(UINT, HANDLE) -> HANDLE;
    IsClipboardFormatAvailable: fn(UINT) -> BOOL;
    SetTimer: fn(HWND, usize, UINT, *mut c_void) -> usize;
    KillTimer: fn(HWND, usize) -> BOOL;
    MessageBoxW: fn(HWND, *const u16, *const u16, UINT) -> i32;
    IsIconic: fn(HWND) -> BOOL;
    RegisterHotKey: fn(HWND, i32, UINT, UINT) -> BOOL;
    UnregisterHotKey: fn(HWND, i32) -> BOOL;
    GetAsyncKeyState: fn(i32) -> i16;
} optional {
    SetWindowsHookExW: fn(i32, HOOKPROC, HINSTANCE, DWORD) -> HHOOK;
    UnhookWindowsHookEx: fn(HHOOK) -> BOOL;
    CallNextHookEx: fn(HHOOK, i32, WPARAM, LPARAM) -> LRESULT;
    GetForegroundWindow: fn() -> HWND;
    GetWindowThreadProcessId: fn(HWND, *mut DWORD) -> DWORD;
    MonitorFromWindow: fn(HWND, DWORD) -> HANDLE;
    GetMonitorInfoW: fn(HANDLE, *mut MONITORINFO) -> BOOL;
    GetWindowLongPtrW: fn(HWND, i32) -> isize;
    SetWindowLongPtrW: fn(HWND, i32, isize) -> isize;
    SetLayeredWindowAttributes: fn(HWND, u32, u8, DWORD) -> BOOL;
    EnumDisplayMonitors: fn(HDC, *const RECT, MONITORENUMPROC, LPARAM) -> BOOL;
    IsZoomed: fn(HWND) -> BOOL;
    SetProcessDpiAwarenessContext: fn(HANDLE) -> BOOL;
    SetProcessDPIAware: fn() -> BOOL;
    GetDpiForWindow: fn(HWND) -> UINT;
    GetDpiForSystem: fn() -> UINT;
    AdjustWindowRectExForDpi: fn(*mut RECT, DWORD, BOOL, DWORD, UINT) -> BOOL;
    SendMessageW: fn(HWND, UINT, WPARAM, LPARAM) -> LRESULT;
    CreateIconFromResourceEx: fn(*const u8, DWORD, BOOL, DWORD, i32, i32, UINT) -> HICON;
    ScreenToClient: fn(HWND, *mut POINT) -> BOOL;
    SetForegroundWindow: fn(HWND) -> BOOL;
    GetSystemMetricsForDpi: fn(i32, UINT) -> i32;
});

/// The tray icon's messages to the window.
const WM_TRAY: u32 = 0x8000 + 7;

thread_local! {
    /// Yui's own title bar: its height and the buttons in it (device px), for the hit
    /// test that lets the rest of it drag the window.
    static CAPTION: Cell<i32> = const { Cell::new(0) };
    static CAPTION_BUTTONS: Cell<[(i32, i32, i32, i32); 4]> = const { Cell::new([(0, 0, 0, 0); 4]) };
    /// The window is hidden in the tray; the icon shown there (made once).
    static TRAY: Cell<bool> = const { Cell::new(false) };
    static TRAY_ICON: Cell<HICON> = const { Cell::new(std::ptr::null_mut()) };
}

/// The tray icon for a window (Yui's icon at the small size).
unsafe fn tray_data(api: &Api, hwnd: HWND) -> NOTIFYICONDATAW {
    let mut d: NOTIFYICONDATAW = std::mem::zeroed();
    d.size = std::mem::size_of::<NOTIFYICONDATAW>() as DWORD;
    d.hwnd = hwnd;
    d.id = 1;
    d.flags = 0x1 | 0x2 | 0x4; // message, icon, tip
    d.callback = WM_TRAY;
    let mut icon = TRAY_ICON.with(|t| t.get());
    if icon.is_null() {
        let px = (16.0 * SCALE.with(|x| x.get()).max(1.0)).round() as u32;
        if let (Some(create), Some(data)) = (api.user.CreateIconFromResourceEx, super::icon_entry(ICON, px)) {
            icon = create(data.as_ptr(), data.len() as DWORD, 1, 0x0003_0000, px as i32, px as i32, 0);
            TRAY_ICON.with(|t| t.set(icon));
        }
    }
    d.icon = icon;
    for (i, c) in "Yui".encode_utf16().enumerate() {
        d.tip[i] = c;
    }
    d
}

/// Back out of the tray: the icon goes, the window comes up in front.
unsafe fn leave_tray(api: &Api, hwnd: HWND) {
    if TRAY.with(|t| t.replace(false)) {
        if let Some(notify) = api.shell.as_ref().and_then(|s| s.Shell_NotifyIconW) {
            let mut d = tray_data(api, hwnd);
            notify(2, &mut d); // NIM_DELETE
        }
    }
    (api.user.ShowWindow)(hwnd, 5); // SW_SHOW
    if let Some(f) = api.user.SetForegroundWindow {
        f(hwnd);
    }
}

/// Yui's icon: 16 to 64 px as bitmaps and 256 px as PNG.
const ICON: &[u8] = include_bytes!("../../assets/icon.ico");

/// Yui's icon on its window and in the taskbar, sized for the screen's scale.
unsafe fn set_icons(api: &Api, hwnd: HWND, dpi: u32) {
    let (Some(create), Some(send)) = (api.user.CreateIconFromResourceEx, api.user.SendMessageW) else { return };
    // ICON_BIG (the taskbar, the switcher), then ICON_SMALL (the title bar)
    for (which, base) in [(1usize, 32u32), (0, 16)] {
        let px = base * dpi.max(96) / 96;
        if let Some(data) = super::icon_entry(ICON, px) {
            let h = create(data.as_ptr(), data.len() as DWORD, 1, 0x0003_0000, px as i32, px as i32, 0);
            if !h.is_null() {
                send(hwnd, 0x0080, which as WPARAM, h as LPARAM);
            }
        }
    }
}

winapi!(Gdi32, "gdi32.dll" {
    ChoosePixelFormat: fn(HDC, *const PIXELFORMATDESCRIPTOR) -> i32;
    SetPixelFormat: fn(HDC, i32, *const PIXELFORMATDESCRIPTOR) -> BOOL;
    DescribePixelFormat: fn(HDC, i32, UINT, *mut PIXELFORMATDESCRIPTOR) -> i32;
    SwapBuffers: fn(HDC) -> BOOL;
    CreateSolidBrush: fn(u32) -> HBRUSH;
    GetDeviceCaps: fn(HDC, i32) -> i32;
} optional {});

winapi!(OpenGl32, "opengl32.dll" {
    wglCreateContext: fn(HDC) -> HGLRC;
    wglMakeCurrent: fn(HDC, HGLRC) -> BOOL;
    wglDeleteContext: fn(HGLRC) -> BOOL;
    wglGetProcAddress: fn(*const u8) -> *const c_void;
} optional {});

winapi!(Dwm, "dwmapi.dll" {} optional {
    DwmSetWindowAttribute: fn(HWND, DWORD, *const c_void, DWORD) -> i32;
    DwmFlush: fn() -> i32;
    DwmExtendFrameIntoClientArea: fn(HWND, *const MARGINS) -> i32;
});

#[repr(C)]
struct MARGINS {
    left: i32,
    right: i32,
    top: i32,
    bottom: i32,
}

/// The system tray's icon data (NOTIFYICONDATAW, as Windows Vista and later know it).
#[repr(C)]
struct NOTIFYICONDATAW {
    size: DWORD,
    hwnd: HWND,
    id: UINT,
    flags: UINT,
    callback: UINT,
    icon: HICON,
    tip: [u16; 128],
    state: DWORD,
    state_mask: DWORD,
    info: [u16; 256],
    version: UINT,
    info_title: [u16; 64],
    info_flags: DWORD,
    guid: [u8; 16],
    balloon_icon: HICON,
}

winapi!(Shell32, "shell32.dll" {} optional {
    DragAcceptFiles: fn(HWND, BOOL);
    DragQueryFileW: fn(HDROP, UINT, *mut u16, UINT) -> UINT;
    DragQueryPoint: fn(HDROP, *mut POINT) -> BOOL;
    DragFinish: fn(HDROP);
    ShellExecuteW: fn(HWND, *const u16, *const u16, *const u16, *const u16, i32) -> HINSTANCE;
    Shell_NotifyIconW: fn(DWORD, *mut NOTIFYICONDATAW) -> BOOL;
});

winapi!(Comdlg32, "comdlg32.dll" {} optional {
    GetOpenFileNameW: fn(*mut OPENFILENAMEW) -> BOOL;
});

winapi!(Winmm, "winmm.dll" {} optional {
    waveInGetNumDevs: fn() -> UINT;
    waveInOpen: fn(*mut HWAVEIN, UINT, *const WAVEFORMATEX, usize, usize, DWORD) -> UINT;
    waveInPrepareHeader: fn(HWAVEIN, *mut WAVEHDR, UINT) -> UINT;
    waveInUnprepareHeader: fn(HWAVEIN, *mut WAVEHDR, UINT) -> UINT;
    waveInAddBuffer: fn(HWAVEIN, *mut WAVEHDR, UINT) -> UINT;
    waveInStart: fn(HWAVEIN) -> UINT;
    waveInReset: fn(HWAVEIN) -> UINT;
    waveInClose: fn(HWAVEIN) -> UINT;
    waveOutOpen: fn(*mut HWAVEOUT, UINT, *const WAVEFORMATEX, usize, usize, DWORD) -> UINT;
    waveOutPrepareHeader: fn(HWAVEOUT, *mut WAVEHDR, UINT) -> UINT;
    waveOutUnprepareHeader: fn(HWAVEOUT, *mut WAVEHDR, UINT) -> UINT;
    waveOutWrite: fn(HWAVEOUT, *mut WAVEHDR, UINT) -> UINT;
    waveOutReset: fn(HWAVEOUT) -> UINT;
    waveOutClose: fn(HWAVEOUT) -> UINT;
    waveInGetDevCapsW: fn(usize, *mut WAVECAPS, UINT) -> UINT;
    waveOutGetNumDevs: fn() -> UINT;
    waveOutGetDevCapsW: fn(usize, *mut WAVECAPS, UINT) -> UINT;
});

/// WAVEINCAPSW and WAVEOUTCAPSW share their start (the name); the output one is four
/// bytes longer, so this is sized for it.
#[repr(C)]
struct WAVECAPS {
    mid: u16,
    pid: u16,
    driver: u32,
    name: [u16; 32],
    formats: u32,
    channels: u16,
    reserved: u16,
    support: u32,
}

unsafe extern "system" fn collect_monitors(m: HANDLE, _dc: HDC, _r: *mut RECT, data: LPARAM) -> BOOL {
    let v = &mut *(data as *mut Vec<HANDLE>);
    if v.len() < 16 {
        v.push(m);
    }
    1
}

winapi!(Gdiplus, "gdiplus.dll" {
    GdiplusStartup: fn(*mut usize, *const GdiplusStartupInput, *mut c_void) -> i32;
    GdipCreateBitmapFromFile: fn(*const u16, *mut HANDLE) -> i32;
    GdipGetImageWidth: fn(HANDLE, *mut u32) -> i32;
    GdipGetImageHeight: fn(HANDLE, *mut u32) -> i32;
    GdipGetImageThumbnail: fn(HANDLE, u32, u32, *mut HANDLE, *mut c_void, *mut c_void) -> i32;
    GdipBitmapLockBits: fn(HANDLE, *const GpRect, u32, i32, *mut BitmapData) -> i32;
    GdipBitmapUnlockBits: fn(HANDLE, *mut BitmapData) -> i32;
    GdipDisposeImage: fn(HANDLE) -> i32;
} optional {});

// ------------------------------------------------------------------ screen sharing (GDI)

#[repr(C)]
struct CURSORINFO {
    cbSize: DWORD,
    flags: DWORD,
    hCursor: HCURSOR,
    ptScreenPos: POINT,
}

#[repr(C)]
struct ICONINFO {
    fIcon: BOOL,
    xHotspot: DWORD,
    yHotspot: DWORD,
    hbmMask: HANDLE,
    hbmColor: HANDLE,
}

#[repr(C)]
struct BITMAPINFO {
    bmiHeader: BITMAPINFOHEADER,
    bmiColors: [u32; 4],
}

type WNDENUMPROC = unsafe extern "system" fn(HWND, LPARAM) -> BOOL;

winapi!(CapUser32, "user32.dll" {
    GetDC: fn(HWND) -> HDC;
    ReleaseDC: fn(HWND, HDC) -> i32;
    GetSystemMetrics: fn(i32) -> i32;
    GetWindowRect: fn(HWND, *mut RECT) -> BOOL;
    IsWindow: fn(HWND) -> BOOL;
    IsWindowVisible: fn(HWND) -> BOOL;
    IsIconic: fn(HWND) -> BOOL;
    GetCursorInfo: fn(*mut CURSORINFO) -> BOOL;
    GetIconInfo: fn(HICON, *mut ICONINFO) -> BOOL;
    DrawIconEx: fn(HDC, i32, i32, HICON, i32, i32, UINT, HBRUSH, UINT) -> BOOL;
    EnumWindows: fn(WNDENUMPROC, LPARAM) -> BOOL;
    GetWindowTextW: fn(HWND, *mut u16, i32) -> i32;
    GetWindowLongW: fn(HWND, i32) -> i32;
    GetWindow: fn(HWND, UINT) -> HWND;
} optional {
    PrintWindow: fn(HWND, HDC, UINT) -> BOOL;
});

winapi!(CapGdi32, "gdi32.dll" {
    CreateCompatibleDC: fn(HDC) -> HDC;
    DeleteDC: fn(HDC) -> BOOL;
    CreateDIBSection: fn(HDC, *const BITMAPINFO, UINT, *mut *mut c_void, HANDLE, DWORD) -> HANDLE;
    SelectObject: fn(HDC, HANDLE) -> HANDLE;
    DeleteObject: fn(HANDLE) -> BOOL;
    BitBlt: fn(HDC, i32, i32, i32, i32, HDC, i32, i32, DWORD) -> BOOL;
    StretchBlt: fn(HDC, i32, i32, i32, i32, HDC, i32, i32, i32, i32, DWORD) -> BOOL;
    SetStretchBltMode: fn(HDC, i32) -> i32;
    SetBrushOrgEx: fn(HDC, i32, i32, *mut POINT) -> BOOL;
    GdiFlush: fn() -> BOOL;
} optional {});

winapi!(CapDwm, "dwmapi.dll" {} optional {
    DwmGetWindowAttribute: fn(HWND, DWORD, *mut c_void, DWORD) -> i32;
});

winapi!(CapTime, "winmm.dll" {} optional {
    timeBeginPeriod: fn(UINT) -> UINT;
    timeEndPeriod: fn(UINT) -> UINT;
});

const SM_CXSCREEN: i32 = 0;
const SM_CYSCREEN: i32 = 1;
const SM_CXCURSOR: i32 = 13;
const SRCCOPY: u32 = 0x00CC_0020;
const HALFTONE: i32 = 4;
const PW_RENDERFULLCONTENT: u32 = 2;
const DWMWA_EXTENDED_FRAME_BOUNDS: u32 = 9;
const DWMWA_CLOAKED: u32 = 14;
const CURSOR_SHOWING: u32 = 1;
const DI_NORMAL: u32 = 3;
const GW_OWNER: u32 = 4;
const GWL_EXSTYLE: i32 = -20;
const WS_EX_TOOLWINDOW: u32 = 0x80;

/// A 32-bit top-down DIB selected into its own memory DC.
struct Dib {
    dc: HDC,
    bmp: HANDLE,
    old: HANDLE,
    bits: *mut u8,
    w: i32,
    h: i32,
}

/// GDI capture of the primary screen or one window, on the capture thread. The
/// picture is scaled into a DIB no larger than 1920x1080 (HALFTONE filtering) and the
/// pointer is drawn in.
struct GdiGrab {
    u: CapUser32,
    g: CapGdi32,
    dwm: Option<CapDwm>,
    time: Option<CapTime>,
    window: Option<HWND>,
    out: Option<Dib>,
    scratch: Option<Dib>,
}

impl GdiGrab {
    unsafe fn new(src: &ShareSource) -> Option<GdiGrab> {
        let u = CapUser32::load().ok()?;
        let g = CapGdi32::load().ok()?;
        let window = match src {
            ShareSource::Screen => None,
            ShareSource::Window { id, .. } => {
                let h = *id as usize as HWND;
                if (u.IsWindow)(h) == 0 {
                    return None;
                }
                Some(h)
            }
        };
        let time = CapTime::load().ok();
        // a 1 ms timer resolution keeps the 30 Hz schedule even
        if let Some(f) = time.as_ref().and_then(|t| t.timeBeginPeriod) {
            f(1);
        }
        Some(GdiGrab { u, g, dwm: CapDwm::load().ok(), time, window, out: None, scratch: None })
    }

    unsafe fn dib(&self, slot: &mut Option<Dib>, w: i32, h: i32) -> bool {
        if let Some(d) = slot {
            if d.w == w && d.h == h {
                return true;
            }
        }
        if let Some(d) = slot.take() {
            self.free(d);
        }
        let screen = (self.u.GetDC)(std::ptr::null_mut());
        if screen.is_null() {
            return false;
        }
        let dc = (self.g.CreateCompatibleDC)(screen);
        let bi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: 0,
                biSizeImage: 0,
                biXPelsPerMeter: 0,
                biYPelsPerMeter: 0,
                biClrUsed: 0,
                biClrImportant: 0,
            },
            bmiColors: [0; 4],
        };
        let mut bits: *mut c_void = std::ptr::null_mut();
        let bmp = (self.g.CreateDIBSection)(screen, &bi, 0, &mut bits, std::ptr::null_mut(), 0);
        (self.u.ReleaseDC)(std::ptr::null_mut(), screen);
        if dc.is_null() || bmp.is_null() || bits.is_null() {
            if !bmp.is_null() {
                (self.g.DeleteObject)(bmp);
            }
            if !dc.is_null() {
                (self.g.DeleteDC)(dc);
            }
            return false;
        }
        let old = (self.g.SelectObject)(dc, bmp);
        (self.g.SetStretchBltMode)(dc, HALFTONE);
        (self.g.SetBrushOrgEx)(dc, 0, 0, std::ptr::null_mut());
        *slot = Some(Dib { dc, bmp, old, bits: bits as *mut u8, w, h });
        true
    }

    unsafe fn free(&self, d: Dib) {
        (self.g.SelectObject)(d.dc, d.old);
        (self.g.DeleteObject)(d.bmp);
        (self.g.DeleteDC)(d.dc);
    }

    /// Scale `src` (a rect of `sdc`) into the output DIB.
    unsafe fn blit(&mut self, sdc: HDC, sx: i32, sy: i32, sw: i32, sh: i32) -> bool {
        let (tw, th) = capture::fit(sw.max(0) as u32, sh.max(0) as u32);
        if tw == 0 {
            return false;
        }
        let mut out = self.out.take();
        if !self.dib(&mut out, tw as i32, th as i32) {
            return false;
        }
        let d = out.as_ref().unwrap();
        let ok = if tw as i32 == sw && th as i32 == sh {
            (self.g.BitBlt)(d.dc, 0, 0, sw, sh, sdc, sx, sy, SRCCOPY)
        } else {
            (self.g.StretchBlt)(d.dc, 0, 0, tw as i32, th as i32, sdc, sx, sy, sw, sh, SRCCOPY)
        };
        self.out = out;
        ok != 0
    }

    /// Draw the pointer into the output, given which part of the screen it shows.
    unsafe fn pointer(&self, sx: i32, sy: i32, sw: i32, sh: i32) {
        let Some(d) = self.out.as_ref() else { return };
        let mut ci = CURSORINFO { cbSize: std::mem::size_of::<CURSORINFO>() as u32, flags: 0, hCursor: std::ptr::null_mut(), ptScreenPos: POINT::default() };
        if (self.u.GetCursorInfo)(&mut ci) == 0 || ci.flags & CURSOR_SHOWING == 0 || ci.hCursor.is_null() {
            return;
        }
        let mut ii = ICONINFO { fIcon: 0, xHotspot: 0, yHotspot: 0, hbmMask: std::ptr::null_mut(), hbmColor: std::ptr::null_mut() };
        if (self.u.GetIconInfo)(ci.hCursor, &mut ii) == 0 {
            return;
        }
        if !ii.hbmMask.is_null() {
            (self.g.DeleteObject)(ii.hbmMask);
        }
        if !ii.hbmColor.is_null() {
            (self.g.DeleteObject)(ii.hbmColor);
        }
        let (px, py) = (ci.ptScreenPos.x - sx, ci.ptScreenPos.y - sy);
        if px < 0 || py < 0 || px >= sw || py >= sh {
            return;
        }
        let k = d.w as f32 / sw.max(1) as f32;
        let size = ((self.u.GetSystemMetrics)(SM_CXCURSOR) as f32 * k).round().max(10.0) as i32;
        let x = ((px - ii.xHotspot as i32) as f32 * k).round() as i32;
        let y = ((py - ii.yHotspot as i32) as f32 * k).round() as i32;
        (self.u.DrawIconEx)(d.dc, x, y, ci.hCursor, size, size, 0, std::ptr::null_mut(), DI_NORMAL);
    }
}

impl capture::Grabber for GdiGrab {
    fn grab(&mut self, out: &mut Vec<u8>) -> capture::Grab {
        use capture::Grab;
        unsafe {
            match self.window {
                None => {
                    let sw = (self.u.GetSystemMetrics)(SM_CXSCREEN);
                    let sh = (self.u.GetSystemMetrics)(SM_CYSCREEN);
                    let screen = (self.u.GetDC)(std::ptr::null_mut());
                    if screen.is_null() {
                        return Grab::Gone;
                    }
                    let ok = self.blit(screen, 0, 0, sw, sh);
                    (self.u.ReleaseDC)(std::ptr::null_mut(), screen);
                    if !ok {
                        return Grab::Gone;
                    }
                    self.pointer(0, 0, sw, sh);
                }
                Some(hwnd) => {
                    if (self.u.IsWindow)(hwnd) == 0 {
                        return Grab::Gone;
                    }
                    if (self.u.IsIconic)(hwnd) != 0 {
                        return Grab::Same;
                    }
                    let mut wr = RECT::default();
                    if (self.u.GetWindowRect)(hwnd, &mut wr) == 0 {
                        return Grab::Gone;
                    }
                    let (ww, wh) = (wr.right - wr.left, wr.bottom - wr.top);
                    if ww <= 0 || wh <= 0 || ww > 7680 || wh > 7680 {
                        return Grab::Same;
                    }
                    // the visible frame, without the invisible resize borders
                    let mut vis = wr;
                    if let Some(f) = self.dwm.as_ref().and_then(|d| d.DwmGetWindowAttribute) {
                        let mut r = RECT::default();
                        if f(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut RECT as *mut c_void, std::mem::size_of::<RECT>() as u32) == 0 && r.right > r.left && r.bottom > r.top {
                            vis = r;
                        }
                    }
                    let (ox, oy) = ((vis.left - wr.left).clamp(0, ww - 1), (vis.top - wr.top).clamp(0, wh - 1));
                    let (vw, vh) = ((vis.right - vis.left).min(ww - ox), (vis.bottom - vis.top).min(wh - oy));
                    let printed = match self.u.PrintWindow {
                        Some(pw) => {
                            let mut sc = self.scratch.take();
                            let ok = self.dib(&mut sc, ww, wh) && pw(hwnd, sc.as_ref().unwrap().dc, PW_RENDERFULLCONTENT) != 0;
                            if ok {
                                let sdc = sc.as_ref().unwrap().dc;
                                let ok2 = self.blit(sdc, ox, oy, vw, vh);
                                self.scratch = sc;
                                ok2
                            } else {
                                self.scratch = sc;
                                false
                            }
                        }
                        None => false,
                    };
                    if !printed {
                        // fall back to what is on screen where the window is
                        let screen = (self.u.GetDC)(std::ptr::null_mut());
                        if screen.is_null() {
                            return Grab::Gone;
                        }
                        let ok = self.blit(screen, vis.left, vis.top, vw, vh);
                        (self.u.ReleaseDC)(std::ptr::null_mut(), screen);
                        if !ok {
                            return Grab::Gone;
                        }
                    }
                    self.pointer(vis.left, vis.top, vw, vh);
                }
            }
            (self.g.GdiFlush)();
            let Some(d) = self.out.as_ref() else { return Grab::Gone };
            let n = (d.w * d.h * 4) as usize;
            out.clear();
            out.extend_from_slice(std::slice::from_raw_parts(d.bits, n));
            Grab::Frame(d.w as u32, d.h as u32)
        }
    }
}

impl Drop for GdiGrab {
    fn drop(&mut self) {
        unsafe {
            if let Some(d) = self.out.take() {
                self.free(d);
            }
            if let Some(d) = self.scratch.take() {
                self.free(d);
            }
            if let Some(f) = self.time.as_ref().and_then(|t| t.timeEndPeriod) {
                f(1);
            }
        }
    }
}

/// Secure random bytes from the system (BCryptGenRandom, system preferred RNG).
pub fn os_random(buf: &mut [u8]) -> bool {
    type GenRandom = unsafe extern "system" fn(*mut c_void, *mut u8, u32, u32) -> i32;
    const BCRYPT_USE_SYSTEM_PREFERRED_RNG: u32 = 2;
    unsafe {
        let lib = LoadLibraryW(wide("bcrypt.dll").as_ptr());
        if lib.is_null() {
            return false;
        }
        let p = GetProcAddress(lib, b"BCryptGenRandom\0".as_ptr());
        if p.is_null() {
            return false;
        }
        let f: GenRandom = std::mem::transmute::<*const c_void, GenRandom>(p);
        buf.chunks_mut(1 << 16).all(|c| f(std::ptr::null_mut(), c.as_mut_ptr(), c.len() as u32, BCRYPT_USE_SYSTEM_PREFERRED_RNG) == 0)
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Guid {
    d1: u32,
    d2: u16,
    d3: u16,
    d4: [u8; 8],
}

const fn guid(d1: u32, d2: u16, d3: u16, d4: [u8; 8]) -> Guid {
    Guid { d1, d2, d3, d4 }
}

/// Decode any sound the system can (MP3, AAC, WMA, FLAC...) with Media Foundation's
/// source reader, as 44.1 kHz stereo (at most ten minutes). Runs on a worker thread;
/// every interface is released and Media Foundation shut down again before it returns.
pub fn decode_media(path: &std::path::Path) -> Option<Vec<i16>> {
    type Hr = i32;
    type CoInit = unsafe extern "system" fn(*mut c_void, u32) -> Hr;
    type CoUninit = unsafe extern "system" fn();
    type MfStartup = unsafe extern "system" fn(u32, u32) -> Hr;
    type MfShutdown = unsafe extern "system" fn() -> Hr;
    type MfCreateMediaType = unsafe extern "system" fn(*mut *mut c_void) -> Hr;
    type MfCreateReader = unsafe extern "system" fn(*const u16, *mut c_void, *mut *mut c_void) -> Hr;
    type Release = unsafe extern "system" fn(*mut c_void) -> u32;
    type SetGuid = unsafe extern "system" fn(*mut c_void, *const Guid, *const Guid) -> Hr;
    type SetU32 = unsafe extern "system" fn(*mut c_void, *const Guid, u32) -> Hr;
    type GetU32 = unsafe extern "system" fn(*mut c_void, *const Guid, *mut u32) -> Hr;
    type SetSelection = unsafe extern "system" fn(*mut c_void, u32, BOOL) -> Hr;
    type SetType = unsafe extern "system" fn(*mut c_void, u32, *mut u32, *mut c_void) -> Hr;
    type GetType = unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> Hr;
    type ReadSample = unsafe extern "system" fn(*mut c_void, u32, u32, *mut u32, *mut u32, *mut i64, *mut *mut c_void) -> Hr;
    type Contiguous = unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> Hr;
    type Lock = unsafe extern "system" fn(*mut c_void, *mut *mut u8, *mut u32, *mut u32) -> Hr;
    type Unlock = unsafe extern "system" fn(*mut c_void) -> Hr;
    const MT_MAJOR: Guid = guid(0x48eb_a18e, 0xf8c9, 0x4687, [0xbf, 0x11, 0x0a, 0x74, 0xc9, 0xf9, 0x6a, 0x8f]);
    const MT_SUBTYPE: Guid = guid(0xf7e3_4c9a, 0x42e8, 0x4714, [0xb7, 0x4b, 0xcb, 0x29, 0xd7, 0x2c, 0x35, 0xe5]);
    const AUDIO: Guid = guid(0x7364_7561, 0x0000, 0x0010, [0x80, 0x00, 0x00, 0xaa, 0x00, 0x38, 0x9b, 0x71]);
    const PCM: Guid = guid(0x0000_0001, 0x0000, 0x0010, [0x80, 0x00, 0x00, 0xaa, 0x00, 0x38, 0x9b, 0x71]);
    const BITS: Guid = guid(0xf2de_b57f, 0x40fa, 0x4764, [0xaa, 0x33, 0xed, 0x4f, 0x2d, 0x1f, 0xf6, 0x69]);
    const RATE: Guid = guid(0x5fae_eae7, 0x0290, 0x4c31, [0x9e, 0x8a, 0xc5, 0x34, 0xf6, 0x8d, 0x9d, 0xba]);
    const CHANNELS: Guid = guid(0x37e4_8bf5, 0x645e, 0x4c5b, [0x89, 0xde, 0xad, 0xa9, 0xe2, 0x9b, 0x69, 0x6a]);
    const FIRST_AUDIO: u32 = 0xFFFF_FFFD;
    const ALL_STREAMS: u32 = 0xFFFF_FFFE;
    const END_OF_STREAM: u32 = 0x2;
    unsafe fn vt<T: Copy>(obj: *mut c_void, i: usize) -> T {
        let table = *(obj as *const *const usize);
        std::mem::transmute_copy::<usize, T>(&*table.add(i))
    }
    unsafe fn release(obj: *mut c_void) {
        if !obj.is_null() {
            vt::<Release>(obj, 2)(obj);
        }
    }
    unsafe {
        let ole = LoadLibraryW(wide("ole32.dll").as_ptr());
        let plat = LoadLibraryW(wide("mfplat.dll").as_ptr());
        let rw = LoadLibraryW(wide("mfreadwrite.dll").as_ptr());
        if ole.is_null() || plat.is_null() || rw.is_null() {
            return None;
        }
        let get = |m: HMODULE, n: &[u8]| -> Option<*const c_void> {
            let p = GetProcAddress(m, n.as_ptr());
            if p.is_null() {
                None
            } else {
                Some(p)
            }
        };
        let co_init: CoInit = std::mem::transmute(get(ole, b"CoInitializeEx\0")?);
        let co_uninit: CoUninit = std::mem::transmute(get(ole, b"CoUninitialize\0")?);
        let startup: MfStartup = std::mem::transmute(get(plat, b"MFStartup\0")?);
        let shutdown: MfShutdown = std::mem::transmute(get(plat, b"MFShutdown\0")?);
        let make_type: MfCreateMediaType = std::mem::transmute(get(plat, b"MFCreateMediaType\0")?);
        let make_reader: MfCreateReader = std::mem::transmute(get(rw, b"MFCreateSourceReaderFromURL\0")?);
        let co = co_init(std::ptr::null_mut(), 0) >= 0;
        if startup(0x0002_0070, 0) < 0 {
            if co {
                co_uninit();
            }
            return None;
        }
        let mut out: Option<Vec<i16>> = None;
        let mut reader: *mut c_void = std::ptr::null_mut();
        let url = wide(&path.to_string_lossy());
        if make_reader(url.as_ptr(), std::ptr::null_mut(), &mut reader) >= 0 && !reader.is_null() {
            // only the first sound stream, decoded to 16 bit PCM
            vt::<SetSelection>(reader, 4)(reader, ALL_STREAMS, 0);
            vt::<SetSelection>(reader, 4)(reader, FIRST_AUDIO, 1);
            let mut want: *mut c_void = std::ptr::null_mut();
            if make_type(&mut want) >= 0 && !want.is_null() {
                vt::<SetGuid>(want, 24)(want, &MT_MAJOR, &AUDIO);
                vt::<SetGuid>(want, 24)(want, &MT_SUBTYPE, &PCM);
                vt::<SetU32>(want, 21)(want, &BITS, 16);
                let ok = vt::<SetType>(reader, 7)(reader, FIRST_AUDIO, std::ptr::null_mut(), want) >= 0;
                release(want);
                // what it really gives: its rate and channels
                let mut got: *mut c_void = std::ptr::null_mut();
                if ok && vt::<GetType>(reader, 6)(reader, FIRST_AUDIO, &mut got) >= 0 && !got.is_null() {
                    let (mut rate, mut ch, mut bits) = (0u32, 0u32, 0u32);
                    vt::<GetU32>(got, 7)(got, &RATE, &mut rate);
                    vt::<GetU32>(got, 7)(got, &CHANNELS, &mut ch);
                    vt::<GetU32>(got, 7)(got, &BITS, &mut bits);
                    release(got);
                    if (4_000..=192_000).contains(&rate) && (1..=8).contains(&ch) && bits == 16 {
                        let limit = crate::audio::MAX_FRAMES * rate as usize / crate::audio::RATE as usize * ch as usize;
                        let mut raw: Vec<i16> = Vec::new();
                        loop {
                            let (mut idx, mut flags, mut ts) = (0u32, 0u32, 0i64);
                            let mut sample: *mut c_void = std::ptr::null_mut();
                            if vt::<ReadSample>(reader, 9)(reader, FIRST_AUDIO, 0, &mut idx, &mut flags, &mut ts, &mut sample) < 0 {
                                release(sample);
                                break;
                            }
                            if !sample.is_null() {
                                let mut buf: *mut c_void = std::ptr::null_mut();
                                if vt::<Contiguous>(sample, 41)(sample, &mut buf) >= 0 && !buf.is_null() {
                                    let (mut p, mut max, mut len) = (std::ptr::null_mut::<u8>(), 0u32, 0u32);
                                    if vt::<Lock>(buf, 3)(buf, &mut p, &mut max, &mut len) >= 0 && !p.is_null() {
                                        let n = (len as usize / 2).min(limit.saturating_sub(raw.len()));
                                        let bytes = std::slice::from_raw_parts(p, n * 2);
                                        raw.extend(bytes.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])));
                                        vt::<Unlock>(buf, 4)(buf);
                                    }
                                    release(buf);
                                }
                                release(sample);
                            }
                            if flags & END_OF_STREAM != 0 || raw.len() >= limit {
                                break;
                            }
                        }
                        let frames = raw.len() / ch as usize;
                        if frames > 0 {
                            let mut st: Vec<f32> = Vec::with_capacity(frames * 2);
                            for f in 0..frames {
                                let l = raw[f * ch as usize] as f32 / 32768.0;
                                let r = if ch >= 2 { raw[f * ch as usize + 1] as f32 / 32768.0 } else { l };
                                st.push(l);
                                st.push(r);
                            }
                            out = Some(crate::audio::resample_stereo(&st, rate));
                        }
                    }
                }
            }
            release(reader);
        }
        shutdown();
        if co {
            co_uninit();
        }
        out
    }
}

winapi!(WinHttp, "winhttp.dll" {
    WinHttpOpen: fn(*const u16, DWORD, *const u16, *const u16, DWORD) -> HANDLE;
    WinHttpConnect: fn(HANDLE, *const u16, u16, DWORD) -> HANDLE;
    WinHttpOpenRequest: fn(HANDLE, *const u16, *const u16, *const u16, *const u16, *const *const u16, DWORD) -> HANDLE;
    WinHttpSendRequest: fn(HANDLE, *const u16, DWORD, *mut c_void, DWORD, DWORD, usize) -> BOOL;
    WinHttpReceiveResponse: fn(HANDLE, *mut c_void) -> BOOL;
    WinHttpQueryHeaders: fn(HANDLE, DWORD, *const u16, *mut c_void, *mut DWORD, *mut DWORD) -> BOOL;
    WinHttpQueryDataAvailable: fn(HANDLE, *mut DWORD) -> BOOL;
    WinHttpReadData: fn(HANDLE, *mut c_void, DWORD, *mut DWORD) -> BOOL;
    WinHttpSetTimeouts: fn(HANDLE, i32, i32, i32, i32) -> BOOL;
    WinHttpCloseHandle: fn(HANDLE) -> BOOL;
    WinHttpSetOption: fn(HANDLE, DWORD, *mut c_void, DWORD) -> BOOL;
} optional {});

/// GET https://{host}{path} with WinHTTP (the system's proxy settings, TLS checked by
/// Windows), at most `limit` bytes. Redirects are never followed here: they come back
/// as where they point, for the caller to check before going on.
pub fn https_get(host: &str, path: &str, limit: usize) -> Result<super::Fetched, String> {
    const ACCESS_AUTOMATIC: DWORD = 4;
    const ACCESS_DEFAULT: DWORD = 0;
    const FLAG_SECURE: DWORD = 0x0080_0000;
    const QUERY_STATUS: DWORD = 19 | 0x2000_0000;
    const QUERY_LOCATION: DWORD = 33;
    const OPTION_REDIRECT_POLICY: DWORD = 88;
    let limit = limit.min(16 << 20);
    unsafe {
        let api = WinHttp::load()?;
        let agent = wide("Yui");
        let mut session = (api.WinHttpOpen)(agent.as_ptr(), ACCESS_AUTOMATIC, std::ptr::null(), std::ptr::null(), 0);
        if session.is_null() {
            session = (api.WinHttpOpen)(agent.as_ptr(), ACCESS_DEFAULT, std::ptr::null(), std::ptr::null(), 0);
        }
        if session.is_null() {
            return Err("the network could not be opened".into());
        }
        (api.WinHttpSetTimeouts)(session, 8000, 8000, 8000, 10000);
        let close = |h: HANDLE| {
            if !h.is_null() {
                (api.WinHttpCloseHandle)(h);
            }
        };
        let whost = wide(host);
        let conn = (api.WinHttpConnect)(session, whost.as_ptr(), 443, 0);
        if conn.is_null() {
            close(session);
            return Err("could not reach the server".into());
        }
        let verb = wide("GET");
        let wpath = wide(path);
        let req = (api.WinHttpOpenRequest)(conn, verb.as_ptr(), wpath.as_ptr(), std::ptr::null(), std::ptr::null(), std::ptr::null(), FLAG_SECURE);
        if !req.is_null() {
            let mut never: DWORD = 0;
            (api.WinHttpSetOption)(req, OPTION_REDIRECT_POLICY, &mut never as *mut DWORD as *mut c_void, 4);
        }
        let mut out = Vec::new();
        let mut moved: Option<String> = None;
        let mut result: Result<(), String> = Ok(());
        if req.is_null() || (api.WinHttpSendRequest)(req, std::ptr::null(), 0, std::ptr::null_mut(), 0, 0, 0) == 0 || (api.WinHttpReceiveResponse)(req, std::ptr::null_mut()) == 0 {
            result = Err("the server did not answer".into());
        } else {
            let mut status: DWORD = 0;
            let mut len: DWORD = 4;
            (api.WinHttpQueryHeaders)(req, QUERY_STATUS, std::ptr::null(), &mut status as *mut DWORD as *mut c_void, &mut len, std::ptr::null_mut());
            if matches!(status, 301 | 302 | 303 | 307 | 308) {
                let mut buf = vec![0u16; 2048];
                let mut blen: DWORD = (buf.len() * 2) as DWORD;
                if (api.WinHttpQueryHeaders)(req, QUERY_LOCATION, std::ptr::null(), buf.as_mut_ptr() as *mut c_void, &mut blen, std::ptr::null_mut()) != 0 {
                    moved = Some(String::from_utf16_lossy(&buf[..(blen as usize / 2).min(buf.len())]));
                } else {
                    result = Err("it moved somewhere unsaid".into());
                }
            } else if status != 200 {
                result = Err(if status == 404 { "that is gone".into() } else { format!("the server said {status}") });
            } else {
                loop {
                    let mut avail: DWORD = 0;
                    if (api.WinHttpQueryDataAvailable)(req, &mut avail) == 0 || avail == 0 {
                        break;
                    }
                    let want = (avail as usize).min(64 << 10);
                    let at = out.len();
                    if at + want > limit {
                        result = Err("the answer was too large".into());
                        break;
                    }
                    out.resize(at + want, 0);
                    let mut got: DWORD = 0;
                    if (api.WinHttpReadData)(req, out[at..].as_mut_ptr() as *mut c_void, want as DWORD, &mut got) == 0 {
                        out.truncate(at);
                        break;
                    }
                    out.truncate(at + got as usize);
                    if got == 0 {
                        break;
                    }
                }
            }
        }
        close(req);
        close(conn);
        close(session);
        result.map(|_| match moved {
            Some(url) => super::Fetched::Moved(url),
            None => super::Fetched::Body(out),
        })
    }
}

unsafe extern "system" fn collect_windows(hwnd: HWND, lp: LPARAM) -> BOOL {
    let v = &mut *(lp as *mut Vec<HWND>);
    if v.len() < 1024 {
        v.push(hwnd);
    }
    1
}

struct Api {
    user: User32,
    gdi: Gdi32,
    gl: OpenGl32,
    dwm: Option<Dwm>,
    shell: Option<Shell32>,
    dlg: Option<Comdlg32>,
    mm: Option<Winmm>,
    opengl_module: HMODULE,
}

const CS_VREDRAW: u32 = 0x1;
const CS_HREDRAW: u32 = 0x2;
const CS_OWNDC: u32 = 0x20;
const WS_OVERLAPPEDWINDOW: u32 = 0x00CF_0000;
const WS_EX_APPWINDOW: u32 = 0x0004_0000;
const SW_SHOWDEFAULT: i32 = 10;
const PM_REMOVE: u32 = 1;
const QS_ALLINPUT: u32 = 0x04FF;
const WM_DESTROY: u32 = 0x0002;
const WM_SIZE: u32 = 0x0005;
const WM_SETFOCUS: u32 = 0x0007;
const WM_KILLFOCUS: u32 = 0x0008;
const WM_PAINT: u32 = 0x000F;
const WM_CLOSE: u32 = 0x0010;
const WM_QUIT: u32 = 0x0012;
const WM_ERASEBKGND: u32 = 0x0014;
const WM_SETCURSOR: u32 = 0x0020;
const WM_GETMINMAXINFO: u32 = 0x0024;
const WM_KEYDOWN: u32 = 0x0100;
const WM_KEYUP: u32 = 0x0101;
const WM_CHAR: u32 = 0x0102;
const WM_SYSKEYDOWN: u32 = 0x0104;
const WM_SYSKEYUP: u32 = 0x0105;
const WM_SYSCHAR: u32 = 0x0106;
const WM_TIMER: u32 = 0x0113;
const WM_MOUSEMOVE: u32 = 0x0200;
const WM_LBUTTONDOWN: u32 = 0x0201;
const WM_LBUTTONUP: u32 = 0x0202;
const WM_RBUTTONDOWN: u32 = 0x0204;
const WM_RBUTTONUP: u32 = 0x0205;
const WM_MBUTTONDOWN: u32 = 0x0207;
const WM_MBUTTONUP: u32 = 0x0208;
const WM_MOUSEWHEEL: u32 = 0x020A;
const WM_MOUSEHWHEEL: u32 = 0x020E;
const WM_ENTERSIZEMOVE: u32 = 0x0231;
const WM_EXITSIZEMOVE: u32 = 0x0232;
const WM_DROPFILES: u32 = 0x0233;
const WM_MOUSELEAVE: u32 = 0x02A3;
const WM_DPICHANGED: u32 = 0x02E0;
const WM_HOTKEY: u32 = 0x0312;
const MOD_ALT: u32 = 0x1;
const MOD_CONTROL: u32 = 0x2;
const MOD_SHIFT: u32 = 0x4;
const MOD_NOREPEAT: u32 = 0x4000;
/// Global shortcut ids start here (the app range), one per registered combination.
const HOTKEY_ID0: i32 = 0xB100;
const WM_XBUTTONDOWN: u32 = 0x020B;
const WM_XBUTTONUP: u32 = 0x020C;
const WH_MOUSE_LL: i32 = 14;

#[repr(C)]
struct MONITORINFO {
    size: DWORD,
    monitor: RECT,
    work: RECT,
    flags: DWORD,
}

/// The file name of the program that owns a window ("player.exe"), lower case.
unsafe fn window_exe(api: &Api, hwnd: HWND) -> Option<String> {
    let get_pid = api.user.GetWindowThreadProcessId?;
    let mut pid: DWORD = 0;
    get_pid(hwnd, &mut pid);
    if pid == 0 {
        return None;
    }
    // PROCESS_QUERY_LIMITED_INFORMATION: the name and nothing else
    let h = OpenProcess(0x1000, 0, pid);
    if h.is_null() {
        return None;
    }
    let mut buf = [0u16; 520];
    let mut n: DWORD = buf.len() as DWORD;
    let ok = QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut n) != 0;
    CloseHandle(h);
    if !ok {
        return None;
    }
    let path = String::from_utf16_lossy(&buf[..n as usize]);
    path.rsplit(['\\', '/']).next().map(|f| f.to_lowercase())
}

/// A window's title: printable characters only, kept short.
unsafe fn window_title(u: &CapUser32, hwnd: HWND) -> String {
    let mut buf = [0u16; 256];
    let n = (u.GetWindowTextW)(hwnd, buf.as_mut_ptr(), buf.len() as i32);
    if n <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..(n as usize).min(buf.len())]).chars().filter(|c| !c.is_control()).take(60).collect::<String>().trim().to_string()
}

/// Programs that are full screen without being games.
const NOT_GAMES: [&str; 22] = [
    "explorer.exe",
    "chrome.exe",
    "msedge.exe",
    "firefox.exe",
    "opera.exe",
    "brave.exe",
    "vivaldi.exe",
    "vlc.exe",
    "mpv.exe",
    "mpc-hc64.exe",
    "potplayermini64.exe",
    "powerpnt.exe",
    "winword.exe",
    "excel.exe",
    "teams.exe",
    "ms-teams.exe",
    "discord.exe",
    "obs64.exe",
    "spotify.exe",
    "applicationframehost.exe",
    "code.exe",
    "yui.exe",
];

#[repr(C)]
struct MSLLHOOKSTRUCT {
    pt: POINT,
    mouse_data: DWORD,
    flags: DWORD,
    time: DWORD,
    extra: usize,
}
const SIZE_MINIMIZED: usize = 1;
const HTCLIENT: u16 = 1;
const TME_LEAVE: u32 = 2;
const SPI_GETWORKAREA: u32 = 0x30;
const SWP_NOZORDER: u32 = 0x4;
const SWP_NOACTIVATE: u32 = 0x10;
const GMEM_MOVEABLE: u32 = 0x2;
const CF_UNICODETEXT: u32 = 13;
const CF_DIB: u32 = 8;
const LOGPIXELSX: i32 = 88;
const WHDR_DONE: u32 = 1;
const WAVE_MAPPER: u32 = 0xFFFF_FFFF;

fn loword(x: usize) -> u16 {
    (x & 0xffff) as u16
}
fn hiword(x: usize) -> u16 {
    ((x >> 16) & 0xffff) as u16
}
fn x_lparam(l: LPARAM) -> i32 {
    (l & 0xffff) as u16 as i16 as i32
}
fn y_lparam(l: LPARAM) -> i32 {
    ((l >> 16) & 0xffff) as u16 as i16 as i32
}

/// Show an error dialog (used before/without a window).
pub fn message_box(title: &str, text: &str) {
    unsafe {
        let lib = LoadLibraryW(wide("user32.dll").as_ptr());
        if lib.is_null() {
            return;
        }
        let p = GetProcAddress(lib, b"MessageBoxW\0".as_ptr());
        if p.is_null() {
            return;
        }
        let f: unsafe extern "system" fn(HWND, *const u16, *const u16, UINT) -> i32 = std::mem::transmute(p);
        f(std::ptr::null_mut(), wide(text).as_ptr(), wide(title).as_ptr(), 0x10);
    }
}

// ------------------------------------------------------------------ audio

struct MicCapture {
    hwi: HWAVEIN,
    bufs: Vec<Box<[i16]>>,
    hdrs: Vec<Box<WAVEHDR>>,
    level: f32,
}

struct Speaker {
    hwo: HWAVEOUT,
    playing: Vec<(Box<[i16]>, Box<WAVEHDR>)>,
}

// ------------------------------------------------------------------ the ghost hud

#[repr(C)]
struct SIZE {
    cx: i32,
    cy: i32,
}

#[repr(C)]
struct BLENDFUNCTION {
    BlendOp: u8,
    BlendFlags: u8,
    SourceConstantAlpha: u8,
    AlphaFormat: u8,
}

winapi!(HudUser32, "user32.dll" {
    UpdateLayeredWindow: fn(HWND, HDC, *const POINT, *const SIZE, HDC, *const POINT, u32, *const BLENDFUNCTION, DWORD) -> BOOL;
    DefWindowProcW: fn(HWND, UINT, WPARAM, LPARAM) -> LRESULT;
    SetCapture: fn(HWND) -> HWND;
    ReleaseCapture: fn() -> BOOL;
    TrackMouseEvent: fn(*mut TRACKMOUSEEVENT) -> BOOL;
} optional {});

/// The small see-through window over a game: its own class, a DIB it is drawn from.
struct GhostHud {
    hwnd: HWND,
    dc: HDC,
    bmp: HANDLE,
    old: HANDLE,
    bits: *mut u8,
    w: i32,
    h: i32,
    shown: bool,
    gdi: CapGdi32,
    user: HudUser32,
}

thread_local! {
    static HUD_EVENTS: std::cell::RefCell<Vec<(u8, i32, i32)>> = const { std::cell::RefCell::new(Vec::new()) };
    static HUD_FNS: Cell<Option<(unsafe extern "system" fn(HWND, UINT, WPARAM, LPARAM) -> LRESULT, unsafe extern "system" fn(HWND) -> HWND, unsafe extern "system" fn() -> BOOL, unsafe extern "system" fn(*mut TRACKMOUSEEVENT) -> BOOL)>> = const { Cell::new(None) };
    static HUD_TRACKING: Cell<bool> = const { Cell::new(false) };
}

/// The HUD's window procedure: presses, moves and leaving go to the app; it never takes
/// the focus away from the game.
unsafe extern "system" fn hud_proc(hwnd: HWND, msg: UINT, wp: WPARAM, lp: LPARAM) -> LRESULT {
    const WM_MOUSEACTIVATE: UINT = 0x0021;
    const WM_MOUSEMOVE: UINT = 0x0200;
    const WM_LBUTTONDOWN: UINT = 0x0201;
    const WM_LBUTTONUP: UINT = 0x0202;
    const WM_MOUSELEAVE: UINT = 0x02A3;
    const MA_NOACTIVATE: LRESULT = 3;
    let Some((def, capture, release, track)) = HUD_FNS.with(|f| f.get()) else { return 0 };
    let (x, y) = ((lp & 0xFFFF) as u16 as i16 as i32, ((lp >> 16) & 0xFFFF) as u16 as i16 as i32);
    let push = |k: u8| {
        HUD_EVENTS.with(|e| {
            let mut e = e.borrow_mut();
            if e.len() < 256 {
                e.push((k, x, y));
            }
        })
    };
    match msg {
        WM_MOUSEACTIVATE => MA_NOACTIVATE,
        WM_LBUTTONDOWN => {
            capture(hwnd);
            push(0);
            0
        }
        WM_MOUSEMOVE => {
            if !HUD_TRACKING.with(|t| t.get()) {
                let mut tme = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as DWORD, dwFlags: 2, hwndTrack: hwnd, dwHoverTime: 0 };
                track(&mut tme);
                HUD_TRACKING.with(|t| t.set(true));
            }
            push(1);
            0
        }
        WM_LBUTTONUP => {
            release();
            push(2);
            0
        }
        WM_MOUSELEAVE => {
            HUD_TRACKING.with(|t| t.set(false));
            push(3);
            0
        }
        _ => def(hwnd, msg, wp, lp),
    }
}

impl GhostHud {
    unsafe fn create() -> Option<GhostHud> {
        const WS_POPUP: DWORD = 0x8000_0000;
        const WS_EX_LAYERED: DWORD = 0x0008_0000;
        const WS_EX_TOPMOST: DWORD = 0x0000_0008;
        const WS_EX_TOOLWINDOW: DWORD = 0x0000_0080;
        const WS_EX_NOACTIVATE: DWORD = 0x0800_0000;
        let user = HudUser32::load().ok()?;
        let gdi = CapGdi32::load().ok()?;
        let main = User32::load().ok()?;
        HUD_FNS.with(|f| f.set(Some((user.DefWindowProcW, user.SetCapture, user.ReleaseCapture, user.TrackMouseEvent))));
        let hinst = GetModuleHandleW(std::ptr::null());
        let class = wide("YuiGhostHud");
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as UINT,
            style: 0,
            lpfnWndProc: hud_proc,
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: std::ptr::null_mut(),
            hCursor: (main.LoadCursorW)(std::ptr::null_mut(), 32512 as *const u16),
            hbrBackground: std::ptr::null_mut(),
            lpszMenuName: std::ptr::null(),
            lpszClassName: class.as_ptr(),
            hIconSm: std::ptr::null_mut(),
        };
        // registering twice is harmless (the second time simply fails)
        (main.RegisterClassExW)(&wc);
        let title = wide("Yui");
        let hwnd = (main.CreateWindowExW)(
            WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            class.as_ptr(),
            title.as_ptr(),
            WS_POPUP,
            18,
            18,
            64,
            64,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            hinst,
            std::ptr::null_mut(),
        );
        if hwnd.is_null() {
            return None;
        }
        let dc = (gdi.CreateCompatibleDC)(std::ptr::null_mut());
        if dc.is_null() {
            (main.DestroyWindow)(hwnd);
            return None;
        }
        Some(GhostHud { hwnd, dc, bmp: std::ptr::null_mut(), old: std::ptr::null_mut(), bits: std::ptr::null_mut(), w: 0, h: 0, shown: false, gdi, user })
    }

    /// A new picture: (re)make the DIB if its size changed, copy, and update the window.
    unsafe fn present(&mut self, w: i32, h: i32, px: &[u8]) -> bool {
        if w <= 0 || h <= 0 || w > 2048 || h > 512 || px.len() != (w * h * 4) as usize {
            return false;
        }
        if w != self.w || h != self.h || self.bmp.is_null() {
            if !self.bmp.is_null() {
                (self.gdi.SelectObject)(self.dc, self.old);
                (self.gdi.DeleteObject)(self.bmp);
                self.bmp = std::ptr::null_mut();
            }
            let bi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: 0,
                    biSizeImage: 0,
                    biXPelsPerMeter: 0,
                    biYPelsPerMeter: 0,
                    biClrUsed: 0,
                    biClrImportant: 0,
                },
                bmiColors: [0; 4],
            };
            let mut bits: *mut c_void = std::ptr::null_mut();
            let bmp = (self.gdi.CreateDIBSection)(self.dc, &bi, 0, &mut bits, std::ptr::null_mut(), 0);
            if bmp.is_null() || bits.is_null() {
                return false;
            }
            self.old = (self.gdi.SelectObject)(self.dc, bmp);
            self.bmp = bmp;
            self.bits = bits as *mut u8;
            self.w = w;
            self.h = h;
        }
        std::ptr::copy_nonoverlapping(px.as_ptr(), self.bits, px.len());
        let at = POINT { x: 18, y: 18 };
        let size = SIZE { cx: w, cy: h };
        let src = POINT { x: 0, y: 0 };
        let blend = BLENDFUNCTION { BlendOp: 0, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: 1 };
        (self.user.UpdateLayeredWindow)(self.hwnd, std::ptr::null_mut(), &at, &size, self.dc, &src, 0, &blend, 2) != 0
    }
}

impl Drop for GhostHud {
    fn drop(&mut self) {
        unsafe {
            if !self.bmp.is_null() {
                (self.gdi.SelectObject)(self.dc, self.old);
                (self.gdi.DeleteObject)(self.bmp);
            }
            (self.gdi.DeleteDC)(self.dc);
            if let Ok(u) = User32::load() {
                (u.DestroyWindow)(self.hwnd);
            }
        }
    }
}

// ------------------------------------------------------------------ host

struct Win32Host {
    api: *const Api,
    hwnd: HWND,
    cursor: CursorIcon,
    cursors: [HCURSOR; 5],
    quit: bool,
    mic: Option<MicCapture>,
    /// The Echo Chamber's music: its own output, 44.1 kHz stereo.
    music: Option<Speaker>,
    /// The Ghost HUD's window, once made (and whether making it failed).
    hud: Option<GhostHud>,
    hud_failed: bool,
    /// The last frame drew nothing in the window: no swap.
    skip_present: bool,
    gdip: Option<(Gdiplus, usize)>,
    gdip_failed: bool,
    refresh: f32,
    title: String,
    share: Option<capture::Capture>,
    /// user32 and dwmapi entry points for listing windows to share (loaded on first use)
    cap: Option<(CapUser32, Option<CapDwm>)>,
    /// The microphone and the speaker in use (WAVE_MAPPER: the system's default).
    in_dev: u32,
    out_dev: u32,
    /// The window is see-through right now (a layered window).
    layered: bool,
}

impl Win32Host {
    fn api(&self) -> &Api {
        unsafe { &*self.api }
    }

    fn apply_cursor(&self) {
        let idx = match self.cursor {
            CursorIcon::Arrow => 0,
            CursorIcon::Hand => 1,
            CursorIcon::Text => 2,
            CursorIcon::Move => 3,
            CursorIcon::Crosshair => 4,
        };
        let c = self.cursors[idx];
        CURSOR.with(|x| x.set(c));
        unsafe { (self.api().user.SetCursor)(c) };
    }

    fn gdiplus(&mut self) -> Option<&Gdiplus> {
        if self.gdip.is_none() && !self.gdip_failed {
            unsafe {
                match Gdiplus::load() {
                    Ok(g) => {
                        let input = GdiplusStartupInput { GdiplusVersion: 1, DebugEventCallback: std::ptr::null_mut(), SuppressBackgroundThread: 0, SuppressExternalCodecs: 0 };
                        let mut token = 0usize;
                        if (g.GdiplusStartup)(&mut token, &input, std::ptr::null_mut()) == 0 {
                            self.gdip = Some((g, token));
                        } else {
                            self.gdip_failed = true;
                        }
                    }
                    Err(_) => self.gdip_failed = true,
                }
            }
        }
        self.gdip.as_ref().map(|g| &g.0)
    }
}

impl Host for Win32Host {
    fn custom_frame(&self) -> bool {
        true
    }
    fn set_caption(&mut self, height: i32, buttons: &[(i32, i32, i32, i32)]) {
        CAPTION.with(|c| c.set(height.max(0)));
        let mut b = [(0, 0, 0, 0); 4];
        for (i, r) in buttons.iter().take(4).enumerate() {
            b[i] = *r;
        }
        CAPTION_BUTTONS.with(|c| c.set(b));
    }
    fn minimize_to_tray(&mut self) {
        unsafe {
            let api = &*self.api;
            let added = match api.shell.as_ref().and_then(|s| s.Shell_NotifyIconW) {
                Some(notify) if !TRAY.with(|t| t.get()) => {
                    let mut d = tray_data(api, self.hwnd);
                    let ok = notify(0, &mut d) != 0; // NIM_ADD
                    TRAY.with(|t| t.set(ok));
                    ok
                }
                Some(_) => true,
                _ => false,
            };
            // with no tray to go to, down to the taskbar instead
            (api.user.ShowWindow)(self.hwnd, if added { 0 } else { 6 });
        }
    }
    fn toggle_maximize(&mut self) {
        unsafe {
            let api = &*self.api;
            let zoomed = api.user.IsZoomed.map_or(false, |z| z(self.hwnd) != 0);
            (api.user.ShowWindow)(self.hwnd, if zoomed { 9 } else { 3 });
        }
    }
    fn is_maximized(&self) -> bool {
        unsafe { (*self.api).user.IsZoomed.map_or(false, |z| z(self.hwnd) != 0) }
    }
    fn global_binds_supported(&self) -> bool {
        true
    }
    fn region(&mut self) -> String {
        let mut buf = [0u16; 85];
        let n = unsafe { GetUserDefaultLocaleName(buf.as_mut_ptr(), buf.len() as i32) };
        if n <= 1 {
            return String::new();
        }
        super::region_of(&String::from_utf16_lossy(&buf[..(n - 1) as usize]))
    }
    fn fullscreen_in_front(&mut self) -> bool {
        unsafe {
            if self.cap.is_none() {
                if let Ok(u) = CapUser32::load() {
                    self.cap = Some((u, CapDwm::load().ok()));
                }
            }
            let api = &*self.api;
            let Some((u, _)) = self.cap.as_ref() else { return false };
            let (Some(fg), Some(mon), Some(info)) = (api.user.GetForegroundWindow, api.user.MonitorFromWindow, api.user.GetMonitorInfoW) else { return false };
            let w = fg();
            if w.is_null() || w == self.hwnd {
                return false;
            }
            let mut r: RECT = std::mem::zeroed();
            let mut mi = MONITORINFO { size: std::mem::size_of::<MONITORINFO>() as DWORD, monitor: std::mem::zeroed(), work: std::mem::zeroed(), flags: 0 };
            if (u.GetWindowRect)(w, &mut r) == 0 || info(mon(w, 2), &mut mi) == 0 {
                return false;
            }
            let m = mi.monitor;
            // the desktop itself (or the shell's own windows) never counts
            let shell = window_exe(api, w).map_or(false, |e| e == "explorer.exe");
            !shell && r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom
        }
    }
    fn activity(&mut self) -> Option<(u8, String)> {
        unsafe {
            if self.cap.is_none() {
                if let Ok(u) = CapUser32::load() {
                    self.cap = Some((u, CapDwm::load().ok()));
                }
            }
            let api = &*self.api;
            let (u, _) = self.cap.as_ref()?;
            // a game: the window in front fills its whole screen and isn't a browser,
            // a player or another program known to go full screen
            if let (Some(fg), Some(mon), Some(info)) = (api.user.GetForegroundWindow, api.user.MonitorFromWindow, api.user.GetMonitorInfoW) {
                let w = fg();
                if !w.is_null() && w != self.hwnd {
                    let mut r: RECT = std::mem::zeroed();
                    let mut mi = MONITORINFO { size: std::mem::size_of::<MONITORINFO>() as DWORD, monitor: std::mem::zeroed(), work: std::mem::zeroed(), flags: 0 };
                    if (u.GetWindowRect)(w, &mut r) != 0 && info(mon(w, 2), &mut mi) != 0 {
                        let m = mi.monitor;
                        let full = r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom;
                        if full {
                            if let Some(exe) = window_exe(api, w) {
                                if !NOT_GAMES.contains(&exe.as_str()) {
                                    let title = window_title(u, w);
                                    if !title.is_empty() {
                                        return Some((2, title));
                                    }
                                }
                            }
                        }
                    }
                }
            }
            // music: a player's window is titled "artist - song" while it plays
            let mut all: Vec<HWND> = Vec::new();
            (u.EnumWindows)(collect_windows, &mut all as *mut Vec<HWND> as LPARAM);
            for hwnd in all {
                if (u.IsWindowVisible)(hwnd) == 0 && (u.IsIconic)(hwnd) == 0 {
                    continue;
                }
                let title = window_title(u, hwnd);
                if !title.contains(" - ") {
                    continue;
                }
                if window_exe(api, hwnd).as_deref() == Some("spotify.exe") {
                    return Some((1, title));
                }
            }
            None
        }
    }
    fn set_global_binds(&mut self, binds: &[GlobalBind]) -> Vec<bool> {
        let api = self.api();
        let user = &api.user;
        unsafe {
            // let go of everything claimed before
            let old = HOTKEYS.with(|h| std::mem::take(&mut *h.borrow_mut()));
            for i in 0..old.len() as i32 {
                (user.UnregisterHotKey)(self.hwnd, HOTKEY_ID0 + i);
            }
            HELD.with(|h| h.borrow_mut().clear());
            MOUSE_BINDS.with(|m| m.borrow_mut().clear());
            let mut live = Vec::with_capacity(binds.len());
            let mut keys = Vec::new();
            let mut mice = Vec::new();
            for &(id, chord, hold) in binds {
                if let Key::Mouse(b @ (4 | 5)) = chord.key {
                    mice.push((id, b, chord, hold));
                    live.push(user.SetWindowsHookExW.is_some());
                    continue;
                }
                let Some(vk) = vk_from_key(chord.key) else {
                    live.push(false);
                    continue;
                };
                let mods = MOD_NOREPEAT | if chord.ctrl { MOD_CONTROL } else { 0 } | if chord.alt { MOD_ALT } else { 0 } | if chord.shift { MOD_SHIFT } else { 0 };
                let ok = (user.RegisterHotKey)(self.hwnd, HOTKEY_ID0 + keys.len() as i32, mods, vk) != 0;
                if ok {
                    keys.push((id, vk, hold));
                } else {
                    // keep the numbering of the ones that did register
                    keys.push((u32::MAX, vk, false));
                }
                live.push(ok);
            }
            HOTKEYS.with(|h| *h.borrow_mut() = keys);
            // mouse side buttons are not hotkeys: a low level hook sees them (and only
            // them: every other mouse message is passed straight on)
            let want_hook = !mice.is_empty();
            MOUSE_BINDS.with(|m| *m.borrow_mut() = mice);
            let hook = HOOK.with(|h| h.get());
            if want_hook && hook.is_null() {
                if let Some(set) = user.SetWindowsHookExW {
                    let h = set(WH_MOUSE_LL, mouse_hook, GetModuleHandleW(std::ptr::null()), 0);
                    HOOK.with(|x| x.set(h));
                }
            } else if !want_hook && !hook.is_null() {
                if let Some(unhook) = user.UnhookWindowsHookEx {
                    unhook(hook);
                }
                HOOK.with(|x| x.set(std::ptr::null_mut()));
            }
            live
        }
    }
    fn share_sources(&mut self) -> Vec<ShareSource> {
        let mut out = vec![ShareSource::Screen];
        unsafe {
            if self.cap.is_none() {
                if let Ok(u) = CapUser32::load() {
                    self.cap = Some((u, CapDwm::load().ok()));
                }
            }
            let Some((u, dwm)) = self.cap.as_ref() else { return out };
            let mut all: Vec<HWND> = Vec::new();
            (u.EnumWindows)(collect_windows, &mut all as *mut Vec<HWND> as LPARAM);
            for hwnd in all {
                if hwnd == self.hwnd || (u.IsWindowVisible)(hwnd) == 0 || (u.IsIconic)(hwnd) != 0 || !(u.GetWindow)(hwnd, GW_OWNER).is_null() {
                    continue;
                }
                if (u.GetWindowLongW)(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW != 0 {
                    continue;
                }
                if let Some(f) = dwm.as_ref().and_then(|d| d.DwmGetWindowAttribute) {
                    let mut cloaked: u32 = 0;
                    if f(hwnd, DWMWA_CLOAKED, &mut cloaked as *mut u32 as *mut c_void, 4) == 0 && cloaked != 0 {
                        continue;
                    }
                }
                let mut buf = [0u16; 256];
                let n = (u.GetWindowTextW)(hwnd, buf.as_mut_ptr(), buf.len() as i32);
                if n <= 0 {
                    continue;
                }
                // titles come from other programs: printable characters only, kept short
                let title: String = String::from_utf16_lossy(&buf[..(n as usize).min(buf.len())]).chars().filter(|c| !c.is_control()).take(80).collect();
                let title = title.trim().to_string();
                if title.is_empty() {
                    continue;
                }
                out.push(ShareSource::Window { id: hwnd as usize as u64, title });
                if out.len() > 12 {
                    break;
                }
            }
        }
        out
    }
    fn start_share(&mut self, src: &ShareSource) -> bool {
        if let ShareSource::Window { id, .. } = src {
            // never this window (it would only show itself)
            if *id == self.hwnd as usize as u64 {
                return false;
            }
        }
        let src = src.clone();
        let c = capture::Capture::start(move || unsafe { GdiGrab::new(&src) });
        // give the thread a moment to report a source it cannot open
        std::thread::sleep(std::time::Duration::from_millis(15));
        let ok = c.alive();
        self.share = if ok { Some(c) } else { None };
        ok
    }
    fn stop_share(&mut self) {
        self.share = None;
    }
    fn share_alive(&self) -> bool {
        self.share.as_ref().map_or(false, |c| c.alive())
    }
    fn share_frame(&mut self, seen: u64, f: &mut dyn FnMut(&ShareFrame)) -> u64 {
        self.share.as_ref().map_or(seen, |c| c.latest(seen, f))
    }
    fn set_cursor(&mut self, icon: CursorIcon) {
        if icon != self.cursor {
            self.cursor = icon;
            self.apply_cursor();
        }
    }

    fn clipboard_text(&mut self) -> Option<String> {
        unsafe {
            let u = &self.api().user;
            if (u.IsClipboardFormatAvailable)(CF_UNICODETEXT) == 0 || (u.OpenClipboard)(self.hwnd) == 0 {
                return None;
            }
            let h = (u.GetClipboardData)(CF_UNICODETEXT);
            let mut out = None;
            if !h.is_null() {
                let p = GlobalLock(h) as *const u16;
                if !p.is_null() {
                    let max = GlobalSize(h) / 2;
                    let mut n = 0;
                    while n < max && *p.add(n) != 0 {
                        n += 1;
                    }
                    let s = String::from_utf16_lossy(std::slice::from_raw_parts(p, n));
                    out = Some(s.replace("\r\n", "\n"));
                    GlobalUnlock(h);
                }
            }
            (u.CloseClipboard)();
            out
        }
    }

    fn set_clipboard_text(&mut self, text: &str) {
        unsafe {
            let u = &self.api().user;
            let w: Vec<u16> = text.replace('\n', "\r\n").encode_utf16().chain(std::iter::once(0)).collect();
            if (u.OpenClipboard)(self.hwnd) == 0 {
                return;
            }
            (u.EmptyClipboard)();
            let h = GlobalAlloc(GMEM_MOVEABLE, w.len() * 2);
            if !h.is_null() {
                let p = GlobalLock(h) as *mut u16;
                if !p.is_null() {
                    std::ptr::copy_nonoverlapping(w.as_ptr(), p, w.len());
                    GlobalUnlock(h);
                    if (u.SetClipboardData)(CF_UNICODETEXT, h).is_null() {
                        GlobalFree(h);
                    }
                } else {
                    GlobalFree(h);
                }
            }
            (u.CloseClipboard)();
        }
    }

    fn clipboard_image(&mut self) -> Option<RgbaImage> {
        unsafe {
            let u = &self.api().user;
            if (u.IsClipboardFormatAvailable)(CF_DIB) == 0 || (u.OpenClipboard)(self.hwnd) == 0 {
                return None;
            }
            let h = (u.GetClipboardData)(CF_DIB);
            let mut out = None;
            if !h.is_null() {
                let p = GlobalLock(h) as *const u8;
                let size = if p.is_null() { 0 } else { GlobalSize(h) };
                if !p.is_null() && size >= std::mem::size_of::<BITMAPINFOHEADER>() {
                    let bih = &*(p as *const BITMAPINFOHEADER);
                    let w = bih.biWidth.unsigned_abs();
                    let hh = bih.biHeight.unsigned_abs();
                    let bpp = bih.biBitCount as usize;
                    if (bpp == 24 || bpp == 32) && (bih.biCompression == 0 || bih.biCompression == 3) && crate::image::sane_size(w, hh) {
                        let mut off = bih.biSize as usize;
                        if bih.biCompression == 3 && bih.biSize == 40 {
                            off += 12;
                        }
                        let stride = ((w as usize * bpp / 8) + 3) & !3;
                        if off.saturating_add(stride.saturating_mul(hh as usize)) <= size {
                            let mut px = vec![0u8; w as usize * hh as usize * 4];
                            let bottom_up = bih.biHeight > 0;
                            let mut any_alpha = false;
                            for y in 0..hh as usize {
                                let sy = if bottom_up { hh as usize - 1 - y } else { y };
                                let row = p.add(off + sy * stride);
                                for x in 0..w as usize {
                                    let s = row.add(x * bpp / 8);
                                    let o = (y * w as usize + x) * 4;
                                    px[o] = *s.add(2);
                                    px[o + 1] = *s.add(1);
                                    px[o + 2] = *s;
                                    px[o + 3] = if bpp == 32 { *s.add(3) } else { 255 };
                                    any_alpha |= px[o + 3] != 0;
                                }
                            }
                            if !any_alpha {
                                for a in px.iter_mut().skip(3).step_by(4) {
                                    *a = 255;
                                }
                            }
                            out = Some(RgbaImage { w, h: hh, px });
                        }
                    }
                }
                if !p.is_null() {
                    GlobalUnlock(h);
                }
            }
            (u.CloseClipboard)();
            out
        }
    }

    fn load_image(&mut self, path: &std::path::Path) -> Option<RgbaImage> {
        if let Some(img) = crate::image::load_basic(path) {
            return Some(img);
        }
        let wpath = wide(&path.to_string_lossy());
        unsafe {
            let g = self.gdiplus()?;
            let mut bmp: HANDLE = std::ptr::null_mut();
            if (g.GdipCreateBitmapFromFile)(wpath.as_ptr(), &mut bmp) != 0 || bmp.is_null() {
                return None;
            }
            let (mut w, mut h) = (0u32, 0u32);
            (g.GdipGetImageWidth)(bmp, &mut w);
            (g.GdipGetImageHeight)(bmp, &mut h);
            // Very large images are scaled down by the codec first.
            let max = 4096u32;
            let mut src = bmp;
            if w > max || h > max {
                let k = max as f32 / w.max(h) as f32;
                let (tw, th) = (((w as f32 * k) as u32).max(1), ((h as f32 * k) as u32).max(1));
                let mut thumb: HANDLE = std::ptr::null_mut();
                if (g.GdipGetImageThumbnail)(bmp, tw, th, &mut thumb, std::ptr::null_mut(), std::ptr::null_mut()) == 0 && !thumb.is_null() {
                    src = thumb;
                    w = tw;
                    h = th;
                }
            }
            if !crate::image::sane_size(w, h) || w > max || h > max {
                if src != bmp {
                    (g.GdipDisposeImage)(src);
                }
                (g.GdipDisposeImage)(bmp);
                return None;
            }
            let rect = GpRect { x: 0, y: 0, w: w as i32, h: h as i32 };
            let mut data: BitmapData = std::mem::zeroed();
            let mut out = None;
            if (g.GdipBitmapLockBits)(src, &rect, 1, 0x0026_200A, &mut data) == 0 && !data.Scan0.is_null() {
                let mut px = vec![0u8; w as usize * h as usize * 4];
                for y in 0..h as usize {
                    let row = data.Scan0.offset(y as isize * data.Stride as isize);
                    for x in 0..w as usize {
                        let s = row.add(x * 4);
                        let o = (y * w as usize + x) * 4;
                        px[o] = *s.add(2);
                        px[o + 1] = *s.add(1);
                        px[o + 2] = *s;
                        px[o + 3] = *s.add(3);
                    }
                }
                (g.GdipBitmapUnlockBits)(src, &mut data);
                out = Some(RgbaImage { w, h, px });
            }
            if src != bmp {
                (g.GdipDisposeImage)(src);
            }
            (g.GdipDisposeImage)(bmp);
            out
        }
    }

    fn open_url(&mut self, url: &str) {
        // Only web links, re-encoded so nothing in them can act as a command line argument.
        let Some(url) = super::safe_web_url(url) else { return };
        if let Some(sh) = self.api().shell.as_ref().and_then(|s| s.ShellExecuteW) {
            unsafe { sh(self.hwnd, wide("open").as_ptr(), wide(&url).as_ptr(), std::ptr::null(), std::ptr::null(), 1) };
        }
    }

    fn open_path(&mut self, path: &std::path::Path) {
        let Some(sh) = self.api().shell.as_ref().and_then(|s| s.ShellExecuteW) else { return };
        // Programs and scripts are never launched from a conversation: show them in Explorer instead.
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
        let runnable = matches!(
            ext.as_str(),
            "exe"
                | "com"
                | "bat"
                | "cmd"
                | "msi"
                | "msp"
                | "msix"
                | "appx"
                | "ps1"
                | "psm1"
                | "vbs"
                | "vbe"
                | "js"
                | "jse"
                | "wsf"
                | "wsh"
                | "scr"
                | "pif"
                | "lnk"
                | "url"
                | "hta"
                | "cpl"
                | "msc"
                | "jar"
                | "reg"
                | "inf"
                | "dll"
                | "sys"
                | "application"
                | "appref-ms"
                | "gadget"
                | "settingcontent-ms"
        );
        unsafe {
            if runnable && path.is_file() {
                let args = format!("/select,\"{}\"", path.to_string_lossy());
                sh(self.hwnd, wide("open").as_ptr(), wide("explorer.exe").as_ptr(), wide(&args).as_ptr(), std::ptr::null(), 1);
            } else {
                sh(self.hwnd, wide("open").as_ptr(), wide(&path.to_string_lossy()).as_ptr(), std::ptr::null(), std::ptr::null(), 1);
            }
        }
    }

    fn pick_files(&mut self) -> Vec<PathBuf> {
        let Some(f) = self.api().dlg.as_ref().and_then(|d| d.GetOpenFileNameW) else { return Vec::new() };
        let mut buf = vec![0u16; 32768];
        let filter: Vec<u16> = "All files\0*.*\0Images\0*.png;*.jpg;*.jpeg;*.gif;*.bmp;*.webp\0\0".encode_utf16().collect();
        unsafe {
            let mut ofn: OPENFILENAMEW = std::mem::zeroed();
            ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
            ofn.hwndOwner = self.hwnd;
            ofn.lpstrFilter = filter.as_ptr();
            ofn.lpstrFile = buf.as_mut_ptr();
            ofn.nMaxFile = buf.len() as u32;
            // OFN_ALLOWMULTISELECT | OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_NOCHANGEDIR
            ofn.Flags = 0x200 | 0x80000 | 0x1000 | 0x8;
            if f(&mut ofn) == 0 {
                return Vec::new();
            }
        }
        let parts: Vec<String> = buf.split(|&c| c == 0).take_while(|s| !s.is_empty()).map(String::from_utf16_lossy).collect();
        match parts.len() {
            0 => Vec::new(),
            1 => vec![PathBuf::from(&parts[0])],
            _ => parts[1..].iter().map(|f| PathBuf::from(&parts[0]).join(f)).collect(),
        }
    }

    fn mic_available(&self) -> bool {
        self.api().mm.as_ref().and_then(|m| m.waveInGetNumDevs).map(|f| unsafe { f() } > 0).unwrap_or(false)
    }

    fn set_mic_capture(&mut self, on: bool) -> bool {
        let api = self.api;
        let Some(mm) = (unsafe { &*api }).mm.as_ref() else { return false };
        if on {
            if self.mic.is_some() {
                return true;
            }
            let (Some(open), Some(prep), Some(add), Some(start)) = (mm.waveInOpen, mm.waveInPrepareHeader, mm.waveInAddBuffer, mm.waveInStart) else { return false };
            if !self.mic_available() {
                return false;
            }
            unsafe {
                let fmt = WAVEFORMATEX { wFormatTag: 1, nChannels: 1, nSamplesPerSec: 16000, nAvgBytesPerSec: 32000, nBlockAlign: 2, wBitsPerSample: 16, cbSize: 0 };
                let mut hwi: HWAVEIN = std::ptr::null_mut();
                if open(&mut hwi, self.in_dev, &fmt, 0, 0, 0) != 0 || hwi.is_null() {
                    return false;
                }
                let mut cap = MicCapture { hwi, bufs: Vec::new(), hdrs: Vec::new(), level: 0.0 };
                for _ in 0..4 {
                    // 50 ms of 16 kHz mono per buffer.
                    let mut b = vec![0i16; 800].into_boxed_slice();
                    let mut h = Box::new(WAVEHDR {
                        lpData: b.as_mut_ptr() as *mut u8,
                        dwBufferLength: (b.len() * 2) as u32,
                        dwBytesRecorded: 0,
                        dwUser: 0,
                        dwFlags: 0,
                        dwLoops: 0,
                        lpNext: std::ptr::null_mut(),
                        reserved: 0,
                    });
                    prep(hwi, &mut *h, std::mem::size_of::<WAVEHDR>() as u32);
                    add(hwi, &mut *h, std::mem::size_of::<WAVEHDR>() as u32);
                    cap.bufs.push(b);
                    cap.hdrs.push(h);
                }
                start(hwi);
                self.mic = Some(cap);
            }
            true
        } else {
            if let Some(mut cap) = self.mic.take() {
                unsafe {
                    if let Some(reset) = mm.waveInReset {
                        reset(cap.hwi);
                    }
                    if let Some(unprep) = mm.waveInUnprepareHeader {
                        for h in cap.hdrs.iter_mut() {
                            unprep(cap.hwi, &mut **h, std::mem::size_of::<WAVEHDR>() as u32);
                        }
                    }
                    if let Some(close) = mm.waveInClose {
                        close(cap.hwi);
                    }
                }
            }
            true
        }
    }

    fn mic_level(&mut self) -> f32 {
        self.mic_blocks(&mut |_| {})
    }

    fn mic_blocks(&mut self, f: &mut dyn FnMut(&[i16])) -> f32 {
        let api = self.api;
        let Some(mm) = (unsafe { &*api }).mm.as_ref() else { return 0.0 };
        let Some(cap) = self.mic.as_mut() else { return 0.0 };
        let Some(add) = mm.waveInAddBuffer else { return 0.0 };
        let mut newest = None;
        for i in 0..cap.hdrs.len() {
            let h = &mut cap.hdrs[i];
            // The driver writes these fields from another thread.
            let flags = unsafe { std::ptr::read_volatile(&h.dwFlags) };
            if flags & WHDR_DONE != 0 {
                let n = (unsafe { std::ptr::read_volatile(&h.dwBytesRecorded) } as usize / 2).min(cap.bufs[i].len());
                if n > 0 {
                    let s = &cap.bufs[i][..n];
                    let sum: f64 = s.iter().map(|&v| (v as f64) * (v as f64)).sum();
                    newest = Some(((sum / n as f64).sqrt() / 32768.0) as f32);
                    f(s);
                }
                h.dwFlags &= !WHDR_DONE;
                unsafe { add(cap.hwi, &mut **h, std::mem::size_of::<WAVEHDR>() as u32) };
            }
        }
        if let Some(l) = newest {
            cap.level = l;
        }
        cap.level
    }

    fn music_push(&mut self, samples: &[i16]) -> bool {
        let api = self.api;
        let Some(mm) = (unsafe { &*api }).mm.as_ref() else { return false };
        let (Some(open), Some(prep), Some(unprep), Some(write)) = (mm.waveOutOpen, mm.waveOutPrepareHeader, mm.waveOutUnprepareHeader, mm.waveOutWrite) else { return false };
        if samples.is_empty() {
            return true;
        }
        unsafe {
            if self.music.is_none() {
                let fmt = WAVEFORMATEX { wFormatTag: 1, nChannels: 2, nSamplesPerSec: 44_100, nAvgBytesPerSec: 44_100 * 4, nBlockAlign: 4, wBitsPerSample: 16, cbSize: 0 };
                let mut hwo: HWAVEOUT = std::ptr::null_mut();
                if open(&mut hwo, self.out_dev, &fmt, 0, 0, 0) != 0 || hwo.is_null() {
                    return false;
                }
                self.music = Some(Speaker { hwo, playing: Vec::new() });
            }
            let m = self.music.as_mut().unwrap();
            let hwo = m.hwo;
            m.playing.retain_mut(|(_, h)| {
                let done = std::ptr::read_volatile(&h.dwFlags) & WHDR_DONE != 0;
                if done {
                    unprep(hwo, &mut **h, std::mem::size_of::<WAVEHDR>() as u32);
                }
                !done
            });
            // a few buffers ahead is enough (about a fifth of a second)
            if m.playing.len() >= 5 {
                return false;
            }
            let mut data: Box<[i16]> = samples.to_vec().into_boxed_slice();
            let mut h = Box::new(WAVEHDR {
                lpData: data.as_mut_ptr() as *mut u8,
                dwBufferLength: (data.len() * 2) as u32,
                dwBytesRecorded: 0,
                dwUser: 0,
                dwFlags: 0,
                dwLoops: 0,
                lpNext: std::ptr::null_mut(),
                reserved: 0,
            });
            prep(hwo, &mut *h, std::mem::size_of::<WAVEHDR>() as u32);
            write(hwo, &mut *h, std::mem::size_of::<WAVEHDR>() as u32);
            m.playing.push((data, h));
        }
        true
    }

    fn hud(&mut self, frame: Option<(u32, u32, &[u8])>) {
        const SW_HIDE: i32 = 0;
        const SW_SHOWNOACTIVATE: i32 = 4;
        let show = self.api().user.ShowWindow;
        match frame {
            None => {
                if let Some(h) = self.hud.as_mut() {
                    if h.shown {
                        unsafe { show(h.hwnd, SW_HIDE) };
                        h.shown = false;
                    }
                }
            }
            Some((w, h, px)) => {
                if self.hud.is_none() && !self.hud_failed {
                    self.hud = unsafe { GhostHud::create() };
                    self.hud_failed = self.hud.is_none();
                }
                if let Some(hd) = self.hud.as_mut() {
                    let ok = unsafe { hd.present(w as i32, h as i32, px) };
                    if ok && !hd.shown {
                        unsafe { show(hd.hwnd, SW_SHOWNOACTIVATE) };
                        hd.shown = true;
                    }
                }
            }
        }
    }

    fn hud_events(&mut self) -> Vec<(u8, i32, i32)> {
        HUD_EVENTS.with(|e| std::mem::take(&mut *e.borrow_mut()))
    }

    fn hud_supported(&self) -> bool {
        !self.hud_failed
    }
    fn skip_present(&mut self) -> bool {
        self.skip_present = true;
        true
    }

    fn music_queued(&mut self) -> Option<usize> {
        let m = self.music.as_ref()?;
        Some(m.playing.iter().filter(|(_, h)| unsafe { std::ptr::read_volatile(&h.dwFlags) } & WHDR_DONE == 0).map(|(d, _)| d.len() / 2).sum())
    }

    fn music_stop(&mut self) {
        let api = self.api;
        let Some(mm) = (unsafe { &*api }).mm.as_ref() else { return };
        if let Some(mut m) = self.music.take() {
            unsafe {
                if let Some(reset) = mm.waveOutReset {
                    reset(m.hwo);
                }
                if let Some(unprep) = mm.waveOutUnprepareHeader {
                    for (_, h) in m.playing.iter_mut() {
                        unprep(m.hwo, &mut **h, std::mem::size_of::<WAVEHDR>() as u32);
                    }
                }
                if let Some(close) = mm.waveOutClose {
                    close(m.hwo);
                }
            }
        }
    }

    fn set_title(&mut self, title: &str) {
        if title != self.title {
            self.title = title.to_string();
            unsafe { (self.api().user.SetWindowTextW)(self.hwnd, wide(title).as_ptr()) };
        }
    }

    fn refresh_rate(&self) -> f32 {
        self.refresh
    }

    fn set_opacity(&mut self, a: f32) {
        let api = self.api();
        let (Some(get), Some(set), Some(layer)) = (api.user.GetWindowLongPtrW, api.user.SetWindowLongPtrW, api.user.SetLayeredWindowAttributes) else { return };
        const WS_EX_LAYERED: isize = 0x0008_0000;
        unsafe {
            let ex = get(self.hwnd, GWL_EXSTYLE);
            if a >= 0.999 {
                // fully there again: an ordinary window (layered ones cost more to draw)
                if self.layered {
                    set(self.hwnd, GWL_EXSTYLE, ex & !WS_EX_LAYERED);
                    self.layered = false;
                }
                return;
            }
            if !self.layered {
                set(self.hwnd, GWL_EXSTYLE, ex | WS_EX_LAYERED);
                self.layered = true;
            }
            layer(self.hwnd, 0, (a.clamp(0.0, 1.0) * 255.0) as u8, 2);
        }
    }

    fn monitors(&mut self) -> Vec<crate::platform::Monitor> {
        let api = self.api();
        let (Some(enum_m), Some(info), Some(from)) = (api.user.EnumDisplayMonitors, api.user.GetMonitorInfoW, api.user.MonitorFromWindow) else { return Vec::new() };
        let mut out = Vec::new();
        unsafe {
            let mut handles: Vec<HANDLE> = Vec::new();
            enum_m(std::ptr::null_mut(), std::ptr::null(), collect_monitors, &mut handles as *mut Vec<HANDLE> as LPARAM);
            let here = from(self.hwnd, 2);
            for m in handles {
                let mut mi = MONITORINFO { size: std::mem::size_of::<MONITORINFO>() as DWORD, monitor: std::mem::zeroed(), work: std::mem::zeroed(), flags: 0 };
                if info(m, &mut mi) == 0 {
                    continue;
                }
                let r = mi.monitor;
                out.push(crate::platform::Monitor { x: r.left, y: r.top, w: r.right - r.left, h: r.bottom - r.top, primary: mi.flags & 1 != 0, current: m == here });
            }
        }
        out
    }

    fn move_to_monitor(&mut self, i: usize) -> bool {
        let api = self.api;
        let (Some(enum_m), Some(info)) = (unsafe { &*api }.user.EnumDisplayMonitors, unsafe { &*api }.user.GetMonitorInfoW) else { return false };
        unsafe {
            if self.cap.is_none() {
                if let Ok(u) = CapUser32::load() {
                    self.cap = Some((u, CapDwm::load().ok()));
                }
            }
            let Some((u, _)) = self.cap.as_ref() else { return false };
            let mut handles: Vec<HANDLE> = Vec::new();
            enum_m(std::ptr::null_mut(), std::ptr::null(), collect_monitors, &mut handles as *mut Vec<HANDLE> as LPARAM);
            let Some(&m) = handles.get(i) else { return false };
            let mut mi = MONITORINFO { size: std::mem::size_of::<MONITORINFO>() as DWORD, monitor: std::mem::zeroed(), work: std::mem::zeroed(), flags: 0 };
            if info(m, &mut mi) == 0 {
                return false;
            }
            let zoomed = (*api).user.IsZoomed.map_or(false, |z| z(self.hwnd) != 0);
            if zoomed {
                ((*api).user.ShowWindow)(self.hwnd, 9);
            }
            let mut wr: RECT = std::mem::zeroed();
            (u.GetWindowRect)(self.hwnd, &mut wr);
            let wk = mi.work;
            let (ww, wh) = ((wr.right - wr.left).min(wk.right - wk.left), (wr.bottom - wr.top).min(wk.bottom - wk.top));
            let (x, y) = (wk.left + (wk.right - wk.left - ww) / 2, wk.top + (wk.bottom - wk.top - wh) / 2);
            ((*api).user.SetWindowPos)(self.hwnd, std::ptr::null_mut(), x, y, ww, wh, SWP_NOZORDER | SWP_NOACTIVATE);
            if zoomed {
                ((*api).user.ShowWindow)(self.hwnd, 3);
            }
        }
        true
    }

    fn audio_devices(&mut self, input: bool) -> Vec<String> {
        let Some(mm) = self.api().mm.as_ref() else { return Vec::new() };
        let (count, caps) = if input { (mm.waveInGetNumDevs, mm.waveInGetDevCapsW) } else { (mm.waveOutGetNumDevs, mm.waveOutGetDevCapsW) };
        let (Some(count), Some(caps)) = (count, caps) else { return Vec::new() };
        let mut out = Vec::new();
        unsafe {
            for i in 0..count().min(32) {
                let mut c: WAVECAPS = std::mem::zeroed();
                let size = if input { 80 } else { 84 };
                if caps(i as usize, &mut c, size) == 0 {
                    let n = c.name.iter().position(|&ch| ch == 0).unwrap_or(32);
                    out.push(String::from_utf16_lossy(&c.name[..n]));
                }
            }
        }
        out
    }

    fn set_audio_device(&mut self, input: bool, name: Option<&str>) {
        let list = self.audio_devices(input);
        let dev = name.and_then(|n| list.iter().position(|d| d == n)).map_or(WAVE_MAPPER, |i| i as u32);
        if input {
            if dev != self.in_dev {
                self.in_dev = dev;
                if self.mic.is_some() {
                    self.set_mic_capture(false);
                    self.set_mic_capture(true);
                }
            }
        } else if dev != self.out_dev {
            self.out_dev = dev;
            // the music moves too (the next push opens the new one)
            self.music_stop();
        }
    }

    fn request_quit(&mut self) {
        self.quit = true;
    }
}

// ------------------------------------------------------------------ window state

/// Owned by the main loop. The window procedure only touches it (through `STATE`)
/// to render during live resizing, and never while a frame is in progress.
struct State {
    api: *const Api,
    hdc: HDC,
    app: Option<Box<dyn App>>,
    host: Win32Host,
    last: Instant,
    pace: Pace,
    use_dwm_flush: bool,
    intervals: Vec<f32>,
    period: f32,
}

thread_local! {
    static STATE: Cell<*mut State> = const { Cell::new(std::ptr::null_mut()) };
    static API: Cell<*const Api> = const { Cell::new(std::ptr::null()) };
    // Everything the window procedure needs lives outside `State`.
    static QUEUE: std::cell::RefCell<Vec<Event>> = const { std::cell::RefCell::new(Vec::new()) };
    static BUSY: Cell<bool> = const { Cell::new(false) };
    static SIZING: Cell<bool> = const { Cell::new(false) };
    static SIZE: Cell<(u32, u32)> = const { Cell::new((0, 0)) };
    static SCALE: Cell<f32> = const { Cell::new(1.0) };
    static TRACKING: Cell<bool> = const { Cell::new(false) };
    static SURROGATE: Cell<u16> = const { Cell::new(0) };
    static BUTTONS: Cell<u32> = const { Cell::new(0) };
    static CURSOR: Cell<HCURSOR> = const { Cell::new(std::ptr::null_mut()) };
    static MIN_SIZE: Cell<(i32, i32)> = const { Cell::new((720, 500)) };
    /// Claimed system wide hotkeys, by registration number: (action, virtual key, held).
    static HOTKEYS: std::cell::RefCell<Vec<(u32, u32, bool)>> = const { std::cell::RefCell::new(Vec::new()) };
    /// Held system wide shortcuts (push to talk) waiting for their key to come up.
    static HELD: std::cell::RefCell<Vec<(u32, u32)>> = const { std::cell::RefCell::new(Vec::new()) };
    /// Mouse side buttons bound system wide: (action, button, combination, held).
    static MOUSE_BINDS: std::cell::RefCell<Vec<(u32, u8, crate::binds::Chord, bool)>> = const { std::cell::RefCell::new(Vec::new()) };
    static HOOK: Cell<HHOOK> = const { Cell::new(std::ptr::null_mut()) };
}

fn push(e: Event) {
    QUEUE.with(|q| q.borrow_mut().push(e));
}

fn queue_empty() -> bool {
    QUEUE.with(|q| q.borrow().is_empty())
}

/// Render a frame from inside the window procedure (live resize), if it's safe.
unsafe fn frame_from_wndproc() {
    if BUSY.with(|b| b.get()) {
        return;
    }
    let sp = STATE.with(|s| s.get());
    if !sp.is_null() {
        do_frame(&mut *sp);
    }
}

/// The low level mouse hook: only the side buttons are looked at, everything goes on.
unsafe extern "system" fn mouse_hook(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let api = API.with(|a| a.get());
    if code >= 0 && !api.is_null() && (wp as u32 == WM_XBUTTONDOWN || wp as u32 == WM_XBUTTONUP) {
        let api = &*api;
        let info = &*(lp as *const MSLLHOOKSTRUCT);
        let button = if (info.mouse_data >> 16) & 0xFFFF == 1 { 4u8 } else { 5u8 };
        let down = wp as u32 == WM_XBUTTONDOWN;
        let key = |vk: i32| ((api.user.GetAsyncKeyState)(vk) as u16 & 0x8000) != 0;
        let (ctrl, alt, shift) = (key(0x11), key(0x12), key(0x10));
        MOUSE_BINDS.with(|m| {
            for &(id, b, chord, hold) in m.borrow().iter() {
                if b != button {
                    continue;
                }
                if down && chord.ctrl == ctrl && chord.alt == alt && chord.shift == shift {
                    push(Event::Global { id, down: true });
                } else if !down && hold {
                    push(Event::Global { id, down: false });
                }
            }
        });
    }
    if api.is_null() {
        return 0;
    }
    match (*api).user.CallNextHookEx {
        Some(next) => next(std::ptr::null_mut(), code, wp, lp),
        None => 0,
    }
}

/// The virtual key for a bindable key (the inverse of `key_from_vk`).
fn vk_from_key(k: Key) -> Option<u32> {
    Some(match k {
        Key::Backspace => 0x08,
        Key::Tab => 0x09,
        Key::Enter => 0x0D,
        Key::Escape => 0x1B,
        Key::Space => 0x20,
        Key::PageUp => 0x21,
        Key::PageDown => 0x22,
        Key::End => 0x23,
        Key::Home => 0x24,
        Key::Left => 0x25,
        Key::Up => 0x26,
        Key::Right => 0x27,
        Key::Down => 0x28,
        Key::Insert => 0x2D,
        Key::Delete => 0x2E,
        Key::F(n @ 1..=24) => 0x6F + n as u32,
        Key::Char(c @ '0'..='9') => c as u32,
        Key::Char(c @ 'a'..='z') => c.to_ascii_uppercase() as u32,
        Key::Char(';') => 0xBA,
        Key::Char('=') => 0xBB,
        Key::Char(',') => 0xBC,
        Key::Char('-') => 0xBD,
        Key::Char('.') => 0xBE,
        Key::Char('/') => 0xBF,
        Key::Char('`') => 0xC0,
        Key::Char('[') => 0xDB,
        Key::Char('\\') => 0xDC,
        Key::Char(']') => 0xDD,
        Key::Char('\'') => 0xDE,
        Key::Char('+') => 0x6B,
        Key::Other(vk) => vk,
        _ => return None,
    })
}

fn key_from_vk(vk: usize) -> Key {
    match vk {
        0x08 => Key::Backspace,
        0x09 => Key::Tab,
        0x0D => Key::Enter,
        0x1B => Key::Escape,
        0x20 => Key::Space,
        0x21 => Key::PageUp,
        0x22 => Key::PageDown,
        0x23 => Key::End,
        0x24 => Key::Home,
        0x25 => Key::Left,
        0x26 => Key::Up,
        0x27 => Key::Right,
        0x28 => Key::Down,
        0x2D => Key::Insert,
        0x2E => Key::Delete,
        0x30..=0x39 => Key::Char((b'0' + (vk - 0x30) as u8) as char),
        0x41..=0x5A => Key::Char((b'a' + (vk - 0x41) as u8) as char),
        0x60..=0x69 => Key::Char((b'0' + (vk - 0x60) as u8) as char),
        0x6B => Key::Char('+'),
        0x6D => Key::Char('-'),
        0x70..=0x87 => Key::F((vk - 0x6F) as u8),
        0xBA => Key::Char(';'),
        0xBB => Key::Char('='),
        0xBC => Key::Char(','),
        0xBD => Key::Char('-'),
        0xBE => Key::Char('.'),
        0xBF => Key::Char('/'),
        0xC0 => Key::Char('`'),
        0xDB => Key::Char('['),
        0xDC => Key::Char('\\'),
        0xDD => Key::Char(']'),
        0xDE => Key::Char('\''),
        _ => Key::Other(vk as u32),
    }
}

unsafe fn mods(api: &Api) -> Mods {
    let down = |vk: i32| ((api.user.GetKeyState)(vk) as u16 & 0x8000) != 0;
    let mut m = Mods { shift: down(0x10), ctrl: down(0x11), alt: down(0x12), meta: down(0x5B) || down(0x5C) };
    // AltGr arrives as Ctrl + right Alt: it is a typing modifier, not a shortcut.
    if m.ctrl && down(0xA5) {
        m.ctrl = false;
        m.alt = false;
    }
    m
}

unsafe fn client_size(api: &Api, hwnd: HWND) -> (u32, u32) {
    let mut r = RECT::default();
    (api.user.GetClientRect)(hwnd, &mut r);
    ((r.right - r.left).max(1) as u32, (r.bottom - r.top).max(1) as u32)
}

unsafe fn window_dpi(api: &Api, hwnd: HWND, hdc: HDC) -> u32 {
    if let Some(f) = api.user.GetDpiForWindow {
        let d = f(hwnd);
        if d > 0 {
            return d;
        }
    }
    if !hdc.is_null() {
        let d = (api.gdi.GetDeviceCaps)(hdc, LOGPIXELSX);
        if d > 0 {
            return d as u32;
        }
    }
    96
}

/// Deliver queued events, render one frame and present it.
unsafe fn do_frame(st: &mut State) {
    if BUSY.with(|b| b.get()) || st.app.is_none() {
        return;
    }
    BUSY.with(|b| b.set(true));
    let events: Vec<Event> = QUEUE.with(|q| std::mem::take(&mut *q.borrow_mut()));
    let app = st.app.as_mut().unwrap();
    for e in events {
        app.event(e, &mut st.host);
    }
    let now = Instant::now();
    let mut dt = (now - st.last).as_secs_f32();
    st.last = now;
    // Snap the frame time to the display period when it's close: steadier motion.
    if st.period > 0.0 && (dt - st.period).abs() < st.period * 0.2 {
        dt = st.period;
    }
    st.pace = app.frame(&mut st.host, dt);
    if std::mem::take(&mut st.host.skip_present) {
        BUSY.with(|b| b.set(false));
        return;
    }
    let api = &*st.api;
    (api.gdi.SwapBuffers)(st.hdc);
    if st.use_dwm_flush {
        if let Some(f) = api.dwm.as_ref().and_then(|d| d.DwmFlush) {
            f();
        }
    }
    // Learn the display period from presented frames while animating.
    if st.pace == Pace::Animate && !SIZING.with(|x| x.get()) {
        st.intervals.push(dt);
        if st.intervals.len() >= 90 {
            let mut v = st.intervals.clone();
            v.sort_by(|a, b| a.partial_cmp(b).unwrap());
            let med = v[v.len() / 2];
            if med < 0.004 && !st.use_dwm_flush {
                // SwapBuffers isn't waiting for vblank (common in windowed mode): let DWM pace frames.
                st.use_dwm_flush = true;
            } else if med > 0.004 {
                st.period = med;
                st.host.refresh = 1.0 / med;
            }
            st.intervals.clear();
        }
    }
    BUSY.with(|b| b.set(false));
}

/// The frame Yui does without, answered before anything else in the window is set up,
/// so the very first layout already has none: no system frame (maximized, inset by
/// the edge Windows hangs past the screen), the edges resize, Yui's title bar drags and
/// its buttons click, and the tray icon calls the window back.
unsafe fn frame_msg(api: &Api, hwnd: HWND, msg: UINT, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    match msg {
        // no frame: the whole window is Yui's (maximized, inset by the edge Windows
        // hangs past the screen)
        0x0083 if wp != 0 => {
            if api.user.IsZoomed.map_or(false, |z| z(hwnd) != 0) {
                let r = &mut *(lp as *mut RECT);
                let dpi = (SCALE.with(|x| x.get()) * 96.0).round() as UINT;
                let f = match api.user.GetSystemMetricsForDpi {
                    Some(m) => m(32, dpi) + m(92, dpi),
                    None => (8.0 * SCALE.with(|x| x.get())).round() as i32,
                };
                r.left += f;
                r.top += f;
                r.right -= f;
                r.bottom -= f;
            }
            Some(0)
        }
        0x0086 => Some((api.user.DefWindowProcW)(hwnd, msg, wp, -1)), // WM_NCACTIVATE: nothing to paint
        // where the pointer is: the edges resize, Yui's title bar drags, its buttons click
        0x0084 => {
            let bar = CAPTION.with(|c| c.get());
            if bar > 0 {
                let mut pt = POINT { x: (lp as usize & 0xffff) as u16 as i16 as i32, y: ((lp as usize >> 16) & 0xffff) as u16 as i16 as i32 };
                if let Some(f) = api.user.ScreenToClient {
                    f(hwnd, &mut pt);
                }
                let (w, h) = client_size(api, hwnd);
                let (w, h) = (w as i32, h as i32);
                if !api.user.IsZoomed.map_or(false, |z| z(hwnd) != 0) {
                    let b = (6.0 * SCALE.with(|x| x.get())).round().max(4.0) as i32;
                    let (l, r, t, d) = (pt.x < b, pt.x >= w - b, pt.y < b, pt.y >= h - b);
                    let edge = match (l, r, t, d) {
                        (true, _, true, _) => 13,
                        (_, true, true, _) => 14,
                        (true, _, _, true) => 16,
                        (_, true, _, true) => 17,
                        (true, ..) => 10,
                        (_, true, ..) => 11,
                        (_, _, true, _) => 12,
                        (.., true) => 15,
                        _ => 0,
                    };
                    if edge != 0 {
                        return Some(edge);
                    }
                }
                if (0..bar).contains(&pt.y) {
                    let on_button = CAPTION_BUTTONS.with(|c| c.get()).iter().any(|&(x, y, bw, bh)| bw > 0 && pt.x >= x && pt.x < x + bw && pt.y >= y && pt.y < y + bh);
                    return Some(if on_button { 1 } else { 2 }); // HTCLIENT, HTCAPTION
                }
                return Some(1);
            }
            None
        }
        WM_TRAY => {
            let m = (lp as usize & 0xffff) as u32;
            if m == 0x0202 || m == 0x0205 || m == 0x0203 {
                leave_tray(api, hwnd);
            }
            Some(0)
        }
        _ => None,
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: UINT, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let api = API.with(|a| a.get());
    if api.is_null() {
        return 0;
    }
    let api = &*api;
    if let Some(r) = frame_msg(api, hwnd, msg, wp, lp) {
        return r;
    }
    if STATE.with(|s| s.get()).is_null() {
        return (api.user.DefWindowProcW)(hwnd, msg, wp, lp);
    }
    let sizing = SIZING.with(|x| x.get());
    match msg {
        WM_CLOSE => {
            push(Event::CloseRequested);
            return 0;
        }
        WM_DESTROY => {
            if TRAY.with(|t| t.get()) {
                leave_tray(api, hwnd);
            }
            (api.user.PostQuitMessage)(0);
            return 0;
        }

        WM_ERASEBKGND => return 1,
        WM_PAINT => {
            (api.user.ValidateRect)(hwnd, std::ptr::null());
            if sizing {
                frame_from_wndproc();
            }
            return 0;
        }
        WM_SIZE => {
            if wp == SIZE_MINIMIZED {
                push(Event::Minimized(true));
            } else {
                let (w, h) = (loword(lp as usize) as u32, hiword(lp as usize) as u32);
                push(Event::Minimized(false));
                if w > 0 && h > 0 && (w, h) != SIZE.with(|x| x.get()) {
                    SIZE.with(|x| x.set((w, h)));
                    push(Event::Resized { w, h, scale: SCALE.with(|x| x.get()) });
                    if sizing {
                        frame_from_wndproc();
                    }
                }
            }
            return 0;
        }
        WM_ENTERSIZEMOVE => {
            SIZING.with(|x| x.set(true));
            (api.user.SetTimer)(hwnd, 1, 15, std::ptr::null_mut());
            return 0;
        }
        WM_EXITSIZEMOVE => {
            SIZING.with(|x| x.set(false));
            (api.user.KillTimer)(hwnd, 1);
            return 0;
        }
        WM_TIMER => {
            if sizing {
                frame_from_wndproc();
            }
            return 0;
        }
        WM_DPICHANGED => {
            let scale = (loword(wp) as f32 / 96.0).max(0.5);
            SCALE.with(|x| x.set(scale));
            let r = &*(lp as *const RECT);
            (api.user.SetWindowPos)(hwnd, std::ptr::null_mut(), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
            let (w, h) = client_size(api, hwnd);
            SIZE.with(|x| x.set((w, h)));
            push(Event::Resized { w, h, scale });
            return 0;
        }
        WM_GETMINMAXINFO => {
            let mm = &mut *(lp as *mut MINMAXINFO);
            let (mw, mh) = MIN_SIZE.with(|x| x.get());
            mm.ptMinTrackSize = POINT { x: mw, y: mh };
            return 0;
        }
        WM_SETCURSOR => {
            if loword(lp as usize) == HTCLIENT {
                let c = CURSOR.with(|x| x.get());
                if !c.is_null() {
                    (api.user.SetCursor)(c);
                    return 1;
                }
            }
        }
        WM_SETFOCUS => {
            push(Event::Focus(true));
            return 0;
        }
        WM_KILLFOCUS => {
            BUTTONS.with(|b| b.set(0));
            push(Event::Focus(false));
            return 0;
        }
        WM_MOUSEMOVE => {
            if !TRACKING.with(|t| t.get()) {
                let mut tme = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                (api.user.TrackMouseEvent)(&mut tme);
                TRACKING.with(|t| t.set(true));
            }
            push(Event::MouseMove { x: x_lparam(lp) as f32, y: y_lparam(lp) as f32 });
            return 0;
        }
        WM_MOUSELEAVE => {
            TRACKING.with(|t| t.set(false));
            push(Event::MouseLeave);
            return 0;
        }
        WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_LBUTTONUP | WM_RBUTTONUP | WM_MBUTTONUP => {
            let (button, bit) = match msg {
                WM_LBUTTONDOWN | WM_LBUTTONUP => (MouseButton::Left, 1),
                WM_RBUTTONDOWN | WM_RBUTTONUP => (MouseButton::Right, 2),
                _ => (MouseButton::Middle, 4),
            };
            let (x, y) = (x_lparam(lp) as f32, y_lparam(lp) as f32);
            let down = matches!(msg, WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN);
            let buttons = BUTTONS.with(|b| b.get());
            if down {
                if buttons == 0 {
                    (api.user.SetCapture)(hwnd);
                }
                BUTTONS.with(|b| b.set(buttons | bit));
                push(Event::MouseDown { button, x, y });
            } else {
                let nb = buttons & !bit;
                BUTTONS.with(|b| b.set(nb));
                if nb == 0 {
                    (api.user.ReleaseCapture)();
                }
                push(Event::MouseUp { button, x, y });
            }
            return 0;
        }
        WM_XBUTTONDOWN | WM_XBUTTONUP => {
            // the side buttons are keys as far as binding goes: 4 back, 5 forward
            let key = Key::Mouse(if hiword(wp) == 1 { 4 } else { 5 });
            let m = mods(api);
            if msg == WM_XBUTTONDOWN {
                push(Event::KeyDown { key, mods: m, repeat: false });
            } else {
                push(Event::KeyUp { key, mods: m });
            }
            return 1;
        }
        WM_MOUSEWHEEL => {
            push(Event::Wheel { dx: 0.0, dy: hiword(wp) as i16 as f32 / 120.0 });
            return 0;
        }
        WM_MOUSEHWHEEL => {
            push(Event::Wheel { dx: hiword(wp) as i16 as f32 / 120.0, dy: 0.0 });
            return 0;
        }
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            // Let Windows handle Alt+F4 and Alt+Space.
            if msg == WM_SYSKEYDOWN && (wp == 0x73 || wp == 0x20) {
                return (api.user.DefWindowProcW)(hwnd, msg, wp, lp);
            }
            let m = mods(api);
            let repeat = (lp >> 30) & 1 == 1;
            push(Event::KeyDown { key: key_from_vk(wp), mods: m, repeat });
            return 0;
        }
        WM_KEYUP | WM_SYSKEYUP => {
            let m = mods(api);
            push(Event::KeyUp { key: key_from_vk(wp), mods: m });
            return 0;
        }
        WM_CHAR => {
            let u = wp as u32;
            if (0xD800..0xDC00).contains(&u) {
                SURROGATE.with(|x| x.set(u as u16));
                return 0;
            }
            let hs = SURROGATE.with(|x| x.get());
            let c = if (0xDC00..0xE000).contains(&u) && hs != 0 {
                SURROGATE.with(|x| x.set(0));
                char::from_u32(0x10000 + (((hs as u32) - 0xD800) << 10) + (u - 0xDC00))
            } else {
                char::from_u32(u)
            };
            if let Some(c) = c {
                if !c.is_control() {
                    push(Event::Text(c));
                }
            }
            return 0;
        }
        WM_SYSCHAR => return 0,
        WM_HOTKEY => {
            let i = wp as i32 - HOTKEY_ID0;
            let hk = HOTKEYS.with(|h| h.borrow().get(i.max(0) as usize).copied());
            if let (true, Some((id, vk, hold))) = (i >= 0, hk) {
                if id != u32::MAX {
                    if hold {
                        let already = HELD.with(|h| h.borrow().iter().any(|x| x.0 == id));
                        if already {
                            return 0;
                        }
                        HELD.with(|h| h.borrow_mut().push((id, vk)));
                    }
                    push(Event::Global { id, down: true });
                }
            }
            return 0;
        }
        WM_DROPFILES => {
            let hdrop = wp as HDROP;
            if let Some(sh) = api.shell.as_ref() {
                if let (Some(q), Some(fin)) = (sh.DragQueryFileW, sh.DragFinish) {
                    let n = q(hdrop, 0xFFFF_FFFF, std::ptr::null_mut(), 0);
                    let mut files = Vec::new();
                    for i in 0..n {
                        let len = q(hdrop, i, std::ptr::null_mut(), 0) as usize;
                        let mut buf = vec![0u16; len + 1];
                        q(hdrop, i, buf.as_mut_ptr(), (len + 1) as u32);
                        files.push(PathBuf::from(String::from_utf16_lossy(&buf[..len])));
                    }
                    // where it was let go (a sticker dropped on a bud of the vine)
                    if let Some(qp) = sh.DragQueryPoint {
                        let mut pt = POINT { x: 0, y: 0 };
                        if qp(hdrop, &mut pt) != 0 {
                            push(Event::MouseMove { x: pt.x as f32, y: pt.y as f32 });
                        }
                    }
                    fin(hdrop);
                    push(Event::DroppedFiles(files));
                }
            }
            return 0;
        }
        _ => {}
    }
    (api.user.DefWindowProcW)(hwnd, msg, wp, lp)
}

pub fn run(title: &str, make_app: impl FnOnce(GlLoader, &mut dyn Host, u32, u32, f32) -> Box<dyn App>) {
    unsafe {
        let api = match (|| -> Result<Api, String> {
            Ok(Api {
                user: User32::load()?,
                gdi: Gdi32::load()?,
                gl: OpenGl32::load()?,
                dwm: Dwm::load().ok(),
                shell: Shell32::load().ok(),
                dlg: Comdlg32::load().ok(),
                mm: Winmm::load().ok(),
                opengl_module: LoadLibraryW(wide("opengl32.dll").as_ptr()),
            })
        })() {
            Ok(a) => Box::new(a),
            Err(e) => {
                message_box("Yui", &format!("Yui could not start: {e}"));
                std::process::exit(1);
            }
        };
        let api_ptr: *const Api = &*api;
        API.with(|a| a.set(api_ptr));

        if let Some(f) = api.user.SetProcessDpiAwarenessContext {
            // DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2
            f(-4isize as HANDLE);
        } else if let Some(f) = api.user.SetProcessDPIAware {
            f();
        }

        let hinst = GetModuleHandleW(std::ptr::null());
        let class = wide("YuiWindow");
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_OWNDC | CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: wndproc,
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: std::ptr::null_mut(),
            hCursor: (api.user.LoadCursorW)(std::ptr::null_mut(), 32512 as *const u16),
            hbrBackground: (api.gdi.CreateSolidBrush)(0x002C_282A),
            lpszMenuName: std::ptr::null(),
            lpszClassName: class.as_ptr(),
            hIconSm: std::ptr::null_mut(),
        };
        if (api.user.RegisterClassExW)(&wc) == 0 {
            message_box("Yui", "Yui could not register its window class.");
            std::process::exit(1);
        }

        // Initial size: 1440 x 900 logical, kept inside the work area.
        let sys_dpi = api.user.GetDpiForSystem.map(|f| f()).unwrap_or(96).max(96);
        let scale0 = sys_dpi as f32 / 96.0;
        let mut work = RECT::default();
        (api.user.SystemParametersInfoW)(SPI_GETWORKAREA, 0, &mut work as *mut RECT as *mut c_void, 0);
        let (ww, wh) = ((work.right - work.left).max(800), (work.bottom - work.top).max(600));
        let cw = ((1440.0 * scale0) as i32).min((ww as f32 * 0.92) as i32);
        let ch = ((900.0 * scale0) as i32).min((wh as f32 * 0.9) as i32);
        let mut r = RECT { left: 0, top: 0, right: cw, bottom: ch };
        match api.user.AdjustWindowRectExForDpi {
            Some(f) => {
                f(&mut r, WS_OVERLAPPEDWINDOW, 0, WS_EX_APPWINDOW, sys_dpi);
            }
            None => {
                (api.user.AdjustWindowRectEx)(&mut r, WS_OVERLAPPEDWINDOW, 0, WS_EX_APPWINDOW);
            }
        }
        let (fw, fh) = (r.right - r.left, r.bottom - r.top);
        let x = work.left + (ww - fw).max(0) / 2;
        let y = work.top + (wh - fh).max(0) / 2;
        let wtitle = wide(title);
        let hwnd =
            (api.user.CreateWindowExW)(WS_EX_APPWINDOW, class.as_ptr(), wtitle.as_ptr(), WS_OVERLAPPEDWINDOW, x, y, fw, fh, std::ptr::null_mut(), std::ptr::null_mut(), hinst, std::ptr::null_mut());
        if hwnd.is_null() {
            message_box("Yui", "Yui could not create its window.");
            std::process::exit(1);
        }
        // Dark, charcoal title bar where Windows supports it.
        if let Some(set) = api.dwm.as_ref().and_then(|d| d.DwmSetWindowAttribute) {
            let on: i32 = 1;
            if set(hwnd, 20, &on as *const i32 as *const c_void, 4) != 0 {
                set(hwnd, 19, &on as *const i32 as *const c_void, 4);
            }
            let caption: u32 = 0x0012_1113; // matches the frame colour
            set(hwnd, 35, &caption as *const u32 as *const c_void, 4);
            set(hwnd, 34, &caption as *const u32 as *const c_void, 4);
            let text: u32 = 0x00C0_B8B8;
            set(hwnd, 36, &text as *const u32 as *const c_void, 4);
        }
        if let Some(f) = api.shell.as_ref().and_then(|s| s.DragAcceptFiles) {
            f(hwnd, 1);
        }
        set_icons(&api, hwnd, sys_dpi);
        // No frame: Yui draws its own title bar. A sliver of DWM frame keeps the shadow
        // (and Windows 11's rounded corners).
        if let Some(ext) = api.dwm.as_ref().and_then(|d| d.DwmExtendFrameIntoClientArea) {
            ext(hwnd, &MARGINS { left: 0, right: 0, top: 1, bottom: 0 });
        }
        (api.user.SetWindowPos)(hwnd, std::ptr::null_mut(), 0, 0, 0, 0, 0x20 | 0x2 | 0x1 | SWP_NOZORDER | SWP_NOACTIVATE);

        // OpenGL context.
        let hdc = (api.user.GetDC)(hwnd);
        let pfd = PIXELFORMATDESCRIPTOR {
            nSize: std::mem::size_of::<PIXELFORMATDESCRIPTOR>() as u16,
            nVersion: 1,
            dwFlags: 0x4 | 0x20 | 0x1,
            iPixelType: 0,
            cColorBits: 32,
            cAlphaBits: 8,
            cDepthBits: 0,
            ..Default::default()
        };
        let pf = (api.gdi.ChoosePixelFormat)(hdc, &pfd);
        if pf == 0 || (api.gdi.SetPixelFormat)(hdc, pf, &pfd) == 0 {
            message_box("Yui", "Yui needs OpenGL, but no suitable pixel format was found. Please update your graphics driver.");
            std::process::exit(1);
        }
        let glrc = (api.gl.wglCreateContext)(hdc);
        if glrc.is_null() || (api.gl.wglMakeCurrent)(hdc, glrc) == 0 {
            message_box("Yui", "Yui could not create an OpenGL context. Please update your graphics driver.");
            std::process::exit(1);
        }
        let gpa = api.gl.wglGetProcAddress;
        let module = api.opengl_module;
        let loader = move |name: &str| -> *const c_void {
            let mut n = name.as_bytes().to_vec();
            n.push(0);
            let p = gpa(n.as_ptr());
            let bad = p.is_null() || matches!(p as isize, 1 | 2 | 3 | -1);
            if bad {
                GetProcAddress(module, n.as_ptr())
            } else {
                p
            }
        };
        // vsync
        let swap = loader("wglSwapIntervalEXT");
        if !swap.is_null() {
            let f: unsafe extern "system" fn(i32) -> BOOL = std::mem::transmute(swap);
            f(1);
        }

        let dpi = window_dpi(&api, hwnd, hdc);
        let scale = dpi as f32 / 96.0;
        let (w, h) = client_size(&api, hwnd);
        let cursors = [
            (api.user.LoadCursorW)(std::ptr::null_mut(), 32512 as *const u16),
            (api.user.LoadCursorW)(std::ptr::null_mut(), 32649 as *const u16),
            (api.user.LoadCursorW)(std::ptr::null_mut(), 32513 as *const u16),
            (api.user.LoadCursorW)(std::ptr::null_mut(), 32646 as *const u16),
            (api.user.LoadCursorW)(std::ptr::null_mut(), 32515 as *const u16),
        ];
        let host = Win32Host {
            api: api_ptr,
            hwnd,
            cursor: CursorIcon::Arrow,
            cursors,
            quit: false,
            mic: None,
            music: None,
            hud: None,
            hud_failed: false,
            skip_present: false,
            gdip: None,
            gdip_failed: false,
            refresh: 60.0,
            title: title.to_string(),
            share: None,
            cap: None,
            in_dev: WAVE_MAPPER,
            out_dev: WAVE_MAPPER,
            layered: false,
        };
        SIZE.with(|x| x.set((w, h)));
        SCALE.with(|x| x.set(scale));
        MIN_SIZE.with(|x| x.set(((720.0 * scale) as i32, (500.0 * scale) as i32)));
        CURSOR.with(|x| x.set(cursors[0]));
        let mut state = Box::new(State { api: api_ptr, hdc, app: None, host, last: Instant::now(), pace: Pace::Animate, use_dwm_flush: false, intervals: Vec::new(), period: 0.0 });
        let sp: *mut State = &mut *state;
        STATE.with(|s| s.set(sp));
        let app = make_app(&loader, &mut state.host, w, h, scale);
        state.app = Some(app);
        push(Event::Resized { w, h, scale });
        // Render before showing, so the window never flashes white.
        do_frame(&mut state);
        (api.user.ShowWindow)(hwnd, SW_SHOWDEFAULT);

        let mut msg: MSG = std::mem::zeroed();
        'main: loop {
            while (api.user.PeekMessageW)(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                if msg.message == WM_QUIT {
                    break 'main;
                }
                (api.user.TranslateMessage)(&msg);
                (api.user.DispatchMessageW)(&msg);
            }
            // a held system wide shortcut (push to talk) ends when its key comes up
            let up: Vec<u32> = HELD.with(|h| {
                let mut v = Vec::new();
                h.borrow_mut().retain(|&(id, vk)| {
                    let still = ((api.user.GetAsyncKeyState)(vk as i32) as u16 & 0x8000) != 0;
                    if !still {
                        v.push(id);
                    }
                    still
                });
                v
            });
            for id in up {
                push(Event::Global { id, down: false });
            }
            if state.host.quit {
                break;
            }
            do_frame(&mut state);
            if state.host.quit {
                break;
            }
            let wait_ms = match state.pace {
                Pace::Animate => 0,
                Pace::Ambient(s) | Pace::Idle(s) => (s * 1000.0) as u32,
            };
            if wait_ms > 0 && queue_empty() {
                (api.user.MsgWaitForMultipleObjects)(0, std::ptr::null(), 0, wait_ms, QS_ALLINPUT);
            } else if !state.use_dwm_flush && state.period == 0.0 && state.pace == Pace::Animate {
                // Until vsync behaviour is known, avoid spinning flat out.
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
        }
        if let Some(app) = state.app.as_mut() {
            app.shutdown();
        }
        state.host.set_mic_capture(false);
        state.host.set_global_binds(&[]);
        state.host.share = None;
        state.host.music_stop();
        state.host.hud = None;
        state.app = None;
        STATE.with(|s| s.set(std::ptr::null_mut()));
        (api.gl.wglMakeCurrent)(std::ptr::null_mut(), std::ptr::null_mut());
        (api.gl.wglDeleteContext)(glrc);
        (api.user.ReleaseDC)(hwnd, hdc);
        (api.user.DestroyWindow)(hwnd);
    }
}
