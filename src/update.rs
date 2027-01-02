//! Yeni sürüm: GitHub'daki yayından öğrenilir, imzası bizim anahtarımızla doğrulanmadan bilgisayara konmaz.

use std::collections::HashMap;
use std::io::{self, Read};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::LazyLock;
use std::time::Duration;
use std::{env, fmt, fs, mem, thread};

use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use minisign_verify::{PublicKey, Signature};
use serde::Deserialize;

use crate::net::{self, NetError};

pub const CURRENT: &str = env!("CARGO_PKG_VERSION");
pub const PAGE: &str = "https://github.com/suleymanfatihunal/tunebolt-for-youtube-music/releases/latest";
const LATEST: &str =
    "https://github.com/suleymanfatihunal/tunebolt-for-youtube-music/releases/latest/download/latest.json";
/// Yayınlar bu anahtarın gizli eşiyle imzalanır; o yalnızca GitHub'ın kasasındadır.
const KEY: &str = "RWT7PcbcgTy2hSEeP6CRJYWEUEfOOe530dacpoEZkuWtfHpfWR6j0ITg";
/// `latest.json` içinde bu programın kendi dosyası. Kurulum dosyası, önceki uygulamanın baktığı addadır.
const PLATFORM: &str = if cfg!(windows) {
    "windows-x86_64-app"
} else if cfg!(target_os = "linux") {
    "linux-x86_64-app"
} else {
    "other"
};
/// Yeni sürüm bu imlerle açılır.
const UPDATED: &str = "--updated";
const PLAYING: &str = "--play";
const PART: u64 = 2 << 20;
const LARGEST: u64 = 200 << 20;

#[derive(Debug, Deserialize)]
struct Latest {
    version: String,
    platforms: HashMap<String, File>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct File {
    url: String,
    /// Yayınlama aracının verdiği biçimde: minisign imzasının base64 hali
    signature: String,
    #[serde(default)]
    size: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Release {
    pub version: String,
    /// Bu sistem için kendiliğinden kurulabilecek dosya yoksa kullanıcı yayın sayfasına gönderilir.
    pub file: Option<File>,
}

#[derive(Debug)]
pub enum UpdateError {
    Net(NetError),
    /// İmza, dosyaya ya da sürüme uymuyor.
    Signature,
    Disk(io::Error),
    /// Program tüm kullanıcılar için kurulu ve yönetici izni verilmedi.
    #[cfg_attr(not(windows), expect(dead_code, reason = "yalnızca Windows'ta sorulur"))]
    Denied,
}

impl fmt::Display for UpdateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Net(error) => error.fmt(f),
            Self::Signature => f.write_str("imza doğrulanamadı"),
            Self::Disk(error) => error.fmt(f),
            Self::Denied => f.write_str("yönetici izni verilmedi"),
        }
    }
}

/// Daha yeni bir sürüm varsa onu döndürür.
pub fn check() -> net::Result<Option<Release>> {
    let latest: Latest = net::get_json(&net::service("UPDATES", LATEST), &[])?;
    Ok(newer(latest))
}

fn newer(mut latest: Latest) -> Option<Release> {
    (numbers(&latest.version)? > numbers(CURRENT)?)
        .then(|| Release { file: latest.platforms.remove(PLATFORM), version: latest.version })
}

fn numbers(version: &str) -> Option<[u32; 3]> {
    let mut parts = version.trim_start_matches('v').split('.').map(|part| part.parse().ok());
    let numbers = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(numbers)
}

/// Dosyayı parça parça alır ve doğrular. `progress` 0 ile 1 arasındadır.
pub fn download(file: &File, version: &str, progress: impl Fn(f32)) -> Result<Vec<u8>, UpdateError> {
    if !(1..=LARGEST).contains(&file.size) {
        return Err(UpdateError::Net(NetError::Unexpected));
    }
    let mut content = Vec::with_capacity(file.size as usize);
    while (content.len() as u64) < file.size {
        let start = content.len() as u64;
        let end = (start + PART).min(file.size) - 1;
        let part = net::retry(4, || net::get_range(&file.url, start, end, net::AGENT_NAME));
        content.extend(part.map_err(UpdateError::Net)?);
        progress(content.len() as f32 / file.size as f32);
    }
    verify(&content, &file.signature, version, &net::service("UPDATE_KEY", KEY)).ok_or(UpdateError::Signature)?;
    Ok(content)
}

/// İmza yalnızca dosyayı değil sürümü de bağlar; eski bir dosya yeni sürüm diye verilemez.
fn verify(content: &[u8], signature: &str, version: &str, key: &str) -> Option<()> {
    let text = String::from_utf8(BASE64_STANDARD.decode(signature.trim()).ok()?).ok()?;
    let signature = Signature::decode(&text).ok()?;
    PublicKey::from_base64(key).ok()?.verify(content, &signature, false).ok()?;
    let signed = signature.trusted_comment().split('\t').find_map(|field| field.strip_prefix("version:"))?;
    (signed == version).then_some(())
}

/// Linux, adı değişen programın yeni adını söyler; asıl yer değişiklikten önce öğrenilir.
static PROGRAM: LazyLock<Option<PathBuf>> = LazyLock::new(|| env::current_exe().ok());

/// Çalışan programın yeri ve yanındaki yeni ve eski dosya
fn beside() -> io::Result<(PathBuf, PathBuf, PathBuf)> {
    let program = PROGRAM.clone().ok_or(io::ErrorKind::NotFound)?;
    let (new, old) = (program.with_extension("new"), program.with_extension("old"));
    Ok((program, new, old))
}

/// Doğrulanmış yeni programı kurar. Program klasörüne yalnızca yönetici yazabiliyorsa Windows izin sorar.
pub fn install(content: &[u8], file: &File, version: &str) -> Result<(), UpdateError> {
    match replace(content) {
        #[cfg(windows)]
        Err(error) if error.kind() == io::ErrorKind::PermissionDenied => {
            elevated::ask(content, &file.signature, version)
        }
        result => {
            let _ = (file, version);
            result.map_err(UpdateError::Disk)
        }
    }
}

/// Tüm kullanıcılar için kurulu programın güncellenmesi. Klasöre yazmak için bu program kendini yönetici olarak bir
/// kez daha açar; o kopya dosyayı imzasıyla baştan doğrular, kullanıcının klasöründe duran hiçbir şeye güvenmez.
#[cfg(windows)]
mod elevated {
    use std::path::Path;

    use serde::Serialize;

    use super::*;
    use crate::{store, system};

    const REPLACE: &str = "--replace";
    const PROGRAM: &str = "TuneBolt.new";
    const PAPERS: &str = "TuneBolt.json";

    #[derive(Serialize, Deserialize)]
    struct Papers {
        version: String,
        signature: String,
    }

    pub fn ask(content: &[u8], signature: &str, version: &str) -> Result<(), UpdateError> {
        let folder = store::FOLDER.join("update");
        let papers = Papers { version: version.into(), signature: signature.into() };
        let hand = || {
            fs::create_dir_all(&folder)?;
            fs::write(folder.join(PROGRAM), content)?;
            fs::write(folder.join(PAPERS), serde_json::to_vec(&papers)?)?;
            system::run_elevated(&beside()?.0, &format!("{REPLACE} \"{}\"", folder.display()))
        };
        let result = hand();
        let _ = fs::remove_dir_all(&folder);
        match result.map_err(UpdateError::Disk)? {
            Some(0) => Ok(()),
            Some(code) => Err(UpdateError::Disk(io::Error::other(format!("yetkili kopya {code} ile bitti")))),
            None => Err(UpdateError::Denied),
        }
    }

    /// Program yetkili kopya olarak açıldıysa işini yapar ve çıkış kodunu verir.
    pub fn serve() -> Option<i32> {
        let mut arguments = env::args_os().skip(1);
        if arguments.next()? != REPLACE {
            return None;
        }
        let done = arguments.next().and_then(|folder| take(Path::new(&folder)));
        Some(i32::from(done.is_none()))
    }

    fn take(folder: &Path) -> Option<()> {
        let papers: Papers = serde_json::from_slice(&fs::read(folder.join(PAPERS)).ok()?).ok()?;
        let mut content = Vec::new();
        fs::File::open(folder.join(PROGRAM)).ok()?.take(LARGEST).read_to_end(&mut content).ok()?;
        // Eski bir sürümü geri koydurmak da olmaz.
        if numbers(&papers.version)? <= numbers(CURRENT)? {
            return None;
        }
        verify(&content, &papers.signature, &papers.version, &net::service("UPDATE_KEY", KEY))?;
        replace(&content).ok()?;
        system::note_version(&papers.version);
        // Eski dosya hâlâ çalışıyor; kullanıcının kendisi de sonradan silemez.
        system::delete_at_restart(&beside().ok()?.2);
        Some(())
    }
}
#[cfg(windows)]
pub use elevated::serve as serve_elevated;

/// Yeni programı çalışanın yerine koyar. Çalışan dosya silinemez ama adı değiştirilebilir.
fn replace(content: &[u8]) -> io::Result<()> {
    let (program, new, old) = beside()?;
    fs::write(&new, content)?;
    fs::set_permissions(&new, fs::metadata(&program)?.permissions())?;
    let _ = fs::remove_file(&old);
    fs::rename(&program, &old)?;
    fs::rename(&new, &program).inspect_err(|_| {
        let _ = fs::rename(&old, &program);
    })
}

/// Uygulama kapanırken çağrılır; yeni sürüm bu süreç bitince açılır.
pub fn start_new(playing: bool) {
    let Ok((program, _, old)) = beside() else { return };
    let mut command = Command::new(&program);
    command.arg(UPDATED).args(playing.then_some(PLAYING));
    match command.stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() {
        // Borunun bu ucu süreçle birlikte kapanır; yeni sürüm bunu bekler.
        Ok(child) => mem::forget(child),
        Err(error) => {
            log::error!("yeni sürüm açılamadı: {error}");
            let _ = fs::rename(&old, &program).and_then(|()| Command::new(&program).spawn());
        }
    }
}

fn asked_for(argument: &str) -> bool {
    env::args().skip(1).any(|given| given == argument)
}

/// Güncellemeden sonraki ilk açılış; önceki sürüm çalıyor idiyse ikinci değer doğrudur.
pub fn just_updated() -> Option<bool> {
    asked_for(UPDATED).then(|| asked_for(PLAYING))
}

/// Yeni sürüm, eskisi bütünüyle kapanmadan pencere açmaz. `first`: çalışan başka bir kopya yok mu?
pub fn after_old(first: impl Fn() -> bool) -> bool {
    if just_updated().is_none() {
        return first();
    }
    let _ = io::stdin().read_to_end(&mut Vec::new());
    // Boru, kapanan sürecin diğer kaynaklarından bir an önce bırakılmış olabilir.
    (0..50).any(|_| {
        let free = first();
        if !free {
            thread::sleep(Duration::from_millis(100));
        }
        free
    })
}

/// Önceki güncellemeden kalan dosyalar
pub fn clean() {
    if let Ok((_, new, old)) = beside() {
        let _ = fs::remove_file(new);
        let _ = fs::remove_file(old);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn latest(version: &str) -> Latest {
        let file = File { url: "u".into(), signature: "s".into(), size: 1 };
        Latest { version: version.into(), platforms: [(PLATFORM.into(), file)].into() }
    }

    #[test]
    fn only_a_higher_version_is_an_update() {
        assert_eq!(newer(latest(CURRENT)), None);
        assert_eq!(newer(latest("0.9.9")), None);
        assert_eq!(newer(latest("bozuk")), None);
        assert!(newer(latest("99.0.0")).is_some_and(|release| release.file.is_some()));
        assert!(numbers("1.10.0") > numbers("1.9.9"));
        assert_eq!(numbers("1.2.3.4"), None);
    }

    /// Deneme anahtarı ve `tauri signer sign --app-version 1.2.3` ile imzalanmış, içeriği "TuneBolt" olan dosya
    const TEST_KEY: &str = "RWQ7b+P/WlQqv/DXYQhkoA9PkMo4DEwGLK3Ml9dGQNA8UcoYvGEeC5Zb";
    const SIGNATURE: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVRN2IrUC9XbFFxdncvb2dCUlZUaGtI\
        MHR2ZkFwK09aSmlrcmY0cURhejFnVlVidEg2YklKeDJjSi91R21jNjQ5QjA1akxURjJaU1hNVHRZS3hRS09xcU9XQ0ZxS1Rwd1Fj\
        PQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzk4NDg4MzAxCWZpbGU6ZG9zeWEJdmVyc2lvbjoxLjIuMwp3Qy91elJncWNu\
        M1RiUzhqNTZXNUlPUVBHcWJYTGh4TmJFc08wRHRoekpjem1QaXo2SWlHWGJiRU1vVzFhMGdHWWF0WHhISjhhYTcxOXJHN2xsUkVD\
        QT09Cg==";

    #[test]
    fn the_signature_covers_the_file_and_the_version() {
        assert_eq!(verify(b"TuneBolt", SIGNATURE, "1.2.3", TEST_KEY), Some(()));
        assert_eq!(verify(b"TuneBolt", SIGNATURE, "1.2.4", TEST_KEY), None);
        assert_eq!(verify(b"TuneBol!", SIGNATURE, "1.2.3", TEST_KEY), None);
        assert_eq!(verify(b"TuneBolt", SIGNATURE, "1.2.3", KEY), None);
        assert!(PublicKey::from_base64(KEY).is_ok());
    }
}
