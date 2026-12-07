//! Bộ máy ghép dấu tiếng Việt (Telex / VNI), không phụ thuộc Windows.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Method {
    Telex,
    Vni,
}

/// Mỗi nhóm: nguyên âm gốc + 5 dấu (sắc, huyền, hỏi, ngã, nặng)
const GROUPS: [[char; 6]; 12] = [
    ['a', 'á', 'à', 'ả', 'ã', 'ạ'],
    ['ă', 'ắ', 'ằ', 'ẳ', 'ẵ', 'ặ'],
    ['â', 'ấ', 'ầ', 'ẩ', 'ẫ', 'ậ'],
    ['e', 'é', 'è', 'ẻ', 'ẽ', 'ẹ'],
    ['ê', 'ế', 'ề', 'ể', 'ễ', 'ệ'],
    ['i', 'í', 'ì', 'ỉ', 'ĩ', 'ị'],
    ['o', 'ó', 'ò', 'ỏ', 'õ', 'ọ'],
    ['ô', 'ố', 'ồ', 'ổ', 'ỗ', 'ộ'],
    ['ơ', 'ớ', 'ờ', 'ở', 'ỡ', 'ợ'],
    ['u', 'ú', 'ù', 'ủ', 'ũ', 'ụ'],
    ['ư', 'ứ', 'ừ', 'ử', 'ữ', 'ự'],
    ['y', 'ý', 'ỳ', 'ỷ', 'ỹ', 'ỵ'],
];
const FAMILY: [char; 12] = ['a', 'a', 'a', 'e', 'e', 'i', 'o', 'o', 'o', 'u', 'u', 'y'];

pub const A: usize = 0;
pub const AB: usize = 1;
pub const AC: usize = 2;
pub const E: usize = 3;
pub const EC: usize = 4;
pub const O: usize = 6;
pub const OC: usize = 7;
pub const OH: usize = 8;
pub const U: usize = 9;
pub const UH: usize = 10;

const INITIALS: &[&str] = &[
    "", "b", "c", "ch", "d", "đ", "g", "gh", "gi", "h", "k", "kh", "l", "m", "n", "ng", "ngh", "nh", "p", "ph",
    "qu", "r", "s", "t", "th", "tr", "v", "x",
];
const FINALS: &[&str] = &["", "c", "ch", "m", "n", "ng", "nh", "p", "t"];
const CLUSTERS: &[&str] = &[
    "a", "e", "i", "o", "u", "y", "ai", "ao", "au", "ay", "eo", "eu", "ia", "ie", "iu", "oa", "oe", "oi", "oo", "ua",
    "ue", "ui", "uo", "uu", "uy", "ye", "ieu", "oai", "oay", "oeo", "uay", "uoi", "uou", "uya", "uye", "uyu", "yeu",
];

pub fn lower(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}

fn upper(c: char) -> char {
    c.to_uppercase().next().unwrap_or(c)
}

/// (nhóm, dấu, chữ hoa?)
pub fn decompose(c: char) -> Option<(usize, usize, bool)> {
    let l = lower(c);
    for (g, row) in GROUPS.iter().enumerate() {
        if let Some(t) = row.iter().position(|&x| x == l) {
            return Some((g, t, l != c));
        }
    }
    None
}

fn compose(g: usize, tone: usize, up: bool) -> char {
    let c = GROUPS[g][tone];
    if up {
        upper(c)
    } else {
        c
    }
}

pub fn is_vowel(c: char) -> bool {
    decompose(c).is_some()
}

fn group_of(c: char) -> Option<usize> {
    decompose(c).map(|d| d.0)
}

fn tone_of(c: char) -> usize {
    decompose(c).map_or(0, |d| d.1)
}

fn family_of(c: char) -> char {
    decompose(c).map_or('\0', |d| FAMILY[d.0])
}

fn with_tone(c: char, tone: usize) -> char {
    match decompose(c) {
        Some((g, _, up)) => compose(g, tone, up),
        None => c,
    }
}

fn with_group(c: char, group: usize) -> char {
    match decompose(c) {
        Some((_, t, up)) => compose(group, t, up),
        None => c,
    }
}

fn is_shaped(g: Option<usize>) -> bool {
    matches!(g, Some(AB) | Some(AC) | Some(EC) | Some(OC) | Some(OH) | Some(UH))
}

fn lower_str(w: &[char]) -> String {
    w.iter().map(|&c| lower(c)).collect()
}

pub fn common_prefix(a: &[char], b: &[char]) -> usize {
    a.iter().zip(b).take_while(|(x, y)| x == y).count()
}

/// Vần (nguyên âm đã bỏ dấu thanh) có thật trong tiếng Việt, dùng để nhận ra từ không phải tiếng Việt.
const NUCLEI: &[&str] = &[
    "a", "ă", "â", "e", "ê", "i", "o", "ô", "ơ", "u", "ư", "y", "ai", "ao", "au", "âu", "ay", "ây", "eo", "êu", "ia",
    "iê", "iu", "oa", "oă", "oe", "oi", "ôi", "ơi", "oo", "ua", "uâ", "uê", "ui", "uô", "uơ", "uy", "ưa", "ưi", "ưu",
    "ươ", "yê", "iêu", "oai", "oay", "oeo", "uây", "uôi", "uya", "uyê", "uyu", "ươi", "ươu", "yêu",
];

/// Áp kiểu chữ hoa của từ gõ vào cho nội dung thay thế: ko -> không, Ko -> Không, KO -> KHÔNG
fn apply_case(pattern: &[char], text: &str) -> Vec<char> {
    let letters: Vec<char> = pattern.iter().copied().filter(|c| c.is_alphabetic()).collect();
    if letters.len() >= 2 && letters.iter().all(|c| c.is_uppercase()) {
        return text.chars().flat_map(|c| c.to_uppercase()).collect();
    }
    let mut out: Vec<char> = text.chars().collect();
    if pattern.first().is_some_and(|c| c.is_uppercase()) {
        if let Some(f) = out.first_mut() {
            *f = upper(*f);
        }
    }
    out
}

pub struct Engine {
    pub method: Method,
    /// true: oà, uý ; false: òa, úy
    pub new_tone_style: bool,
    word: Vec<char>,
    /// sau khi "hoàn tác" (vd: ass -> as) thì không biến đổi nữa tới hết từ
    frozen: bool,
    /// vị trí chữ ư sinh ra từ phím w đứng riêng
    standalone_w: Option<usize>,
    /// các phím đã gõ của từ hiện tại (để khôi phục từ tiếng Anh, tra gõ tắt)
    raw: Vec<char>,
    /// false khi đã xoá lùi giữa từ: không còn biết chắc phím gốc
    raw_valid: bool,
}

impl Default for Engine {
    fn default() -> Self {
        Self::new()
    }
}

impl Engine {
    pub fn new() -> Self {
        Engine {
            method: Method::Telex,
            new_tone_style: false,
            word: Vec::new(),
            frozen: false,
            standalone_w: None,
            raw: Vec::new(),
            raw_valid: true,
        }
    }

    pub fn word(&self) -> &[char] {
        &self.word
    }

    pub fn reset(&mut self) {
        self.word.clear();
        self.frozen = false;
        self.standalone_w = None;
        self.raw.clear();
        self.raw_valid = true;
    }

    pub fn backspace(&mut self) {
        self.word.pop();
        if matches!(self.standalone_w, Some(i) if i >= self.word.len()) {
            self.standalone_w = None;
        }
        if self.word.is_empty() {
            self.reset();
        } else {
            self.raw_valid = false;
        }
    }

    /// Gọi khi kết thúc từ (dấu cách, Enter, dấu câu). Trả về nội dung thay cho từ vừa gõ:
    /// gõ tắt (ko -> không) hoặc khôi phục phím gốc khi từ không phải tiếng Việt (ưindows -> windows).
    pub fn word_end(
        &self,
        macros: Option<&std::collections::HashMap<String, String>>,
        restore: bool,
    ) -> Option<Vec<char>> {
        if self.word.is_empty() {
            return None;
        }
        if let Some(m) = macros {
            let mut keys = vec![lower_str(&self.word)];
            if self.raw_valid {
                keys.push(lower_str(&self.raw));
            }
            if let Some(v) = keys.iter().find_map(|k| m.get(k)) {
                let r = apply_case(&self.word, v);
                return (r != self.word).then_some(r);
            }
        }
        if restore && self.raw_valid && !self.frozen && self.raw != self.word && !self.is_valid_word() {
            return Some(self.raw.clone());
        }
        None
    }

    /// Từ hiện tại có thể là một tiếng (âm tiết) tiếng Việt không
    pub fn is_valid_word(&self) -> bool {
        let w = &self.word;
        if !w.iter().any(|&c| is_vowel(c)) {
            return true;
        }
        let Some((s, e)) = Self::analyze_valid(w) else { return false };
        let nucleus: String = w[s..e].iter().map(|&c| lower(with_tone(c, 0))).collect();
        if !NUCLEI.contains(&nucleus.as_str()) {
            return false;
        }
        let fin = lower_str(&w[e..]);
        let tone = Self::current_tone(w);
        if matches!(fin.as_str(), "c" | "ch" | "p" | "t") && !matches!(tone, 0 | 1 | 5) {
            return false; // tắc, bắt, hộp: chỉ đi với sắc/nặng
        }
        if matches!(fin.as_str(), "ch" | "nh") {
            let last = nucleus.chars().last().unwrap_or(' ');
            if !matches!(last, 'a' | 'ê' | 'i' | 'y') {
                return false;
            }
        }
        true
    }

    /// Xử lý một phím chữ, trả về từ mới (người gọi tự so với từ cũ).
    pub fn process(&mut self, key: char) -> Vec<char> {
        self.raw.push(key);
        let w = self.word.clone();
        let r = if self.frozen { None } else { self.transform(&w, key) };
        let r = match r {
            Some(r) => r,
            None => {
                let mut x = w;
                x.push(key);
                if self.frozen {
                    x
                } else {
                    self.normalize(&x)
                }
            }
        };
        self.word = r.clone();
        r
    }

    fn transform(&mut self, w: &[char], key: char) -> Option<Vec<char>> {
        let k = lower(key);
        match self.method {
            Method::Telex => match k {
                's' => self.tone(w, 1, key),
                'f' => self.tone(w, 2, key),
                'r' => self.tone(w, 3, key),
                'x' => self.tone(w, 4, key),
                'j' => self.tone(w, 5, key),
                'z' => self.tone(w, 0, key),
                'a' | 'e' | 'o' => self.circumflex(w, k, key),
                'w' => self.telex_w(w, key),
                'd' => self.stroke(w, key),
                _ => None,
            },
            Method::Vni => match k {
                '1'..='5' => self.tone(w, k as usize - '0' as usize, key),
                '0' => self.tone(w, 0, key),
                '6' => self.circumflex(w, '*', key),
                '7' => self.mark(w, key, true, false),
                '8' => self.mark(w, key, false, true),
                '9' => self.stroke(w, key),
                _ => None,
            },
        }
    }

    /// Tách từ thành [phụ âm đầu][cụm nguyên âm s..e)[phụ âm cuối]
    fn analyze(w: &[char]) -> Option<(usize, usize)> {
        let n = w.len();
        let mut i = 0;
        while i < n && !is_vowel(w[i]) {
            i += 1;
        }
        if i == n {
            return None;
        }
        if i > 0 && i + 1 < n && is_vowel(w[i + 1]) {
            let prev = lower(w[i - 1]);
            let f = family_of(w[i]);
            if (prev == 'q' && f == 'u') || (prev == 'g' && f == 'i' && i == 1) {
                i += 1; // qu, gi
            }
        }
        let s = i;
        while i < n && is_vowel(w[i]) {
            i += 1;
        }
        let e = i;
        if w[e..].iter().any(|&c| is_vowel(c)) {
            return None;
        }
        Some((s, e))
    }

    fn valid(w: &[char], s: usize, e: usize) -> bool {
        if e - s > 3 {
            return false;
        }
        let cluster: String = w[s..e].iter().map(|&c| family_of(c)).collect();
        INITIALS.contains(&lower_str(&w[..s]).as_str())
            && FINALS.contains(&lower_str(&w[e..]).as_str())
            && CLUSTERS.contains(&cluster.as_str())
    }

    fn analyze_valid(w: &[char]) -> Option<(usize, usize)> {
        Self::analyze(w).filter(|&(s, e)| Self::valid(w, s, e))
    }

    fn tone_index(&self, w: &[char], s: usize, e: usize) -> usize {
        if let Some(j) = (s..e).rev().find(|&j| is_shaped(group_of(w[j]))) {
            return j; // ưu tiên ă â ê ô ơ ư (ươ -> ơ)
        }
        let len = e - s;
        if len == 1 {
            return s;
        }
        if e < w.len() {
            return e - 1; // có phụ âm cuối: toán, hoạch
        }
        if len == 3 {
            return s + 1; // oai, uya, uyu
        }
        if self.new_tone_style {
            let p = [family_of(w[s]), family_of(w[s + 1])];
            if p == ['o', 'a'] || p == ['o', 'e'] || p == ['u', 'y'] {
                return s + 1;
            }
        }
        s // hòa, mía, múa
    }

    fn current_tone(w: &[char]) -> usize {
        w.iter().rev().map(|&c| tone_of(c)).find(|&t| t > 0).unwrap_or(0)
    }

    fn strip_tones(w: &[char]) -> Vec<char> {
        w.iter().map(|&c| with_tone(c, 0)).collect()
    }

    fn set_tone(&self, mut stripped: Vec<char>, s: usize, e: usize, tone: usize) -> Vec<char> {
        if tone != 0 {
            let idx = self.tone_index(&stripped, s, e);
            stripped[idx] = with_tone(stripped[idx], tone);
        }
        stripped
    }

    /// Đặt lại dấu vào đúng vị trí (vd: hòa + n -> hoàn)
    fn normalize(&self, w: &[char]) -> Vec<char> {
        let Some((s, e)) = Self::analyze_valid(w) else { return w.to_vec() };
        let tone = Self::current_tone(w);
        if tone == 0 {
            return w.to_vec();
        }
        self.set_tone(Self::strip_tones(w), s, e, tone)
    }

    fn tone(&mut self, w: &[char], tone: usize, key: char) -> Option<Vec<char>> {
        let (s, e) = Self::analyze_valid(w)?;
        let cur = Self::current_tone(w);
        let mut stripped = Self::strip_tones(w);
        if tone == 0 {
            return if cur == 0 { None } else { Some(stripped) };
        }
        if cur == tone {
            self.frozen = true;
            stripped.push(key);
            return Some(stripped);
        }
        Some(self.set_tone(stripped, s, e, tone))
    }

    /// â ê ô ; fam = 'a' | 'e' | 'o' | '*' (VNI 6)
    fn circumflex(&mut self, w: &[char], fam: char, key: char) -> Option<Vec<char>> {
        let (s, e) = Self::analyze_valid(w)?;
        for j in (s..e).rev() {
            let f = family_of(w[j]);
            if !matches!(f, 'a' | 'e' | 'o') || (fam != '*' && f != fam) {
                continue;
            }
            let (target, plain) = match f {
                'a' => (AC, A),
                'e' => (EC, E),
                _ => (OC, O),
            };
            let mut a = w.to_vec();
            if group_of(w[j]) == Some(target) {
                a[j] = with_group(w[j], plain);
                self.frozen = true;
                a.push(key);
                return Some(a);
            }
            a[j] = with_group(w[j], target);
            return Some(self.normalize(&a));
        }
        None
    }

    fn telex_w(&mut self, w: &[char], key: char) -> Option<Vec<char>> {
        if let (Some(i), Some(&last)) = (self.standalone_w, w.last()) {
            if i + 1 == w.len() && group_of(last) == Some(UH) {
                self.frozen = true;
                self.standalone_w = None;
                let mut a = w[..w.len() - 1].to_vec();
                a.push(key); // ww -> w
                return Some(a);
            }
        }
        if !w.iter().any(|&c| is_vowel(c)) {
            if !INITIALS.contains(&lower_str(w).as_str()) {
                return None;
            }
            self.standalone_w = Some(w.len());
            let mut a = w.to_vec();
            a.push(if key.is_uppercase() { 'Ư' } else { 'ư' }); // w -> ư, tw -> tư
            return Some(a);
        }
        self.mark(w, key, true, true)
    }

    /// horn: ơ ư (và ươ) ; breve: ă
    fn mark(&mut self, w: &[char], key: char, horn: bool, breve: bool) -> Option<Vec<char>> {
        let (s, e) = Self::analyze_valid(w)?;
        let mut a = w.to_vec();
        if horn {
            for j in s..e.saturating_sub(1) {
                if family_of(w[j]) == 'u' && family_of(w[j + 1]) == 'o' {
                    if group_of(w[j]) == Some(UH) && group_of(w[j + 1]) == Some(OH) {
                        a[j] = with_group(w[j], U);
                        a[j + 1] = with_group(w[j + 1], O);
                        self.frozen = true;
                        a.push(key);
                        return Some(a);
                    }
                    a[j] = with_group(w[j], UH);
                    a[j + 1] = with_group(w[j + 1], OH);
                    return Some(self.normalize(&a));
                }
            }
        }
        for j in (s..e).rev() {
            let (target, plain) = match family_of(w[j]) {
                'o' if horn => (OH, O),
                'u' if horn => (UH, U),
                'a' if breve => (AB, A),
                _ => continue,
            };
            if group_of(w[j]) == Some(target) {
                a[j] = with_group(w[j], plain);
                self.frozen = true;
                a.push(key);
                return Some(a);
            }
            a[j] = with_group(w[j], target);
            return Some(self.normalize(&a));
        }
        None
    }

    /// dd -> đ (VNI: d9)
    fn stroke(&mut self, w: &[char], key: char) -> Option<Vec<char>> {
        let &c0 = w.first()?;
        let mut a = w.to_vec();
        match c0 {
            'd' | 'D' => {
                a[0] = if c0 == 'd' { 'đ' } else { 'Đ' };
                Some(self.normalize(&a))
            }
            'đ' | 'Đ' => {
                a[0] = if c0 == 'đ' { 'd' } else { 'D' };
                a.push(key);
                self.frozen = true;
                Some(a)
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Mô phỏng gõ phím và cách app gửi Backspace + chữ ra màn hình.
    /// ' ' = kết thúc từ, '<' = Backspace
    fn type_keys(en: &mut Engine, keys: &str) -> String {
        type_with(en, keys, None, true)
    }

    fn type_with(
        en: &mut Engine,
        keys: &str,
        macros: Option<&std::collections::HashMap<String, String>>,
        restore: bool,
    ) -> String {
        let mut screen: Vec<char> = Vec::new();
        en.reset();
        for c in keys.chars() {
            match c {
                ' ' => {
                    if let Some(r) = en.word_end(macros, restore) {
                        screen.truncate(screen.len() - en.word().len());
                        screen.extend_from_slice(&r);
                    }
                    screen.push(' ');
                    en.reset();
                }
                '<' => {
                    screen.pop();
                    en.backspace();
                }
                _ => {
                    let before = en.word().to_vec();
                    let after = en.process(c);
                    let p = common_prefix(&before, &after);
                    screen.truncate(screen.len() - (before.len() - p));
                    screen.extend_from_slice(&after[p..]);
                }
            }
        }
        screen.into_iter().collect()
    }

    fn check(en: &mut Engine, cases: &[(&str, &str)]) {
        let mut fails = Vec::new();
        for &(keys, expect) in cases {
            let got = type_keys(en, keys);
            if got != expect {
                fails.push(format!("[{:?}] '{}' => '{}' (mong đợi '{}')", en.method, keys, got, expect));
            }
        }
        assert!(fails.is_empty(), "\n{}", fails.join("\n"));
    }

    #[test]
    fn telex() {
        let mut t = Engine::new();
        check(
            &mut t,
            &[
                ("tieengs vieejt", "tiếng việt"),
                ("Vieejt Nam", "Việt Nam"),
                ("VIEEJT NAM", "VIỆT NAM"),
                ("nguowif", "người"),
                ("dduwowcj", "được"),
                ("truwowngf", "trường"),
                ("ruwowuj", "rượu"),
                ("hoaf", "hòa"),
                ("hoafn", "hoàn"),
                ("toans", "toán"),
                ("quas", "quá"),
                ("gias", "giá"),
                ("gif", "gì"),
                ("huyeenf", "huyền"),
                ("khuyeens", "khuyến"),
                ("chuyeenj", "chuyện"),
                ("cuoocs", "cuốc"),
                ("khoer", "khỏe"),
                ("thuys", "thúy"),
                ("muwa", "mưa"),
                ("ddi", "đi"),
                ("did", "đi"),
                ("didd", "did"),
                ("ddd", "dd"),
                ("ass", "as"),
                ("aaa", "aa"),
                ("w", "ư"),
                ("ww", "w"),
                ("tuw", "tư"),
                ("tw", "tư"),
                ("string", "string"),
                ("hello", "hello"),
                ("tieesng", "tiếng"),
                ("tiengs", "tiéng"),
                ("aws", "ắ"),
                ("hoawcj", "hoặc"),
                ("baoz", "baoz"),
                ("basz", "ba"),
                ("toos<a", "ta"),
                ("toois<", "tố"),
                ("Ddaay laf mootj caau tieengs Vieejt", "Đây là một câu tiếng Việt"),
                ("giuwax", "giữa"),
                ("khuyur", "khuỷu"),
                ("ngoaif", "ngoài"),
            ],
        );
    }

    #[test]
    fn real_words_are_not_restored() {
        let mut t = Engine::new();
        let keys = "nguyeenx quyeenf khuya ngoaif hoawcj oanh khuyur xooong chuyeenj ruwowuj nguwowif giuwax \
                    ddeemf thuys gif quas dduwowcj tuw w hoaf toans khoer muwa cuoocs huyeenf ddi ichs eechs \
                    uoongs yeeu oaix quyr gioongs ddoongf nhaatj baawts hojc ngheex kiaf truwowngf ";
        let expect = "nguyễn quyền khuya ngoài hoặc oanh khuỷu xoong chuyện rượu người giữa \
                      đềm thúy gì quá được tư ư hòa toán khỏe mưa cuốc huyền đi ích ếch \
                      uống yêu oãi quỷ giống đồng nhật bắt học nghễ kìa trường ";
        check(&mut t, &[(keys, expect)]);
    }

    #[test]
    fn restore_non_vietnamese() {
        let mut t = Engine::new();
        check(
            &mut t,
            &[
                ("windows ", "windows "),
                ("Windows ", "Windows "),
                ("text ", "text "),
                ("use ", "use "),
                ("google ", "google "),
                ("ass ", "as "),
                ("pass ", "pas "), // ss = bỏ dấu, giữ nguyên ý người gõ
                ("tieengs ", "tiếng "),
            ],
        );
        // tắt khôi phục: giữ nguyên chữ đã ghép
        assert_eq!(type_with(&mut t, "windows ", None, false), "ưindows ");
        // đã xoá lùi giữa từ thì không khôi phục (không còn biết phím gốc)
        assert_eq!(type_with(&mut t, "texa<t ", None, true), "tẽt ");
    }

    #[test]
    fn macros() {
        let mut t = Engine::new();
        let m: std::collections::HashMap<String, String> =
            [("ko", "không"), ("vn", "Việt Nam"), ("dc", "được")].iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
        for (keys, expect) in [
            ("ko ", "không "),
            ("Ko ", "Không "),
            ("KO ", "KHÔNG "),
            ("vn ", "Việt Nam "),
            ("dc dduwowcj ", "được được "),
            ("kok ", "kok "),
            ("ko", "ko"),
        ] {
            assert_eq!(type_with(&mut t, keys, Some(&m), true), expect, "keys {keys:?}");
        }
    }

    #[test]
    fn telex_new_tone_style() {
        let mut t = Engine::new();
        t.new_tone_style = true;
        check(&mut t, &[("thuys", "thuý"), ("hoaf", "hoà"), ("hoafn", "hoàn")]);
    }

    #[test]
    fn vni() {
        let mut v = Engine::new();
        v.method = Method::Vni;
        check(
            &mut v,
            &[
                ("tie61ng Vie65t", "tiếng Việt"),
                ("d9u7o7c5", "được"),
                ("nguo72i", "người"),
                ("a81", "ắ"),
                ("123", "123"),
            ],
        );
    }
}
