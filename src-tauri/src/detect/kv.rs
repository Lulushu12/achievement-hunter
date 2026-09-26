//! Valve KeyValues: binary (appcache/stats/*.bin) and text VDF (libraryfolders.vdf, *.acf).

#[derive(Debug, Clone, PartialEq)]
pub enum Kv {
    Map(Vec<(String, Kv)>),
    Str(String),
    Int(i64),
    Float(f64),
}

impl Kv {
    pub fn get(&self, key: &str) -> Option<&Kv> {
        match self {
            Kv::Map(m) => m.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, v)| v),
            _ => None,
        }
    }

    pub fn entries(&self) -> &[(String, Kv)] {
        match self {
            Kv::Map(m) => m,
            _ => &[],
        }
    }

    pub fn as_str(&self) -> Option<String> {
        match self {
            Kv::Str(s) => Some(s.clone()),
            Kv::Int(i) => Some(i.to_string()),
            Kv::Float(f) => Some(f.to_string()),
            Kv::Map(_) => None,
        }
    }

    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Kv::Int(i) => Some(*i),
            Kv::Float(f) => Some(*f as i64),
            Kv::Str(s) => s.trim().parse().ok(),
            Kv::Map(_) => None,
        }
    }

    pub fn str_at(&self, key: &str) -> Option<String> {
        self.get(key).and_then(Kv::as_str)
    }
}

// ------------------------------------------------------------------ binary

struct Reader<'a> {
    d: &'a [u8],
    p: usize,
}

impl<'a> Reader<'a> {
    fn byte(&mut self) -> Option<u8> {
        let b = *self.d.get(self.p)?;
        self.p += 1;
        Some(b)
    }
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let s = self.d.get(self.p..self.p + n)?;
        self.p += n;
        Some(s)
    }
    fn cstr(&mut self) -> Option<String> {
        let rest = self.d.get(self.p..)?;
        let end = rest.iter().position(|&b| b == 0)?;
        self.p += end + 1;
        Some(String::from_utf8_lossy(&rest[..end]).into_owned())
    }
    fn wstr(&mut self) -> Option<String> {
        let mut units = vec![];
        loop {
            let b = self.take(2)?;
            let u = u16::from_le_bytes([b[0], b[1]]);
            if u == 0 {
                break;
            }
            units.push(u);
        }
        Some(String::from_utf16_lossy(&units))
    }
}

/// Parses a binary KeyValues document. Returns the top-level map (whose single entry is usually
/// the root node, e.g. `"730"` or `"cache"`).
pub fn parse_binary(data: &[u8]) -> Option<Kv> {
    let mut r = Reader { d: data, p: 0 };
    let map = read_map(&mut r, 0)?;
    Some(Kv::Map(map))
}

fn read_map(r: &mut Reader, depth: usize) -> Option<Vec<(String, Kv)>> {
    if depth > 64 {
        return None;
    }
    let mut out = vec![];
    loop {
        let Some(t) = r.byte() else { return Some(out) };
        if t == 0x08 || t == 0x0B {
            return Some(out);
        }
        let key = r.cstr()?;
        let v = match t {
            0x00 => Kv::Map(read_map(r, depth + 1)?),
            0x01 => Kv::Str(r.cstr()?),
            0x02 | 0x04 | 0x06 => {
                let b = r.take(4)?;
                Kv::Int(i32::from_le_bytes([b[0], b[1], b[2], b[3]]) as i64)
            }
            0x03 => {
                let b = r.take(4)?;
                Kv::Float(f32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f64)
            }
            0x05 => Kv::Str(r.wstr()?),
            0x07 | 0x0A => {
                let b: [u8; 8] = r.take(8)?.try_into().ok()?;
                if t == 0x07 {
                    Kv::Int(u64::from_le_bytes(b) as i64)
                } else {
                    Kv::Int(i64::from_le_bytes(b))
                }
            }
            _ => return None,
        };
        out.push((key, v));
    }
}

// ------------------------------------------------------------------ text VDF

#[derive(Debug, PartialEq)]
enum Tok {
    Str(String),
    Open,
    Close,
}

fn tokenize(src: &str) -> Vec<Tok> {
    let mut out = vec![];
    let mut it = src.chars().peekable();
    while let Some(&c) = it.peek() {
        match c {
            '{' => {
                it.next();
                out.push(Tok::Open);
            }
            '}' => {
                it.next();
                out.push(Tok::Close);
            }
            '"' => {
                it.next();
                let mut s = String::new();
                while let Some(c) = it.next() {
                    match c {
                        '"' => break,
                        '\\' => match it.next() {
                            Some('n') => s.push('\n'),
                            Some('t') => s.push('\t'),
                            Some(o) => s.push(o),
                            None => break,
                        },
                        o => s.push(o),
                    }
                }
                out.push(Tok::Str(s));
            }
            '/' => {
                it.next();
                if it.peek() == Some(&'/') {
                    for c in it.by_ref() {
                        if c == '\n' {
                            break;
                        }
                    }
                }
            }
            c if c.is_whitespace() => {
                it.next();
            }
            _ => {
                let mut s = String::new();
                while let Some(&c) = it.peek() {
                    if c.is_whitespace() || c == '{' || c == '}' || c == '"' {
                        break;
                    }
                    s.push(c);
                    it.next();
                }
                out.push(Tok::Str(s));
            }
        }
    }
    out
}

/// Parses a text VDF document into the same tree shape as `parse_binary` (all leaves are strings).
pub fn parse_text(src: &str) -> Kv {
    let toks = tokenize(src);
    let mut i = 0;
    Kv::Map(text_map(&toks, &mut i, 0))
}

fn text_map(toks: &[Tok], i: &mut usize, depth: usize) -> Vec<(String, Kv)> {
    let mut out = vec![];
    while *i < toks.len() {
        match &toks[*i] {
            Tok::Close => {
                *i += 1;
                return out;
            }
            Tok::Open => {
                *i += 1;
            }
            Tok::Str(k) => {
                let key = k.clone();
                *i += 1;
                match toks.get(*i) {
                    Some(Tok::Str(v)) => {
                        out.push((key, Kv::Str(v.clone())));
                        *i += 1;
                    }
                    Some(Tok::Open) if depth < 64 => {
                        *i += 1;
                        out.push((key, Kv::Map(text_map(toks, i, depth + 1))));
                    }
                    _ => return out,
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at<'a>(v: &'a Kv, keys: &[&str]) -> Option<&'a Kv> {
        keys.iter().try_fold(v, |node, k| node.get(k))
    }

    #[test]
    fn text_vdf() {
        let v = parse_text(
            r#""libraryfolders" { "0" { "path" "/a/b" // c
                "apps" { "570" "0" } } }"#,
        );
        assert_eq!(at(&v, &["libraryfolders", "0", "path"]).and_then(Kv::as_str).as_deref(), Some("/a/b"));
        assert_eq!(at(&v, &["libraryfolders", "0", "apps", "570"]).and_then(Kv::as_i64), Some(0));
    }

    #[test]
    fn binary_kv() {
        let mut d = vec![0u8];
        d.extend(b"root\0");
        d.push(1);
        d.extend(b"name\0hi\0");
        d.push(2);
        d.extend(b"n\0");
        d.extend(7i32.to_le_bytes());
        d.extend([8, 8]);
        let v = parse_binary(&d).unwrap();
        assert_eq!(at(&v, &["root", "name"]).and_then(Kv::as_str).as_deref(), Some("hi"));
        assert_eq!(at(&v, &["root", "n"]).and_then(Kv::as_i64), Some(7));
    }
}
