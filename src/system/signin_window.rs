//! Google ile oturum açma penceresi. Kullanıcı Google'ın kendi sayfasını görür; şifresi bu uygulamadan geçmez.
//! Sayfa Windows'un WebView2 bileşeninde, uygulamanın ayrı bir kopyasında açılır (bkz. `signin.rs`). Sonuç yazılır
//! yazılmaz süreç biter: bileşen kendi olaylarının ortasında kapatılınca çöktüğü için hiç kapatılmaz.

use std::cell::{Cell, RefCell};
use std::io::{BufRead, Write};
use std::rc::Rc;
use std::time::Instant;

use webview2_com::Microsoft::Web::WebView2::Win32::{
    COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC, COREWEBVIEW2_PROCESS_FAILED_KIND,
    COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED, ICoreWebView2, ICoreWebView2_2, ICoreWebView2Controller,
    ICoreWebView2CookieList, ICoreWebView2Environment, ICoreWebView2Environment10, ICoreWebView2Settings2,
};
use webview2_com::{
    ContentLoadingEventHandler, CreateCoreWebView2ControllerCompletedHandler,
    CreateCoreWebView2EnvironmentCompletedHandler, DOMContentLoadedEventHandler, GetCookiesCompletedHandler,
    NavigationCompletedEventHandler, ProcessFailedEventHandler, take_pwstr,
};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CLEARTYPE_QUALITY, CreateFontW, CreateSolidBrush, DT_CENTER, DT_SINGLELINE, DT_VCENTER, DeleteObject,
    DrawTextW, EndPaint, FW_NORMAL, FillRect, HDC, InvalidateRect, PAINTSTRUCT, SelectObject, SetBkMode, SetTextColor,
    TRANSPARENT, UpdateWindow,
};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{GetCurrentProcess, TerminateProcess};
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForWindow, SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;
use windows::Win32::UI::WindowsAndMessaging::{
    CREATESTRUCTW, CreateWindowExW, DefWindowProcW, DispatchMessageW, GWLP_USERDATA, GetClientRect, GetMessageW,
    GetWindowLongPtrW, IDC_ARROW, IDI_APPLICATION, KillTimer, LoadCursorW, LoadIconW, MSG, PostMessageW,
    RegisterClassW, SW_HIDE, SW_SHOW, SWP_NOACTIVATE, SWP_NOZORDER, SetForegroundWindow, SetTimer, SetWindowLongPtrW,
    SetWindowPos, ShowWindow, TranslateMessage, WM_APP, WM_CLOSE, WM_DPICHANGED, WM_ERASEBKGND, WM_NCCREATE, WM_PAINT,
    WM_SETFOCUS, WM_SIZE, WM_TIMER, WNDCLASSW, WS_CLIPCHILDREN, WS_OVERLAPPEDWINDOW,
};
use windows::core::{BOOL, Error, HSTRING, Interface, PCWSTR, PWSTR, Result, w};

use super::SignIn;
use super::signin::{HELPER, SHOW, Word};
use super::webview::{address, create_environment, list_cookies, place};
use super::windows::IDENTITY;
use crate::store::FOLDER;

const SITE: &str = "https://music.youtube.com";
const LOGIN: &str = "https://accounts.google.com/ServiceLogin?ltmpl=music&service=youtube&passive=true\
    &continue=https%3A%2F%2Fwww.youtube.com%2Fsignin%3Faction_handle_signin%3Dtrue%26app%3Ddesktop\
    %26next%3Dhttps%253A%252F%252Fmusic.youtube.com%252F";

/// Uygulamadan gelen "göster" isteği
const WM_SHOW_NOW: u32 = WM_APP + 1;
const TICK: usize = 1;
const AGAIN: usize = 2;
/// Bir önceki pencerenin tarayıcısı kapanmaktayken açılış başarısız olabilir; bu kadar kez yeniden denenir.
const TRIES: u32 = 4;
const GROUND: COLORREF = COLORREF(0x0f_0f0f);
const INK: COLORREF = COLORREF(0xd0_d0d0);
/// Mavi, yeşil, kırmızı sırasıyla
const RED: COLORREF = COLORREF(0x33_00ff);

/// Program oturum penceresi olarak açıldıysa pencereyi yürütür; o zaman bu çağrı dönmez.
pub fn is_sign_in_window() -> bool {
    let mut words = std::env::args().skip(1);
    if words.next().as_deref() != Some(HELPER) {
        return false;
    }
    let (title, wait) = (words.next().unwrap_or_default(), words.next().unwrap_or_default());
    if let Err(error) = run(&title, wait) {
        say(&Word::Trouble(format!("açılamadı: {error}")));
    }
    end(SignIn::Unavailable)
}

fn say(word: &Word) {
    let Ok(line) = serde_json::to_string(word) else { return };
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{line}").and_then(|()| out.flush());
}

/// Sonucu yazar ve süreci hemen bitirir. WebView2 olaylarının içinden de çağrılabilir: geriye çalışacak kod kalmaz.
fn end(result: SignIn) -> ! {
    say(&Word::End(result));
    // SAFETY: Süreç yalnızca bu pencere için açıldı.
    let _ = unsafe { TerminateProcess(GetCurrentProcess(), 0) };
    std::process::abort()
}

struct State {
    started: Instant,
    wait: String,
    window: Cell<HWND>,
    controller: RefCell<Option<ICoreWebView2Controller>>,
    agent: RefCell<String>,
    /// Google'ın sayfası göründü
    arrived: Cell<bool>,
    tries: Cell<u32>,
}

impl State {
    fn note(&self, what: &str) {
        say(&Word::Note(format!("{what}, {} ms", self.started.elapsed().as_millis())));
    }

    fn fit(&self) {
        let mut area = RECT::default();
        if let Some(controller) = &*self.controller.borrow() {
            // SAFETY: Pencere ve denetleyici bu iş parçacığınındır.
            let _ = unsafe { GetClientRect(self.window.get(), &mut area).and_then(|()| controller.SetBounds(area)) };
        }
    }

    /// Bekleme yazısının yerini sayfa alır.
    fn reveal(&self) {
        if self.arrived.replace(true) {
            return;
        }
        self.note("sayfa göründü");
        // SAFETY: Pencere bu iş parçacığınındır.
        let _ = unsafe { KillTimer(Some(self.window.get()), TICK) };
        if let Some(controller) = &*self.controller.borrow() {
            // SAFETY: Denetleyici açık.
            let _ = unsafe { controller.SetIsVisible(true) };
        }
        self.focus();
    }

    fn focus(&self) {
        if let (true, Some(controller)) = (self.arrived.get(), &*self.controller.borrow()) {
            // SAFETY: Denetleyici açık.
            let _ = unsafe { controller.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC) };
        }
    }

    /// Sayfa açılamadı ya da tarayıcısı kapandı: az sonra yeniden denenir, olmazsa vazgeçilir.
    fn failed(&self, error: &Error) {
        self.tries.set(self.tries.get() + 1);
        if self.tries.get() >= TRIES {
            give_up(error);
        }
        say(&Word::Trouble(format!("sayfa açılamadı, yeniden denenecek: {error}")));
        // Eski denetleyici kapatılmaz; tarayıcısı ölmüşse kapatmak süreci de düşürebilir.
        std::mem::forget(self.controller.take());
        // SAFETY: Pencere bu iş parçacığınındır.
        unsafe { SetTimer(Some(self.window.get()), AGAIN, 700, None) };
    }

    /// Sayfa gelene kadar görünen yazı ve altında gidip gelen çizgi
    fn paint(&self, canvas: HDC) {
        // SAFETY: Fırça ve yazı tipi bu işlev içinde oluşturulup bırakılır.
        unsafe {
            let mut area = RECT::default();
            let _ = GetClientRect(self.window.get(), &mut area);
            let fill = |area: RECT, color| {
                let brush = CreateSolidBrush(color);
                FillRect(canvas, &area, brush);
                let _ = DeleteObject(brush.into());
            };
            let scale = |size: i32| size * GetDpiForWindow(self.window.get()) as i32 / 96;
            let (middle, half) = ((area.left + area.right) / 2, scale(90));
            let line = area.top + (area.bottom - area.top) / 2 + scale(24);
            fill(RECT { bottom: line, ..area }, GROUND);
            fill(RECT { top: line + scale(3), ..area }, GROUND);
            fill(RECT { top: line, bottom: line + scale(3), right: middle - half, ..area }, GROUND);
            fill(RECT { top: line, bottom: line + scale(3), left: middle + half, ..area }, GROUND);
            let turn = self.started.elapsed().as_secs_f32() / 0.9;
            let place = (0.5 - 0.5 * (turn * std::f32::consts::PI).cos()) * (2 * half - scale(50)) as f32;
            let (from, to) = (middle - half + place as i32, middle - half + place as i32 + scale(50));
            let track = RECT { top: line, bottom: line + scale(3), left: middle - half, right: middle + half };
            fill(RECT { right: from, ..track }, COLORREF(0x2a_2a2a));
            fill(RECT { left: to, ..track }, COLORREF(0x2a_2a2a));
            fill(RECT { left: from, right: to, ..track }, RED);

            let font = CreateFontW(
                -scale(17),
                0,
                0,
                0,
                FW_NORMAL.0 as i32,
                0,
                0,
                0,
                Default::default(),
                Default::default(),
                Default::default(),
                CLEARTYPE_QUALITY,
                0,
                w!("Segoe UI"),
            );
            let before = SelectObject(canvas, font.into());
            SetBkMode(canvas, TRANSPARENT);
            SetTextColor(canvas, INK);
            let mut text: Vec<u16> = self.wait.encode_utf16().collect();
            let mut spot = RECT { top: line - scale(60), bottom: line - scale(14), ..area };
            DrawTextW(canvas, &mut text, &mut spot, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
            SelectObject(canvas, before);
            let _ = DeleteObject(font.into());
        }
    }
}

fn run(title: &str, wait: String) -> Result<()> {
    let state = Rc::new(State {
        started: Instant::now(),
        wait,
        window: Cell::default(),
        controller: RefCell::default(),
        agent: RefCell::default(),
        arrived: Cell::default(),
        tries: Cell::default(),
    });
    // SAFETY: Bütün çağrılar pencerenin iş parçacığında; `state` ileti döngüsü bitene kadar yaşar.
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = SetCurrentProcessExplicitAppUserModelID(IDENTITY);
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let module = GetModuleHandleW(None)?;
        let class = WNDCLASSW {
            lpfnWndProc: Some(handle),
            hInstance: module.into(),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            hIcon: LoadIconW(Some(module.into()), PCWSTR(1 as _)).or_else(|_| LoadIconW(None, IDI_APPLICATION))?,
            lpszClassName: w!("TuneBoltSignIn"),
            ..Default::default()
        };
        RegisterClassW(&class);
        let window = CreateWindowExW(
            Default::default(),
            class.lpszClassName,
            &HSTRING::from(title),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            0,
            0,
            520,
            720,
            None,
            None,
            Some(module.into()),
            Some(Rc::as_ptr(&state).cast()),
        )?;
        state.window.set(window);
        let dark = BOOL::from(true);
        let _ = DwmSetWindowAttribute(
            window,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            (&raw const dark).cast(),
            size_of::<BOOL>() as u32,
        );
        place(window, 520, 720);
        listen(window);
        open_browser(&state)?;
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
    Ok(())
}

/// Uygulamanın isteklerini bekler; uygulama kapanırsa pencere de kapanır.
fn listen(window: HWND) {
    let window = window.0 as usize;
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines().map_while(std::io::Result::ok) {
            if line.trim() == SHOW {
                // SAFETY: Pencere süreç boyunca yaşar.
                let _ = unsafe { PostMessageW(Some(HWND(window as *mut _)), WM_SHOW_NOW, WPARAM(0), LPARAM(0)) };
            }
        }
        end(SignIn::Closed);
    });
}

unsafe extern "system" fn handle(window: HWND, message: u32, first: WPARAM, second: LPARAM) -> LRESULT {
    // SAFETY: Göstergeyi `run` verdi ve süreç bitene kadar geçerli tutuyor.
    unsafe {
        if message == WM_NCCREATE {
            let created = second.0 as *const CREATESTRUCTW;
            SetWindowLongPtrW(window, GWLP_USERDATA, (*created).lpCreateParams as isize);
        }
        let state = (GetWindowLongPtrW(window, GWLP_USERDATA) as *const State).as_ref();
        let Some(state) = state else { return DefWindowProcW(window, message, first, second) };
        match message {
            WM_SHOW_NOW => {
                if trial() {
                    return LRESULT(0);
                }
                state.note("pencere gösterildi");
                if !state.arrived.get() {
                    SetTimer(Some(window), TICK, 30, None);
                }
                let _ = ShowWindow(window, SW_SHOW);
                let _ = SetForegroundWindow(window);
                let _ = UpdateWindow(window);
                state.focus();
            }
            WM_SIZE => state.fit(),
            WM_SETFOCUS => state.focus(),
            WM_DPICHANGED => {
                let area = *(second.0 as *const RECT);
                let (width, height) = (area.right - area.left, area.bottom - area.top);
                let _ = SetWindowPos(window, None, area.left, area.top, width, height, SWP_NOZORDER | SWP_NOACTIVATE);
            }
            WM_ERASEBKGND => return LRESULT(1),
            WM_TIMER if first.0 == AGAIN => {
                let _ = KillTimer(Some(window), AGAIN);
                // Klasör bozulmuş olabilir; son denemeler temiz bir klasörle yapılır.
                if state.tries.get() + 1 >= TRIES - 1 {
                    let _ = std::fs::remove_dir_all(FOLDER.join("browser"));
                }
                let pointer: *const State = state;
                Rc::increment_strong_count(pointer);
                let state = Rc::from_raw(pointer);
                if let Err(error) = open_browser(&state) {
                    state.failed(&error);
                }
            }
            WM_TIMER => {
                let _ = InvalidateRect(Some(window), None, false);
            }
            WM_PAINT => {
                let mut held = PAINTSTRUCT::default();
                let canvas = BeginPaint(window, &mut held);
                state.paint(canvas);
                let _ = EndPaint(window, &held);
            }
            WM_CLOSE => {
                let _ = ShowWindow(window, SW_HIDE);
                end(SignIn::Closed);
            }
            _ => return DefWindowProcW(window, message, first, second),
        }
    }
    LRESULT(0)
}

fn trial() -> bool {
    std::env::var_os("TUNEBOLT_TRIAL").is_some()
}

unsafe fn open_browser(state: &Rc<State>) -> Result<()> {
    let state = Rc::clone(state);
    let ready = move |result: Result<()>, environment: Option<ICoreWebView2Environment>| {
        let opened = result.and_then(|()| environment.ok_or_else(Error::empty)).and_then(|environment| {
            state.note("bileşen hazır");
            // SAFETY: Pencere açık.
            unsafe { open_view(&state, &environment, true).or_else(|_| open_view(&state, &environment, false)) }
        });
        if let Err(error) = opened {
            state.failed(&error);
        }
        Ok(())
    };
    let handler = CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(ready));
    // SAFETY: Klasör dizesi çağrı boyunca yaşar.
    unsafe { create_environment(&FOLDER.join("browser"), None, &handler) }
}

fn give_up(error: &Error) -> ! {
    say(&Word::Trouble(format!("sayfa açılamadı: {error}")));
    end(SignIn::Unavailable)
}

/// `private`: çerezler yalnızca bellekte durur. Klasör böylece silinmeden kalabilir ve sonraki açılış çabuklaşır.
unsafe fn open_view(state: &Rc<State>, environment: &ICoreWebView2Environment, private: bool) -> Result<()> {
    let (state, again) = (Rc::clone(state), environment.clone());
    let window = state.window.get();
    let opened = move |result: Result<()>, controller: Option<ICoreWebView2Controller>| {
        let shown = result.and_then(|()| controller.ok_or_else(Error::empty)).and_then(|controller| {
            // SAFETY: Denetleyici az önce açıldı.
            let view = unsafe {
                controller.SetIsVisible(state.arrived.get())?;
                controller.CoreWebView2()?
            };
            *state.controller.borrow_mut() = Some(controller);
            state.fit();
            // SAFETY: Görünüm aynı iş parçacığında açık.
            unsafe { load_page(&state, &view) }
        });
        let Err(error) = shown else { return Ok(()) };
        // Kurum ayarı gizli gezinmeyi kapatmış olabilir.
        // SAFETY: Pencere açık.
        if !private || unsafe { open_view(&state, &again, false) }.is_err() {
            state.failed(&error);
        }
        Ok(())
    };
    let opened = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(opened));
    // SAFETY: Pencere açık, bütün nesneler bu iş parçacığında.
    unsafe {
        if !private {
            say(&Word::OnDisk);
            return environment.CreateCoreWebView2Controller(window, &opened);
        }
        let environment = environment.cast::<ICoreWebView2Environment10>()?;
        let options = environment.CreateCoreWebView2ControllerOptions()?;
        options.SetIsInPrivateModeEnabled(true)?;
        environment.CreateCoreWebView2ControllerWithOptions(window, &options, &opened)
    }
}

unsafe fn load_page(state: &Rc<State>, view: &ICoreWebView2) -> Result<()> {
    // SAFETY: Denetleyici açık ve aynı iş parçacığında.
    unsafe {
        let settings = view.Settings()?;
        settings.SetAreDevToolsEnabled(false)?;
        settings.SetIsStatusBarEnabled(false)?;
        if let Ok(settings) = settings.cast::<ICoreWebView2Settings2>() {
            let mut agent = PWSTR::null();
            settings.UserAgent(&mut agent)?;
            *state.agent.borrow_mut() = take_pwstr(agent);
        }
        let mut token = 0;
        // Site yüklenmeye başladığında çerezler çoğunlukla hazırdır; sayfanın tamamı beklenmez.
        let held = Rc::clone(state);
        let begun = ContentLoadingEventHandler::create(Box::new(move |view, _| {
            let Some(view) = view else { return Ok(()) };
            if address(&view)?.starts_with(SITE) { read_cookies(&held, &view, true) } else { Ok(()) }
        }));
        view.add_ContentLoading(&begun, &mut token)?;
        let held = Rc::clone(state);
        let drawn = DOMContentLoadedEventHandler::create(Box::new(move |_, _| {
            held.reveal();
            Ok(())
        }));
        view.cast::<ICoreWebView2_2>()?.add_DOMContentLoaded(&drawn, &mut token)?;
        let held = Rc::clone(state);
        let arrived = NavigationCompletedEventHandler::create(Box::new(move |view, _| {
            held.reveal();
            let Some(view) = view else { return Ok(()) };
            let address = address(&view)?;
            // Adresin geri kalanı oturum bilgisi taşıyabilir; günlüğe yazılmaz.
            held.note(address.split('/').nth(2).unwrap_or_default());
            if address.starts_with(SITE) { read_cookies(&held, &view, false) } else { Ok(()) }
        }));
        view.add_NavigationCompleted(&arrived, &mut token)?;
        let held = Rc::clone(state);
        let died = ProcessFailedEventHandler::create(Box::new(move |_, event| {
            let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
            if let Some(event) = event {
                event.ProcessFailedKind(&mut kind)?;
            }
            // Ötekileri WebView2 kendisi yeniden başlatır.
            if kind == COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED {
                held.arrived.set(false);
                held.failed(&Error::from_hresult(windows::Win32::Foundation::E_ABORT));
            }
            Ok(())
        }));
        view.add_ProcessFailed(&died, &mut token)?;
        if trial() {
            // Sessiz denemede hesap yoktur: uydurma bir çerezle pencerenin kendi yolu baştan sona yürütülür.
            let cookies = view.cast::<ICoreWebView2_2>()?.CookieManager()?;
            cookies.AddOrUpdateCookie(&cookies.CreateCookie(
                w!("SAPISID"),
                w!("deneme"),
                w!(".youtube.com"),
                w!("/"),
            )?)?;
            return view.Navigate(&HSTRING::from(SITE));
        }
        view.Navigate(&HSTRING::from(LOGIN))
    }
}

/// `early`: sayfa daha yüklenirken; oturumun bütün çerezleri gelmemişse sayfanın sonu beklenir.
unsafe fn read_cookies(state: &Rc<State>, view: &ICoreWebView2, early: bool) -> Result<()> {
    let state = Rc::clone(state);
    let read = move |_: Result<()>, list: Option<ICoreWebView2CookieList>| {
        let Some(list) = list else { return Ok(()) };
        let cookies = list_cookies(&list)?;
        let has = |wanted: &str| cookies.iter().any(|(name, _)| name == wanted);
        // Oturum açılmadan da çerez vardır; belirleyici olan budur.
        let signed_in = has("SAPISID") || has("__Secure-3PAPISID");
        if signed_in && (!early || has("LOGIN_INFO")) {
            // SAFETY: Pencere bu iş parçacığınındır.
            let _ = unsafe { ShowWindow(state.window.get(), SW_HIDE) };
            state.note("oturum açıldı");
            let agent = state.agent.borrow().clone();
            end(SignIn::Done { agent, cookies });
        }
        Ok(())
    };
    let handler = GetCookiesCompletedHandler::create(Box::new(read));
    // SAFETY: Görünüm açık.
    unsafe { view.cast::<ICoreWebView2_2>()?.CookieManager()?.GetCookies(&HSTRING::from(SITE), &handler) }
}
