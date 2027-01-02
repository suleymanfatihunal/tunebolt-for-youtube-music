use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;

use slint::Window;
use slint::winit_030::WinitWindowAccessor;
use slint::winit_030::winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows::Data::Xml::Dom::XmlDocument;
use windows::Foundation::{TimeSpan, TypedEventHandler, Uri};
use windows::Media::{
    MediaPlaybackStatus, MediaPlaybackType, PlaybackPositionChangeRequestedEventArgs, SystemMediaTransportControls,
    SystemMediaTransportControlsButton as Button, SystemMediaTransportControlsButtonPressedEventArgs,
    SystemMediaTransportControlsTimelineProperties,
};
use windows::Storage::Streams::RandomAccessStreamReference;
use windows::UI::Notifications::{ToastNotification, ToastNotificationManager};
use windows::Win32::Foundation::{
    CloseHandle, ERROR_ALREADY_EXISTS, ERROR_CANCELLED, GetLastError, HWND, WAIT_OBJECT_0,
};
use windows::Win32::Foundation::{HLOCAL, LocalFree};
use windows::Win32::Security::Cryptography::{
    CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
};
use windows::Win32::Storage::FileSystem::{MOVEFILE_DELAY_UNTIL_REBOOT, MoveFileExW};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW,
    RegSetKeyValueW,
};
use windows::Win32::System::Threading::{
    CreateEventW, GetCurrentThread, GetExitCodeProcess, INFINITE, SetEvent, SetThreadPriority,
    THREAD_PRIORITY_BELOW_NORMAL, THREAD_PRIORITY_HIGHEST, THREAD_PRIORITY_NORMAL, THREAD_PRIORITY_TIME_CRITICAL,
    WaitForSingleObject,
};
use windows::Win32::System::WinRT::ISystemMediaTransportControlsInterop;
use windows::Win32::UI::Shell::{
    SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, SetCurrentProcessExplicitAppUserModelID,
    ShellExecuteExW,
};
use windows::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow, SW_HIDE};
use windows::core::{HSTRING, PCWSTR, Ref, Result, w};

use super::{MediaAction, Pace, Song, taskbar};
use crate::store::FOLDER;

/// Klavyedeki medya tuşları ve Windows'un medya kartı.
pub struct MediaCard(SystemMediaTransportControls);

impl MediaCard {
    pub fn new(window: &Window, act: fn(MediaAction)) -> Option<Self> {
        let handle = window.with_winit_window(|window| match window.window_handle().ok()?.as_raw() {
            RawWindowHandle::Win32(handle) => Some(HWND(handle.hwnd.get() as *mut _)),
            _ => None,
        })??;
        if let Err(error) = taskbar::open(handle, act) {
            log::warn!("görev çubuğu düğmeleri yok: {error}");
        }
        Self::connect(handle, act).inspect_err(|error| log::warn!("medya kartı yok: {error}")).ok()
    }

    fn connect(window: HWND, act: fn(MediaAction)) -> Result<Self> {
        let source = windows::core::factory::<SystemMediaTransportControls, ISystemMediaTransportControlsInterop>()?;
        // SAFETY: Pencere uygulama boyunca yaşar; gizlenince de yok edilmez.
        let controls: SystemMediaTransportControls = unsafe { source.GetForWindow(window)? };
        controls.SetIsEnabled(true)?;
        controls.SetIsPlayEnabled(true)?;
        controls.SetIsPauseEnabled(true)?;
        controls.SetIsNextEnabled(true)?;
        controls.SetIsPreviousEnabled(true)?;
        controls.ButtonPressed(&TypedEventHandler::new(
            move |_, args: Ref<'_, SystemMediaTransportControlsButtonPressedEventArgs>| {
                let args = args.ok()?;
                match args.Button()? {
                    Button::Play => act(MediaAction::Play),
                    Button::Pause => act(MediaAction::Pause),
                    Button::Next => act(MediaAction::Next),
                    Button::Previous => act(MediaAction::Previous),
                    _ => {}
                }
                Ok(())
            },
        ))?;
        controls.PlaybackPositionChangeRequested(&TypedEventHandler::new(
            move |_, args: Ref<'_, PlaybackPositionChangeRequestedEventArgs>| {
                let args = args.ok()?;
                act(MediaAction::Seek(args.RequestedPlaybackPosition()?.Duration as f64 / 1e7));
                Ok(())
            },
        ))?;
        Ok(Self(controls))
    }

    pub fn show(&self, song: &Song) {
        let update = || -> Result<()> {
            let updater = self.0.DisplayUpdater()?;
            updater.SetType(MediaPlaybackType::Music)?;
            let music = updater.MusicProperties()?;
            music.SetTitle(&HSTRING::from(song.title))?;
            music.SetArtist(&HSTRING::from(song.artist))?;
            music.SetAlbumTitle(&HSTRING::from(song.album))?;
            if !song.cover.is_empty() {
                let address = Uri::CreateUri(&HSTRING::from(song.cover))?;
                updater.SetThumbnail(&RandomAccessStreamReference::CreateFromUri(&address)?)?;
            }
            updater.Update()
        };
        if let Err(error) = update() {
            log::warn!("medya kartı: {error}");
        }
    }

    pub fn state(&self, playing: bool, position: f64, duration: f64) {
        taskbar::show(playing);
        let span = |seconds: f64| TimeSpan { Duration: (seconds.max(0.0) * 1e7) as i64 };
        let update = || -> Result<()> {
            self.0.SetPlaybackStatus(if playing {
                MediaPlaybackStatus::Playing
            } else {
                MediaPlaybackStatus::Paused
            })?;
            let timeline = SystemMediaTransportControlsTimelineProperties::new()?;
            timeline.SetEndTime(span(duration))?;
            timeline.SetMaxSeekTime(span(duration))?;
            timeline.SetPosition(span(position.min(duration)))?;
            self.0.UpdateTimelineProperties(&timeline)
        };
        if let Err(error) = update() {
            log::warn!("medya kartı: {error}");
        }
    }
}

/// Windows'un uygulamayı bildirimlerde ve medya kartında tanıyacağı ad. Medya bilgisini gösteren programların
/// çoğu bunu olduğu gibi yazar; o yüzden yayıncının adını taşımaz.
pub const IDENTITY: PCWSTR = w!("TuneBolt");

/// Pencereler açılmadan önce çağrılır. Kurulum olmadığı için ad ve simge kullanıcının kendi kaydına yazılır.
pub fn prepare(icon: &[u8]) {
    let picture = FOLDER.join("simge.png");
    if !picture.exists() {
        let _ = std::fs::create_dir_all(&*FOLDER).and_then(|()| std::fs::write(&picture, icon));
    }
    let key = w!("Software\\Classes\\AppUserModelId\\TuneBolt");
    write_registry(HKEY_CURRENT_USER, key, w!("DisplayName"), "TuneBolt");
    write_registry(HKEY_CURRENT_USER, key, w!("IconUri"), &picture.display().to_string());
    // SAFETY: Ad geçerli, sıfırla biten bir dizedir.
    if let Err(error) = unsafe { SetCurrentProcessExplicitAppUserModelID(IDENTITY) } {
        log::warn!("uygulama kimliği: {error}");
    }
}

/// Kurulum dosyasıyla kurulduysa "Yüklü uygulamalar" listesindeki sürüm de yenilenir. Tüm kullanıcılar için
/// kurulu olanınkini ancak yetkili kopya yazabilir.
pub fn note_version(version: &str) {
    let key = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\TuneBolt for YouTube Music");
    let here = std::env::current_exe().ok();
    for root in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        let mut place = [0u16; 520];
        let mut size = size_of_val(&place) as u32;
        // SAFETY: Alan ve boyu birbirine uyar; değer yoksa hata döner.
        let found = unsafe {
            let into = Some(place.as_mut_ptr().cast());
            RegGetValueW(root, key, w!("InstallLocation"), RRF_RT_REG_SZ, None, into, Some(&mut size))
        };
        let place = String::from_utf16_lossy(&place);
        let place = Path::new(place.trim_end_matches('\0').trim_matches('"'));
        if found.is_ok() && here.as_ref().is_some_and(|here| here.parent() == Some(place)) {
            write_registry(root, key, w!("DisplayVersion"), version);
        }
    }
}

/// Programı yönetici olarak açar ve bitmesini bekler. Çıkış kodunu, kullanıcı izin vermediyse `None` verir.
pub fn run_elevated(program: &Path, arguments: &str) -> std::io::Result<Option<u32>> {
    let (program, arguments) = (HSTRING::from(program), HSTRING::from(arguments));
    let mut asked = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        lpVerb: w!("runas"),
        lpFile: PCWSTR(program.as_ptr()),
        lpParameters: PCWSTR(arguments.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };
    // SAFETY: Dizeler çağrı boyunca yaşar; süreç tutamağı bir kez kapatılır.
    unsafe {
        if let Err(error) = ShellExecuteExW(&mut asked) {
            return if error.code() == ERROR_CANCELLED.to_hresult() { Ok(None) } else { Err(error.into()) };
        }
        WaitForSingleObject(asked.hProcess, INFINITE);
        let mut code = 1;
        let result = GetExitCodeProcess(asked.hProcess, &mut code);
        let _ = CloseHandle(asked.hProcess);
        result?;
        Ok(Some(code))
    }
}

/// Kullanımdaki dosyayı Windows bir dahaki açılışında siler; yalnızca yönetici isteyebilir.
pub fn delete_at_restart(file: &Path) {
    // SAFETY: Ad çağrı boyunca yaşar.
    let _ = unsafe { MoveFileExW(&HSTRING::from(file), None, MOVEFILE_DELAY_UNTIL_REBOOT) };
}

/// Sessiz bildirim; ses müziğin üstüne binmez.
pub fn notify(title: &str, text: &str, picture: Option<&Path>) {
    let plain = |text: &str| text.replace('&', "&amp;").replace('<', "&lt;").replace('"', "&quot;");
    let picture = picture.map_or_else(String::new, |path| {
        format!("<image placement=\"appLogoOverride\" src=\"{}\"/>", plain(&path.display().to_string()))
    });
    let content = format!(
        "<toast duration=\"short\"><visual><binding template=\"ToastGeneric\"><text>{}</text><text>{}</text>{picture}\
         </binding></visual><audio silent=\"true\"/></toast>",
        plain(title),
        plain(text)
    );
    let show = || -> Result<()> {
        let document = XmlDocument::new()?;
        document.LoadXml(&HSTRING::from(content))?;
        let toast = ToastNotification::CreateToastNotification(&document)?;
        // Aynı etiketli yeni bildirim eskisinin yerini alır; bildirim merkezi şarkılarla dolmaz.
        toast.SetTag(&HSTRING::from("song"))?;
        ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from("TuneBolt"))?.Show(&toast)
    };
    if let Err(error) = show() {
        log::warn!("bildirim: {error}");
    }
}

fn write_registry(root: HKEY, key: PCWSTR, name: PCWSTR, value: &str) -> bool {
    let value: Vec<u16> = value.encode_utf16().chain([0]).collect();
    // SAFETY: Uzunluk, sondaki sıfırla birlikte bayt cinsindendir.
    unsafe { RegSetKeyValueW(root, key, name, REG_SZ.0, Some(value.as_ptr().cast()), (value.len() * 2) as u32) }.is_ok()
}

/// Uygulama zaten açıksa onun penceresini öne getirir ve `false` döner.
pub fn first_instance(reopened: fn()) -> bool {
    // Ayrı veri klasörüyle açılan deneme, kullanıcının uygulamasıyla karışmaz.
    let mut hasher = DefaultHasher::new();
    FOLDER.hash(&mut hasher);
    let name = HSTRING::from(format!("Local\\TuneBolt-{:016x}", hasher.finish()));
    // SAFETY: Ad geçerli bir dizedir; olay kapatılmaz, süreçle birlikte biter.
    let (event, exists) = unsafe {
        let Ok(event) = CreateEventW(None, false, false, &name) else { return true };
        (event, GetLastError() == ERROR_ALREADY_EXISTS)
    };
    if exists {
        // SAFETY: Olay az önce açıldı. Öne gelme izni ilk kopyaya devredilir.
        unsafe {
            let _ = AllowSetForegroundWindow(ASFW_ANY);
            let _ = SetEvent(event);
            let _ = CloseHandle(event);
        }
        return false;
    }
    let event = event.0 as usize;
    std::thread::spawn(move || {
        let event = windows::Win32::Foundation::HANDLE(event as *mut _);
        // SAFETY: Olay süreç boyunca açık kalır.
        while unsafe { WaitForSingleObject(event, INFINITE) } == WAIT_OBJECT_0 {
            reopened();
        }
    });
    true
}

/// Oturum açılınca başlama; yalnızca kullanıcının kendi kaydına yazılır.
pub fn set_autostart(on: bool) -> bool {
    let (key, name) = (w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run"), w!("TuneBolt"));
    if !on {
        // SAFETY: Dizeler geçerli; değer yoksa hata önemsizdir.
        let _ = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key, name) };
        return true;
    }
    let Ok(program) = std::env::current_exe() else { return false };
    write_registry(HKEY_CURRENT_USER, key, name, &format!("\"{}\" --tray", program.display()))
}

/// Windows'un kullanıcı hesabına bağlı şifrelemesi: dosya başka hesapta ya da bilgisayarda açılmaz.
pub fn seal(content: &[u8]) -> Option<Vec<u8>> {
    // SAFETY: Girdi çağrı boyunca yaşar, çıktı `take` içinde bırakılır.
    transform(content, |input, output| unsafe {
        CryptProtectData(input, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, output)
    })
}

pub fn unseal(sealed: &[u8]) -> Option<Vec<u8>> {
    // SAFETY: `seal` ile aynı.
    transform(sealed, |input, output| unsafe {
        CryptUnprotectData(input, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, output)
    })
}

fn transform(
    content: &[u8],
    work: impl FnOnce(&CRYPT_INTEGER_BLOB, &mut CRYPT_INTEGER_BLOB) -> Result<()>,
) -> Option<Vec<u8>> {
    let input = CRYPT_INTEGER_BLOB { cbData: u32::try_from(content.len()).ok()?, pbData: content.as_ptr().cast_mut() };
    let mut output = CRYPT_INTEGER_BLOB::default();
    work(&input, &mut output).inspect_err(|error| log::warn!("oturum şifrelenemedi: {error}")).ok()?;
    // SAFETY: Windows `cbData` baytlık bir alan ayırdı; kopyalandıktan sonra geri verilir.
    unsafe {
        let copy = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
        let _ = LocalFree(Some(HLOCAL(output.pbData.cast())));
        Some(copy)
    }
}

/// Çağıran iş parçacığının işlemcideki sırasını ayarlar.
pub fn set_pace(pace: Pace) {
    let priority = match pace {
        Pace::Sound => THREAD_PRIORITY_TIME_CRITICAL,
        Pace::High => THREAD_PRIORITY_HIGHEST,
        Pace::Normal => THREAD_PRIORITY_NORMAL,
        Pace::Low => THREAD_PRIORITY_BELOW_NORMAL,
    };
    // SAFETY: Tutamaç yalnızca çağıran iş parçacığını gösterir ve kapatılması gerekmez.
    if let Err(error) = unsafe { SetThreadPriority(GetCurrentThread(), priority) } {
        log::warn!("iş parçacığının sırası değişmedi: {error}");
    }
}
