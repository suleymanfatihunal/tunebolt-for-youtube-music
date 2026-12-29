//! Oturum penceresinin ve YouTube sayfasının ortak WebView2 işleri

use std::path::{Path, PathBuf};

use webview2_com::Microsoft::Web::WebView2::Win32::{
    ICoreWebView2, ICoreWebView2CookieList, ICoreWebView2CreateCoreWebView2EnvironmentCompletedHandler,
    ICoreWebView2EnvironmentOptions,
};
use webview2_com::{CoreWebView2EnvironmentOptions, take_pwstr};
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RRF_SUBKEY_WOW6432KEY, RegGetValueW,
};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::{GetCursorPos, SWP_NOACTIVATE, SWP_NOZORDER, SetWindowPos};
use windows::core::{BOOL, Error, HRESULT, HSTRING, Interface, PCSTR, PCWSTR, PWSTR, Result, s, w};

/// Pencereyi, imlecin bulunduğu ekranın ortasına koyar. Boy, ölçeksiz pikseldir.
pub unsafe fn place(window: HWND, width: i32, height: i32) {
    // SAFETY: Pencere az önce bu iş parçacığında açıldı.
    unsafe {
        let mut pointer = POINT::default();
        let _ = GetCursorPos(&mut pointer);
        let monitor = MonitorFromPoint(pointer, MONITOR_DEFAULTTONEAREST);
        let mut found = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        if !GetMonitorInfoW(monitor, &mut found).as_bool() {
            return;
        }
        let area = found.rcWork;
        let flags = SWP_NOZORDER | SWP_NOACTIVATE;
        // Önce o ekrana taşınır; ekranın ölçeği ancak ondan sonra bilinir.
        let _ = SetWindowPos(window, None, area.left, area.top, width, height, flags);
        let dpi = GetDpiForWindow(window) as i32;
        let width = (width * dpi / 96).min(area.right - area.left);
        let height = (height * dpi / 96).min(area.bottom - area.top);
        let (left, top) = ((area.left + area.right - width) / 2, (area.top + area.bottom - height) / 2);
        let _ = SetWindowPos(window, None, left, top, width, height, flags);
    }
}

pub unsafe fn address(view: &ICoreWebView2) -> Result<String> {
    let mut address = PWSTR::null();
    // SAFETY: Dizeyi `take_pwstr` bırakır.
    unsafe {
        view.Source(&mut address)?;
        Ok(take_pwstr(address))
    }
}

pub fn list_cookies(list: &ICoreWebView2CookieList) -> Result<Vec<(String, String)>> {
    // SAFETY: Liste bu çağrı boyunca geçerlidir; dizeleri `take_pwstr` bırakır.
    unsafe {
        let mut count = 0;
        list.Count(&mut count)?;
        let mut cookies = Vec::with_capacity(count as usize);
        for index in 0..count {
            let cookie = list.GetValueAtIndex(index)?;
            let (mut name, mut value) = (PWSTR::null(), PWSTR::null());
            cookie.Name(&mut name)?;
            cookie.Value(&mut value)?;
            cookies.push((take_pwstr(name), take_pwstr(value)));
        }
        Ok(cookies)
    }
}

type Create = unsafe extern "system" fn(
    BOOL,
    i32,
    PCWSTR,
    *mut core::ffi::c_void,
    ICoreWebView2CreateCoreWebView2EnvironmentCompletedHandler,
) -> HRESULT;

/// Kurulu WebView2'yi doğrudan açar; ayrı bir yükleyici DLL'i dağıtılmaz.
/// `arguments`: tarayıcının açılış seçenekleri. Aynı klasör hep aynı seçeneklerle açılmalı.
pub unsafe fn create_environment(
    folder: &Path,
    arguments: Option<&str>,
    handler: &ICoreWebView2CreateCoreWebView2EnvironmentCompletedHandler,
) -> Result<()> {
    let library = find_runtime().ok_or_else(Error::empty)?;
    // SAFETY: Giriş noktası WebView2'nin kendi yükleyicisinin çağırdığıdır; imzası sürümler arasında sabittir.
    unsafe {
        let library = LoadLibraryW(&HSTRING::from(library.as_path()))?;
        let name: PCSTR = s!("CreateWebViewEnvironmentWithOptionsInternal");
        let create = GetProcAddress(library, name).ok_or_else(Error::from_thread)?;
        let create: Create = std::mem::transmute(create);
        let options = arguments.map(|arguments| {
            let options = CoreWebView2EnvironmentOptions::default();
            options.set_additional_browser_arguments(arguments.into());
            ICoreWebView2EnvironmentOptions::from(options)
        });
        let given = options.as_ref().map_or(std::ptr::null_mut(), Interface::as_raw);
        create(true.into(), 0, PCWSTR(HSTRING::from(folder).as_ptr()), given, handler.clone()).ok()
    }
}

pub fn find_runtime() -> Option<PathBuf> {
    let key = w!("Software\\Microsoft\\EdgeUpdate\\ClientState\\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}");
    let place = [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER].into_iter().find_map(|root| {
        let mut text = [0u16; 1024];
        let mut size = size_of_val(&text) as u32;
        let flags = RRF_RT_REG_SZ | RRF_SUBKEY_WOW6432KEY;
        // SAFETY: Boyut, dizinin bayt cinsinden uzunluğudur.
        let found = unsafe {
            RegGetValueW(root, key, w!("EBWebView"), flags, None, Some(text.as_mut_ptr().cast()), Some(&mut size))
        };
        found.is_ok().then(|| String::from_utf16_lossy(&text[..(size as usize / 2).saturating_sub(1)]))
    })?;
    let library = Path::new(&place).join("EBWebView\\x64\\EmbeddedBrowserWebView.dll");
    library.is_file().then_some(library)
}
