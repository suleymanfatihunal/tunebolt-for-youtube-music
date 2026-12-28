//! Google ile oturum açma penceresi (Linux ve macOS). Kullanıcı Google'ın kendi sayfasını, bilgisayarında kurulu
//! Chrome, Edge, Brave ya da Chromium'da ayrı ve geçici bir profille görür; şifresi bu uygulamadan geçmez.
//! Tarayıcıyla yalnızca onu başlatan sürecin görebildiği bir boru üzerinden konuşulur.

use std::io::{BufRead, BufReader, Error, ErrorKind, Result, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::SignIn;
use crate::net;
use crate::store::FOLDER;

const SITE: &str = "https://music.youtube.com";
const LOGIN: &str = "https://accounts.google.com/ServiceLogin?ltmpl=music&service=youtube&passive=true\
    &continue=https%3A%2F%2Fwww.youtube.com%2Fsignin%3Faction_handle_signin%3Dtrue%26app%3Ddesktop\
    %26next%3Dhttps%253A%252F%252Fmusic.youtube.com%252F";
const LOOK_EVERY: Duration = Duration::from_millis(600);
const ANSWER_IN: Duration = Duration::from_secs(20);

/// Sonuç bir kez, kendi iş parçacığından gelir.
pub fn sign_in(done: impl FnOnce(SignIn) + Send + 'static) {
    std::thread::spawn(move || {
        let Some(program) = installed() else {
            log::info!("oturum için uygun tarayıcı kurulu değil");
            return done(SignIn::Unavailable);
        };
        let folder = profile(&program);
        // Önceki denemeden kalan sayfa verisi yeni oturuma karışmasın.
        let _ = std::fs::remove_dir_all(&folder);
        let result = Browser::open(&program, &folder).and_then(Browser::wait).unwrap_or_else(|error| {
            log::warn!("oturum penceresi açılamadı: {error}");
            SignIn::Unavailable
        });
        let _ = std::fs::remove_dir_all(&folder);
        done(result);
    });
}

/// Snap ile kurulan tarayıcı gizli klasörlere yazamaz; ona kendi klasöründe yer açılır.
fn profile(program: &Path) -> PathBuf {
    let snap = program.starts_with("/snap/bin").then(|| program.file_name()).flatten();
    match (snap, std::env::var_os("HOME")) {
        (Some(name), Some(home)) => Path::new(&home).join("snap").join(name).join("common/tunebolt-signin"),
        _ => FOLDER.join("signin"),
    }
}

fn installed() -> Option<PathBuf> {
    if cfg!(target_os = "macos") {
        let home = std::env::var_os("HOME").map(|home| Path::new(&home).join("Applications"));
        let folders = [Some(PathBuf::from("/Applications")), home];
        return ["Google Chrome", "Microsoft Edge", "Brave Browser", "Chromium", "Vivaldi"].iter().find_map(|name| {
            let program = format!("{name}.app/Contents/MacOS/{name}");
            folders.iter().flatten().map(|folder| folder.join(&program)).find(|path| path.is_file())
        });
    }
    let names = [
        "google-chrome-stable",
        "google-chrome",
        "microsoft-edge-stable",
        "microsoft-edge",
        "brave-browser",
        "brave",
        "chromium",
        "chromium-browser",
        "vivaldi-stable",
    ];
    let folders: Vec<PathBuf> = std::env::split_paths(&std::env::var_os("PATH")?).collect();
    names.iter().find_map(|name| folders.iter().map(|folder| folder.join(name)).find(|path| path.is_file()))
}

struct Browser {
    process: Child,
    asks: ChildStdin,
    answers: Receiver<Value>,
    asked: u64,
}

impl Browser {
    fn open(program: &Path, folder: &Path) -> Result<Self> {
        std::fs::create_dir_all(folder)?;
        // Tarayıcı komutları 3 numaralı dosyadan okur, yanıtları 4'e yazar.
        let mut process = Command::new("/bin/sh")
            .args(["-c", "exec \"$0\" \"$@\" 3<&0 4>&1 </dev/null >/dev/null"])
            .arg(program)
            .arg(format!("--app={}", net::service("LOGIN", LOGIN)))
            .arg(format!("--user-data-dir={}", folder.display()))
            .args(["--remote-debugging-pipe", "--no-first-run", "--no-default-browser-check"])
            .args(["--password-store=basic", "--use-mock-keychain", "--window-size=520,720"])
            .args(std::env::var("TUNEBOLT_BROWSER").iter().filter(|_| cfg!(debug_assertions)))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let (Some(asks), Some(output)) = (process.stdin.take(), process.stdout.take()) else {
            return Err(ErrorKind::BrokenPipe.into());
        };
        let (send, answers) = channel();
        std::thread::spawn(move || {
            for message in BufReader::new(output).split(0).map_while(Result::ok) {
                let Ok(message) = serde_json::from_slice::<Value>(&message) else { continue };
                if message["id"].is_u64() && send.send(message).is_err() {
                    break;
                }
            }
        });
        Ok(Self { process, asks, answers, asked: 0 })
    }

    /// Boru kapandıysa `None`: kullanıcı tarayıcıyı kapatmıştır.
    fn ask(&mut self, method: &str) -> Result<Option<Value>> {
        self.asked += 1;
        let mut message = serde_json::to_vec(&json!({ "id": self.asked, "method": method }))?;
        message.push(0);
        if self.asks.write_all(&message).and_then(|()| self.asks.flush()).is_err() {
            return Ok(None);
        }
        let until = Instant::now() + ANSWER_IN;
        loop {
            match self.answers.recv_timeout(until.saturating_duration_since(Instant::now())) {
                Ok(mut answer) if answer["id"] == self.asked => return Ok(Some(answer["result"].take())),
                Ok(_) => {}
                Err(RecvTimeoutError::Disconnected) => return Ok(None),
                Err(RecvTimeoutError::Timeout) => {
                    return Err(Error::new(ErrorKind::TimedOut, "tarayıcı yanıt vermedi"));
                }
            }
        }
    }

    fn wait(mut self) -> Result<SignIn> {
        let result = self.watch();
        let _ = self.ask("Browser.close");
        for _ in 0..30 {
            if !matches!(self.process.try_wait(), Ok(None)) {
                return result;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        let _ = self.process.kill();
        let _ = self.process.wait();
        result
    }

    fn watch(&mut self) -> Result<SignIn> {
        let site = net::service("SITE", SITE);
        let Some(version) = self.ask("Browser.getVersion")? else {
            return Err(Error::new(ErrorKind::BrokenPipe, "tarayıcı hemen kapandı"));
        };
        let agent = version["userAgent"].as_str().unwrap_or_default().to_owned();
        let mut opened = false;
        loop {
            let Some(targets) = self.ask("Target.getTargets")? else { return Ok(SignIn::Closed) };
            let pages = open_pages(&targets);
            // macOS'ta son pencere kapanınca tarayıcı açık kalır.
            if opened && pages.is_empty() {
                return Ok(SignIn::Closed);
            }
            opened |= !pages.is_empty();
            if pages.iter().any(|address| address.starts_with(&*site)) {
                let Some(found) = self.ask("Storage.getCookies")? else { return Ok(SignIn::Closed) };
                let cookies = cookies_of(&found, site.split('/').nth(2).unwrap_or_default());
                // Oturum açılmadan da çerez vardır; belirleyici olan budur.
                if cookies.iter().any(|(name, _)| name == "SAPISID" || name == "__Secure-3PAPISID") {
                    return Ok(SignIn::Done { agent, cookies });
                }
            }
            std::thread::sleep(LOOK_EVERY);
        }
    }
}

fn open_pages(targets: &Value) -> Vec<&str> {
    let targets = targets["targetInfos"].as_array().map(Vec::as_slice).unwrap_or_default();
    targets.iter().filter(|target| target["type"] == "page").filter_map(|target| target["url"].as_str()).collect()
}

/// Tarayıcının bu siteye göndereceği çerezler
fn cookies_of(found: &Value, host: &str) -> Vec<(String, String)> {
    let host = host.split(':').next().unwrap_or_default();
    let found = found["cookies"].as_array().map(Vec::as_slice).unwrap_or_default();
    let ours = |cookie: &&Value| {
        let domain = cookie["domain"].as_str().unwrap_or_default();
        let wide = domain.strip_prefix('.').is_some_and(|domain| host.ends_with(&format!(".{domain}")));
        (domain == host || domain.strip_prefix('.') == Some(host) || wide) && cookie["path"] == "/"
    };
    let pair = |cookie: &Value| Some((cookie["name"].as_str()?.to_owned(), cookie["value"].as_str()?.to_owned()));
    found.iter().filter(ours).filter_map(pair).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_cookies_of_the_site_are_taken() {
        let cookie = |name: &str, domain: &str| json!({ "name": name, "value": "x", "domain": domain, "path": "/" });
        let found = json!({ "cookies": [
            cookie("SAPISID", ".youtube.com"),
            cookie("SAPISID", ".google.com"),
            cookie("own", "music.youtube.com"),
            cookie("www", "www.youtube.com"),
            cookie("trick", ".notyoutube.com"),
        ] });
        let names: Vec<_> = cookies_of(&found, "music.youtube.com").into_iter().map(|(name, _)| name).collect();
        assert_eq!(names, ["SAPISID", "own"]);
    }

    #[test]
    fn closed_windows_are_noticed() {
        let targets = json!({ "targetInfos": [
            { "type": "service_worker", "url": "https://music.youtube.com/sw.js" },
            { "type": "page", "url": "https://accounts.google.com/" },
        ] });
        assert_eq!(open_pages(&targets), ["https://accounts.google.com/"]);
        assert!(open_pages(&json!({ "targetInfos": [] })).is_empty());
    }
}
