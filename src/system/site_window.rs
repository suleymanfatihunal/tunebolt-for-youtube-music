//! YouTube Music'in kendi sayfasını tutan pencere (bkz. `site.rs`). Ekranın dışında durur ve odak almaz; yalnızca
//! YouTube kullanıcıya bir şey soracaksa görünür. Oturum pencerelerindeki gibi, süreç biterken bileşen kapatılmaz.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::io::{BufRead, Write};
use std::rc::Rc;
use std::sync::{Mutex, PoisonError};
use std::time::Instant;

use serde::Serialize;
use webview2_com::Microsoft::Web::WebView2::Win32::{
    COREWEBVIEW2_COOKIE_SAME_SITE_KIND_LAX, COREWEBVIEW2_COOKIE_SAME_SITE_KIND_NONE,
    COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
    COREWEBVIEW2_PROCESS_FAILED_KIND, COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED,
    COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED, COREWEBVIEW2_WEB_ERROR_STATUS,
    COREWEBVIEW2_WEB_ERROR_STATUS_OPERATION_CANCELED, ICoreWebView2, ICoreWebView2_2, ICoreWebView2_19,
    ICoreWebView2Controller, ICoreWebView2CookieList, ICoreWebView2Environment, ICoreWebView2Environment10,
};
use webview2_com::{
    AddScriptToExecuteOnDocumentCreatedCompletedHandler, CreateCoreWebView2ControllerCompletedHandler,
    CreateCoreWebView2EnvironmentCompletedHandler, ExecuteScriptCompletedHandler, GetCookiesCompletedHandler,
    NavigationCompletedEventHandler, NewWindowRequestedEventHandler, ProcessFailedEventHandler,
    WebMessageReceivedEventHandler, take_pwstr,
};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{GetCurrentProcess, TerminateProcess};
use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext};
use windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;
use windows::Win32::UI::WindowsAndMessaging::{
    CREATESTRUCTW, CreateWindowExW, DefWindowProcW, DispatchMessageW, GWL_EXSTYLE, GWLP_USERDATA, GetClientRect,
    GetMessageW, GetWindowLongPtrW, IDC_ARROW, IDI_APPLICATION, KillTimer, LoadCursorW, LoadIconW, MSG, PostMessageW,
    RegisterClassW, SW_HIDE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, SetForegroundWindow,
    SetTimer, SetWindowLongPtrW, SetWindowPos, ShowWindow, TranslateMessage, WM_APP, WM_CLOSE, WM_NCCREATE, WM_SIZE,
    WM_TIMER, WNDCLASSW, WS_EX_APPWINDOW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_OVERLAPPEDWINDOW,
};
use windows::core::{BOOL, Error, HSTRING, Interface, PCWSTR, PWSTR, Result, w};

use super::site::HELPER;
use super::site_words::{Opening, Order, PageNews, PageWord, State, Word};
use super::webview::{address, create_environment, list_cookies, place};
use super::windows::IDENTITY;
use crate::net;
use crate::store::FOLDER;

const SITE: &str = "https://music.youtube.com";
const PAGE: &str = include_str!("site_page.js");
/// Medya kartını ve tuşlarını uygulamanın kendisi yönetir; ekranın dışındaki pencere de uykuya dalmamalı.
const ARGUMENTS: &str = "--autoplay-policy=no-user-gesture-required \
    --disable-features=HardwareMediaKeyHandling,MediaSessionService,CalculateNativeWinOcclusion";
const WM_ORDER: u32 = WM_APP + 1;
const COOKIES: usize = 1;
const COOKIES_EVERY_MS: u32 = 5000;
/// Site oturumu tazelemek için bir an Google'a uğrayabilir; bu süre içinde dönmesi beklenir.
const RETURN: usize = 2;
const RETURN_MS: u32 = 5000;
const AWAY: i32 = -32000;
/// Sayfanın betiğinin okuyabildiği çerezler; ötekiler yalnızca isteklerle gider.
const READABLE: [&str; 8] =
    ["SAPISID", "APISID", "__Secure-1PAPISID", "__Secure-3PAPISID", "SID", "SIDCC", "PREF", "VISITOR_INFO1_LIVE"];

/// Program YouTube'un sayfası olarak açıldıysa onu yürütür; o zaman bu çağrı dönmez.
pub fn is_site_window() -> bool {
    if std::env::args().nth(1).as_deref() != Some(HELPER) {
        return false;
    }
    if let Err(error) = run() {
        say(&Word::Trouble(format!("açılamadı: {error}")));
    }
    end()
}

fn say(word: &Word) {
    let Ok(line) = serde_json::to_string(word) else { return };
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{line}").and_then(|()| out.flush());
}

/// WebView2 kendi olaylarının ortasında kapatılınca çökebildiği için süreç doğrudan bitirilir.
fn end() -> ! {
    // SAFETY: Süreç yalnızca bu sayfa için açıldı.
    let _ = unsafe { TerminateProcess(GetCurrentProcess(), 0) };
    std::process::abort()
}

static ORDERS: Mutex<VecDeque<Order>> = Mutex::new(VecDeque::new());

struct Window {
    handle: Cell<HWND>,
    controller: RefCell<Option<ICoreWebView2Controller>>,
    view: RefCell<Option<ICoreWebView2>>,
    /// Sayfada açık olan şarkı
    opening: RefCell<Option<Opening>>,
    asked: Cell<Instant>,
    /// Sayfaya eklenen betiğin numarası; yeni şarkıda yerine yenisi konur.
    script: RefCell<Option<String>>,
    /// Tarayıcı açılıyor ya da açık
    begun: Cell<bool>,
    /// YouTube'un sorusu ekranda
    asking: Cell<bool>,
    /// Uygulamanın son verdiği ve tarayıcıda son görülen çerezler
    given_cookies: RefCell<Vec<(String, String)>>,
    told_cookies: RefCell<Vec<(String, String)>>,
}

/// Sayfadaki betiğe verilenler
#[derive(Serialize)]
struct Handed<'a> {
    token: u64,
    video: &'a str,
    state: State,
    confirmed: bool,
}

fn run() -> Result<()> {
    let state = Rc::new(Window {
        handle: Cell::default(),
        controller: RefCell::default(),
        view: RefCell::default(),
        opening: RefCell::default(),
        asked: Cell::new(Instant::now()),
        script: RefCell::default(),
        begun: Cell::default(),
        asking: Cell::default(),
        given_cookies: RefCell::default(),
        told_cookies: RefCell::default(),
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
            lpszClassName: w!("TuneBoltSite"),
            ..Default::default()
        };
        RegisterClassW(&class);
        let window = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            class.lpszClassName,
            w!("YouTube Music"),
            WS_OVERLAPPEDWINDOW,
            AWAY,
            AWAY,
            480,
            360,
            None,
            None,
            Some(module.into()),
            Some(Rc::as_ptr(&state).cast()),
        )?;
        state.handle.set(window);
        let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
        SetTimer(Some(window), COOKIES, COOKIES_EVERY_MS, None);
        listen(window);
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
    Ok(())
}

/// Uygulamanın isteklerini pencereye iletir; uygulama kapanırsa sayfa da kapanır.
fn listen(window: HWND) {
    let window = window.0 as usize;
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines().map_while(std::io::Result::ok) {
            let Ok(order) = serde_json::from_str(&line) else { continue };
            ORDERS.lock().unwrap_or_else(PoisonError::into_inner).push_back(order);
            // SAFETY: Pencere süreç boyunca yaşar.
            let _ = unsafe { PostMessageW(Some(HWND(window as *mut _)), WM_ORDER, WPARAM(0), LPARAM(0)) };
        }
        end();
    });
}

unsafe extern "system" fn handle(window: HWND, message: u32, first: WPARAM, second: LPARAM) -> LRESULT {
    // SAFETY: Göstergeyi `run` bir `Rc`den verdi ve süreç bitene kadar geçerli tutuyor.
    unsafe {
        if message == WM_NCCREATE {
            let created = second.0 as *const CREATESTRUCTW;
            SetWindowLongPtrW(window, GWLP_USERDATA, (*created).lpCreateParams as isize);
        }
        let pointer = GetWindowLongPtrW(window, GWLP_USERDATA) as *const Window;
        if pointer.is_null() {
            return DefWindowProcW(window, message, first, second);
        }
        Rc::increment_strong_count(pointer);
        let state = Rc::from_raw(pointer);
        match message {
            WM_ORDER => {
                // Kilit, iş yapılırken tutulmaz.
                let next = || ORDERS.lock().unwrap_or_else(PoisonError::into_inner).pop_front();
                while let Some(order) = next() {
                    state.obey(order);
                }
            }
            WM_SIZE => state.fit(),
            WM_TIMER if first.0 == COOKIES => state.read_cookies(),
            WM_TIMER if first.0 == RETURN => {
                let _ = KillTimer(Some(window), RETURN);
                state.returned();
            }
            WM_CLOSE => {
                state.leave();
                if let Some(opening) = state.opening.take() {
                    say(&Word::Closed(opening.token));
                }
                state.blank();
            }
            _ => return DefWindowProcW(window, message, first, second),
        }
    }
    LRESULT(0)
}

fn note(text: impl Into<String>) {
    say(&Word::Note(text.into()));
}

/// Tek seferlik işlerin hatası günlüğe yazılır; sayfanın kendisi gelmezse uygulama bunu ayrıca öğrenir.
fn check(what: &str, result: Result<()>) {
    if let Err(error) = result {
        say(&Word::Trouble(format!("{what}: {error}")));
    }
}

impl Window {
    fn obey(self: &Rc<Self>, order: Order) {
        match order {
            Order::Open(opening) => {
                self.leave();
                self.asked.set(Instant::now());
                *self.opening.borrow_mut() = Some(*opening);
                if self.view.borrow().is_some() {
                    check("şarkı açılamadı", self.open_song());
                } else if !self.begun.replace(true) {
                    self.open_browser();
                }
            }
            Order::Change(token, state) => {
                let mut opening = self.opening.borrow_mut();
                let Some(opening) = opening.as_mut().filter(|opening| opening.token == token) else { return };
                opening.state = state;
                self.hand_state(token, state);
            }
            Order::Warm => {
                if !self.begun.replace(true) {
                    self.open_browser();
                }
            }
            Order::Rest | Order::Close => {
                self.leave();
                self.read_cookies();
                self.opening.take();
                self.blank();
            }
        }
    }

    fn blank(&self) {
        if let Some(view) = &*self.view.borrow() {
            // SAFETY: Görünüm açık ve bu iş parçacığınındır.
            check("sayfa boşaltılamadı", unsafe { view.Navigate(w!("about:blank")) });
        }
    }

    fn hand_state(&self, token: u64, state: State) {
        let (Some(view), Ok(state)) = (&*self.view.borrow(), serde_json::to_string(&state)) else { return };
        let script = HSTRING::from(format!("window.tunebolt?.({token}, {state})"));
        let done = ExecuteScriptCompletedHandler::create(Box::new(|_, _| Ok(())));
        // SAFETY: Görünüm açık ve bu iş parçacığınındır.
        check("istek iletilemedi", unsafe { view.ExecuteScript(&script, &done) });
    }

    fn fit(&self) {
        let mut area = RECT::default();
        if let Some(controller) = &*self.controller.borrow() {
            // SAFETY: Pencere ve denetleyici bu iş parçacığınındır.
            let _ = unsafe { GetClientRect(self.handle.get(), &mut area).and_then(|()| controller.SetBounds(area)) };
        }
    }

    /// Görünmeyen sayfa çizilmez ve ekran belleğini geri verir; ses sürer.
    fn draw(&self, on: bool) {
        if let Some(controller) = &*self.controller.borrow() {
            // SAFETY: Denetleyici açık.
            let _ = unsafe { controller.SetIsVisible(on) };
        }
        if let Some(Ok(view)) = self.view.borrow().as_ref().map(ICoreWebView2::cast::<ICoreWebView2_19>) {
            let level = if on {
                COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
            } else {
                COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
            };
            // SAFETY: Görünüm açık.
            let _ = unsafe { view.SetMemoryUsageTargetLevel(level) };
        }
    }

    /// YouTube'un sorusunu kullanıcı kendisi yanıtlar.
    fn ask(&self) {
        if self.asking.replace(true) {
            return;
        }
        let window = self.handle.get();
        // SAFETY: Pencere bu iş parçacığınındır.
        unsafe {
            let _ = ShowWindow(window, SW_HIDE);
            SetWindowLongPtrW(window, GWL_EXSTYLE, WS_EX_APPWINDOW.0 as isize);
            place(window, 960, 640);
            let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
            // Kullanıcı başka bir programdaysa Windows öne getirmez, görev çubuğunda belirtir.
            let _ = SetForegroundWindow(window);
        }
        self.draw(true);
        self.fit();
    }

    /// Önceki şarkının işleri biter: pencere ekranın dışına döner.
    fn leave(&self) {
        // SAFETY: Pencere bu iş parçacığınındır.
        let _ = unsafe { KillTimer(Some(self.handle.get()), RETURN) };
        if !self.asking.replace(false) {
            return;
        }
        let window = self.handle.get();
        // SAFETY: Pencere bu iş parçacığınındır.
        unsafe {
            let _ = ShowWindow(window, SW_HIDE);
            SetWindowLongPtrW(window, GWL_EXSTYLE, (WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE).0 as isize);
            let _ = SetWindowPos(window, None, AWAY, AWAY, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
            let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
        }
    }

    fn open_browser(self: &Rc<Self>) {
        let state = Rc::clone(self);
        let ready = move |result: Result<()>, environment: Option<ICoreWebView2Environment>| {
            let opened = result.and_then(|()| environment.ok_or_else(Error::empty));
            if let Err(error) = opened.and_then(|environment| state.open_view(&environment)) {
                give_up(&error);
            }
            Ok(())
        };
        let handler = CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(ready));
        // SAFETY: Bütün nesneler bu iş parçacığında.
        if let Err(error) = unsafe { create_environment(&FOLDER.join("site"), Some(ARGUMENTS), &handler) } {
            give_up(&error);
        }
    }

    /// Oturum yalnızca gizli kipte açılır: çerezler diske yazılmaz.
    fn open_view(self: &Rc<Self>, environment: &ICoreWebView2Environment) -> Result<()> {
        let state = Rc::clone(self);
        let opened = move |result: Result<()>, controller: Option<ICoreWebView2Controller>| {
            let shown = result.and_then(|()| controller.ok_or_else(Error::empty)).and_then(|controller| {
                // SAFETY: Denetleyici az önce açıldı.
                let view = unsafe { controller.CoreWebView2()? };
                *state.controller.borrow_mut() = Some(controller);
                state.fit();
                state.follow(&view)?;
                *state.view.borrow_mut() = Some(view);
                state.open_song()
            });
            if let Err(error) = shown {
                give_up(&error);
            }
            Ok(())
        };
        let opened = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(opened));
        // SAFETY: Pencere açık, bütün nesneler bu iş parçacığında.
        unsafe {
            let environment = environment.cast::<ICoreWebView2Environment10>()?;
            let options = environment.CreateCoreWebView2ControllerOptions()?;
            options.SetIsInPrivateModeEnabled(true)?;
            environment.CreateCoreWebView2ControllerWithOptions(self.handle.get(), &options, &opened)
        }
    }

    fn follow(self: &Rc<Self>, view: &ICoreWebView2) -> Result<()> {
        // SAFETY: Görünüm açık ve aynı iş parçacığında.
        unsafe {
            let settings = view.Settings()?;
            settings.SetAreDevToolsEnabled(false)?;
            settings.SetIsStatusBarEnabled(false)?;
            settings.SetAreDefaultContextMenusEnabled(false)?;
            let mut token = 0;
            let held = Rc::clone(self);
            let said = WebMessageReceivedEventHandler::create(Box::new(move |view, event| {
                let (Some(view), Some(event)) = (view, event) else { return Ok(()) };
                if !address(&view)?.starts_with(&*site()) {
                    return Ok(());
                }
                let mut text = PWSTR::null();
                event.TryGetWebMessageAsString(&mut text)?;
                if let Ok(word) = serde_json::from_str(&take_pwstr(text)) {
                    held.heard(word);
                }
                Ok(())
            }));
            view.add_WebMessageReceived(&said, &mut token)?;
            let held = Rc::clone(self);
            let arrived = NavigationCompletedEventHandler::create(Box::new(move |view, event| {
                let (Some(view), Some(event)) = (view, event) else { return Ok(()) };
                let (mut good, mut status) = (BOOL::default(), COREWEBVIEW2_WEB_ERROR_STATUS::default());
                event.IsSuccess(&mut good)?;
                event.WebErrorStatus(&mut status)?;
                if status != COREWEBVIEW2_WEB_ERROR_STATUS_OPERATION_CANCELED {
                    held.arrived(good.as_bool(), &address(&view)?);
                }
                Ok(())
            }));
            view.add_NavigationCompleted(&arrived, &mut token)?;
            let popup = NewWindowRequestedEventHandler::create(Box::new(|_, event| match event {
                Some(event) => event.SetHandled(true),
                None => Ok(()),
            }));
            view.add_NewWindowRequested(&popup, &mut token)?;
            let died = ProcessFailedEventHandler::create(Box::new(|_, event| {
                let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
                if let Some(event) = event {
                    event.ProcessFailedKind(&mut kind)?;
                }
                let deadly = [
                    COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED,
                    COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED,
                ];
                if deadly.contains(&kind) {
                    say(&Word::Trouble(format!("tarayıcı süreci bitti ({})", kind.0)));
                    end();
                }
                Ok(())
            }));
            view.add_ProcessFailed(&died, &mut token)
        }
    }

    /// Oturumu tarayıcıya, betiği sayfaya koyar ve şarkının sayfasını açar.
    fn open_song(self: &Rc<Self>) -> Result<()> {
        let view = self.view.borrow().clone().ok_or_else(Error::empty)?;
        let (script, page) = {
            let opening = self.opening.borrow();
            let Some(opening) = &*opening else { return Ok(()) };
            self.give_cookies(&view, &opening.cookies)?;
            let Opening { token, state, confirmed, .. } = *opening;
            let handed = Handed { token, video: &opening.video, state, confirmed };
            let handed = serde_json::to_string(&handed).map_err(|_| Error::empty())?;
            let page = format!("{}/watch?v={}", site(), opening.video);
            (format!("{}({handed});", PAGE.trim_end()), page)
        };
        self.draw(true);
        let state = Rc::clone(self);
        let target = view.clone();
        let added = AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(move |result, id| {
            result?;
            *state.script.borrow_mut() = Some(id);
            // SAFETY: Görünüm açık.
            unsafe { target.Navigate(&HSTRING::from(&page)) }
        }));
        // SAFETY: Görünüm açık ve bu iş parçacığınındır.
        unsafe {
            if let Some(old) = self.script.take() {
                view.RemoveScriptToExecuteOnDocumentCreated(&HSTRING::from(old))?;
            }
            view.AddScriptToExecuteOnDocumentCreated(&HSTRING::from(script), &added)
        }
    }

    fn heard(self: &Rc<Self>, word: PageWord) {
        let Some(state) = self.opening.borrow().as_ref().filter(|o| o.token == word.token).map(|o| o.state) else {
            return;
        };
        match &word.news {
            // Sayfa açılırken istek değişmiş olabilir.
            PageNews::Hello => return self.hand_state(word.token, state),
            PageNews::Started { .. } => {
                note(format!("şarkı {} ms'de başladı", self.asked.get().elapsed().as_millis()));
                self.leave();
                self.draw(false);
                self.read_cookies();
            }
            PageNews::Asks => {
                note("YouTube onay istiyor");
                self.ask();
            }
            PageNews::Refused { status, .. } => note(format!("YouTube vermedi: {status}")),
            PageNews::Place { .. } | PageNews::Ended => {}
        }
        say(&Word::Page(word));
    }

    /// Şarkının sayfası yerine başka bir yere (ör. oturum açma) varılmış ya da hiç varılamamış olabilir.
    fn arrived(&self, good: bool, address: &str) {
        let Some(token) = self.opening.borrow().as_ref().map(|opening| opening.token) else { return };
        if self.asking.get() || (good && address.starts_with(&*site())) {
            return;
        }
        if good {
            // SAFETY: Pencere bu iş parçacığınındır.
            unsafe { SetTimer(Some(self.handle.get()), RETURN, RETURN_MS, None) };
        } else {
            Self::fail(token, "OFFLINE", address);
        }
    }

    fn returned(&self) {
        let Some(token) = self.opening.borrow().as_ref().map(|opening| opening.token) else { return };
        let Some(view) = self.view.borrow().clone() else { return };
        // SAFETY: Görünüm açık.
        let address = unsafe { address(&view) }.unwrap_or_default();
        if !self.asking.get() && !address.starts_with(&*site()) {
            Self::fail(token, "ELSEWHERE", &address);
        }
    }

    /// Adresin yalnızca sunucusu yazılır; geri kalanı oturum bilgisi taşıyabilir.
    fn fail(token: u64, status: &str, address: &str) {
        let host = address.split('/').nth(2).unwrap_or_default();
        say(&Word::Trouble(format!("şarkının sayfası açılamadı ({status} {host})")));
        let news = PageNews::Refused { status: status.into(), reason: String::new() };
        say(&Word::Page(PageWord { token, news }));
    }

    /// Site, çerezleri tarayıcıda yenilemiş olabilir; yalnızca uygulamanın son verdiğinden beri değiştirdikleri konur.
    fn give_cookies(&self, view: &ICoreWebView2, cookies: &[(String, String)]) -> Result<()> {
        let (given, told) = (self.given_cookies.borrow(), self.told_cookies.borrow());
        let known = |cookie: &&(String, String)| given.contains(cookie) || told.contains(cookie);
        let fresh: Vec<_> = cookies.iter().filter(|cookie| !known(cookie)).collect();
        drop((given, told));
        put_cookies(view, &fresh)?;
        *self.given_cookies.borrow_mut() = cookies.to_vec();
        Ok(())
    }

    /// Site çerezlerini yenilemişse uygulama da yenilerini kullanmalı; yoksa saklanan oturum bir süre sonra düşer.
    fn read_cookies(self: &Rc<Self>) {
        let Some(turn) = self.opening.borrow().as_ref().map(|opening| opening.turn) else { return };
        let Some(view) = self.view.borrow().clone() else { return };
        let state = Rc::clone(self);
        let read = move |_: Result<()>, list: Option<ICoreWebView2CookieList>| {
            let Some(list) = list else { return Ok(()) };
            let cookies = list_cookies(&list)?;
            let known = |cookie: &(String, String)| {
                [&state.given_cookies, &state.told_cookies].iter().any(|old| old.borrow().contains(cookie))
            };
            let fresh: Vec<_> = cookies.iter().filter(|cookie| !known(cookie)).cloned().collect();
            if !fresh.is_empty() {
                say(&Word::Cookies(turn, fresh));
            }
            *state.told_cookies.borrow_mut() = cookies;
            Ok(())
        };
        let handler = GetCookiesCompletedHandler::create(Box::new(read));
        // SAFETY: Görünüm açık.
        let asked = unsafe {
            view.cast::<ICoreWebView2_2>()
                .and_then(|view| view.CookieManager())
                .and_then(|cookies| cookies.GetCookies(&HSTRING::from(&*site()), &handler))
        };
        check("çerezler okunamadı", asked);
    }
}

fn give_up(error: &Error) -> ! {
    say(&Word::Trouble(format!("sayfa açılamadı: {error}")));
    end()
}

fn site() -> std::borrow::Cow<'static, str> {
    net::service("SITE", SITE)
}

fn put_cookies(view: &ICoreWebView2, cookies: &[&(String, String)]) -> Result<()> {
    // Deneme sunucusunun adresi bir alan adı değildir.
    let domain = if &*site() == SITE { w!(".youtube.com") } else { w!("127.0.0.1") };
    // SAFETY: Görünüm açık; dizeler çağrı boyunca yaşar.
    unsafe {
        let manager = view.cast::<ICoreWebView2_2>()?.CookieManager()?;
        // `__Host-` çerezleri bir alan adıyla konamaz; oturum onlarsız da geçerlidir.
        for (name, value) in cookies.iter().filter(|(name, _)| !name.starts_with("__Host-")) {
            let cookie = manager.CreateCookie(&HSTRING::from(name), &HSTRING::from(value), domain, w!("/"))?;
            cookie.SetIsSecure(true)?;
            cookie.SetIsHttpOnly(!READABLE.contains(&name.as_str()))?;
            let elsewhere = name.starts_with("__Secure-3P") || name == "LOGIN_INFO" || name == "VISITOR_INFO1_LIVE";
            cookie.SetSameSite(if elsewhere {
                COREWEBVIEW2_COOKIE_SAME_SITE_KIND_NONE
            } else {
                COREWEBVIEW2_COOKIE_SAME_SITE_KIND_LAX
            })?;
            manager.AddOrUpdateCookie(&cookie)?;
        }
    }
    Ok(())
}
