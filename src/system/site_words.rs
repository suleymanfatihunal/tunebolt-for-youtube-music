//! Uygulama ile YouTube'un sayfası arasında gidip gelen sözler

use serde::{Deserialize, Serialize};

/// Uygulamadan sayfaya, satır başına bir JSON
#[derive(Serialize, Deserialize)]
pub enum Order {
    Open(Box<Opening>),
    Change(u64, State),
    Rest,
    /// Az sonra bir şarkı açılacak; tarayıcı şimdiden başlasın.
    Warm,
    /// Yalnızca uygulamanın içinde kullanılır; sayfa bunu sürecinin bitmesiyle öğrenir.
    Close,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Opening {
    pub token: u64,
    /// Oturumun sırası; çerezler yalnızca aynı oturuma geri yazılır.
    pub turn: u64,
    pub video: String,
    pub state: State,
    /// Kullanıcı bu çalışmada YouTube'un içerik uyarısını onayladı.
    pub confirmed: bool,
    /// Oturumun çerezleri; tarayıcıya konur, sayfadaki betiğe verilmez.
    pub cookies: Vec<(String, String)>,
}

/// Çalmanın istenen hali. Sayfa kendini buna uydurur; geç kalan istek böylece sırayı bozmaz.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct State {
    pub play: bool,
    /// Genlik, 0-1
    pub volume: f32,
    pub speed: f32,
    pub keep_pitch: bool,
    /// Kaçıncı sarma olduğu ve yeri
    pub seek: (u32, f64),
}

/// Sayfadan uygulamaya
#[derive(Serialize, Deserialize)]
pub enum Word {
    Note(String),
    Trouble(String),
    Page(PageWord),
    /// Site bu sıradaki oturumun çerezlerini yeniledi.
    Cookies(u64, Vec<(String, String)>),
    /// Kullanıcı YouTube'un sorusunu yanıtlamadan pencereyi kapattı.
    Closed(u64),
}

/// Sayfadaki betiğin gönderdiği söz
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PageWord {
    pub token: u64,
    #[serde(flatten)]
    pub news: PageNews,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum PageNews {
    /// Betik çalışmaya başladı.
    Hello,
    Started {
        of: f64,
    },
    Place {
        at: f64,
        of: f64,
        ad: bool,
        moving: bool,
        waiting: bool,
    },
    Ended,
    /// YouTube şarkıyı bu hesaba vermedi.
    Refused {
        status: String,
        reason: String,
    },
    /// YouTube, sayfasında bir soru soruyor.
    Asks,
}

#[derive(Debug, Clone, PartialEq)]
pub enum SiteNews {
    Page(PageNews),
    Closed,
    /// Sayfa açılamadı ya da süreci bitti.
    Lost,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_and_the_app_speak_the_same_words() {
        let said = r#"{"token":7,"kind":"place","at":0,"of":30.5,"ad":false,"moving":false,"waiting":true}"#;
        let place = PageNews::Place { at: 0.0, of: 30.5, ad: false, moving: false, waiting: true };
        assert_eq!(serde_json::from_str::<PageWord>(said).ok(), Some(PageWord { token: 7, news: place }));
        for (said, news) in [
            (r#"{"token":1,"kind":"hello"}"#, PageNews::Hello),
            (r#"{"token":1,"kind":"started","of":4}"#, PageNews::Started { of: 4.0 }),
            (r#"{"token":1,"kind":"ended"}"#, PageNews::Ended),
            (r#"{"token":1,"kind":"asks"}"#, PageNews::Asks),
        ] {
            assert_eq!(serde_json::from_str::<PageWord>(said).ok(), Some(PageWord { token: 1, news }));
        }
        let state = State { play: true, volume: 0.25, speed: 1.0, keep_pitch: true, seek: (3, 12.5) };
        let sent = r#"{"play":true,"volume":0.25,"speed":1.0,"keepPitch":true,"seek":[3,12.5]}"#;
        assert_eq!(serde_json::to_string(&state).unwrap_or_default(), sent);
    }
}
