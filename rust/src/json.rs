//! Reads and writes config.json, a flat JSON object, the way the C# build's System.Text.Json setup did:
//! comments and trailing commas are accepted, and values this build does not use are written back unchanged.

/// One top-level value: `text` is what the C# build's `ToString()` returned for it, `json` how it is written.
#[derive(Clone, Debug, PartialEq)]
pub struct Value {
    pub text: String,
    pub json: String,
}

impl Value {
    pub fn int(v: i32) -> Value {
        Value { text: v.to_string(), json: v.to_string() }
    }

    pub fn string(s: &str) -> Value {
        Value { text: s.to_string(), json: escape(s) }
    }
}

pub fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04X}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Indented like System.Text.Json's WriteIndented output.
pub fn write(entries: &[(String, Value)]) -> String {
    if entries.is_empty() {
        return "{}".to_string();
    }
    let mut out = String::from("{\n");
    for (i, (key, value)) in entries.iter().enumerate() {
        out.push_str("  ");
        out.push_str(&escape(key));
        out.push_str(": ");
        out.push_str(&value.json);
        if i + 1 < entries.len() {
            out.push(',');
        }
        out.push('\n');
    }
    out.push('}');
    out
}

/// Parses a top-level object; None when the text is not one (the caller then starts from defaults).
/// A key that appears twice keeps its last value.
pub fn parse(text: &str) -> Option<Vec<(String, Value)>> {
    let mut p = Parser { s: text.trim_start_matches('\u{feff}').as_bytes(), i: 0 };
    p.skip_ws()?;
    p.expect(b'{')?;
    let mut entries: Vec<(String, Value)> = Vec::new();
    loop {
        p.skip_ws()?;
        if p.peek()? == b'}' {
            p.i += 1;
            break;
        }
        let key = p.string()?;
        p.skip_ws()?;
        p.expect(b':')?;
        p.skip_ws()?;
        let value = p.value()?;
        match entries.iter_mut().find(|(k, _)| *k == key) {
            Some(entry) => entry.1 = value,
            None => entries.push((key, value)),
        }
        p.skip_ws()?;
        match p.peek()? {
            b',' => p.i += 1,
            b'}' => {
                p.i += 1;
                break;
            }
            _ => return None,
        }
    }
    // Only whitespace and comments may follow
    if p.skip_ws().is_none() {
        return None;
    }
    if p.i != p.s.len() {
        return None;
    }
    Some(entries)
}

struct Parser<'a> {
    s: &'a [u8],
    i: usize,
}

impl Parser<'_> {
    fn peek(&self) -> Option<u8> {
        self.s.get(self.i).copied()
    }

    fn expect(&mut self, c: u8) -> Option<()> {
        if self.peek()? != c {
            return None;
        }
        self.i += 1;
        Some(())
    }

    /// Skips whitespace and comments; None on an unterminated block comment.
    fn skip_ws(&mut self) -> Option<()> {
        loop {
            match self.peek() {
                Some(b' ' | b'\t' | b'\n' | b'\r') => self.i += 1,
                Some(b'/') if self.s.get(self.i + 1) == Some(&b'/') => {
                    while let Some(c) = self.peek() {
                        if c == b'\n' {
                            break;
                        }
                        self.i += 1;
                    }
                }
                Some(b'/') if self.s.get(self.i + 1) == Some(&b'*') => {
                    self.i += 2;
                    loop {
                        if self.i + 1 >= self.s.len() {
                            return None;
                        }
                        if self.s[self.i] == b'*' && self.s[self.i + 1] == b'/' {
                            self.i += 2;
                            break;
                        }
                        self.i += 1;
                    }
                }
                _ => return Some(()),
            }
        }
    }

    fn value(&mut self) -> Option<Value> {
        let start = self.i;
        match self.peek()? {
            b'"' => {
                let text = self.string()?;
                Some(Value { text, json: raw(self.s, start, self.i)? })
            }
            b'{' | b'[' => {
                self.nested()?;
                let json = raw(self.s, start, self.i)?;
                Some(Value { text: json.clone(), json })
            }
            b't' => self.literal("true", "True"),
            b'f' => self.literal("false", "False"),
            b'n' => self.literal("null", ""),
            b'-' | b'0'..=b'9' => {
                while let Some(b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9') = self.peek() {
                    self.i += 1;
                }
                let json = raw(self.s, start, self.i)?;
                Some(Value { text: json.clone(), json })
            }
            _ => None,
        }
    }

    fn literal(&mut self, word: &str, text: &str) -> Option<Value> {
        if !self.s[self.i..].starts_with(word.as_bytes()) {
            return None;
        }
        self.i += word.len();
        Some(Value { text: text.to_string(), json: word.to_string() })
    }

    /// Skips an object or array, keeping strings intact; trailing commas and comments inside are kept as written.
    fn nested(&mut self) -> Option<()> {
        let mut depth = 0usize;
        loop {
            match self.peek()? {
                b'{' | b'[' => {
                    depth += 1;
                    self.i += 1;
                }
                b'}' | b']' => {
                    depth -= 1;
                    self.i += 1;
                    if depth == 0 {
                        return Some(());
                    }
                }
                b'"' => {
                    self.string()?;
                }
                b'/' if matches!(self.s.get(self.i + 1), Some(b'/' | b'*')) => self.skip_ws()?,
                _ => self.i += 1,
            }
        }
    }

    fn string(&mut self) -> Option<String> {
        self.expect(b'"')?;
        let mut out: Vec<u16> = Vec::new();
        let mut run_start = self.i;
        loop {
            let c = self.peek()?;
            match c {
                b'"' => {
                    push_utf8(&mut out, &self.s[run_start..self.i])?;
                    self.i += 1;
                    return String::from_utf16(&out).ok();
                }
                b'\\' => {
                    push_utf8(&mut out, &self.s[run_start..self.i])?;
                    self.i += 1;
                    let e = self.peek()?;
                    self.i += 1;
                    match e {
                        b'"' => out.push('"' as u16),
                        b'\\' => out.push('\\' as u16),
                        b'/' => out.push('/' as u16),
                        b'b' => out.push(8),
                        b'f' => out.push(12),
                        b'n' => out.push('\n' as u16),
                        b'r' => out.push('\r' as u16),
                        b't' => out.push('\t' as u16),
                        b'u' => {
                            let hex = std::str::from_utf8(self.s.get(self.i..self.i + 4)?).ok()?;
                            out.push(u16::from_str_radix(hex, 16).ok()?);
                            self.i += 4;
                        }
                        _ => return None,
                    }
                    run_start = self.i;
                }
                _ => self.i += 1,
            }
        }
    }
}

fn raw(s: &[u8], start: usize, end: usize) -> Option<String> {
    std::str::from_utf8(&s[start..end]).ok().map(str::to_string)
}

fn push_utf8(out: &mut Vec<u16>, bytes: &[u8]) -> Option<()> {
    out.extend(std::str::from_utf8(bytes).ok()?.encode_utf16());
    Some(())
}

/// int.TryParse as the C# build used it: surrounding whitespace and a sign are allowed, nothing else.
pub fn parse_int(text: &str) -> Option<i32> {
    let t = text.trim();
    let digits = t.strip_prefix(['-', '+']).unwrap_or(t);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    t.parse::<i32>().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_keeps_unknown_values() {
        let text = "\u{feff}{\n  // comment\n  \"performance_mode\": 3,\n  \"fan_profile_cpu_3\": \"3A-3D-40-44-48-4D-51-62-08-11-16-1A-22-29-30-45\",\n  \"obj\": {\"a\": [1, 2, {\"b\": \"}\"}]},\n  \"flag\": true,\n  \"none\": null,\n  \"f\": 1.5,\n  \"name\": \"\\u4E2D\\\"x\\\\\",\n}";
        let entries = parse(text).unwrap();
        assert_eq!(entries.len(), 7);
        assert_eq!(entries[0].1.text, "3");
        assert_eq!(entries[2].1.json, "{\"a\": [1, 2, {\"b\": \"}\"}]}");
        assert_eq!(entries[3].1.text, "True");
        assert_eq!(entries[4].1.text, "");
        assert_eq!(parse_int(&entries[5].1.text), None);
        assert_eq!(entries[6].1.text, "中\"x\\");
        let written = write(&entries);
        let again = parse(&written).unwrap();
        assert_eq!(again, entries.iter().map(|(k, v)| (k.clone(), v.clone())).collect::<Vec<_>>());
    }

    #[test]
    fn written_strings_parse_back() {
        let entries = vec![
            ("a".to_string(), Value::string("x\"y\\z\n\u{1}中")),
            ("b".to_string(), Value::int(-5)),
        ];
        let again = parse(&write(&entries)).unwrap();
        assert_eq!(again[0].1.text, "x\"y\\z\n\u{1}中");
        assert_eq!(again[1].1.text, "-5");
    }

    #[test]
    fn rejects_broken_files() {
        assert!(parse("").is_none());
        assert!(parse("[]").is_none());
        assert!(parse("{\"a\": 1").is_none());
        assert!(parse("{\"a\" 1}").is_none());
        assert!(parse("{\"a\": 1} x").is_none());
        assert!(parse("{\"a\": \"1}").is_none());
        assert!(parse("{} /* open").is_none());
        assert_eq!(parse("{}").unwrap().len(), 0);
        assert_eq!(parse(" { } // end").unwrap().len(), 0);
    }

    #[test]
    fn duplicate_key_keeps_last() {
        let entries = parse("{\"a\": 1, \"a\": 2}").unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].1.text, "2");
    }

    #[test]
    fn ints_parse_like_try_parse() {
        assert_eq!(parse_int(" 42 "), Some(42));
        assert_eq!(parse_int("-1"), Some(-1));
        assert_eq!(parse_int("+7"), Some(7));
        assert_eq!(parse_int("1.0"), None);
        assert_eq!(parse_int(""), None);
        assert_eq!(parse_int("True"), None);
        assert_eq!(parse_int("99999999999"), None);
    }
}
