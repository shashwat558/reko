//! Follows a reader through their script.
//!
//! The speech recogniser gives a running guess of the current utterance. We
//! take its last few words and align them against the script around the
//! reader's position with a small local alignment, scoring words by exact,
//! near-spelling and sound-alike matches. That copes with misheard words,
//! ad-libs (extra words) and skipped words, and prefers the nearest match
//! ahead when a phrase repeats. If the reader jumps far away, a wider search
//! with a stricter threshold picks them back up.

/// One comparable unit of the script. Several tokens can belong to one
/// displayed word (e.g. "2026" → "twenty twenty six").
#[derive(Clone, Debug, PartialEq)]
pub struct Token {
    pub norm: String,
    pub code: String,
    /// Index of the displayed word this token came from.
    pub word: usize,
}

/// How many recognised words we align at a time.
const TAIL: usize = 8;
const WINDOW_BACK: usize = 24;
const WINDOW_AHEAD: usize = 70;

pub struct Follower {
    script: Vec<Token>,
    /// Index of the next script token we expect to hear.
    pos: usize,
    /// Tokens of the utterance last seen, to skip duplicate updates.
    last_hyp: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Progress {
    /// Displayed word index of the last word read.
    pub word: usize,
    /// Token position (next expected).
    pub pos: usize,
}

impl Follower {
    pub fn new(script: Vec<Token>) -> Self {
        Follower { script, pos: 0, last_hyp: Vec::new() }
    }

    /// Move to the first token of a displayed word (manual scroll, click).
    pub fn set_word(&mut self, word: usize) {
        self.pos = self.script.iter().position(|t| t.word >= word).unwrap_or(self.script.len());
        self.last_hyp.clear();
    }

    /// A new utterance started (the recogniser hit an endpoint).
    pub fn new_utterance(&mut self) {
        self.last_hyp.clear();
    }

    /// Feed the recogniser's current text for this utterance.
    pub fn update(&mut self, text: &str) -> Option<Progress> {
        let hyp: Vec<Token> = tokenize(text, 0, false);
        if hyp.is_empty() {
            return None;
        }
        let norms: Vec<String> = hyp.iter().map(|t| t.norm.clone()).collect();
        if norms == self.last_hyp {
            return None;
        }
        self.last_hyp = norms;
        let tail = &hyp[hyp.len().saturating_sub(TAIL)..];

        let lo = self.pos.saturating_sub(WINDOW_BACK);
        let hi = (self.pos + WINDOW_AHEAD).min(self.script.len());
        let mut found = self.best(tail, lo, hi).filter(|m| self.acceptable(m, tail.len()));

        if found.is_none() && tail.len() >= 4 {
            // Lost: look everywhere, but only take a convincing match.
            found = self
                .best(tail, 0, self.script.len())
                .filter(|m| m.matches >= 4 && m.score >= 6.0 && m.end + 1 != self.pos);
        }

        let m = found?;
        let new_pos = m.end + 1;
        if new_pos == self.pos {
            return None;
        }
        self.pos = new_pos;
        Some(Progress { word: self.script[m.end].word, pos: self.pos })
    }

    fn acceptable(&self, m: &Match, tail_len: usize) -> bool {
        let next = self.pos as isize;
        let end = m.end as isize;
        if end + 1 < next {
            // Going back: only when clearly re-reading earlier text.
            return m.matches >= 3 && m.score >= 5.0;
        }
        let ahead = end - next; // 0 = the very next word
        if tail_len == 1 || m.matches == 1 {
            // A single word only counts right where we expect it.
            return ahead <= 2 && m.strong;
        }
        if ahead > 12 {
            return m.matches >= 3 && m.score >= 4.5;
        }
        m.matches >= 2 && m.score >= 2.6
    }

    /// Best local alignment of `tail` ending inside script[lo..hi].
    fn best(&self, tail: &[Token], lo: usize, hi: usize) -> Option<Match> {
        if lo >= hi || tail.is_empty() {
            return None;
        }
        let s = &self.script[lo..hi];
        let (n, m) = (tail.len(), s.len());
        const GAP_HYP: f32 = 0.7; // extra spoken word
        const GAP_SCRIPT: f32 = 0.6; // skipped script word
        // score, matched words, last cell was a strong match
        let mut dp = vec![vec![(0f32, 0u16, false); m + 1]; n + 1];
        let mut best: Option<Match> = None;
        for i in 1..=n {
            for j in 1..=m {
                let sim = similarity(&tail[i - 1], &s[j - 1]);
                let diag = dp[i - 1][j - 1];
                let mut cell = if sim > 0.0 {
                    (diag.0 + 2.0 * sim, diag.1 + 1, sim >= 0.95)
                } else {
                    (diag.0 - 1.0, diag.1, false)
                };
                let up = dp[i - 1][j];
                if up.0 - GAP_HYP > cell.0 {
                    cell = (up.0 - GAP_HYP, up.1, false);
                }
                let left = dp[i][j - 1];
                if left.0 - GAP_SCRIPT > cell.0 {
                    cell = (left.0 - GAP_SCRIPT, left.1, false);
                }
                if cell.0 <= 0.0 {
                    cell = (0.0, 0, false);
                }
                dp[i][j] = cell;

                // The alignment must reach the newest spoken word (or the one
                // before it, which may still be a half-heard partial) and end
                // on a matched script word.
                if i + 1 >= n && sim > 0.0 && cell.1 > 0 {
                    let abs = lo + j - 1;
                    let dist = abs as f32 - self.pos as f32;
                    let penalty = if dist >= 0.0 { dist * 0.035 } else { -dist * 0.12 };
                    let adj = cell.0 - penalty - if i < n { 0.4 } else { 0.0 };
                    if best.as_ref().is_none_or(|b| adj > b.adj) {
                        best = Some(Match { end: abs, score: cell.0, adj, matches: cell.1 as usize, strong: cell.2 });
                    }
                }
            }
        }
        best
    }
}

#[derive(Debug, Clone)]
struct Match {
    end: usize,
    score: f32,
    adj: f32,
    matches: usize,
    strong: bool,
}

// ---- normalising ----------------------------------------------------------

fn is_cjk(c: char) -> bool {
    matches!(c as u32,
        0x3040..=0x30FF | 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF | 0xAC00..=0xD7AF)
}

/// Split text into comparable tokens. `english_numbers` spells out digits
/// (the recognisers write numbers as words).
pub fn tokenize(text: &str, word: usize, english_numbers: bool) -> Vec<Token> {
    let mut out = Vec::new();
    let lower = text.to_lowercase();
    for raw in lower.split(|c: char| c.is_whitespace() || c == '-' || c == '—' || c == '–' || c == '/') {
        let mut cur = String::new();
        let flush = |cur: &mut String, out: &mut Vec<Token>| {
            if cur.is_empty() {
                return;
            }
            if english_numbers && cur.chars().all(|c| c.is_ascii_digit()) {
                for w in number_words(cur) {
                    out.push(Token { code: phonetic(&w), norm: w, word });
                }
            } else {
                out.push(Token { code: phonetic(cur), norm: std::mem::take(cur), word });
            }
            cur.clear();
        };
        for c in raw.chars() {
            if is_cjk(c) {
                flush(&mut cur, &mut out);
                out.push(Token { norm: c.to_string(), code: c.to_string(), word });
            } else if c.is_alphanumeric() {
                cur.push(c);
            } else if c == '&' {
                flush(&mut cur, &mut out);
                out.push(Token { norm: "and".into(), code: phonetic("and"), word });
            } else if c == '%' {
                flush(&mut cur, &mut out);
                out.push(Token { norm: "percent".into(), code: phonetic("percent"), word });
            }
            // apostrophes and other punctuation are dropped: "it's" → "its"
        }
        flush(&mut cur, &mut out);
    }
    out
}

/// Tokens for a whole script given its displayed words.
pub fn script_tokens(words: &[String], english: bool) -> Vec<Token> {
    words.iter().enumerate().flat_map(|(i, w)| tokenize(w, i, english)).collect()
}

fn number_words(digits: &str) -> Vec<String> {
    const ONES: [&str; 20] = [
        "zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve",
        "thirteen", "fourteen", "fifteen", "sixteen", "seventeen", "eighteen", "nineteen",
    ];
    const TENS: [&str; 10] = ["", "", "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety"];
    fn below_100(n: u64, out: &mut Vec<String>) {
        if n < 20 {
            out.push(ONES[n as usize].into());
        } else {
            out.push(TENS[(n / 10) as usize].into());
            if !n.is_multiple_of(10) {
                out.push(ONES[(n % 10) as usize].into());
            }
        }
    }
    fn below_1000(n: u64, out: &mut Vec<String>) {
        if n >= 100 {
            out.push(ONES[(n / 100) as usize].into());
            out.push("hundred".into());
            if !n.is_multiple_of(100) {
                below_100(n % 100, out);
            }
        } else {
            below_100(n, out);
        }
    }
    let Ok(n) = digits.parse::<u64>() else { return vec![digits.to_string()] };
    if digits.len() > 9 {
        return vec![digits.to_string()];
    }
    let mut out = Vec::new();
    // Years are read in pairs: 1999 → nineteen ninety nine, 2026 → twenty twenty six.
    if digits.len() == 4 && (1100..2000).contains(&n) || (2010..2100).contains(&n) {
        below_100(n / 100, &mut out);
        let rest = n % 100;
        if rest == 0 {
            out.push("hundred".into());
        } else if rest < 10 {
            out.push("oh".into());
            below_100(rest, &mut out);
        } else {
            below_100(rest, &mut out);
        }
        return out;
    }
    if n == 0 {
        return vec!["zero".into()];
    }
    let (m, rest) = (n / 1_000_000, n % 1_000_000);
    if m > 0 {
        below_1000(m, &mut out);
        out.push("million".into());
    }
    let (t, r) = (rest / 1000, rest % 1000);
    if t > 0 {
        below_1000(t, &mut out);
        out.push("thousand".into());
    }
    if r > 0 {
        below_1000(r, &mut out);
    }
    out
}

/// A rough sound-alike key for Latin-script words: keeps the first letter,
/// merges consonants that sound alike, and drops vowels.
pub fn phonetic(w: &str) -> String {
    let w = w.replace("ph", "f").replace("ck", "k").replace("gh", "").replace("th", "0").replace("sh", "x").replace("ch", "x");
    let mut out = String::new();
    let mut prev = ' ';
    for (i, c) in w.chars().enumerate() {
        let k = match c {
            'a' | 'e' | 'i' | 'o' | 'u' | 'y' | 'h' | 'w' => {
                if i == 0 {
                    'a'
                } else {
                    prev = ' ';
                    continue;
                }
            }
            'c' | 'k' | 'q' | 'g' | 'j' => 'k',
            's' | 'z' | 'x' => 's',
            'd' | 't' => 't',
            'b' | 'p' => 'p',
            'f' | 'v' => 'f',
            'm' | 'n' => 'n',
            c => c,
        };
        if k != prev {
            out.push(k);
        }
        prev = k;
    }
    out
}

fn levenshtein(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut prev = row[0];
        row[0] = i;
        for j in 1..=b.len() {
            let tmp = row[j];
            row[j] = if a[i - 1] == b[j - 1] { prev } else { 1 + prev.min(row[j]).min(row[j - 1]) };
            prev = tmp;
        }
    }
    row[b.len()]
}

pub fn similarity(a: &Token, b: &Token) -> f32 {
    if a.norm == b.norm {
        return 1.0;
    }
    let (la, lb) = (a.norm.chars().count(), b.norm.chars().count());
    let longest = la.max(lb);
    if la.min(lb) >= 4 {
        let d = levenshtein(&a.norm, &b.norm);
        if 1.0 - d as f32 / longest as f32 >= 0.75 {
            return 0.8;
        }
        if b.norm.starts_with(&a.norm) || a.norm.starts_with(&b.norm) {
            return 0.6;
        }
    }
    if la.min(lb) >= 3 && !a.code.is_empty() && a.code == b.code {
        return 0.7;
    }
    // Short words: one letter off counts a little ("an"/"and", "the"/"they").
    if longest <= 4 && la.min(lb) >= 2 && levenshtein(&a.norm, &b.norm) == 1 {
        return 0.45;
    }
    0.0
}

// ---- voice commands ---------------------------------------------------------

pub fn command(utterance: &str) -> Option<&'static str> {
    let t: Vec<String> = tokenize(utterance, 0, false).into_iter().map(|t| t.norm).collect();
    let s = t.join(" ");
    Some(match s.as_str() {
        "go back" => "back",
        "go next" | "go forward" => "forward",
        "go start" | "go to start" | "go to the start" | "go top" | "go to top" | "go to the top" => "restart",
        "go end" | "go to end" | "go to the end" | "go finish" => "end",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn script(text: &str) -> Follower {
        let words: Vec<String> = text.split_whitespace().map(String::from).collect();
        Follower::new(script_tokens(&words, true))
    }

    /// Feed an utterance word by word, as the recogniser's partials grow.
    fn speak(f: &mut Follower, said: &str) -> Option<Progress> {
        let words: Vec<&str> = said.split_whitespace().collect();
        let mut last = None;
        for i in 1..=words.len() {
            if let Some(p) = f.update(&words[..i].join(" ")) {
                last = Some(p);
            }
        }
        f.new_utterance();
        last
    }

    const TEXT: &str = "Hi, and welcome to Reko. This is a sample script, so you can see how everything works \
        before you write your own. Press space to start and stop scrolling. The up and down arrow keys change the speed.";

    #[test]
    fn follows_exact_reading() {
        let mut f = script(TEXT);
        let p = speak(&mut f, "hi and welcome to reko this is a sample script").unwrap();
        assert_eq!(p.word, 9); // "script,"
        let p = speak(&mut f, "so you can see how everything works").unwrap();
        assert_eq!(p.word, 16); // "works"
    }

    #[test]
    fn tolerates_misrecognition_and_adlibs() {
        let mut f = script(TEXT);
        // "reko" heard as "rico", an ad-lib "um really", "sample" heard as "simple"
        let p = speak(&mut f, "hi and welcome to rico um really this is a simple script").unwrap();
        assert_eq!(p.word, 9);
    }

    #[test]
    fn handles_skipped_sentence() {
        let mut f = script(TEXT);
        speak(&mut f, "hi and welcome to reko");
        // skips "This is a sample script, so you can see how everything works before you write your own."
        let p = speak(&mut f, "press space to start and stop scrolling").unwrap();
        assert_eq!(p.word, 28); // "scrolling."
    }

    #[test]
    fn single_common_word_does_not_jump() {
        let mut f = script(TEXT);
        speak(&mut f, "hi and welcome to reko");
        // A lone "the" far ahead must not move us.
        assert!(speak(&mut f, "the").is_none());
    }

    #[test]
    fn repeated_phrase_prefers_nearest() {
        let mut f = script("we will go now. then we stop. we will go now and then we rest.");
        let p = speak(&mut f, "we will go now").unwrap();
        assert_eq!(p.word, 3);
        speak(&mut f, "then we stop");
        let p = speak(&mut f, "we will go now").unwrap();
        assert_eq!(p.word, 10);
    }

    #[test]
    fn recovers_after_jump_back() {
        let mut f = script(TEXT);
        speak(&mut f, "hi and welcome to reko this is a sample script so you can see how everything works");
        let p = speak(&mut f, "this is a sample script").unwrap();
        assert_eq!(p.word, 9);
    }

    #[test]
    fn numbers_are_spelled() {
        let mut f = script("In 2026 we shipped 42 features to users.");
        let p = speak(&mut f, "in twenty twenty six we shipped forty two features").unwrap();
        assert_eq!(p.word, 5);
    }

    #[test]
    fn commands() {
        assert_eq!(command("Go back."), Some("back"));
        assert_eq!(command("go to the top"), Some("restart"));
        assert_eq!(command("go back home"), None);
    }

    #[test]
    fn phonetic_keys() {
        assert_eq!(phonetic("phone"), phonetic("fone"));
        assert_eq!(phonetic("their"), phonetic("there"));
    }
}
