//! Japonca sözlerin Latin harfli okunuşu. Karakterlerin okunuşu kakasi sözlüğünden gelir; Japonca
//! sözcükleri ayırmadan yazdığı için hiragana bölümler burada sözcüklere ayrılır.

/// Sözlüğün birleşik sözcüklerdeki okunuşla verdiği, tek başınayken başka okunan karakterler.
const ALONE: [(&str, &str); 9] = [
    ("君", "kimi"),
    ("名", "na"),
    ("人", "hito"),
    ("日", "hi"),
    ("月", "tsuki"),
    ("後", "ato"),
    ("間", "aida"),
    ("傍", "soba"),
    ("何", "nani"),
];

/// Arasında hiragana olsa da tek sözcük olanlar.
const WHOLE: [&str; 12] =
    ["思い出", "女の子", "男の子", "世の中", "手のひら", "繰り返", "静か", "確か", "遥か", "微か", "僅か", "未だ"];

/// Tek başına duran ekler; yazıldığı gibi değil söylendiği gibi okunur.
const PARTICLES: [(&str, &str); 3] = [("は", "wa"), ("へ", "e"), ("を", "o")];

/// Sözlerde hiragana ile yazılan yaygın sözcükler.
const WORDS: &str = "\
は が を に の と も へ で や か な ね よ さ ぞ わ だ から まで より でも だけ しか ほど など さえ ばかり くらい ぐらい \
って なら ならば けど けれど のに ので ながら たり として みたい みたいな みたいに ような ように ようで そう そうな そうに らしい \
です でした でしょう だろう だった だって じゃ じゃない じゃなくて ます ました ません \
あなた わたし あたし ぼく おれ きみ ふたり ひとり みんな だれ なに どこ いつ いつか いつも いつまで どう どうして なぜ どれ どんな \
この その あの どの これ それ あれ ここ そこ あそこ こんな そんな あんな こう ああ すべて ぜんぶ \
こと もの とき ところ ため まま はず わけ うち なか そば ほう たち さん ちゃん くん つもり \
もう まだ また ただ ずっと きっと もっと ちょっと やっと そっと ぎゅっと はっと ふと すぐ とても ほんとう ほんと たぶん まるで \
やがて いま さよなら さようなら ありがとう ごめん ごめんね おはよう おやすみ ねえ ほら さあ はい いいえ うん もしも もし \
そして だから しかし それでも それなら それとも たとえ なんて なんか なんだ なんで なのに なんだか なんども いくつ いくら \
いる いた いて いない いなくて いなかった いなきゃ いれば いよう います いたい いたら おり \
ある あった あって あり あれば あります あの日 ない なくて なかった なければ なくなる なくした なく なき なし \
なる なった なって なり なれ なれば なれない なりたい なら ならない なろう \
する した して しない しなくて しなかった しよう しても してる してた している していた すれば したい しまう しまった しまって せず せずに \
くれる くれた くれて くれない くれれば もらう もらった もらって あげる あげた あげたい ください \
みる みた みて みない みたら みよう みせて おく おいて おいた いく いった いって いけない いけ いこう いきたい いかない ゆく \
くる きた きて こない きっと できる できた できない できず できれば \
わかる わかった わかって わからない わかり わからず いう いえない いえば いわない よう \
いい よく よかった よくて よければ うれしい かなしい さみしい さびしい やさしい やさしく つらい こわい すごい かわいい きれい きれいな \
ここから どこか だれか なにか どこまで どこまでも いっしょ いっしょに ゆっくり はじまり はじめ はじめて おわり つづく ひかり \
こころ からだ ことば そら ゆめ うた て た てる てた ている ていた ば たい ず ずに";

/// Bir karakterin ardından gelen, sözcüğün parçası olan ekler (教え·て·くれた → 教えて, くれた).
const ENDINGS: &str = "\
い う え く ぐ け げ こ さ し す せ ず た ち つ て ぬ ば び ぶ べ み む め り る れ じる じて じた \
った って っても んだ んで んでも いた いて いても いだ いで した して しても \
ってる ってた んでる んでた いてる いてた してる してた ている ていた てる てた ても \
っている っていた んでいる んでいた いている いていた している していた \
ない なかった なくて なく なきゃ ずに たい たくて たかった ます ました ません ましょう ろう こう そう とう おう よう \
れる れた れて れない れば れず られる られた られて られない せる せた せて \
かった くて くない ければ しい しく しくて しかった しさ しみ しむ がる がった がって がり かな かに やか やかな らか らかな \
つく ついた ついて つかない つける つけた つけて";
/// Ekin önüne gelebilen kök heceleri (変·わら·ない).
const STEMS: &str = "い え か き け さ し せ た ち て な ね ば び べ ま み め ら り れ わ";
/// Eke benzese de kendi başına sözcük olanlar.
const APART: &str = "なら ならば たち さえ いつ きみ また まま いま みたい みたいな みたいに らしい そう";

const WORD: u32 = 10;
const UNKNOWN: u32 = 15;
const UNKNOWN_LETTER: u32 = 7;

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Hiragana,
    Katakana,
    Han,
    Other,
}

fn kind(c: char) -> Kind {
    match c as u32 {
        0x3041..=0x309f => Kind::Hiragana,
        0x30a0..=0x30ff => Kind::Katakana,
        0x3005 | 0x3400..=0x9fff | 0xf900..=0xfaff => Kind::Han,
        _ => Kind::Other,
    }
}

pub fn read(line: &str) -> String {
    let mut words: Vec<String> = Vec::new();
    // Karakterden önceki saygı eki (お) onun sözcüğüne yazılır.
    let mut honorific = false;
    let mut dated = false;
    let mut rest = line;
    while !rest.is_empty() {
        let letters = run(rest);
        rest = &rest[letters.len()..];
        let han = kind_of(letters) == Some(Kind::Han);
        let kana = match kind_of(letters) {
            Some(Kind::Han) if kind_of(rest) == Some(Kind::Hiragana) => run(rest),
            Some(Kind::Hiragana) => letters,
            _ => "",
        };
        let mut pieces = split(kana, han);
        if han {
            rest = &rest[kana.len()..];
            let ending = if pieces.first().is_some_and(|piece| attaches(piece)) { pieces.remove(0) } else { "" };
            let alone = ALONE.iter().find(|(letter, _)| *letter == letters && ending.is_empty() && !dated);
            let mut read = alone.map_or_else(|| read_word(letters, ending), |(_, reading)| vec![(*reading).to_owned()]);
            if let Some(first) = read.first_mut().filter(|_| honorific) {
                first.insert(0, 'o');
            }
            words.append(&mut read);
        } else if kana.is_empty() {
            words.push(if kind_of(letters) == Some(Kind::Katakana) { read_kana(letters) } else { letters.to_owned() });
        }
        honorific = pieces.last() == Some(&"お") && kind_of(rest) == Some(Kind::Han);
        if honorific {
            pieces.pop();
        }
        words.extend(pieces.into_iter().map(read_kana));
        dated = letters.ends_with(char::is_numeric);
    }
    words.join(" ")
}

fn kind_of(text: &str) -> Option<Kind> {
    text.chars().next().map(kind)
}

/// Metnin başında aynı yazıyla süren bölüm.
fn run(text: &str) -> &str {
    if let Some(whole) = WHOLE.iter().find(|whole| text.starts_with(*whole)) {
        return &text[..whole.len()];
    }
    let first = kind_of(text);
    // Uzatma çizgisi hangi yazıdaysa ona aittir.
    let end = text.find(|c| Some(kind(c)) != first && c != 'ー').unwrap_or(text.len());
    &text[..end]
}

/// Karakterle yazılan sözcük: sözlük ekin bir bölümünü ayırdıysa geri bağlanır.
fn read_word(letters: &str, ending: &str) -> Vec<String> {
    // Sözlüğün sözlerde beklenmeyen okunuş seçtiği fiiller.
    if letters == "愛" && ending.starts_with(['し', 'さ', 'す', 'せ']) && !ending.starts_with("しい") {
        return vec![format!("ai{}", read_kana(ending))];
    }
    match (letters, ending) {
        ("降", "り") => return vec!["furi".to_owned()],
        ("止", "む") => return vec!["yamu".to_owned()],
        ("未だ", _) => return vec![format!("imada{}", read_kana(ending))],
        _ => {}
    }
    let mut words: Vec<String> =
        kakasi::convert(format!("{letters}{ending}")).romaji.split_whitespace().map(str::to_owned).collect();
    let mut left = kakasi::convert(ending).romaji.replace(' ', "");
    while let [.., before, last] = words.as_mut_slice()
        && let Some(shorter) = left.strip_suffix(last.as_str())
    {
        left.truncate(shorter.len());
        before.push_str(last);
        words.pop();
    }
    words
}

fn read_kana(kana: &str) -> String {
    match PARTICLES.iter().find(|(written, _)| *written == kana) {
        Some((_, spoken)) => (*spoken).to_owned(),
        None => kakasi::convert(kana).romaji.split_whitespace().collect(),
    }
}

/// Hiragana bölümü en az zorlamayla sözcüklere ayırır. `after_han` ise ilk parça önündeki
/// karakterin eki olabilir.
fn split(kana: &str, after_han: bool) -> Vec<&str> {
    let mut edges: Vec<usize> = kana.char_indices().map(|(at, _)| at).collect();
    edges.push(kana.len());
    // Her sınır için: oraya en ucuz varış ve son parçanın başladığı sınır.
    let mut best = vec![(u32::MAX, 0); edges.len()];
    best[0] = (0, 0);
    for start in 0..edges.len() {
        for end in start + 1..edges.len() {
            let piece = &kana[edges[start]..edges[end]];
            let known = listed(WORDS, piece) || after_han && start == 0 && attaches(piece);
            let cost = if known { WORD } else { UNKNOWN + UNKNOWN_LETTER * (end - start) as u32 };
            let total = best[start].0 + cost;
            // Eşitlikte uzun ilk parça seçilir.
            if total < best[end].0 || total == best[end].0 && start > best[end].1 {
                best[end] = (total, start);
            }
        }
    }
    let mut pieces = Vec::new();
    let mut end = edges.len() - 1;
    while end > 0 {
        let start = best[end].1;
        pieces.push(&kana[edges[start]..edges[end]]);
        end = start;
    }
    pieces.reverse();
    pieces
}

fn attaches(piece: &str) -> bool {
    let mut rest = piece;
    // En çok iki kök hecesi.
    for _ in 0..3 {
        if listed(ENDINGS, rest) {
            return !listed(APART, piece);
        }
        match rest.chars().next().filter(|c| listed(STEMS, c.encode_utf8(&mut [0; 4]))) {
            Some(c) => rest = &rest[c.len_utf8()..],
            None => return false,
        }
    }
    false
}

fn listed(words: &str, wanted: &str) -> bool {
    words.split(' ').any(|word| word == wanted)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hiragana_is_split_into_words() {
        for (line, wanted) in [
            ("最後にあなたが教えてくれた", "saigo ni anata ga oshiete kureta"),
            ("ありはしないとわかっている", "ari wa shinai to wakatte iru"),
            ("そのすべてを愛してた", "sono subete o aishiteta"),
            ("雨が降り止むまでは帰れない", "ame ga furi yamu made wa kaerenai"),
            ("胸に残り離れない", "mune ni nokori hanarenai"),
            ("きっともうこれ以上傷つくことなど", "kitto mou kore ijou kizutsuku koto nado"),
            ("今でもあなたはわたしの光", "ima demo anata wa watashi no hikari"),
            ("未だに夢ならば", "imada ni yume naraba"),
            ("君の名は", "kimi no na wa"),
            ("お前だけ", "omae dake"),
        ] {
            assert_eq!(read(line), wanted);
        }
    }
}
