use crate::models::{SearchBundle, Track};
use std::collections::HashSet;

const RU: &str = "абвгдеёжзийклмнопрстуфхцчшщъыьэюя";
const LAT: [&str; 33] = ["a","b","v","g","d","e","yo","zh","z","i","y","k","l","m","n","o","p","r","s","t","u","f","kh","ts","ch","sh","shch","","y","","e","yu","ya"];

fn latin(s: &str) -> String {
    let mut out = String::new();
    for c in s.to_lowercase().chars() {
        if let Some(i) = RU.chars().position(|v| v == c) { out.push_str(LAT[i]); }
        else { out.push(c); }
    }
    out
}

pub fn alternative(query: &str) -> Option<String> {
    let q = query.to_lowercase();
    if q.contains('/') || q.contains(':') || q.chars().filter(|c| c.is_alphabetic()).count() < 3 { return None; }
    if q.chars().any(|c| RU.contains(c)) { return Some(latin(&q)); }
    if !q.is_ascii() { return None; }
    let mut s = q.as_str();
    let mut out = String::new();
    while !s.is_empty() {
        let (prefix, letter) = [("shch",'щ'),("sch",'щ'),("zh",'ж'),("kh",'х'),("ts",'ц'),("ch",'ч'),("sh",'ш'),("yo",'ё'),("yu",'ю'),("ya",'я'),("iy",'и'),("yy",'ы'),("y",'ы'),("h",'х'),("j",'й'),("c",'к'),("w",'в')].into_iter()
            .chain(LAT.into_iter().zip(RU.chars()))
            .find(|(k,_)| !k.is_empty() && s.starts_with(k)).unwrap_or((&s[..1],s.chars().next().unwrap()));
        out.push(letter);
        if prefix == "iy" || prefix == "yy" { out.push('й'); }
        s = &s[prefix.len()..];
    }
    (out != q).then_some(out)
}

fn key(s: &str) -> String {
    s.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}

fn matches(q: &str, text: &str) -> bool {
    let text = key(&latin(text));
    q.split_whitespace().all(|word| text.contains(word))
}

pub fn relevant(bundle: &SearchBundle, query: &str) -> bool {
    let q = key(&latin(query));
    bundle.tracks.iter().any(|t| matches(&q,&format!("{} {}", t.title,t.artist_names())))
        || bundle.artists.iter().any(|a| matches(&q,&a.name))
        || bundle.albums.iter().any(|a| matches(&q,&a.title))
}

fn source(t: &Track) -> &str {
    match t.id.split(':').next() {
        Some("bc0") => "bc0",
        Some("sc") => "sc",
        Some("sp" | "spotify") => "sp",
        _ => "yt",
    }
}

pub fn combine(mut first: SearchBundle, extra: SearchBundle, query: &str) -> SearchBundle {
    first.artists.extend(extra.artists);
    first.albums.extend(extra.albums);
    let mut ids = HashSet::new();
    first.artists.retain(|a| ids.insert(a.id.clone()));
    ids.clear();
    first.albums.retain(|a| ids.insert(a.id.clone()));
    ids.clear();
    let mut songs = Vec::new();
    let mut prior: Vec<(String, Vec<String>, String, u64)> = Vec::new();
    for t in first.tracks.into_iter().chain(extra.tracks) {
        if !ids.insert(t.id.clone()) { continue; }
        let title = key(&t.title);
        let mut names: Vec<_> = t.artists.iter().map(|a| key(&a.name)).collect();
        names.sort();
        if t.duration_ms > 0 && !title.is_empty() && !names.is_empty() && !names.iter().any(|n| n.is_empty()) {
            if prior.iter().any(|(name, artists, platform, duration)| name == &title && artists == &names
                && *platform != source(&t) && t.duration_ms.abs_diff(*duration) <= 2000) { continue; }
            prior.push((title,names,source(&t).to_string(),t.duration_ms));
        }
        songs.push(t);
    }
    let q = key(&latin(query));
    songs.sort_by_key(|t| !matches(&q,&format!("{} {}",t.title,t.artist_names())));
    first.tracks = songs;
    first
}
