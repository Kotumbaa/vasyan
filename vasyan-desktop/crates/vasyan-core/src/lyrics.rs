//! LRC parsing and clock conversion. Word spans use UTF-8 byte offsets, as GPUI does.
use std::ops::Range;

#[derive(Debug, Clone)]
pub struct LyricWord {
    pub start_ms: u64,
    pub end_ms: u64,
    pub range: Range<usize>,
}

#[derive(Debug, Clone)]
pub struct LyricLine {
    pub time_ms: Option<u64>,
    pub text: String,
    pub words: Vec<LyricWord>,
}

impl LyricLine {
    pub fn clock(position_ms: u64, offset_ms: i32) -> i128 {
        i128::from(position_ms) + i128::from(offset_ms) + 120
    }

    pub fn seek_ms(&self, offset_ms: i32) -> Option<u64> {
        self.time_ms.map(|ms| ms.saturating_add_signed(-i64::from(offset_ms)))
    }

    pub fn active_word(&self, clock: i128) -> Option<Range<usize>> {
        let ms = u64::try_from(clock).ok()?;
        self.words.iter().find(|w| (w.start_ms..w.end_ms).contains(&ms))
            .map(|w| w.range.clone())
    }
}

fn timestamp(tag: &str) -> Option<u64> {
    let (minutes, rest) = tag.split_once(':')?;
    let (seconds, frac) = rest.split_once('.').unwrap_or((rest, ""));
    let secs = seconds.parse::<u64>().ok()?;
    if secs >= 60 || !frac.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let ms = frac.bytes().take(3).zip([100u64, 10, 1])
        .map(|(c, factor)| u64::from(c - b'0') * factor).sum::<u64>();
    minutes.parse::<u64>().ok()?.checked_mul(60_000)?.checked_add(secs * 1000 + ms)
}

fn enhanced(body: &str) -> (String, Vec<LyricWord>) {
    let mut text = String::new();
    let mut words = Vec::new();
    let mut pending = None;
    let mut rest = body;
    while let Some((before, tail)) = rest.split_once('<') {
        text.push_str(before);
        let Some((ms, after)) = tail.split_once('>')
            .and_then(|(tag, after)| timestamp(tag).map(|ms| (ms, after))) else {
            text.push('<');
            rest = tail;
            continue;
        };
        if let Some((start_ms, start)) = pending {
            if ms < start_ms {
                return (text + after, Vec::new());
            }
            if start < text.len() && start_ms < ms {
                words.push(LyricWord { start_ms, end_ms: ms, range: start..text.len() });
            }
        }
        pending = Some((ms, text.len()));
        rest = after;
    }
    text.push_str(rest);
    if let Some((start_ms, start)) = pending {
        if start < text.len() {
            words.push(LyricWord { start_ms, end_ms: u64::MAX, range: start..text.len() });
        }
    }
    (text, words)
}

pub fn parse_lyrics_lines(format: &str, content: &str) -> Vec<LyricLine> {
    let mut lines = Vec::new();
    let lrc = format.eq_ignore_ascii_case("lrc");
    for raw in content.trim_start_matches('\u{feff}').lines() {
        let mut body = raw.trim();
        let mut times = Vec::new();
        if lrc {
            while let Some((tag, tail)) = body.strip_prefix('[').and_then(|s| s.split_once(']')) {
                if let Some(ms) = timestamp(tag) {
                    times.push(ms);
                } else if !tag.contains(':') {
                    break;
                }
                body = tail.trim_start();
            }
        }
        if body.is_empty() {
            continue;
        }
        if times.is_empty() {
            lines.push(LyricLine { time_ms: None, text: body.into(), words: Vec::new() });
            continue;
        }
        let (text, words) = enhanced(body);
        if text.trim().is_empty() {
            continue;
        }
        let first = times[0];
        for ms in times {
            let mut shifted = words.clone();
            for w in &mut shifted {
                let shift = |v: u64| v.saturating_sub(first).saturating_add(ms);
                w.start_ms = shift(w.start_ms);
                if w.end_ms != u64::MAX {
                    w.end_ms = shift(w.end_ms);
                }
            }
            lines.push(LyricLine { time_ms: Some(ms), text: text.clone(), words: shifted });
        }
    }
    if lines.iter().all(|l| l.time_ms.is_some()) {
        lines.sort_by_key(|l| l.time_ms);
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn word_ranges_preserve_utf8_spaces_and_end_tags() {
        let lines = parse_lyrics_lines("lrc", "[00:02.00]<00:02.00>Два <00:02.50>слова<00:03.00>");
        let line = &lines[0];
        assert_eq!(line.text, "Два слова");
        assert_eq!(&line.text[line.active_word(2499).unwrap()], "Два ");
        assert_eq!(&line.text[line.active_word(2500).unwrap()], "слова");
        assert_eq!(line.active_word(3000), None);
    }

    #[test]
    fn repeated_line_and_offsets() {
        let lines = parse_lyrics_lines("lrc", "[00:01.0][00:12.5]<00:01.00>A\n[00:03.01]B");
        assert_eq!(lines[1].time_ms, Some(3010));
        assert_eq!(lines[2].words[0].start_ms, 12500);
        assert_eq!(lines[0].seek_ms(250), Some(750));
        assert_eq!(lines[0].seek_ms(-250), Some(1250));
        assert_eq!(lines[0].seek_ms(2000), Some(0));
        assert!(LyricLine::clock(0, -250) < 0);
    }

    #[test]
    fn plain_text_is_static() {
        let lines = parse_lyrics_lines("plain", "[00:01.00] <sample>");
        assert_eq!(lines[0].text, "[00:01.00] <sample>");
        assert_eq!(lines[0].seek_ms(250), None);
        assert!(lines[0].words.is_empty());
    }
}
