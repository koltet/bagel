// Hand-written bindings for the slice of Win32, COM, GDI+ and WinHTTP that Bagel uses (no crates).
// Struct layouts and constants follow the LLVM-MinGW headers; COM methods are called by vtable index
// (indices from the headers' *Vtbl structs, counting QueryInterface/AddRef/Release as 0-2).
#![allow(non_camel_case_types, non_snake_case, dead_code, clippy::upper_case_acronyms)]

use core::ffi::c_void;

pub type HWND = isize;
pub type HANDLE = isize;
pub type HDC = isize;
pub type HBRUSH = isize;
pub type HFONT = isize;
pub type HBITMAP = isize;
pub type HGDIOBJ = isize;
pub type HINSTANCE = isize;
pub type HICON = isize;
pub type HCURSOR = isize;
pub type HRGN = isize;
pub type HMENU = isize;
pub type HIMAGELIST = isize;
pub type HMONITOR = isize;
pub type HDWP = isize;
pub type HINTERNET = isize;
pub type WPARAM = usize;
pub type LPARAM = isize;
pub type LRESULT = isize;
pub type BOOL = i32;
pub type HRESULT = i32;
pub type COLORREF = u32;
pub type BSTR = *mut u16;
pub type WNDPROC = unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT;
pub type SUBCLASSPROC = unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM, usize, usize) -> LRESULT;
pub type THREADPROC = unsafe extern "system" fn(*mut c_void) -> u32;

#[repr(C)] #[derive(Clone, Copy, Default, PartialEq, Eq)]
pub struct RECT { pub left: i32, pub top: i32, pub right: i32, pub bottom: i32 }
#[repr(C)] #[derive(Clone, Copy, Default, PartialEq, Eq)]
pub struct POINT { pub x: i32, pub y: i32 }
#[repr(C)] #[derive(Clone, Copy, Default)]
pub struct SIZE { pub cx: i32, pub cy: i32 }
#[repr(C)] #[derive(Clone, Copy)]
pub struct MSG { pub hwnd: HWND, pub message: u32, pub wParam: WPARAM, pub lParam: LPARAM, pub time: u32, pub pt: POINT }
#[repr(C)]
pub struct PAINTSTRUCT { pub hdc: HDC, pub fErase: BOOL, pub rcPaint: RECT, pub fRestore: BOOL, pub fIncUpdate: BOOL, pub rgbReserved: [u8; 32] }
#[repr(C)]
pub struct WNDCLASSEXW {
    pub cbSize: u32, pub style: u32, pub lpfnWndProc: Option<WNDPROC>, pub cbClsExtra: i32, pub cbWndExtra: i32,
    pub hInstance: HINSTANCE, pub hIcon: HICON, pub hCursor: HCURSOR, pub hbrBackground: HBRUSH,
    pub lpszMenuName: *const u16, pub lpszClassName: *const u16, pub hIconSm: HICON,
}
#[repr(C)]
pub struct TRACKMOUSEEVENT { pub cbSize: u32, pub dwFlags: u32, pub hwndTrack: HWND, pub dwHoverTime: u32 }
#[repr(C)] #[derive(Clone, Copy, Default)]
pub struct SCROLLINFO { pub cbSize: u32, pub fMask: u32, pub nMin: i32, pub nMax: i32, pub nPage: u32, pub nPos: i32, pub nTrackPos: i32 }
#[repr(C)] #[derive(Default)]
pub struct MONITORINFO { pub cbSize: u32, pub rcMonitor: RECT, pub rcWork: RECT, pub dwFlags: u32 }
#[repr(C)] #[derive(Clone, Copy)]
pub struct LOGFONTW {
    pub lfHeight: i32, pub lfWidth: i32, pub lfEscapement: i32, pub lfOrientation: i32, pub lfWeight: i32,
    pub lfItalic: u8, pub lfUnderline: u8, pub lfStrikeOut: u8, pub lfCharSet: u8, pub lfOutPrecision: u8,
    pub lfClipPrecision: u8, pub lfQuality: u8, pub lfPitchAndFamily: u8, pub lfFaceName: [u16; 32],
}
#[repr(C)]
pub struct NONCLIENTMETRICSW {
    pub cbSize: u32, pub iBorderWidth: i32, pub iScrollWidth: i32, pub iScrollHeight: i32, pub iCaptionWidth: i32,
    pub iCaptionHeight: i32, pub lfCaptionFont: LOGFONTW, pub iSmCaptionWidth: i32, pub iSmCaptionHeight: i32,
    pub lfSmCaptionFont: LOGFONTW, pub iMenuWidth: i32, pub iMenuHeight: i32, pub lfMenuFont: LOGFONTW,
    pub lfStatusFont: LOGFONTW, pub lfMessageFont: LOGFONTW, pub iPaddedBorderWidth: i32,
}
#[repr(C)] #[derive(Default)]
pub struct BITMAPINFOHEADER {
    pub biSize: u32, pub biWidth: i32, pub biHeight: i32, pub biPlanes: u16, pub biBitCount: u16, pub biCompression: u32,
    pub biSizeImage: u32, pub biXPelsPerMeter: i32, pub biYPelsPerMeter: i32, pub biClrUsed: u32, pub biClrImportant: u32,
}
#[repr(C)] #[derive(Default)]
pub struct BITMAPINFO { pub bmiHeader: BITMAPINFOHEADER, pub bmiColors: [u32; 1] }
#[repr(C)]
pub struct BITMAP { pub bmType: i32, pub bmWidth: i32, pub bmHeight: i32, pub bmWidthBytes: i32, pub bmPlanes: u16, pub bmBitsPixel: u16, pub bmBits: *mut c_void }
#[repr(C)] #[derive(Clone, Copy)]
pub struct DRAWITEMSTRUCT {
    pub CtlType: u32, pub CtlID: u32, pub itemID: u32, pub itemAction: u32, pub itemState: u32,
    pub hwndItem: HWND, pub hDC: HDC, pub rcItem: RECT, pub itemData: usize,
}
#[repr(C)]
pub struct NMHDR { pub hwndFrom: HWND, pub idFrom: usize, pub code: u32 }
#[repr(C)]
pub struct NMCUSTOMDRAW {
    pub hdr: NMHDR, pub dwDrawStage: u32, pub hdc: HDC, pub rc: RECT, pub dwItemSpec: usize, pub uItemState: u32, pub lItemlParam: LPARAM,
}
#[repr(C)]
pub struct NMLVCUSTOMDRAW {
    pub nmcd: NMCUSTOMDRAW, pub clrText: COLORREF, pub clrTextBk: COLORREF, pub iSubItem: i32, pub dwItemType: u32,
    pub clrFace: COLORREF, pub iIconEffect: i32, pub iIconPhase: i32, pub iPartId: i32, pub iStateId: i32, pub rcText: RECT, pub uAlign: u32,
}
#[repr(C)]
pub struct LVITEMW {
    pub mask: u32, pub iItem: i32, pub iSubItem: i32, pub state: u32, pub stateMask: u32, pub pszText: *mut u16,
    pub cchTextMax: i32, pub iImage: i32, pub lParam: LPARAM, pub iIndent: i32, pub iGroupId: i32, pub cColumns: u32,
    pub puColumns: *mut u32, pub piColFmt: *mut i32, pub iGroup: i32,
}
#[repr(C)]
pub struct NMLVDISPINFOW { pub hdr: NMHDR, pub item: LVITEMW }
#[repr(C)]
pub struct NMITEMACTIVATE {
    pub hdr: NMHDR, pub iItem: i32, pub iSubItem: i32, pub uNewState: u32, pub uOldState: u32, pub uChanged: u32,
    pub ptAction: POINT, pub lParam: LPARAM, pub uKeyFlags: u32,
}
#[repr(C)] #[derive(Default)]
pub struct LVHITTESTINFO { pub pt: POINT, pub flags: u32, pub iItem: i32, pub iSubItem: i32, pub iGroup: i32 }
#[repr(C)]
pub struct LVCOLUMNW {
    pub mask: u32, pub fmt: i32, pub cx: i32, pub pszText: *const u16, pub cchTextMax: i32, pub iSubItem: i32,
    pub iImage: i32, pub iOrder: i32, pub cxMin: i32, pub cxDefault: i32, pub cxIdeal: i32,
}
#[repr(C)]
pub struct TTTOOLINFOW {
    pub cbSize: u32, pub uFlags: u32, pub hwnd: HWND, pub uId: usize, pub rect: RECT, pub hinst: HINSTANCE,
    pub lpszText: *const u16, pub lParam: LPARAM, pub lpReserved: *mut c_void,
}
#[repr(C)]
pub struct INITCOMMONCONTROLSEX { pub dwSize: u32, pub dwICC: u32 }
#[repr(C)]
pub struct MINMAXINFO { pub ptReserved: POINT, pub ptMaxSize: POINT, pub ptMaxPosition: POINT, pub ptMinTrackSize: POINT, pub ptMaxTrackSize: POINT }
#[repr(C)] #[derive(Clone, Copy, Default)]
pub struct FILETIME { pub dwLowDateTime: u32, pub dwHighDateTime: u32 }
#[repr(C)]
pub struct WIN32_FIND_DATAW {
    pub dwFileAttributes: u32, pub ftCreationTime: FILETIME, pub ftLastAccessTime: FILETIME, pub ftLastWriteTime: FILETIME,
    pub nFileSizeHigh: u32, pub nFileSizeLow: u32, pub dwReserved0: u32, pub dwReserved1: u32,
    pub cFileName: [u16; 260], pub cAlternateFileName: [u16; 14],
}
#[repr(C)]
pub struct STARTUPINFOW {
    pub cb: u32, pub lpReserved: *mut u16, pub lpDesktop: *mut u16, pub lpTitle: *mut u16, pub dwX: u32, pub dwY: u32,
    pub dwXSize: u32, pub dwYSize: u32, pub dwXCountChars: u32, pub dwYCountChars: u32, pub dwFillAttribute: u32,
    pub dwFlags: u32, pub wShowWindow: u16, pub cbReserved2: u16, pub lpReserved2: *mut u8,
    pub hStdInput: HANDLE, pub hStdOutput: HANDLE, pub hStdError: HANDLE,
}
#[repr(C)]
pub struct PROCESS_INFORMATION { pub hProcess: HANDLE, pub hThread: HANDLE, pub dwProcessId: u32, pub dwThreadId: u32 }
#[repr(C)]
pub struct SRWLOCK { pub ptr: *mut c_void }
#[repr(C)] #[derive(Clone, Copy, PartialEq, Eq)]
pub struct GUID { pub data1: u32, pub data2: u16, pub data3: u16, pub data4: [u8; 8] }
#[repr(C)]
pub struct PROPERTYKEY { pub fmtid: GUID, pub pid: u32 }
#[repr(C)]
pub struct PROPVARIANT { pub vt: u16, pub r1: u16, pub r2: u16, pub r3: u16, pub data: [u64; 2] }
#[repr(C)]
pub struct GdiplusStartupInput { pub GdiplusVersion: u32, pub DebugEventCallback: *mut c_void, pub SuppressBackgroundThread: BOOL, pub SuppressExternalCodecs: BOOL }
#[repr(C)] #[derive(Clone, Copy)]
pub struct PointF { pub x: f32, pub y: f32 }

impl Default for PROPVARIANT { fn default() -> Self { PROPVARIANT { vt: 0, r1: 0, r2: 0, r3: 0, data: [0; 2] } } }

pub const fn guid(d1: u32, d2: u16, d3: u16, d4: [u8; 8]) -> GUID { GUID { data1: d1, data2: d2, data3: d3, data4: d4 } }
pub const fn pkey(d1: u32, d2: u16, d3: u16, d4: [u8; 8], pid: u32) -> PROPERTYKEY { PROPERTYKEY { fmtid: guid(d1, d2, d3, d4), pid } }

pub static IID_IUNKNOWN: GUID = guid(0x00000000, 0x0000, 0x0000, [0xC0, 0, 0, 0, 0, 0, 0, 0x46]);
pub static CLSID_MF_MEDIA_ENGINE_CLASS_FACTORY: GUID = guid(0xb44392da, 0x499b, 0x446b, [0xa4, 0xcb, 0x00, 0x5f, 0xea, 0xd0, 0xe6, 0xd5]);
pub static IID_IMF_MEDIA_ENGINE_CLASS_FACTORY: GUID = guid(0x4d645ace, 0x26aa, 0x4688, [0x9b, 0xe1, 0xdf, 0x35, 0x16, 0x99, 0x0b, 0x93]);
pub static IID_IMF_MEDIA_ENGINE_NOTIFY: GUID = guid(0xfee7c112, 0xe776, 0x42b5, [0x9b, 0xbf, 0x00, 0x48, 0x52, 0x4e, 0x2b, 0xd5]);
pub static MF_MEDIA_ENGINE_CALLBACK: GUID = guid(0xc60381b8, 0x83a4, 0x41f8, [0xa3, 0xd0, 0xde, 0x05, 0x07, 0x68, 0x49, 0xa9]);
pub static MF_MEDIA_ENGINE_AUDIO_CATEGORY: GUID = guid(0xc8d4c51d, 0x350e, 0x41f2, [0xba, 0x46, 0xfa, 0xeb, 0xbb, 0x08, 0x57, 0xf6]);
pub static IID_IPROPERTY_STORE: GUID = guid(0x886d8eeb, 0x8cf2, 0x4446, [0x8d, 0x02, 0xcd, 0xba, 0x1d, 0xbd, 0xcf, 0x99]);
pub static IID_ISHELL_ITEM_IMAGE_FACTORY: GUID = guid(0xbcc18b79, 0xba16, 0x442f, [0x80, 0xc4, 0x8a, 0x59, 0xc3, 0x0c, 0x46, 0x3b]);
pub static CLSID_FILE_OPEN_DIALOG: GUID = guid(0xdc1c5a9c, 0xe88a, 0x4dde, [0xa5, 0xa1, 0x60, 0xf8, 0x2a, 0x20, 0xae, 0xf7]);
pub static IID_IFILE_OPEN_DIALOG: GUID = guid(0xd57c7288, 0xd4ad, 0x4768, [0xbe, 0x02, 0x9d, 0x96, 0x95, 0x32, 0xd9, 0x60]);
pub static FOLDERID_ROAMING_APP_DATA: GUID = guid(0x3eb685db, 0x65f9, 0x4cf6, [0xa0, 0x3a, 0xe3, 0xef, 0x65, 0x72, 0x9f, 0x3d]);

const MUSIC: (u32, u16, u16, [u8; 8]) = (0x56a3372e, 0xce9c, 0x11d2, [0x9f, 0x0e, 0x00, 0x60, 0x97, 0xc6, 0x86, 0xf6]);
pub static PKEY_TITLE: PROPERTYKEY = pkey(0xf29f85e0, 0x4ff9, 0x1068, [0xab, 0x91, 0x08, 0x00, 0x2b, 0x27, 0xb3, 0xd9], 2);
pub static PKEY_MEDIA_DURATION: PROPERTYKEY = pkey(0x64440490, 0x4c8b, 0x11d1, [0x8b, 0x70, 0x08, 0x00, 0x36, 0xb1, 0x1a, 0x03], 3);
pub static PKEY_MEDIA_YEAR: PROPERTYKEY = pkey(MUSIC.0, MUSIC.1, MUSIC.2, MUSIC.3, 5);
pub static PKEY_MUSIC_ALBUM_ARTIST: PROPERTYKEY = pkey(MUSIC.0, MUSIC.1, MUSIC.2, MUSIC.3, 13);
pub static PKEY_MUSIC_ALBUM_TITLE: PROPERTYKEY = pkey(MUSIC.0, MUSIC.1, MUSIC.2, MUSIC.3, 4);
pub static PKEY_MUSIC_ARTIST: PROPERTYKEY = pkey(MUSIC.0, MUSIC.1, MUSIC.2, MUSIC.3, 2);
pub static PKEY_MUSIC_GENRE: PROPERTYKEY = pkey(MUSIC.0, MUSIC.1, MUSIC.2, MUSIC.3, 11);
pub static PKEY_MUSIC_PART_OF_SET: PROPERTYKEY = pkey(MUSIC.0, MUSIC.1, MUSIC.2, MUSIC.3, 37);
pub static PKEY_COMMENT: PROPERTYKEY = pkey(0xf29f85e0, 0x4ff9, 0x1068, [0xab, 0x91, 0x08, 0x00, 0x2b, 0x27, 0xb3, 0xd9], 6);
pub static PKEY_MUSIC_TRACK_NUMBER: PROPERTYKEY = pkey(MUSIC.0, MUSIC.1, MUSIC.2, MUSIC.3, 7);

// ---- constants ----
pub const WM_CREATE: u32 = 0x0001;
pub const WM_DESTROY: u32 = 0x0002;
pub const WM_SIZE: u32 = 0x0005;
pub const WM_PAINT: u32 = 0x000F;
pub const WM_CLOSE: u32 = 0x0010;
pub const WM_ERASEBKGND: u32 = 0x0014;
pub const WM_ENDSESSION: u32 = 0x0016;
pub const WM_SETCURSOR: u32 = 0x0020;
pub const WM_MOUSEACTIVATE: u32 = 0x0021;
pub const WM_GETMINMAXINFO: u32 = 0x0024;
pub const WM_DRAWITEM: u32 = 0x002B;
pub const WM_SETFONT: u32 = 0x0030;
pub const WM_GETFONT: u32 = 0x0031;
pub const WM_NOTIFY: u32 = 0x004E;
pub const WM_NCLBUTTONDOWN: u32 = 0x00A1;
pub const WM_NCRBUTTONDOWN: u32 = 0x00A4;
pub const WM_KEYDOWN: u32 = 0x0100;
pub const WM_KEYUP: u32 = 0x0101;
pub const WM_CHAR: u32 = 0x0102;
pub const WM_SYSKEYDOWN: u32 = 0x0104;
pub const WM_SYSKEYUP: u32 = 0x0105;
pub const WM_SYSCHAR: u32 = 0x0106;
pub const WM_COMMAND: u32 = 0x0111;
pub const WM_TIMER: u32 = 0x0113;
pub const WM_HSCROLL: u32 = 0x0114;
pub const WM_CHANGEUISTATE: u32 = 0x0127;
pub const WM_UPDATEUISTATE: u32 = 0x0128;
pub const WM_CTLCOLOREDIT: u32 = 0x0133;
pub const WM_CTLCOLORSTATIC: u32 = 0x0138;
pub const WM_MOUSEMOVE: u32 = 0x0200;
pub const WM_LBUTTONDOWN: u32 = 0x0201;
pub const WM_LBUTTONUP: u32 = 0x0202;
pub const WM_LBUTTONDBLCLK: u32 = 0x0203;
pub const WM_RBUTTONDOWN: u32 = 0x0204;
pub const WM_MBUTTONDOWN: u32 = 0x0207;
pub const WM_MOUSEWHEEL: u32 = 0x020A;
pub const WM_CAPTURECHANGED: u32 = 0x0215;
pub const WM_MOUSELEAVE: u32 = 0x02A3;
pub const WM_DPICHANGED: u32 = 0x02E0;
pub const WM_HOTKEY: u32 = 0x0312;
pub const WM_COPYDATA: u32 = 0x004A;
pub const COPY_OPEN: usize = 0x4261_6731;   // our WM_COPYDATA tag: a file path to play
#[repr(C)]
pub struct COPYDATASTRUCT { pub dwData: usize, pub cbData: u32, pub lpData: *const c_void }
pub const HKEY_CURRENT_USER: isize = 0x8000_0001u32 as i32 as isize;
pub const REG_SZ: u32 = 1;
pub const SHCNE_ASSOCCHANGED: i32 = 0x0800_0000;
pub const SHCNF_IDLIST: u32 = 0;
pub const WM_APPCOMMAND: u32 = 0x0319;
pub const WM_USER: u32 = 0x0400;
pub const WM_APP: u32 = 0x8000;

pub const WS_CHILD: u32 = 0x4000_0000;
pub const WS_VISIBLE: u32 = 0x1000_0000;
pub const WS_TABSTOP: u32 = 0x0001_0000;
pub const WS_POPUP: u32 = 0x8000_0000;
pub const WS_CAPTION: u32 = 0x00C0_0000;
pub const WS_SYSMENU: u32 = 0x0008_0000;
pub const WS_OVERLAPPEDWINDOW: u32 = 0x00CF_0000;
pub const WS_CLIPCHILDREN: u32 = 0x0200_0000;
pub const WS_EX_DLGMODALFRAME: u32 = 0x1;
pub const WS_EX_TOOLWINDOW: u32 = 0x80;
pub const WS_EX_TOPMOST: u32 = 0x8;
pub const WS_EX_NOACTIVATE: u32 = 0x0800_0000;
pub const WS_EX_CONTROLPARENT: u32 = 0x0001_0000;
pub const ES_AUTOHSCROLL: u32 = 0x80;
pub const ES_NUMBER: u32 = 0x2000;
pub const SS_LEFT: u32 = 0;
pub const SS_RIGHT: u32 = 2;
pub const SS_OWNERDRAW: u32 = 0xD;
pub const SS_NOPREFIX: u32 = 0x80;
pub const SS_NOTIFY: u32 = 0x100;
pub const SS_CENTERIMAGE: u32 = 0x200;
pub const SS_ENDELLIPSIS: u32 = 0x4000;
pub const BS_OWNERDRAW: u32 = 0xB;
pub const EM_GETSEL: u32 = 0xB0;
pub const EM_SETSEL: u32 = 0xB1;
pub const EM_REPLACESEL: u32 = 0xC2;
pub const EM_LIMITTEXT: u32 = 0xC5;
pub const EN_SETFOCUS: u32 = 0x100;
pub const EN_KILLFOCUS: u32 = 0x200;
pub const EN_CHANGE: u32 = 0x300;
pub const STN_CLICKED: u32 = 0;
pub const STN_DBLCLK: u32 = 1;
pub const IDOK: i32 = 1;
pub const IDCANCEL: i32 = 2;
pub const IDYES: i32 = 6;
pub const SW_HIDE: i32 = 0;
pub const SW_SHOW: i32 = 5;
pub const SW_SHOWNA: i32 = 8;
pub const SW_RESTORE: i32 = 9;
pub const SWP_NOSIZE: u32 = 0x1;
pub const SWP_NOZORDER: u32 = 0x4;
pub const SWP_NOACTIVATE: u32 = 0x10;
pub const SWP_SHOWWINDOW: u32 = 0x40;
pub const SWP_HIDEWINDOW: u32 = 0x80;
pub const SIZE_MINIMIZED: usize = 1;
pub const MA_NOACTIVATE: isize = 3;
pub const TME_LEAVE: u32 = 2;
pub const CS_VREDRAW: u32 = 1;
pub const CS_HREDRAW: u32 = 2;
pub const CS_DROPSHADOW: u32 = 0x0002_0000;
pub const DT_LEFT: u32 = 0;
pub const DT_TOP: u32 = 0;
pub const DT_CENTER: u32 = 1;
pub const DT_VCENTER: u32 = 4;
pub const DT_BOTTOM: u32 = 8;
pub const DT_SINGLELINE: u32 = 0x20;
pub const DT_CALCRECT: u32 = 0x400;
pub const DT_NOPREFIX: u32 = 0x800;
pub const DT_END_ELLIPSIS: u32 = 0x8000;
pub const TRANSPARENT: i32 = 1;
pub const SRCCOPY: u32 = 0x00CC_0020;
pub const HALFTONE: i32 = 4;
pub const DIB_RGB_COLORS: u32 = 0;
pub const BI_RGB: u32 = 0;
pub const DC_BRUSH: i32 = 18;
pub const FW_NORMAL: i32 = 400;
pub const FW_BOLD: i32 = 700;
pub const ODT_BUTTON: u32 = 4;
pub const ODS_SELECTED: u32 = 1;
pub const ODS_FOCUS: u32 = 0x10;
pub const GWLP_ID: i32 = -12;
pub const MB_YESNO: u32 = 0x4;
pub const MB_ICONERROR: u32 = 0x10;
pub const MB_ICONQUESTION: u32 = 0x20;
pub const MB_ICONWARNING: u32 = 0x30;
pub const MB_ICONINFORMATION: u32 = 0x40;
pub const MOD_NOREPEAT: u32 = 0x4000;
pub const VK_BACK: u32 = 0x08;
pub const VK_RETURN: u32 = 0x0D;
pub const VK_SHIFT: u32 = 0x10;
pub const VK_CONTROL: u32 = 0x11;
pub const VK_MENU: u32 = 0x12;
pub const VK_ESCAPE: u32 = 0x1B;
pub const VK_SPACE: u32 = 0x20;
pub const VK_PRIOR: u32 = 0x21;
pub const VK_LEFT: u32 = 0x25;
pub const VK_UP: u32 = 0x26;
pub const VK_RIGHT: u32 = 0x27;
pub const VK_DOWN: u32 = 0x28;
pub const VK_DELETE: u32 = 0x2E;
pub const VK_LWIN: u32 = 0x5B;
pub const VK_RWIN: u32 = 0x5C;
pub const VK_DIVIDE: u32 = 0x6F;
pub const VK_F9: u32 = 0x78;
pub const VK_NUMLOCK: u32 = 0x90;
pub const VK_MEDIA_NEXT_TRACK: u32 = 0xB0;
pub const VK_MEDIA_PREV_TRACK: u32 = 0xB1;
pub const VK_MEDIA_STOP: u32 = 0xB2;
pub const VK_MEDIA_PLAY_PAUSE: u32 = 0xB3;
pub const MAPVK_VK_TO_VSC: u32 = 0;
pub const APPCOMMAND_MEDIA_NEXTTRACK: u32 = 11;
pub const APPCOMMAND_MEDIA_PREVIOUSTRACK: u32 = 12;
pub const APPCOMMAND_MEDIA_STOP: u32 = 13;
pub const APPCOMMAND_MEDIA_PLAY_PAUSE: u32 = 14;
pub const FAPPCOMMAND_MASK: u32 = 0xF000;
pub const UIS_SET: u32 = 1;
pub const UIS_CLEAR: u32 = 2;
pub const UISF_HIDEFOCUS: u32 = 1;
pub const SB_VERT: i32 = 1;
pub const SIF_ALL: u32 = 0x17;
pub const WHEEL_DELTA: i32 = 120;
pub const MONITOR_DEFAULTTONEAREST: u32 = 2;
pub const SPI_GETNONCLIENTMETRICS: u32 = 0x29;
pub const SM_CXVSCROLL: i32 = 2;
pub const DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2: isize = -4;
pub const IDC_ARROW: usize = 32512;
pub const IDC_HAND: usize = 32649;
pub const IDI_APPLICATION: usize = 32512;
pub const COINIT_MULTITHREADED: u32 = 0;
pub const COINIT_APARTMENTTHREADED: u32 = 2;
pub const COINIT_DISABLE_OLE1DDE: u32 = 4;
pub const CLSCTX_INPROC_SERVER: u32 = 1;
pub const FOS_PICKFOLDERS: u32 = 0x20;
pub const FOS_FORCEFILESYSTEM: u32 = 0x40;
pub const FOS_ALLOWMULTISELECT: u32 = 0x200;
pub const FOS_PATHMUSTEXIST: u32 = 0x800;
pub const SIGDN_FILESYSPATH: u32 = 0x8005_8000;
pub const SIIGBF_THUMBNAILONLY: u32 = 0x8;
pub const GPS_DEFAULT: u32 = 0;
pub const GPS_READWRITE: u32 = 2;
pub const VT_EMPTY: u16 = 0;
pub const VT_UI4: u16 = 19;
pub const VT_UI8: u16 = 21;
pub const VT_LPWSTR: u16 = 31;
pub const VT_VECTOR: u16 = 0x1000;
pub const GENERIC_READ: u32 = 0x8000_0000;
pub const GENERIC_WRITE: u32 = 0x4000_0000;
pub const FILE_SHARE_READ: u32 = 1;
pub const CREATE_ALWAYS: u32 = 2;
pub const OPEN_EXISTING: u32 = 3;
pub const FILE_ATTRIBUTE_SYSTEM: u32 = 0x4;
pub const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x10;
pub const FILE_ATTRIBUTE_NORMAL: u32 = 0x80;
pub const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
pub const INVALID_HANDLE_VALUE: HANDLE = -1;
pub const INVALID_FILE_ATTRIBUTES: u32 = 0xFFFF_FFFF;
pub const INVALID_FILE_SIZE: u32 = 0xFFFF_FFFF;
pub const MOVEFILE_REPLACE_EXISTING: u32 = 1;
pub const MOVEFILE_WRITE_THROUGH: u32 = 8;
pub const CP_UTF8: u32 = 65001;
pub const DRIVE_FIXED: u32 = 3;
pub const INFINITE: u32 = 0xFFFF_FFFF;
pub const THREAD_PRIORITY_BELOW_NORMAL: i32 = -1;
pub const FIND_EX_INFO_BASIC: i32 = 1;
pub const FIND_EX_SEARCH_NAME_MATCH: i32 = 0;
pub const FIND_FIRST_EX_LARGE_FETCH: u32 = 2;

pub const LVM_FIRST: u32 = 0x1000;
pub const LVM_SETBKCOLOR: u32 = LVM_FIRST + 1;
pub const LVM_SETIMAGELIST: u32 = LVM_FIRST + 3;
pub const LVM_GETITEMCOUNT: u32 = LVM_FIRST + 4;
pub const LVM_GETNEXTITEM: u32 = LVM_FIRST + 12;
pub const LVM_GETITEMRECT: u32 = LVM_FIRST + 14;
pub const LVM_HITTEST: u32 = LVM_FIRST + 18;
pub const LVM_ENSUREVISIBLE: u32 = LVM_FIRST + 19;
pub const LVM_SCROLL: u32 = LVM_FIRST + 20;
pub const LVM_REDRAWITEMS: u32 = LVM_FIRST + 21;
pub const LVM_ARRANGE: u32 = LVM_FIRST + 22;
pub const LVM_GETCOLUMNWIDTH: u32 = LVM_FIRST + 29;
pub const LVM_SETCOLUMNWIDTH: u32 = LVM_FIRST + 30;
pub const LVM_SETTEXTCOLOR: u32 = LVM_FIRST + 36;
pub const LVM_SETTEXTBKCOLOR: u32 = LVM_FIRST + 38;
pub const LVM_SETITEMSTATE: u32 = LVM_FIRST + 43;
pub const LVM_GETITEMSTATE: u32 = LVM_FIRST + 44;
pub const LVM_SETITEMCOUNT: u32 = LVM_FIRST + 47;
pub const LVM_GETITEMSPACING: u32 = LVM_FIRST + 51;
pub const LVM_SETICONSPACING: u32 = LVM_FIRST + 53;
pub const LVM_SETEXTENDEDLISTVIEWSTYLE: u32 = LVM_FIRST + 54;
pub const LVM_INSERTCOLUMNW: u32 = LVM_FIRST + 97;
pub const LVM_SETVIEW: u32 = LVM_FIRST + 142;
pub const LVN_GETDISPINFOW: u32 = 0u32.wrapping_sub(100).wrapping_sub(77);
pub const LVN_ITEMACTIVATE: u32 = 0u32.wrapping_sub(100).wrapping_sub(14);
pub const NM_CLICK: u32 = 0u32.wrapping_sub(2);
pub const NM_RCLICK: u32 = 0u32.wrapping_sub(5);
pub const NM_CUSTOMDRAW: u32 = 0u32.wrapping_sub(12);
pub const LVIR_BOUNDS: i32 = 0;
pub const LVIR_ICON: i32 = 1;
pub const LVIR_LABEL: i32 = 2;
pub const LVNI_SELECTED: u32 = 0x2;
pub const LVIS_FOCUSED: u32 = 0x1;
pub const LVIS_SELECTED: u32 = 0x2;
pub const LVSIL_NORMAL: usize = 0;
pub const LVSIL_SMALL: usize = 1;
pub const LV_VIEW_ICON: usize = 0;
pub const LV_VIEW_DETAILS: usize = 1;
pub const LVA_DEFAULT: usize = 0;
pub const LVS_REPORT: u32 = 0x1;
pub const LVS_SINGLESEL: u32 = 0x4;
pub const LVS_SHOWSELALWAYS: u32 = 0x8;
pub const LVS_OWNERDATA: u32 = 0x1000;
pub const LVS_NOCOLUMNHEADER: u32 = 0x4000;
pub const LVS_EX_FULLROWSELECT: u32 = 0x20;
pub const LVS_EX_DOUBLEBUFFER: u32 = 0x10000;
pub const LVCF_FMT: u32 = 0x1;
pub const LVCF_WIDTH: u32 = 0x2;
pub const LVCF_TEXT: u32 = 0x4;
pub const LVCFMT_LEFT: i32 = 0x0;
pub const LVCFMT_RIGHT: i32 = 0x1;
pub const CW_USEDEFAULT: i32 = 0x8000_0000u32 as i32;
pub const LVIF_TEXT: u32 = 0x1;
pub const LVIF_IMAGE: u32 = 0x2;
pub const CDDS_PREPAINT: u32 = 0x1;
pub const CDDS_POSTPAINT: u32 = 0x2;
pub const CDDS_ITEM: u32 = 0x10000;
pub const CDDS_SUBITEM: u32 = 0x20000;
pub const CDDS_ITEMPREPAINT: u32 = CDDS_ITEM | CDDS_PREPAINT;
pub const CDDS_ITEMPOSTPAINT: u32 = CDDS_ITEM | CDDS_POSTPAINT;
pub const CDRF_DODEFAULT: LRESULT = 0;
pub const CDRF_NEWFONT: LRESULT = 0x2;
pub const CDRF_SKIPDEFAULT: LRESULT = 0x4;
pub const CDRF_NOTIFYPOSTPAINT: LRESULT = 0x10;
pub const CDRF_NOTIFYITEMDRAW: LRESULT = 0x20;
pub const CDRF_NOTIFYSUBITEMDRAW: LRESULT = 0x20;
pub const CDIS_SELECTED: u32 = 0x1;
pub const CDIS_FOCUS: u32 = 0x10;
pub const CDIS_HOT: u32 = 0x40;
pub const CLR_NONE: COLORREF = 0xFFFF_FFFF;
pub const TBM_GETPOS: u32 = WM_USER;
pub const TBM_GETRANGEMIN: u32 = WM_USER + 1;
pub const TBM_GETRANGEMAX: u32 = WM_USER + 2;
pub const TBM_SETPOS: u32 = WM_USER + 5;
pub const TBM_SETRANGEMAX: u32 = WM_USER + 8;
pub const TBM_SETPAGESIZE: u32 = WM_USER + 21;
pub const TBM_GETTHUMBRECT: u32 = WM_USER + 25;
pub const TBM_GETCHANNELRECT: u32 = WM_USER + 26;
pub const TBCD_THUMB: usize = 0x2;
pub const TBCD_CHANNEL: usize = 0x3;
pub const TB_THUMBTRACK: u32 = 5;
pub const TB_ENDTRACK: u32 = 8;
pub const TBS_HORZ: u32 = 0;
pub const TBS_BOTH: u32 = 0x8;
pub const TBS_NOTICKS: u32 = 0x10;
pub const TTM_ADDTOOLW: u32 = WM_USER + 50;
pub const TTS_ALWAYSTIP: u32 = 0x1;
pub const TTF_IDISHWND: u32 = 0x1;
pub const TTF_SUBCLASS: u32 = 0x10;
pub const ILC_COLOR32: u32 = 0x20;
pub const ICC_LISTVIEW_CLASSES: u32 = 0x1;
pub const ICC_BAR_CLASSES: u32 = 0x4;
pub const ICC_STANDARD_CLASSES: u32 = 0x4000;

pub const MF_VERSION: u32 = 0x0002_0070;
pub const MFSTARTUP_LITE: u32 = 1;
pub const MF_MEDIA_ENGINE_AUDIOONLY: u32 = 1;
pub const MF_MEDIA_ENGINE_EVENT_ERROR: u32 = 5;
pub const MF_MEDIA_ENGINE_EVENT_PAUSE: u32 = 9;
pub const MF_MEDIA_ENGINE_EVENT_PLAYING: u32 = 13;
pub const MF_MEDIA_ENGINE_EVENT_ENDED: u32 = 19;
pub const MF_MEDIA_ENGINE_EVENT_DURATIONCHANGE: u32 = 21;
pub const AUDIO_CATEGORY_MEDIA: u32 = 11;

pub const WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY: u32 = 4;
pub const INTERNET_DEFAULT_HTTPS_PORT: u16 = 443;
pub const WINHTTP_FLAG_SECURE: u32 = 0x0080_0000;
pub const WINHTTP_OPTION_DISABLE_FEATURE: u32 = 63;
pub const WINHTTP_DISABLE_REDIRECTS: u32 = 2;
pub const WINHTTP_QUERY_STATUS_CODE: u32 = 19;
pub const WINHTTP_QUERY_LOCATION: u32 = 33;
pub const WINHTTP_QUERY_FLAG_NUMBER: u32 = 0x2000_0000;

pub const E_NOINTERFACE: HRESULT = 0x8000_4002u32 as i32;
pub const S_OK: HRESULT = 0;

// GDI+ enums
pub const SMOOTHING_MODE_ANTIALIAS: i32 = 4;
pub const PIXEL_OFFSET_MODE_HALF: i32 = 4;
pub const UNIT_WORLD: i32 = 0;
pub const LINE_JOIN_MITER: i32 = 0;
pub const LINE_CAP_SQUARE: i32 = 1;
pub const FILL_MODE_ALTERNATE: i32 = 0;

#[inline] pub fn rgb(r: u8, g: u8, b: u8) -> COLORREF { r as u32 | (g as u32) << 8 | (b as u32) << 16 }
#[inline] pub fn get_r(c: COLORREF) -> u8 { c as u8 }
#[inline] pub fn get_g(c: COLORREF) -> u8 { (c >> 8) as u8 }
#[inline] pub fn get_b(c: COLORREF) -> u8 { (c >> 16) as u8 }
#[inline] pub fn loword(v: usize) -> u32 { (v & 0xFFFF) as u32 }
#[inline] pub fn hiword(v: usize) -> u32 { ((v >> 16) & 0xFFFF) as u32 }
#[inline] pub fn makelong(lo: u32, hi: u32) -> u32 { (lo & 0xFFFF) | (hi & 0xFFFF) << 16 }
#[inline] pub fn get_x_lparam(lp: LPARAM) -> i32 { (lp & 0xFFFF) as u16 as i16 as i32 }
#[inline] pub fn get_y_lparam(lp: LPARAM) -> i32 { ((lp >> 16) & 0xFFFF) as u16 as i16 as i32 }
#[inline] pub fn get_wheel_delta(wp: WPARAM) -> i32 { ((wp >> 16) & 0xFFFF) as u16 as i16 as i32 }
#[inline] pub fn succeeded(hr: HRESULT) -> bool { hr >= 0 }

// ---- functions ----
pub const ES_SYSTEM_REQUIRED: u32 = 1;
pub const ES_DISPLAY_REQUIRED: u32 = 2;
pub const ES_CONTINUOUS: u32 = 0x8000_0000;
#[link(name = "kernel32")]
extern "system" {
    pub fn CreateThread(attr: *mut c_void, stack: usize, start: THREADPROC, param: *mut c_void, flags: u32, id: *mut u32) -> HANDLE;
    pub fn SetThreadPriority(h: HANDLE, p: i32) -> BOOL;
    pub fn CloseHandle(h: HANDLE) -> BOOL;
    pub fn CreateEventW(attr: *mut c_void, manual: BOOL, initial: BOOL, name: *const u16) -> HANDLE;
    pub fn SetEvent(h: HANDLE) -> BOOL;
    pub fn WaitForSingleObject(h: HANDLE, ms: u32) -> u32;
    pub fn AcquireSRWLockExclusive(l: *mut SRWLOCK);
    pub fn ReleaseSRWLockExclusive(l: *mut SRWLOCK);
    pub fn GetTickCount64() -> u64;
    pub fn SetThreadExecutionState(flags: u32) -> u32;
    pub fn Sleep(ms: u32);
    pub fn FindFirstFileExW(name: *const u16, level: i32, data: *mut WIN32_FIND_DATAW, op: i32, filter: *mut c_void, flags: u32) -> HANDLE;
    pub fn FindNextFileW(h: HANDLE, data: *mut WIN32_FIND_DATAW) -> BOOL;
    pub fn FindClose(h: HANDLE) -> BOOL;
    pub fn CreateFileW(name: *const u16, access: u32, share: u32, sa: *mut c_void, disp: u32, flags: u32, tmpl: HANDLE) -> HANDLE;
    pub fn WriteFile(h: HANDLE, buf: *const c_void, n: u32, written: *mut u32, ov: *mut c_void) -> BOOL;
    pub fn ReadFile(h: HANDLE, buf: *mut c_void, n: u32, read: *mut u32, ov: *mut c_void) -> BOOL;
    pub fn FlushFileBuffers(h: HANDLE) -> BOOL;
    pub fn GetFileSize(h: HANDLE, high: *mut u32) -> u32;
    pub fn MoveFileExW(from: *const u16, to: *const u16, flags: u32) -> BOOL;
    pub fn DeleteFileW(name: *const u16) -> BOOL;
    pub fn CreateDirectoryW(name: *const u16, sa: *mut c_void) -> BOOL;
    pub fn GetFileAttributesW(name: *const u16) -> u32;
    pub fn GetModuleFileNameW(m: HINSTANCE, buf: *mut u16, n: u32) -> u32;
    pub fn GetModuleHandleW(name: *const u16) -> HINSTANCE;
    pub fn CreateProcessW(app: *const u16, cmd: *mut u16, pa: *mut c_void, ta: *mut c_void, inherit: BOOL, flags: u32,
                          env: *mut c_void, dir: *const u16, si: *mut STARTUPINFOW, pi: *mut PROCESS_INFORMATION) -> BOOL;
    pub fn GetLogicalDrives() -> u32;
    pub fn GetDriveTypeW(root: *const u16) -> u32;
    pub fn MulDiv(a: i32, b: i32, c: i32) -> i32;
    pub fn WideCharToMultiByte(cp: u32, flags: u32, w: *const u16, wn: i32, m: *mut u8, mn: i32, def: *const u8, used: *mut BOOL) -> i32;
    pub fn MultiByteToWideChar(cp: u32, flags: u32, m: *const u8, mn: i32, w: *mut u16, wn: i32) -> i32;
    pub fn GetTempPathW(n: u32, buf: *mut u16) -> u32;
}

#[link(name = "user32")]
extern "system" {
    pub fn RegisterClassExW(wc: *const WNDCLASSEXW) -> u16;
    pub fn CreateWindowExW(ex: u32, cls: *const u16, name: *const u16, style: u32, x: i32, y: i32, w: i32, h: i32,
                           parent: HWND, menu: HMENU, inst: HINSTANCE, param: *mut c_void) -> HWND;
    pub fn DefWindowProcW(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT;
    pub fn DestroyWindow(h: HWND) -> BOOL;
    pub fn ShowWindow(h: HWND, cmd: i32) -> BOOL;
    pub fn UpdateWindow(h: HWND) -> BOOL;
    pub fn SetFocus(h: HWND) -> HWND;
    pub fn GetFocus() -> HWND;
    pub fn EnableWindow(h: HWND, on: BOOL) -> BOOL;
    pub fn GetWindowLongPtrW(h: HWND, i: i32) -> isize;
    pub fn GetMessageW(msg: *mut MSG, h: HWND, min: u32, max: u32) -> BOOL;
    pub fn TranslateMessage(msg: *const MSG) -> BOOL;
    pub fn DispatchMessageW(msg: *const MSG) -> LRESULT;
    pub fn IsDialogMessageW(h: HWND, msg: *mut MSG) -> BOOL;
    pub fn PostMessageW(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> BOOL;
    pub fn SendMessageW(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT;
    pub fn PostQuitMessage(code: i32);
    pub fn IsWindow(h: HWND) -> BOOL;
    pub fn IsWindowVisible(h: HWND) -> BOOL;
    pub fn IsIconic(h: HWND) -> BOOL;
    pub fn FindWindowW(class: *const u16, title: *const u16) -> HWND;
    pub fn SetTimer(h: HWND, id: usize, ms: u32, f: *mut c_void) -> usize;
    pub fn KillTimer(h: HWND, id: usize) -> BOOL;
    pub fn SetWindowTextW(h: HWND, s: *const u16) -> BOOL;
    pub fn GetWindowTextW(h: HWND, s: *mut u16, n: i32) -> i32;
    pub fn GetWindowTextLengthW(h: HWND) -> i32;
    pub fn GetClientRect(h: HWND, r: *mut RECT) -> BOOL;
    pub fn GetWindowRect(h: HWND, r: *mut RECT) -> BOOL;
    pub fn SetWindowPos(h: HWND, after: HWND, x: i32, y: i32, w: i32, hh: i32, flags: u32) -> BOOL;
    pub fn BeginDeferWindowPos(n: i32) -> HDWP;
    pub fn DeferWindowPos(d: HDWP, h: HWND, after: HWND, x: i32, y: i32, w: i32, hh: i32, flags: u32) -> HDWP;
    pub fn EndDeferWindowPos(d: HDWP) -> BOOL;
    pub fn SetWindowRgn(h: HWND, rgn: HRGN, redraw: BOOL) -> i32;
    pub fn GetCursorPos(p: *mut POINT) -> BOOL;
    pub fn ScreenToClient(h: HWND, p: *mut POINT) -> BOOL;
    pub fn ClientToScreen(h: HWND, p: *mut POINT) -> BOOL;
    pub fn SetCapture(h: HWND) -> HWND;
    pub fn ReleaseCapture() -> BOOL;
    pub fn TrackMouseEvent(t: *mut TRACKMOUSEEVENT) -> BOOL;
    pub fn GetForegroundWindow() -> HWND;
    pub fn MonitorFromRect(r: *const RECT, flags: u32) -> HMONITOR;
    pub fn GetMonitorInfoW(m: HMONITOR, mi: *mut MONITORINFO) -> BOOL;
    pub fn LoadCursorW(inst: HINSTANCE, name: *const u16) -> HCURSOR;
    pub fn LoadIconW(inst: HINSTANCE, name: *const u16) -> HICON;
    pub fn SetCursor(c: HCURSOR) -> HCURSOR;
    pub fn MessageBoxW(h: HWND, text: *const u16, caption: *const u16, flags: u32) -> i32;
    pub fn RegisterHotKey(h: HWND, id: i32, mods: u32, vk: u32) -> BOOL;
    pub fn UnregisterHotKey(h: HWND, id: i32) -> BOOL;
    pub fn GetKeyState(vk: i32) -> i16;
    pub fn MapVirtualKeyW(code: u32, map: u32) -> u32;
    pub fn GetKeyNameTextW(lp: i32, buf: *mut u16, n: i32) -> i32;
    pub fn GetScrollInfo(h: HWND, bar: i32, si: *mut SCROLLINFO) -> BOOL;
    pub fn GetParent(h: HWND) -> HWND;
    pub fn SystemParametersInfoForDpi(action: u32, param: u32, pv: *mut c_void, ini: u32, dpi: u32) -> BOOL;
    pub fn GetDpiForWindow(h: HWND) -> u32;
    pub fn GetDpiForSystem() -> u32;
    pub fn GetSystemMetricsForDpi(i: i32, dpi: u32) -> i32;
    pub fn SetProcessDpiAwarenessContext(ctx: isize) -> BOOL;
    pub fn CharLowerBuffW(s: *mut u16, n: u32) -> u32;
    pub fn FillRect(dc: HDC, r: *const RECT, br: HBRUSH) -> i32;
    pub fn DrawTextW(dc: HDC, s: *const u16, n: i32, r: *mut RECT, fmt: u32) -> i32;
    pub fn InvalidateRect(h: HWND, r: *const RECT, erase: BOOL) -> BOOL;
    pub fn BeginPaint(h: HWND, ps: *mut PAINTSTRUCT) -> HDC;
    pub fn EndPaint(h: HWND, ps: *const PAINTSTRUCT) -> BOOL;
    pub fn GetDC(h: HWND) -> HDC;
    pub fn ReleaseDC(h: HWND, dc: HDC) -> i32;
    pub fn PtInRect(r: *const RECT, pt: POINT) -> BOOL;
}

#[link(name = "gdi32")]
extern "system" {
    pub fn CreateSolidBrush(c: COLORREF) -> HBRUSH;
    pub fn GetStockObject(i: i32) -> HGDIOBJ;
    pub fn SetDCBrushColor(dc: HDC, c: COLORREF) -> COLORREF;
    pub fn SelectObject(dc: HDC, o: HGDIOBJ) -> HGDIOBJ;
    pub fn DeleteObject(o: HGDIOBJ) -> BOOL;
    pub fn CreateCompatibleDC(dc: HDC) -> HDC;
    pub fn CreateCompatibleBitmap(dc: HDC, w: i32, h: i32) -> HBITMAP;
    pub fn DeleteDC(dc: HDC) -> BOOL;
    pub fn BitBlt(dc: HDC, x: i32, y: i32, w: i32, h: i32, src: HDC, sx: i32, sy: i32, rop: u32) -> BOOL;
    pub fn StretchBlt(dc: HDC, x: i32, y: i32, w: i32, h: i32, src: HDC, sx: i32, sy: i32, sw: i32, sh: i32, rop: u32) -> BOOL;
    pub fn SetStretchBltMode(dc: HDC, mode: i32) -> i32;
    pub fn SetBrushOrgEx(dc: HDC, x: i32, y: i32, old: *mut POINT) -> BOOL;
    pub fn CreateDIBSection(dc: HDC, bi: *const BITMAPINFO, usage: u32, bits: *mut *mut c_void, sec: HANDLE, off: u32) -> HBITMAP;
    pub fn GdiFlush() -> BOOL;
    pub fn GetObjectW(o: HGDIOBJ, n: i32, out: *mut c_void) -> i32;
    pub fn SetBkMode(dc: HDC, mode: i32) -> i32;
    pub fn SetTextColor(dc: HDC, c: COLORREF) -> COLORREF;
    pub fn SetBkColor(dc: HDC, c: COLORREF) -> COLORREF;
    pub fn GetTextExtentPoint32W(dc: HDC, s: *const u16, n: i32, sz: *mut SIZE) -> BOOL;
    pub fn CreateFontIndirectW(lf: *const LOGFONTW) -> HFONT;
    pub fn CreateRectRgn(l: i32, t: i32, r: i32, b: i32) -> HRGN;
    pub fn IntersectClipRect(dc: HDC, l: i32, t: i32, r: i32, b: i32) -> i32;
    pub fn SelectClipRgn(dc: HDC, rgn: HRGN) -> i32;
    pub fn SetViewportOrgEx(dc: HDC, x: i32, y: i32, old: *mut POINT) -> BOOL;
}

#[link(name = "comctl32")]
extern "system" {
    pub fn InitCommonControlsEx(icc: *const INITCOMMONCONTROLSEX) -> BOOL;
    pub fn ImageList_Create(cx: i32, cy: i32, flags: u32, initial: i32, grow: i32) -> HIMAGELIST;
    pub fn ImageList_Destroy(il: HIMAGELIST) -> BOOL;
    pub fn SetWindowSubclass(h: HWND, f: SUBCLASSPROC, id: usize, data: usize) -> BOOL;
    pub fn DefSubclassProc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT;
}

#[link(name = "shell32")]
extern "system" {
    pub fn SHGetPropertyStoreFromParsingName(path: *const u16, bc: *mut c_void, flags: u32, riid: *const GUID, out: *mut *mut c_void) -> HRESULT;
    pub fn SHCreateItemFromParsingName(path: *const u16, bc: *mut c_void, riid: *const GUID, out: *mut *mut c_void) -> HRESULT;
    pub fn SHChangeNotify(ev: i32, flags: u32, a: *const c_void, b: *const c_void);
    pub fn SHGetKnownFolderPath(id: *const GUID, flags: u32, token: HANDLE, out: *mut *mut u16) -> HRESULT;
}

#[link(name = "shlwapi")]
extern "system" {
    pub fn StrCmpLogicalW(a: *const u16, b: *const u16) -> i32;
    pub fn StrStrIW(s: *const u16, find: *const u16) -> *const u16;
    pub fn PathFindFileNameW(p: *const u16) -> *const u16;
    pub fn SHSetValueW(key: isize, sub: *const u16, name: *const u16, ty: u32, data: *const c_void, cb: u32) -> i32;
    pub fn SHGetValueW(key: isize, sub: *const u16, name: *const u16, ty: *mut u32, data: *mut c_void, cb: *mut u32) -> i32;
}

#[link(name = "ole32")]
extern "system" {
    pub fn CoInitializeEx(r: *mut c_void, flags: u32) -> HRESULT;
    pub fn CoUninitialize();
    pub fn CoCreateInstance(cls: *const GUID, outer: *mut c_void, ctx: u32, riid: *const GUID, out: *mut *mut c_void) -> HRESULT;
    pub fn CoTaskMemFree(p: *mut c_void);
    pub fn PropVariantClear(v: *mut PROPVARIANT) -> HRESULT;
}

#[link(name = "oleaut32")]
extern "system" {
    pub fn SysAllocString(s: *const u16) -> BSTR;
    pub fn SysFreeString(s: BSTR);
}

#[link(name = "propsys")]
extern "system" {
    pub fn PropVariantToStringAlloc(v: *const PROPVARIANT, out: *mut *mut u16) -> HRESULT;
}

#[link(name = "mfplat")]
extern "system" {
    pub fn MFStartup(version: u32, flags: u32) -> HRESULT;
    pub fn MFShutdown() -> HRESULT;
    pub fn MFCreateAttributes(out: *mut *mut c_void, initial: u32) -> HRESULT;
}

#[link(name = "uxtheme")]
extern "system" {
    pub fn SetWindowTheme(h: HWND, app: *const u16, id: *const u16) -> HRESULT;
}

#[link(name = "dwmapi")]
extern "system" {
    pub fn DwmSetWindowAttribute(h: HWND, attr: u32, v: *const c_void, n: u32) -> HRESULT;
}

#[link(name = "winhttp")]
extern "system" {
    pub fn WinHttpOpen(agent: *const u16, access: u32, proxy: *const u16, bypass: *const u16, flags: u32) -> HINTERNET;
    pub fn WinHttpConnect(s: HINTERNET, server: *const u16, port: u16, r: u32) -> HINTERNET;
    pub fn WinHttpOpenRequest(c: HINTERNET, verb: *const u16, path: *const u16, ver: *const u16, referrer: *const u16,
                              accept: *const *const u16, flags: u32) -> HINTERNET;
    pub fn WinHttpSetOption(h: HINTERNET, opt: u32, buf: *const c_void, n: u32) -> BOOL;
    pub fn WinHttpSendRequest(h: HINTERNET, headers: *const u16, hn: u32, opt: *const c_void, on: u32, total: u32, ctx: usize) -> BOOL;
    pub fn WinHttpReceiveResponse(h: HINTERNET, r: *mut c_void) -> BOOL;
    pub fn WinHttpQueryHeaders(h: HINTERNET, level: u32, name: *const u16, buf: *mut c_void, n: *mut u32, index: *mut u32) -> BOOL;
    pub fn WinHttpReadData(h: HINTERNET, buf: *mut c_void, n: u32, read: *mut u32) -> BOOL;
    pub fn WinHttpCloseHandle(h: HINTERNET) -> BOOL;
}

#[link(name = "gdiplus")]
extern "system" {
    pub fn GdiplusStartup(token: *mut usize, input: *const GdiplusStartupInput, output: *mut c_void) -> i32;
    pub fn GdipCreateFromHDC(dc: HDC, g: *mut *mut c_void) -> i32;
    pub fn GdipDeleteGraphics(g: *mut c_void) -> i32;
    pub fn GdipSetSmoothingMode(g: *mut c_void, m: i32) -> i32;
    pub fn GdipSetPixelOffsetMode(g: *mut c_void, m: i32) -> i32;
    pub fn GdipCreateSolidFill(argb: u32, b: *mut *mut c_void) -> i32;
    pub fn GdipDeleteBrush(b: *mut c_void) -> i32;
    pub fn GdipCreatePen1(argb: u32, width: f32, unit: i32, p: *mut *mut c_void) -> i32;
    pub fn GdipDeletePen(p: *mut c_void) -> i32;
    pub fn GdipSetPenLineJoin(p: *mut c_void, j: i32) -> i32;
    pub fn GdipSetPenStartCap(p: *mut c_void, c: i32) -> i32;
    pub fn GdipSetPenEndCap(p: *mut c_void, c: i32) -> i32;
    pub fn GdipCreatePath(fill: i32, p: *mut *mut c_void) -> i32;
    pub fn GdipDeletePath(p: *mut c_void) -> i32;
    pub fn GdipAddPathPolygon(p: *mut c_void, pts: *const PointF, n: i32) -> i32;
    pub fn GdipAddPathEllipse(p: *mut c_void, x: f32, y: f32, w: f32, h: f32) -> i32;
    pub fn GdipFillPath(g: *mut c_void, b: *mut c_void, p: *mut c_void) -> i32;
    pub fn GdipDrawPath(g: *mut c_void, pen: *mut c_void, p: *mut c_void) -> i32;
    pub fn GdipDrawLine(g: *mut c_void, pen: *mut c_void, x1: f32, y1: f32, x2: f32, y2: f32) -> i32;
    pub fn GdipDrawEllipse(g: *mut c_void, pen: *mut c_void, x: f32, y: f32, w: f32, h: f32) -> i32;
    pub fn GdipDrawArc(g: *mut c_void, pen: *mut c_void, x: f32, y: f32, w: f32, h: f32, start: f32, sweep: f32) -> i32;
    pub fn GdipFillPolygon(g: *mut c_void, b: *mut c_void, pts: *const PointF, n: i32, fill: i32) -> i32;
}

// C runtime (UCRT): allocation, case-insensitive compare and the float maths core lacks.
extern "C" {
    pub fn malloc(n: usize) -> *mut c_void;
    pub fn calloc(n: usize, size: usize) -> *mut c_void;
    pub fn realloc(p: *mut c_void, n: usize) -> *mut c_void;
    pub fn free(p: *mut c_void);
    pub fn abort() -> !;
    pub fn _wcsicmp(a: *const u16, b: *const u16) -> i32;
    pub fn wcslen(s: *const u16) -> usize;
    pub fn sinf(x: f32) -> f32;
    pub fn cosf(x: f32) -> f32;
    pub fn sqrtf(x: f32) -> f32;
    pub fn ceilf(x: f32) -> f32;
    pub fn floorf(x: f32) -> f32;
    pub fn fmod(x: f64, y: f64) -> f64;
}

// ---- COM: call a method by vtable index ----
#[inline]
pub unsafe fn vfn(obj: *mut c_void, index: usize) -> *const c_void {
    *(*(obj as *const *const *const c_void)).add(index)
}
macro_rules! com_call {
    ($obj:expr, $idx:expr, ($($t:ty),*) -> $r:ty $(, $a:expr)*) => {{
        let o = $obj as *mut core::ffi::c_void;
        let f: unsafe extern "system" fn(*mut core::ffi::c_void $(, $t)*) -> $r = core::mem::transmute($crate::sys::vfn(o, $idx));
        f(o $(, $a)*)
    }};
}


pub unsafe fn com_release(obj: *mut c_void) -> u32 { com_call!(obj, 2, () -> u32) }

// IMFMediaEngine
pub unsafe fn me_set_source(e: *mut c_void, url: BSTR) -> HRESULT { com_call!(e, 6, (BSTR) -> HRESULT, url) }
pub unsafe fn me_load(e: *mut c_void) -> HRESULT { com_call!(e, 12, () -> HRESULT) }
pub unsafe fn me_is_seeking(e: *mut c_void) -> bool { com_call!(e, 15, () -> BOOL) != 0 }
pub unsafe fn me_get_current_time(e: *mut c_void) -> f64 { com_call!(e, 16, () -> f64) }
pub unsafe fn me_set_current_time(e: *mut c_void, t: f64) -> HRESULT { com_call!(e, 17, (f64) -> HRESULT, t) }
pub unsafe fn me_get_duration(e: *mut c_void) -> f64 { com_call!(e, 19, () -> f64) }
pub unsafe fn me_is_paused(e: *mut c_void) -> bool { com_call!(e, 20, () -> BOOL) != 0 }
pub unsafe fn me_set_loop(e: *mut c_void, on: bool) -> HRESULT { com_call!(e, 31, (BOOL) -> HRESULT, on as BOOL) }
pub unsafe fn me_play(e: *mut c_void) -> HRESULT { com_call!(e, 32, () -> HRESULT) }
pub unsafe fn me_pause(e: *mut c_void) -> HRESULT { com_call!(e, 33, () -> HRESULT) }
pub unsafe fn me_set_volume(e: *mut c_void, v: f64) -> HRESULT { com_call!(e, 37, (f64) -> HRESULT, v) }
pub unsafe fn me_shutdown(e: *mut c_void) -> HRESULT { com_call!(e, 42, () -> HRESULT) }
// IMFMediaEngineClassFactory
pub unsafe fn mecf_create_instance(f: *mut c_void, flags: u32, attr: *mut c_void, out: *mut *mut c_void) -> HRESULT {
    com_call!(f, 3, (u32, *mut c_void, *mut *mut c_void) -> HRESULT, flags, attr, out)
}
// IMFAttributes
pub unsafe fn attr_set_uint32(a: *mut c_void, key: *const GUID, v: u32) -> HRESULT { com_call!(a, 21, (*const GUID, u32) -> HRESULT, key, v) }
pub unsafe fn attr_set_unknown(a: *mut c_void, key: *const GUID, v: *mut c_void) -> HRESULT { com_call!(a, 27, (*const GUID, *mut c_void) -> HRESULT, key, v) }
// IPropertyStore
pub unsafe fn ps_set_value(p: *mut c_void, key: *const PROPERTYKEY, v: *const PROPVARIANT) -> HRESULT {
    com_call!(p, 6, (*const PROPERTYKEY, *const PROPVARIANT) -> HRESULT, key, v)
}
pub unsafe fn ps_commit(p: *mut c_void) -> HRESULT { com_call!(p, 7, () -> HRESULT) }
pub unsafe fn ps_get_value(p: *mut c_void, key: *const PROPERTYKEY, v: *mut PROPVARIANT) -> HRESULT {
    com_call!(p, 5, (*const PROPERTYKEY, *mut PROPVARIANT) -> HRESULT, key, v)
}
// IShellItemImageFactory
pub unsafe fn sif_get_image(f: *mut c_void, size: SIZE, flags: u32, out: *mut HBITMAP) -> HRESULT {
    com_call!(f, 3, (SIZE, u32, *mut HBITMAP) -> HRESULT, size, flags, out)
}
// IFileOpenDialog
pub unsafe fn fd_show(d: *mut c_void, owner: HWND) -> HRESULT { com_call!(d, 3, (HWND) -> HRESULT, owner) }
pub unsafe fn fd_set_options(d: *mut c_void, o: u32) -> HRESULT { com_call!(d, 9, (u32) -> HRESULT, o) }
pub unsafe fn fd_get_options(d: *mut c_void, o: *mut u32) -> HRESULT { com_call!(d, 10, (*mut u32) -> HRESULT, o) }
pub unsafe fn fd_set_title(d: *mut c_void, t: *const u16) -> HRESULT { com_call!(d, 17, (*const u16) -> HRESULT, t) }
pub unsafe fn fod_get_results(d: *mut c_void, out: *mut *mut c_void) -> HRESULT { com_call!(d, 27, (*mut *mut c_void) -> HRESULT, out) }
// IShellItemArray / IShellItem
pub unsafe fn sia_get_count(a: *mut c_void, n: *mut u32) -> HRESULT { com_call!(a, 7, (*mut u32) -> HRESULT, n) }
pub unsafe fn sia_get_item_at(a: *mut c_void, i: u32, out: *mut *mut c_void) -> HRESULT { com_call!(a, 8, (u32, *mut *mut c_void) -> HRESULT, i, out) }
pub unsafe fn si_get_display_name(s: *mut c_void, sigdn: u32, out: *mut *mut u16) -> HRESULT { com_call!(s, 5, (u32, *mut *mut u16) -> HRESULT, sigdn, out) }
