use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

const MAX_FRAME_BYTES: usize = 16384;
const MAX_DECODED_BYTES: usize = 4096;
const MAX_DECODED_DEPTH: usize = 32;
const STALE_AFTER_MS: i64 = 15000;
const EXPIRY_AFTER_MS: i64 = 60000;
const MAX_AGE_MS: i64 = 86400000;
const MAX_SEQ: i64 = 9007199254740991;
const MAX_SLEEPI_COUNT: i64 = 1000000;
const MAX_CAPABILITIES: usize = 16;
const MAX_CAP_LENGTH: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodeError {
    pub reason: &'static str,
}

impl DecodeError {
    fn new(reason: &'static str) -> Self {
        Self { reason }
    }
}

impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "reason={}", self.reason)
    }
}

#[derive(Debug, Clone, PartialEq)]
enum JVal {
    Null,
    Bool(bool),
    Int(i64),
    WideInt(String),
    Float(f64),
    Str(String),
    Arr(Vec<JVal>),
    Obj(BTreeMap<String, JVal>),
}

impl JVal {
    fn decoded_size(&self) -> usize {
        8 + match self {
            JVal::Str(text) => text.len(),
            JVal::Arr(items) => items.iter().map(JVal::decoded_size).sum(),
            JVal::Obj(entries) => entries
                .iter()
                .map(|(key, value)| 8 + key.len() + value.decoded_size())
                .sum(),
            _ => 0,
        }
    }

    fn to_canonical_json(&self) -> String {
        let mut out = String::new();
        self.write_json(&mut out);
        out
    }

    fn write_json(&self, out: &mut String) {
        match self {
            JVal::Null => out.push_str("null"),
            JVal::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            JVal::Int(i) => out.push_str(&i.to_string()),
            JVal::WideInt(i) => out.push_str(i),
            JVal::Float(f) => {
                // Debug uses shortest round-trip float formatting, including a
                // decimal point for integral floats and exponents below 1e-4.
                let encoded = format!("{f:?}");
                if let Some((significand, exponent)) = encoded.split_once("e-") {
                    out.push_str(significand);
                    out.push_str("e-");
                    if exponent.len() == 1 {
                        out.push('0');
                    }
                    out.push_str(exponent);
                } else {
                    out.push_str(&encoded);
                }
            }
            JVal::Str(s) => {
                out.push_str(&serde_json::to_string(s).unwrap_or_else(|_| "\"\"".to_string()));
            }
            JVal::Arr(arr) => {
                out.push('[');
                for (i, item) in arr.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    item.write_json(out);
                }
                out.push(']');
            }
            JVal::Obj(map) => {
                out.push('{');
                for (i, (k, v)) in map.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    out.push_str(&serde_json::to_string(k).unwrap_or_else(|_| "\"\"".to_string()));
                    out.push(':');
                    v.write_json(out);
                }
                out.push('}');
            }
        }
    }
}

struct Parser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn new(s: &'a str) -> Self {
        Self {
            bytes: s.as_bytes(),
            pos: 0,
        }
    }

    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len() {
            match self.bytes[self.pos] {
                b' ' | b'\t' | b'\r' | b'\n' => self.pos += 1,
                _ => break,
            }
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn parse_root(&mut self) -> Result<JVal, DecodeError> {
        self.skip_ws();
        if self.pos >= self.bytes.len() {
            return Err(DecodeError::new("malformed"));
        }
        let val = self.parse_val()?;
        self.skip_ws();
        if self.pos != self.bytes.len() {
            return Err(DecodeError::new("malformed"));
        }
        Ok(val)
    }

    fn parse_val(&mut self) -> Result<JVal, DecodeError> {
        self.skip_ws();
        let b = self.peek().ok_or_else(|| DecodeError::new("malformed"))?;
        match b {
            b'{' => self.parse_obj(),
            b'[' => self.parse_arr(),
            b'"' => self.parse_str().map(JVal::Str),
            b't' => self.expect_lit(b"true", JVal::Bool(true)),
            b'f' => self.expect_lit(b"false", JVal::Bool(false)),
            b'n' => self.expect_lit(b"null", JVal::Null),
            b'N' => self.expect_lit(b"NaN", JVal::Float(f64::NAN)),
            b'I' => self.expect_lit(b"Infinity", JVal::Float(f64::INFINITY)),
            b'-' | b'0'..=b'9' => {
                if self.bytes[self.pos..].starts_with(b"-Infinity") {
                    return self.expect_lit(b"-Infinity", JVal::Float(f64::NEG_INFINITY));
                }
                self.parse_num()
            }
            _ => Err(DecodeError::new("malformed")),
        }
    }

    fn expect_lit(&mut self, lit: &[u8], val: JVal) -> Result<JVal, DecodeError> {
        if self.bytes[self.pos..].starts_with(lit) {
            self.pos += lit.len();
            Ok(val)
        } else {
            Err(DecodeError::new("malformed"))
        }
    }

    fn parse_str(&mut self) -> Result<String, DecodeError> {
        let start = self.pos;
        if self.peek() != Some(b'"') {
            return Err(DecodeError::new("malformed"));
        }
        self.pos += 1;
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            if b == b'\\' {
                self.pos += 1;
                if self.pos >= self.bytes.len() {
                    return Err(DecodeError::new("malformed"));
                }
                let esc = self.bytes[self.pos];
                if esc == b'u' {
                    if self.pos + 4 >= self.bytes.len() {
                        return Err(DecodeError::new("malformed"));
                    }
                    self.pos += 5;
                } else {
                    self.pos += 1;
                }
            } else if b == b'"' {
                self.pos += 1;
                let slice = std::str::from_utf8(&self.bytes[start..self.pos])
                    .map_err(|_| DecodeError::new("malformed"))?;
                return serde_json::from_str::<String>(slice)
                    .map_err(|_| DecodeError::new("malformed"));
            } else if b < 0x20 {
                return Err(DecodeError::new("malformed"));
            } else {
                self.pos += 1;
            }
        }
        Err(DecodeError::new("malformed"))
    }

    fn parse_num(&mut self) -> Result<JVal, DecodeError> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        let mut is_float = false;
        let digit_start = self.pos;
        while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_digit() {
            self.pos += 1;
        }
        if self.pos == digit_start
            || (self.pos - digit_start > 1 && self.bytes[digit_start] == b'0')
        {
            return Err(DecodeError::new("malformed"));
        }
        if self.peek() == Some(b'.') {
            is_float = true;
            self.pos += 1;
            let frac_start = self.pos;
            while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_digit() {
                self.pos += 1;
            }
            if self.pos == frac_start {
                return Err(DecodeError::new("malformed"));
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            is_float = true;
            self.pos += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            let exp_start = self.pos;
            while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_digit() {
                self.pos += 1;
            }
            if self.pos == exp_start {
                return Err(DecodeError::new("malformed"));
            }
        }
        let raw = std::str::from_utf8(&self.bytes[start..self.pos])
            .map_err(|_| DecodeError::new("malformed"))?;
        if is_float {
            let f: f64 = raw.parse().map_err(|_| DecodeError::new("malformed"))?;
            Ok(JVal::Float(f))
        } else {
            Ok(match raw.parse() {
                Ok(value) => JVal::Int(value),
                Err(_) => JVal::WideInt(raw.to_string()),
            })
        }
    }

    fn parse_arr(&mut self) -> Result<JVal, DecodeError> {
        self.pos += 1; // '['
        self.skip_ws();
        let mut items = Vec::new();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(JVal::Arr(items));
        }
        loop {
            items.push(self.parse_val()?);
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b']') => {
                    self.pos += 1;
                    return Ok(JVal::Arr(items));
                }
                _ => return Err(DecodeError::new("malformed")),
            }
        }
    }

    fn parse_obj(&mut self) -> Result<JVal, DecodeError> {
        self.pos += 1; // '{'
        self.skip_ws();
        let mut map = BTreeMap::new();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(JVal::Obj(map));
        }
        loop {
            self.skip_ws();
            let key = self.parse_str()?;
            if map.contains_key(&key) {
                return Err(DecodeError::new("duplicate-id"));
            }
            self.skip_ws();
            if self.peek() != Some(b':') {
                return Err(DecodeError::new("malformed"));
            }
            self.pos += 1;
            let val = self.parse_val()?;
            map.insert(key, val);
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(JVal::Obj(map));
                }
                _ => return Err(DecodeError::new("malformed")),
            }
        }
    }
}

fn check_parse_depth(raw: &[u8]) -> Result<(), DecodeError> {
    let mut depth = 0usize;
    let mut in_string = false;
    let mut escaped = false;
    for &byte in raw {
        if in_string {
            if escaped {
                escaped = false;
            } else if byte == b'\\' {
                escaped = true;
            } else if byte == b'"' {
                in_string = false;
            }
        } else {
            match byte {
                b']' | b'}' => depth = depth.saturating_sub(1),
                b' ' | b'\t' | b'\r' | b'\n' | b',' | b':' => (),
                _ => {
                    if depth > MAX_DECODED_DEPTH {
                        return Err(DecodeError::new("oversized"));
                    }
                    match byte {
                        b'[' | b'{' => depth += 1,
                        b'"' => in_string = true,
                        _ => (),
                    }
                }
            }
        }
    }
    Ok(())
}

fn parse_versioned_frame(raw: &[u8]) -> Result<BTreeMap<String, JVal>, DecodeError> {
    if raw.strip_suffix(b"\n").unwrap_or(raw).len() > MAX_FRAME_BYTES {
        return Err(DecodeError::new("oversized"));
    }
    if raw.starts_with(&[0xEF, 0xBB, 0xBF]) || raw.contains(&0) {
        return Err(DecodeError::new("malformed"));
    }
    let text = std::str::from_utf8(raw).map_err(|_| DecodeError::new("malformed"))?;
    if text.trim().is_empty() {
        return Err(DecodeError::new("malformed"));
    }
    check_parse_depth(raw)?;
    let root = Parser::new(text).parse_root()?;
    let decoded_size = root.decoded_size();
    let JVal::Obj(obj) = root else {
        return Err(DecodeError::new("malformed"));
    };
    if decoded_size > MAX_DECODED_BYTES {
        return Err(DecodeError::new("oversized"));
    }
    if !matches!(obj.get("version"), Some(JVal::Int(1))) {
        return Err(DecodeError::new("unknown-version"));
    }
    Ok(obj)
}

fn is_uuid(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() != 36 {
        return false;
    }
    for (i, &ch) in b.iter().enumerate() {
        if matches!(i, 8 | 13 | 18 | 23) {
            if ch != b'-' {
                return false;
            }
        } else if !matches!(ch, b'0'..=b'9' | b'a'..=b'f') {
            return false;
        }
    }
    true
}

fn is_cap_syntax(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'.' | b'-'))
}

fn classify_age(age_ms: i64) -> &'static str {
    if age_ms <= STALE_AFTER_MS {
        "fresh"
    } else if age_ms <= EXPIRY_AFTER_MS {
        "stale"
    } else {
        "expired"
    }
}

fn is_command_key(k: &str) -> bool {
    matches!(k, "cmd" | "command" | "op")
}

fn capability_status(cap: &str) -> Option<&'static str> {
    match cap {
        "ops-mon.sample" | "resource-cop.pressure" | "sleepi.aggregate" | "ops-man.inspect" => {
            Some("supported")
        }
        "ops-mon.process"
        | "ops-mon.network"
        | "ops-mon.io"
        | "resource-cop.journal"
        | "resource-cop.admission"
        | "resource-cop.governor"
        | "resource-cop.capacity"
        | "sleepi.wait"
        | "sleepi.action"
        | "ops-man.command"
        | "command" => Some("unsupported"),
        _ => None,
    }
}

fn decode_summary_inner(raw: &[u8], bands: bool) -> Result<(JVal, JVal), DecodeError> {
    let obj = parse_versioned_frame(raw)?;

    for k in obj.keys() {
        if is_command_key(k) {
            return Err(DecodeError::new("command"));
        }
        if !matches!(
            k.as_str(),
            "version" | "peer" | "session" | "seq" | "providers"
        ) {
            return Err(DecodeError::new("private-field"));
        }
    }

    let peer = match obj.get("peer") {
        Some(JVal::Str(s)) if is_uuid(s) => s.clone(),
        _ => return Err(DecodeError::new("malformed")),
    };
    let session = match obj.get("session") {
        Some(JVal::Str(s)) if is_uuid(s) => s.clone(),
        _ => return Err(DecodeError::new("malformed")),
    };
    let seq = match obj.get("seq") {
        Some(JVal::Int(i)) => {
            if *i < 0 || *i > MAX_SEQ {
                return Err(DecodeError::new("unbounded"));
            }
            *i
        }
        Some(JVal::WideInt(_)) => return Err(DecodeError::new("unbounded")),
        _ => return Err(DecodeError::new("malformed")),
    };
    let providers = match obj.get("providers") {
        Some(JVal::Obj(p)) => p,
        _ => return Err(DecodeError::new("malformed")),
    };

    let mut freshness_map = BTreeMap::new();
    let mut values_map = BTreeMap::new();

    for (pname, pval) in providers {
        if is_command_key(pname) {
            return Err(DecodeError::new("command"));
        }
        if !matches!(pname.as_str(), "ops-mon" | "resource-cop" | "sleepi") {
            return Err(DecodeError::new("private-field"));
        }
        let pdata = match pval {
            JVal::Obj(m) => m,
            _ => return Err(DecodeError::new("malformed")),
        };
        for pk in pdata.keys() {
            if is_command_key(pk) {
                return Err(DecodeError::new("command"));
            }
            let allowed = match pname.as_str() {
                "ops-mon" => matches!(
                    pk.as_str(),
                    "age_ms" | "cpu_percent" | "memory_available_bytes"
                ),
                "resource-cop" => matches!(pk.as_str(), "age_ms" | "pressure"),
                _ => matches!(pk.as_str(), "age_ms" | "awake" | "asleep"),
            };
            if !allowed {
                return Err(DecodeError::new("private-field"));
            }
        }

        let age_ms = match pdata.get("age_ms") {
            None => return Err(DecodeError::new("malformed")),
            Some(JVal::Int(a)) => {
                if *a < 0 {
                    return Err(DecodeError::new("bad-unit"));
                }
                if *a > MAX_AGE_MS {
                    return Err(DecodeError::new("unbounded"));
                }
                *a
            }
            Some(JVal::WideInt(a)) if !a.starts_with('-') => {
                return Err(DecodeError::new("unbounded"));
            }
            Some(_) => return Err(DecodeError::new("bad-unit")),
        };

        if pname == "ops-mon" {
            if let Some(cpu) = pdata.get("cpu_percent") {
                match cpu {
                    JVal::Int(i) if (0..=100).contains(i) => {}
                    JVal::Float(f) if f.is_finite() && (0.0..=100.0).contains(f) => {}
                    _ => return Err(DecodeError::new("bad-unit")),
                }
            }
            if let Some(mem) = pdata.get("memory_available_bytes") {
                match mem {
                    JVal::WideInt(m) if !m.starts_with('-') => {
                        return Err(DecodeError::new("unbounded"));
                    }
                    JVal::Int(m) if *m >= 0 => {
                        if *m > MAX_SEQ {
                            return Err(DecodeError::new("unbounded"));
                        }
                    }
                    _ => return Err(DecodeError::new("bad-unit")),
                }
            }
        } else if pname == "resource-cop" {
            if let Some(pr) = pdata.get("pressure") {
                match pr {
                    JVal::Str(s)
                        if s == "normal"
                            || (bands
                                && matches!(s.as_str(), "elevated" | "high" | "critical")) => {}
                    _ => return Err(DecodeError::new("bad-unit")),
                }
            }
        } else {
            for cnt_key in ["awake", "asleep"] {
                if let Some(cnt) = pdata.get(cnt_key) {
                    match cnt {
                        JVal::WideInt(c) if !c.starts_with('-') => {
                            return Err(DecodeError::new("unbounded"));
                        }
                        JVal::Int(c) if *c >= 0 => {
                            if *c > MAX_SLEEPI_COUNT {
                                return Err(DecodeError::new("unbounded"));
                            }
                        }
                        _ => return Err(DecodeError::new("bad-unit")),
                    }
                }
            }
        }

        let fr = classify_age(age_ms);
        freshness_map.insert(pname.clone(), JVal::Str(fr.to_string()));
        let mut prov_vals = BTreeMap::new();
        if fr != "expired" {
            for (k, v) in pdata {
                if k != "age_ms" {
                    prov_vals.insert(k.clone(), v.clone());
                }
            }
        }
        values_map.insert(pname.clone(), JVal::Obj(prov_vals));
    }

    let mut norm = BTreeMap::new();
    norm.insert("decision".to_string(), JVal::Str("accept".to_string()));
    norm.insert("reason".to_string(), JVal::Null);
    norm.insert("freshness".to_string(), JVal::Obj(freshness_map.clone()));
    norm.insert("values".to_string(), JVal::Obj(values_map.clone()));

    let mut meta = BTreeMap::new();
    meta.insert("peer".to_string(), JVal::Str(peer));
    meta.insert("session".to_string(), JVal::Str(session));
    meta.insert("seq".to_string(), JVal::Int(seq));
    meta.insert("freshness".to_string(), JVal::Obj(freshness_map));
    meta.insert("values".to_string(), JVal::Obj(values_map));

    Ok((JVal::Obj(norm), JVal::Obj(meta)))
}

pub fn valid_pressure_v2_summary(raw: &[u8]) -> bool {
    decode_summary_inner(raw, true).is_ok()
}

pub fn decode_summary(raw: &[u8]) -> Result<String, DecodeError> {
    let (norm, _) = decode_summary_inner(raw, false)?;
    Ok(format!("{}\n", norm.to_canonical_json()))
}

pub fn decode_subscription(raw: &[u8]) -> Result<String, DecodeError> {
    let obj = parse_versioned_frame(raw)?;

    let op_out = match obj.get("op") {
        Some(JVal::Str(s)) => match s.as_str() {
            "command" | "shell" | "forward" | "wake" | "stop" | "cancel" | "rpc" => {
                return Err(DecodeError::new("command"));
            }
            "subscribe" => "subscribed",
            "unsubscribe" => "unsubscribed",
            "status" => "status",
            _ => return Err(DecodeError::new("malformed")),
        },
        _ => return Err(DecodeError::new("malformed")),
    };

    for k in obj.keys() {
        if !matches!(k.as_str(), "version" | "op" | "client" | "capabilities") {
            return Err(DecodeError::new("malformed"));
        }
    }

    let client = match obj.get("client") {
        Some(JVal::Str(s)) if is_uuid(s) => s.clone(),
        _ => return Err(DecodeError::new("malformed")),
    };

    let caps = match obj.get("capabilities") {
        Some(JVal::Arr(arr)) if !arr.is_empty() => arr,
        _ => return Err(DecodeError::new("malformed")),
    };
    if caps.len() > MAX_CAPABILITIES {
        return Err(DecodeError::new("unbounded"));
    }

    let mut seen = BTreeSet::new();
    let mut results = BTreeMap::new();
    for item in caps {
        let cap = match item {
            JVal::Str(s) => s,
            _ => return Err(DecodeError::new("malformed")),
        };
        if cap.len() > MAX_CAP_LENGTH {
            return Err(DecodeError::new("unbounded"));
        }
        if !is_cap_syntax(cap) {
            return Err(DecodeError::new("malformed"));
        }
        if !seen.insert(cap.as_str()) {
            return Err(DecodeError::new("duplicate-id"));
        }
        let status = capability_status(cap).ok_or_else(|| DecodeError::new("malformed"))?;
        results.insert(cap.clone(), JVal::Str(status.to_string()));
    }

    let mut out = BTreeMap::new();
    out.insert("decision".to_string(), JVal::Str("accept".to_string()));
    out.insert("reason".to_string(), JVal::Null);
    out.insert("op".to_string(), JVal::Str(op_out.to_string()));
    out.insert("client".to_string(), JVal::Str(client));
    out.insert("results".to_string(), JVal::Obj(results));
    Ok(format!("{}\n", JVal::Obj(out).to_canonical_json()))
}

pub fn decode_stream(raw: &[u8]) -> Result<String, DecodeError> {
    if raw.starts_with(&[0xEF, 0xBB, 0xBF]) || raw.contains(&0) {
        return Err(DecodeError::new("malformed"));
    }
    let mut lines: Vec<&[u8]> = raw.split(|&b| b == b'\n').collect();
    if matches!(lines.last(), Some(last) if last.is_empty()) {
        lines.pop();
    }
    if lines.is_empty() {
        return Err(DecodeError::new("malformed"));
    }

    let mut state: BTreeMap<String, (String, i64, &[u8])> = BTreeMap::new();
    let mut retired: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut delivered: Vec<JVal> = Vec::new();
    let mut discarded: i64 = 0;

    for line in lines {
        if line.iter().all(|b| b.is_ascii_whitespace()) {
            return Err(DecodeError::new("malformed"));
        }
        let (_, meta) = decode_summary_inner(line, false)?;
        let (peer, session, seq) = match &meta {
            JVal::Obj(m) => {
                let p = match m.get("peer") {
                    Some(JVal::Str(s)) => s.clone(),
                    _ => unreachable!(),
                };
                let s = match m.get("session") {
                    Some(JVal::Str(s)) => s.clone(),
                    _ => unreachable!(),
                };
                let q = match m.get("seq") {
                    Some(JVal::Int(i)) => *i,
                    _ => unreachable!(),
                };
                (p, s, q)
            }
            _ => unreachable!(),
        };

        if retired
            .get(&peer)
            .is_some_and(|sessions| sessions.contains(&session))
        {
            discarded += 1;
        } else if let Some((prev_sess, prev_seq, prev_payload)) = state.get(&peer) {
            if session != *prev_sess || seq > *prev_seq {
                if session != *prev_sess {
                    retired
                        .entry(peer.clone())
                        .or_default()
                        .insert(prev_sess.clone());
                }
                state.insert(peer, (session, seq, line));
                delivered.push(meta);
            } else if seq == *prev_seq {
                if line == *prev_payload {
                    discarded += 1;
                } else {
                    return Err(DecodeError::new("duplicate-id"));
                }
            } else {
                discarded += 1;
            }
        } else {
            state.insert(peer, (session, seq, line));
            delivered.push(meta);
        }
    }

    let mut out = BTreeMap::new();
    out.insert("decision".to_string(), JVal::Str("accept".to_string()));
    out.insert("reason".to_string(), JVal::Null);
    out.insert("delivered".to_string(), JVal::Arr(delivered));
    out.insert("discarded".to_string(), JVal::Int(discarded));
    Ok(format!("{}\n", JVal::Obj(out).to_canonical_json()))
}
