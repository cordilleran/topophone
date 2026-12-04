//! Reading a CSV or TSV table without guessing. A cell is a number, empty, or text,
//! and every cell keeps where it came from (row, line, column). What the file cannot say is asked,
//! not guessed: the decimal mark when a comma could be one, and the order of a slashed date when
//! day and month could both be first. A bad file is refused with the row, line and column.
//!
//! Pure: text in, a table and its profile out. The page and the data utility share it.
use crate::Error;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// One cell as read.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Cell {
    Empty,
    Number(f64),
    Text(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Decimal {
    Point,
    Comma,
}

/// What the person has said, or nothing yet.
#[derive(Debug, Clone, Default)]
pub struct Options {
    pub delimiter: Option<char>,
    pub decimal: Option<Decimal>,
    /// Columns read as text whatever they hold (a place column of station numbers: 01646500
    /// keeps its zeros).
    pub text_columns: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Table {
    pub delimiter: char,
    pub decimal: Option<Decimal>,
    pub header: Vec<String>,
    pub rows: Vec<Vec<Cell>>,
    /// The line each row starts on (1-based, the header is on line `header_line`).
    pub lines: Vec<usize>,
    pub header_line: usize,
    /// Cells read as numbers that had spaces around them, by column.
    pub spaced: Vec<usize>,
    /// Plain sentences: what was done that the person should know.
    pub notes: Vec<String>,
    /// What the file cannot say. Until answered, the cells concerned stay text.
    pub questions: Vec<String>,
}

const MAX_PROBLEMS: usize = 5;

/// Bytes to text. UTF-8 (with or without a byte-order mark) and UTF-16 with a mark are read as
/// such; anything else is refused, since a wrong guess changes letters silently.
pub fn decode(bytes: &[u8]) -> Result<(String, Vec<String>), Error> {
    let mut notes = Vec::new();
    if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        notes.push("The file starts with a UTF-8 byte-order mark; it was dropped.".into());
        return std::str::from_utf8(rest)
            .map(|s| (s.to_string(), notes))
            .map_err(|e| bad_utf8(rest, e));
    }
    for (mark, le) in [([0xFF, 0xFE], true), ([0xFE, 0xFF], false)] {
        if let Some(rest) = bytes.strip_prefix(&mark) {
            if rest.len() % 2 != 0 {
                return Err(Error::invalid(
                    "",
                    "The file says it is UTF-16 but has an odd number of bytes.",
                ));
            }
            let units: Vec<u16> = rest
                .chunks(2)
                .map(|c| {
                    if le {
                        u16::from_le_bytes([c[0], c[1]])
                    } else {
                        u16::from_be_bytes([c[0], c[1]])
                    }
                })
                .collect();
            notes.push(format!(
                "The file is UTF-16 ({}); it was read as such.",
                if le { "little-endian" } else { "big-endian" }
            ));
            return String::from_utf16(&units).map(|s| (s, notes)).map_err(|_| {
                Error::invalid(
                    "",
                    "The file says it is UTF-16 but holds a broken character.",
                )
            });
        }
    }
    std::str::from_utf8(bytes)
        .map(|s| (s.to_string(), notes))
        .map_err(|e| bad_utf8(bytes, e))
}

fn bad_utf8(b: &[u8], e: std::str::Utf8Error) -> Error {
    let at = e.valid_up_to();
    let line = 1 + b[..at].iter().filter(|&&c| c == b'\n').count();
    Error::invalid(
        format!("line {line}"),
        format!(
            "The file is not UTF-8: byte {} on line {line} is not a character. Save it as UTF-8 (CSV UTF-8 in a spreadsheet) and open it again.",
            at + 1
        ),
    )
}

/// Splits text into records of raw fields, with the line each record starts on. Quotes follow
/// RFC 4180: a quoted field may hold the delimiter, a line break, or a doubled quote.
/// A raw field and whether it was quoted.
type Field = (String, bool);
/// A record and the line it starts on.
type Record = (usize, Vec<Field>);

fn records(text: &str, delim: char) -> Result<Vec<Record>, Error> {
    let mut out = Vec::new();
    let mut line = 1usize;
    let mut chars = text.chars().peekable();
    let mut rec: Vec<Field> = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut start = 1usize;
    let mut at_field_start = true;
    let mut any = false;
    while let Some(c) = chars.next() {
        any = true;
        if at_field_start && c == '"' {
            quoted = true;
            at_field_start = false;
            let open_line = line;
            loop {
                match chars.next() {
                    None => {
                        return Err(Error::invalid(
                            format!("line {open_line}"),
                            format!("A quote opened on line {open_line} is never closed."),
                        ));
                    }
                    Some('"') if chars.peek() == Some(&'"') => {
                        chars.next();
                        field.push('"');
                    }
                    Some('"') => break,
                    Some('\r') => {
                        if chars.peek() == Some(&'\n') {
                            chars.next();
                        }
                        line += 1;
                        field.push('\n');
                    }
                    Some(ch) => {
                        if ch == '\n' {
                            line += 1;
                        }
                        field.push(ch);
                    }
                }
            }
            // After a closing quote: the delimiter, a line end, or the end.
            match chars.peek() {
                None | Some('\n') | Some('\r') => {}
                Some(&d) if d == delim => {}
                Some(&other) => {
                    return Err(Error::invalid(
                        format!("line {line}"),
                        format!(
                            "On line {line}, {other:?} follows a closing quote; a quoted cell must end at the delimiter."
                        ),
                    ));
                }
            }
            continue;
        }
        if c == delim {
            rec.push((std::mem::take(&mut field), quoted));
            quoted = false;
            at_field_start = true;
            continue;
        }
        if c == '\n' || c == '\r' {
            if c == '\r' && chars.peek() == Some(&'\n') {
                chars.next();
            }
            rec.push((std::mem::take(&mut field), quoted));
            out.push((start, std::mem::take(&mut rec)));
            quoted = false;
            at_field_start = true;
            line += 1;
            start = line;
            any = false;
            continue;
        }
        at_field_start = false;
        field.push(c);
    }
    if any {
        rec.push((field, quoted));
        out.push((start, rec));
    }
    Ok(out)
}

/// Comma, tab or semicolon: the one that splits the header into more than one name and the most
/// of the first lines into as many cells as the header. A ragged row is then named by `read`.
fn sniff_delimiter(text: &str) -> Result<char, Error> {
    let mut best: Option<(usize, usize, char)> = None;
    let mut failed = None;
    for d in ['\t', ';', ','] {
        let recs = match records(text, d) {
            Ok(r) => r,
            Err(e) => {
                failed.get_or_insert(e);
                continue;
            }
        };
        let mut rows = recs.iter().filter(|(_, r)| !blank(r)).take(50);
        let Some((_, head)) = rows.next() else {
            continue;
        };
        let w = head.len();
        if w < 2 {
            continue;
        }
        let score = rows.filter(|(_, r)| r.len() == w).count();
        if best.is_none_or(|(s, bw, _)| (score, w) > (s, bw)) {
            best = Some((score, w, d));
        }
    }
    match (best, failed) {
        (Some((_, _, d)), _) => Ok(d),
        (None, Some(e)) => Err(e),
        (None, None) => Err(Error::invalid(
            "",
            "No delimiter splits the header into names: not comma, tab or semicolon. Say which it is.",
        )),
    }
}

fn blank(r: &[Field]) -> bool {
    r.iter().all(|(f, q)| f.is_empty() && !q)
}

/// A plain number: sign, digits, one decimal mark, an exponent. No thousands separators, no
/// spaces inside, no words (`NaN`, `inf`).
pub fn parse_number(s: &str, dec: Decimal) -> Option<f64> {
    let b = s.as_bytes();
    let mark = if dec == Decimal::Point { b'.' } else { b',' };
    let mut i = 0;
    if i < b.len() && (b[i] == b'-' || b[i] == b'+') {
        i += 1;
    }
    let (mut digits, mut seen_mark) = (0, false);
    while i < b.len() {
        match b[i] {
            b'0'..=b'9' => digits += 1,
            c if c == mark && !seen_mark => seen_mark = true,
            _ => break,
        }
        i += 1;
    }
    if digits == 0 {
        return None;
    }
    if i < b.len() && (b[i] == b'e' || b[i] == b'E') {
        i += 1;
        if i < b.len() && (b[i] == b'-' || b[i] == b'+') {
            i += 1;
        }
        let e0 = i;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
        if i == e0 {
            return None;
        }
    }
    if i != b.len() {
        return None;
    }
    let norm = if dec == Decimal::Comma {
        s.replace(',', ".")
    } else {
        s.to_string()
    };
    norm.parse::<f64>().ok().filter(|v| v.is_finite())
}

/// A number with commas between whole groups of three (1,500 or -12,345.6), as 1500.
pub fn parse_grouped(s: &str) -> Option<f64> {
    let body = s.strip_prefix(['-', '+']).unwrap_or(s);
    let (int, frac) = body.split_once('.').unwrap_or((body, ""));
    let mut groups = int.split(',');
    let first = groups.next()?;
    let ok = !first.is_empty()
        && first.len() <= 3
        && first.bytes().all(|c| c.is_ascii_digit())
        && int.contains(',')
        && groups.all(|g| g.len() == 3 && g.bytes().all(|c| c.is_ascii_digit()))
        && frac.bytes().all(|c| c.is_ascii_digit())
        && !(body.contains('.') && frac.is_empty());
    if !ok {
        return None;
    }
    s.replace(',', "")
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
}

/// Is `s` a number written with a decimal comma (and no point)?
fn comma_number(s: &str) -> Option<usize> {
    let t = s.trim();
    let (a, b) = t.split_once(',')?;
    let a = a.strip_prefix(['-', '+']).unwrap_or(a);
    (!a.is_empty()
        && a.bytes().all(|c| c.is_ascii_digit())
        && !b.is_empty()
        && b.bytes().all(|c| c.is_ascii_digit()))
    .then_some(b.len())
}

/// Reads a table. The first non-blank line is the header.
pub fn read(text: &str, opts: &Options) -> Result<Table, Error> {
    // Comment lines at the top (`#`, as in USGS and logger exports): blanked, so line numbers
    // still match the file, and said.
    let comments = text
        .lines()
        .take_while(|l| l.trim_start().starts_with('#') || l.trim().is_empty())
        .enumerate()
        .filter(|(_, l)| l.trim_start().starts_with('#'))
        .map(|(k, _)| k + 1)
        .collect::<Vec<usize>>();
    let owned;
    let text = if comments.is_empty() {
        text
    } else {
        let n = *comments.last().unwrap_or(&0);
        owned = text
            .split_inclusive('\n')
            .enumerate()
            .map(|(k, l)| {
                if k < n && l.trim_start().starts_with('#') {
                    if l.ends_with("\r\n") {
                        "\r\n"
                    } else if l.ends_with('\n') {
                        "\n"
                    } else {
                        ""
                    }
                } else {
                    l
                }
            })
            .collect::<String>();
        owned.as_str()
    };
    let delim = match opts.delimiter {
        Some(d) => d,
        None => sniff_delimiter(text)?,
    };
    let recs = records(text, delim)?;
    let mut notes = Vec::new();
    if !comments.is_empty() {
        notes.push(format!(
            "{} comment line{} at the top (starting with #) {} skipped.",
            comments.len(),
            if comments.len() == 1 { "" } else { "s" },
            if comments.len() == 1 { "was" } else { "were" }
        ));
    }
    let mut blanks = Vec::new();
    let mut it = recs.into_iter().filter(|(line, r)| {
        if comments.contains(line) {
            false
        } else if blank(r) {
            blanks.push(*line);
            false
        } else {
            true
        }
    });
    let Some((header_line, head)) = it.next() else {
        return Err(Error::invalid("", "The file has no lines."));
    };
    let mut header: Vec<String> = head
        .into_iter()
        .map(|(f, _)| f.trim().to_string())
        .collect();
    let mut body: Vec<Record> = it.collect();
    // A format row under the header (USGS RDB: `5s 15s 20d 14n`, a width and a type per column):
    // every cell a number and one of s, d or n. Not data: skipped, and said.
    if let Some((line, r)) = body.first()
        && r.len() == header.len()
        && r.iter().all(|(f, _)| {
            let f = f.trim();
            // By character: a cell ending in an accented letter must not be cut inside it.
            let mut c = f.chars();
            let last = c.next_back();
            let rest = c.as_str();
            !rest.is_empty()
                && rest.bytes().all(|b| b.is_ascii_digit())
                && matches!(last, Some('s' | 'd' | 'n'))
        })
    {
        let shown: Vec<&str> = r.iter().take(4).map(|(f, _)| f.trim()).collect();
        notes.push(format!(
            "Line {line} gives each column's width and type ({}...), as USGS files do; it is not data and was skipped.",
            shown.join(" ")
        ));
        body.remove(0);
    }
    // A delimiter at the end of every line makes an empty last column: drop it, and say so.
    if header.last().is_some_and(String::is_empty)
        && body
            .iter()
            .all(|(_, r)| r.len() == header.len() && r.last().is_some_and(|(f, _)| f.is_empty()))
    {
        header.pop();
        for (_, r) in &mut body {
            r.pop();
        }
        notes.push("Every line ends with a delimiter; the empty last column was dropped.".into());
    }
    let width = header.len();
    let mut problems = Vec::new();
    for (k, (line, r)) in body.iter().enumerate() {
        let n = r.len();
        if n != width && problems.len() < MAX_PROBLEMS {
            problems.push(format!(
                "row {} (line {line}) has {n} cells; the header has {width}",
                k + 1
            ));
        }
    }
    if !problems.is_empty() {
        let more = body.iter().filter(|(_, r)| r.len() != width).count();
        return Err(Error::invalid(
            "rows",
            format!(
                "{}{}. A missing or extra cell shifts every value after it, so nothing was read.",
                problems.join("; "),
                if more > problems.len() {
                    format!("; {} rows in all", more)
                } else {
                    String::new()
                }
            ),
        ));
    }
    // Header names: empty ones are named by position, repeats get a number. Both are noted.
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    for (j, h) in header.iter_mut().enumerate() {
        if h.is_empty() {
            *h = format!("column {}", j + 1);
            notes.push(format!("Column {} has no name; it is called {h:?}.", j + 1));
        }
        let c = seen.entry(h.clone()).or_insert(0);
        *c += 1;
        if *c > 1 {
            let new = format!("{h} ({c})");
            notes.push(format!(
                "Column {} repeats the name {h:?}; it is called {new:?}.",
                j + 1
            ));
            *h = new;
        }
    }
    if !blanks.is_empty() {
        let shown: Vec<String> = blanks.iter().take(5).map(usize::to_string).collect();
        notes.push(format!(
            "{} blank line{} skipped (line {}{}).",
            blanks.len(),
            if blanks.len() == 1 { " was" } else { "s were" },
            shown.join(", "),
            if blanks.len() > 5 { ", ..." } else { "" }
        ));
    }
    // The decimal mark: said, or known from the file, or asked.
    let mut comma_cells = 0usize;
    let mut comma_not_three = false;
    let mut point_cells = 0usize;
    for (_, r) in &body {
        for (f, _) in r {
            if let Some(d) = comma_number(f) {
                comma_cells += 1;
                comma_not_three |= d != 3;
            } else if parse_number(f.trim(), Decimal::Point).is_some_and(|_| f.contains('.')) {
                point_cells += 1;
            }
        }
    }
    let mut questions = Vec::new();
    let decimal = match opts.decimal {
        Some(d) => Some(d),
        None if comma_cells == 0 => Some(Decimal::Point),
        None if comma_not_three && point_cells == 0 => {
            notes.push(format!("{comma_cells} numbers are written with a decimal comma (as 2,5); they were read so."));
            Some(Decimal::Comma)
        }
        None => {
            questions.push(format!(
                "{comma_cells} cells are numbers with a comma (as {:?}). Is the comma a decimal mark, or does it separate thousands? Until you say, they are read as text.",
                body.iter().flat_map(|(_, r)| r).find(|(f, _)| comma_number(f).is_some()).map(|(f, _)| f.as_str()).unwrap_or("")
            ));
            None
        }
    };
    let thousands = opts.decimal == Some(Decimal::Point) && comma_cells > 0;
    if thousands {
        notes.push(format!("{comma_cells} numbers have a comma between thousands (as 1,500), as you said; they were read so."));
    }
    let as_text: Vec<bool> = header
        .iter()
        .map(|h| opts.text_columns.contains(h))
        .collect();
    let mut spaced = vec![0usize; width];
    let mut rows = Vec::with_capacity(body.len());
    let mut lines = Vec::with_capacity(body.len());
    for (line, r) in body {
        let mut row = Vec::with_capacity(width);
        for (j, (f, quoted)) in r.into_iter().enumerate() {
            if f.is_empty() && !quoted {
                row.push(Cell::Empty);
                continue;
            }
            let t = f.trim();
            if as_text[j] {
                row.push(if t.is_empty() {
                    Cell::Empty
                } else {
                    Cell::Text(t.to_string())
                });
                continue;
            }
            // With the mark not yet known, a number with neither comma nor point is still certain.
            let num = match decimal {
                // "The comma separates thousands" (the person's answer): 1,500 is 1500, only
                // in whole groups of three.
                Some(Decimal::Point) if thousands => {
                    parse_number(t, Decimal::Point).or_else(|| parse_grouped(t))
                }
                Some(d) => parse_number(t, d),
                None if !t.contains([',', '.']) => parse_number(t, Decimal::Point),
                None => None,
            };
            match num {
                Some(v) => {
                    if t.len() != f.len() {
                        spaced[j] += 1;
                    }
                    row.push(Cell::Number(if v == 0.0 { 0.0 } else { v }));
                }
                None if f.trim().is_empty() => row.push(Cell::Empty),
                None => row.push(Cell::Text(f)),
            }
        }
        rows.push(row);
        lines.push(line);
    }
    for (j, &n) in spaced.iter().enumerate() {
        if n > 0 {
            notes.push(format!(
                "{n} numbers in {:?} had spaces around them; the spaces were dropped.",
                header[j]
            ));
        }
    }
    Ok(Table {
        delimiter: delim,
        decimal,
        header,
        rows,
        lines,
        header_line,
        spaced,
        notes,
        questions,
    })
}

impl Table {
    /// Where a cell is, in the words the person sees: row, line and column.
    pub fn place(&self, row: usize, col: usize) -> String {
        format!(
            "row {} (line {}), column {:?}",
            row + 1,
            self.lines.get(row).copied().unwrap_or(0),
            self.header.get(col).map(String::as_str).unwrap_or("?")
        )
    }
}

/// A time stamp as written; the profile says which forms a column fits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Stamp {
    pub year: i32,
    pub month: u8,
    pub day: u8,
    /// Seconds after midnight, if a time was written.
    pub seconds: Option<u32>,
    /// Minutes east of UTC, if a zone was written (`Z` is 0).
    pub offset: Option<i32>,
}

/// The forms a date column can take. Slashed and dashed day-first and month-first forms are
/// told apart only when some cell settles it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, PartialOrd, Ord)]
#[serde(rename_all = "kebab-case")]
pub enum DateForm {
    /// 2026-12-02, 2026/12/02, with an optional time and zone.
    YearFirst,
    /// 02/12/2026 or 02-12-2026.
    DayFirst,
    /// 12/02/2026 or 12-02-2026.
    MonthFirst,
    /// 2026-12: a month.
    YearMonth,
    /// 2026: a year.
    Year,
}

fn days_in(y: i32, m: u8) -> u8 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 => 29,
        2 => 28,
        _ => 0,
    }
}

fn num(s: &str, len: std::ops::RangeInclusive<usize>) -> Option<u32> {
    (len.contains(&s.len()) && s.bytes().all(|c| c.is_ascii_digit()))
        .then(|| s.parse().ok())
        .flatten()
}

fn time_and_zone(s: &str) -> Option<(u32, Option<i32>)> {
    let (t, off) = if let Some(t) = s.strip_suffix('Z') {
        (t, Some(0))
    } else if let Some(k) = s.rfind(['+', '-']).filter(|&k| k >= 5) {
        let z = &s[k + 1..];
        let (h, m) = z
            .split_once(':')
            .unwrap_or((z.get(..2)?, z.get(2..).unwrap_or("00")));
        let mins = num(h, 2..=2)? as i32 * 60 + num(m, 2..=2)? as i32;
        (&s[..k], Some(if &s[k..=k] == "-" { -mins } else { mins }))
    } else {
        (s, None)
    };
    let p: Vec<&str> = t.split(':').collect();
    let (h, m, sec) = match p.as_slice() {
        [h, m] => (num(h, 1..=2)?, num(m, 2..=2)?, 0),
        [h, m, s] => {
            let (whole, _frac) = s.split_once('.').unwrap_or((s, ""));
            (num(h, 1..=2)?, num(m, 2..=2)?, num(whole, 2..=2)?)
        }
        _ => return None,
    };
    (h < 24 && m < 60 && sec < 60).then_some((h * 3600 + m * 60 + sec, off))
}

/// Reads `s` as a stamp in one form; None if it does not fit that form.
pub fn parse_stamp(s: &str, form: DateForm) -> Option<Stamp> {
    let s = s.trim();
    let (date, rest) = match s.split_once(['T', ' ']) {
        Some((d, r)) => (d, Some(r.trim())),
        None => (s, None),
    };
    let time = match rest {
        None => None,
        Some(r) => Some(time_and_zone(r)?),
    };
    let (y, m, d) = match form {
        DateForm::Year | DateForm::YearMonth if time.is_some() => return None,
        DateForm::Year => (num(date, 4..=4)? as i32, 1, 1),
        DateForm::YearMonth => {
            let (a, b) = date.split_once('-')?;
            (num(a, 4..=4)? as i32, num(b, 2..=2)? as u8, 1)
        }
        DateForm::YearFirst => {
            let sep = if date.contains('-') { '-' } else { '/' };
            let p: Vec<&str> = date.split(sep).collect();
            let [a, b, c] = p.as_slice() else { return None };
            (
                num(a, 4..=4)? as i32,
                num(b, 1..=2)? as u8,
                num(c, 1..=2)? as u8,
            )
        }
        DateForm::DayFirst | DateForm::MonthFirst => {
            let sep = if date.contains('/') {
                '/'
            } else if date.contains('.') {
                '.'
            } else {
                '-'
            };
            let p: Vec<&str> = date.split(sep).collect();
            let [a, b, c] = p.as_slice() else { return None };
            let (a, b, y) = (
                num(a, 1..=2)? as u8,
                num(b, 1..=2)? as u8,
                num(c, 4..=4)? as i32,
            );
            if form == DateForm::DayFirst {
                (y, b, a)
            } else {
                (y, a, b)
            }
        }
    };
    if !(1..=12).contains(&m) || d == 0 || d > days_in(y, m) {
        return None;
    }
    Some(Stamp {
        year: y,
        month: m,
        day: d,
        seconds: time.map(|t| t.0),
        offset: time.and_then(|t| t.1),
    })
}

/// What a column holds, for the import pane and `sgu table`.
#[derive(Debug, Clone, Serialize)]
pub struct ColumnProfile {
    pub name: String,
    pub numbers: usize,
    pub empty: usize,
    pub texts: usize,
    /// The commonest texts with their counts (at most 10), so "Ice 428, T 12" can be asked about.
    pub common_texts: Vec<(String, usize)>,
    /// The date forms every non-empty cell fits. Day-first and month-first both: asked.
    pub date_forms: Vec<DateForm>,
    /// Some stamps carry a time; some carry a zone.
    pub has_time: bool,
    pub has_zone: bool,
    pub lowest: Option<f64>,
    pub highest: Option<f64>,
    /// Repeated far-off values that may be missing-value codes (asked, never applied).
    pub codes: Vec<f64>,
    /// How many different cells (empty left out): fewer than the rows means a time repeats.
    pub distinct: usize,
    /// Every different cell with its count, commonest first, when there are at most 16 (a column
    /// that may be categories: A, P, e; or 0 and 1). Empty otherwise.
    pub labels: Vec<(String, usize)>,
}

pub fn profile(t: &Table) -> (Vec<ColumnProfile>, Vec<String>) {
    let mut out = Vec::new();
    let mut questions = t.questions.clone();
    for (j, name) in t.header.iter().enumerate() {
        let (mut numbers, mut empty, mut texts) = (0, 0, 0);
        let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
        let mut seen: std::collections::HashMap<u64, usize> = std::collections::HashMap::new();
        let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
        for r in &t.rows {
            match &r[j] {
                Cell::Empty => empty += 1,
                Cell::Number(v) => {
                    *seen.entry(v.to_bits()).or_insert(0) += 1;
                    numbers += 1;
                    lo = lo.min(*v);
                    hi = hi.max(*v);
                }
                Cell::Text(s) => {
                    texts += 1;
                    *counts.entry(s.as_str()).or_insert(0) += 1;
                }
            }
        }
        // Dates: every non-empty cell, as written (a year column is numbers).
        let written: Vec<String> = t
            .rows
            .iter()
            .filter_map(|r| match &r[j] {
                Cell::Empty => None,
                Cell::Text(s) => Some(s.trim().to_string()),
                Cell::Number(v) => Some(format!("{v}")),
            })
            .collect();
        let mut date_forms = Vec::new();
        if !written.is_empty() {
            for form in [
                DateForm::YearFirst,
                DateForm::DayFirst,
                DateForm::MonthFirst,
                DateForm::YearMonth,
            ] {
                if written.iter().all(|s| parse_stamp(s, form).is_some()) {
                    date_forms.push(form);
                }
            }
            // A year column: whole numbers of four digits, and nothing else.
            if date_forms.is_empty()
                && texts == 0
                && t.rows.iter().all(|r| match r[j] {
                    Cell::Number(v) => v.fract() == 0.0 && (1000.0..=9999.0).contains(&v),
                    _ => true,
                })
                && name.to_lowercase().contains("year")
            {
                date_forms.push(DateForm::Year);
            }
        }
        let fits = |f: DateForm| {
            written
                .iter()
                .filter_map(|s| parse_stamp(s, f))
                .collect::<Vec<_>>()
        };
        let stamps = date_forms.first().map(|&f| fits(f)).unwrap_or_default();
        let has_time = stamps.iter().any(|s| s.seconds.is_some());
        let has_zone = stamps.iter().any(|s| s.offset.is_some());
        if date_forms.is_empty() && !written.is_empty() {
            let forms = [
                DateForm::YearFirst,
                DateForm::DayFirst,
                DateForm::MonthFirst,
                DateForm::YearMonth,
            ];
            let fit = |s: &String| forms.iter().any(|&f| parse_stamp(s, f).is_some());
            let main = written
                .iter()
                .filter(|s| parse_stamp(s, DateForm::YearFirst).is_some())
                .count();
            if written.iter().filter(|s| fit(s)).count() * 2 >= written.len()
                && main * 2 >= written.len()
            {
                let odd: Vec<String> = written
                    .iter()
                    .filter(|s| parse_stamp(s, DateForm::YearFirst).is_none())
                    .take(3)
                    .map(|o| format!("{o:?}"))
                    .collect();
                questions.push(format!(
                    "{name:?} looks like dates, but {} of {} cells are not in one form (as {}). Which form are they, and are any not dates?",
                    written.len() - main,
                    written.len(),
                    odd.join(", ")
                ));
            }
        }
        if date_forms.contains(&DateForm::DayFirst) && date_forms.contains(&DateForm::MonthFirst) {
            questions.push(format!(
                "In {name:?} every date could be day first or month first (as {:?}). Which comes first?",
                written[0]
            ));
        }
        if has_time && stamps.iter().any(|s| s.offset.is_none()) && has_zone {
            questions.push(format!("In {name:?} some times carry a time zone and some do not. What zone are the others in?"));
        }
        let distinct = seen.len() + counts.len();
        let labels = if distinct <= 16 {
            let mut l: Vec<(String, usize)> = seen
                .iter()
                .map(|(b, n)| (fmt(f64::from_bits(*b)), *n))
                .chain(counts.iter().map(|(k, n)| (k.to_string(), *n)))
                .collect();
            l.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
            l
        } else {
            Vec::new()
        };
        let mut common: Vec<(String, usize)> = counts
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect();
        common.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        common.truncate(10);
        let date_forms_empty = date_forms.is_empty();
        out.push(ColumnProfile {
            distinct,
            labels,
            name: name.clone(),
            numbers,
            empty,
            texts,
            common_texts: if date_forms.is_empty() {
                common
            } else {
                Vec::new()
            },
            date_forms,
            has_time,
            has_zone,
            lowest: (numbers > 0).then_some(lo),
            highest: (numbers > 0).then_some(hi),
            codes: if date_forms_empty {
                let nums: Vec<f64> = t
                    .rows
                    .iter()
                    .filter_map(|r| match r[j] {
                        Cell::Number(x) => Some(x),
                        _ => None,
                    })
                    .collect();
                far_codes(&nums)
                    .map(|(c, _, _)| c.into_iter().map(|(x, _)| x).collect())
                    .unwrap_or_default()
            } else {
                Vec::new()
            },
        });
    }
    questions.extend(silent_cases(t, &out));
    (out, questions)
}

fn fmt(v: f64) -> String {
    let s = format!("{v}");
    s.strip_suffix(".0").map(str::to_string).unwrap_or(s)
}

/// Repeated values far from the rest with nothing between them and the bulk: missing-value codes,
/// with the quartiles they stand apart from.
/// The codes found (each with its count) and the quartiles they stand apart from.
pub type FarCodes = (Vec<(f64, usize)>, f64, f64);

pub fn far_codes(v: &[f64]) -> Option<FarCodes> {
    if v.len() < 4 {
        return None;
    }
    let mut s = v.to_vec();
    s.sort_by(f64::total_cmp);
    let at = |f: f64| s[((s.len() - 1) as f64 * f).round() as usize];
    let (q1, q3) = (at(0.25), at(0.75));
    let spread = (q3 - q1).max((q3.abs() + q1.abs()) * 0.05);
    if spread <= 0.0 {
        return None;
    }
    let mut counts: BTreeMap<u64, (f64, usize)> = BTreeMap::new();
    for &x in v {
        if x < q1 - 10.0 * spread || x > q3 + 10.0 * spread {
            counts.entry(x.to_bits()).or_insert((x, 0)).1 += 1;
        }
    }
    // The nearest other value is itself far: a gap, not a tail.
    let alone = |x: f64| {
        s.iter()
            .filter(|&&y| y != x)
            .map(|&y| (y - x).abs())
            .fold(f64::INFINITY, f64::min)
            > 10.0 * spread
    };
    Some((
        counts
            .into_values()
            .filter(|&(x, n)| n >= 2 && alone(x))
            .collect(),
        q1,
        q3,
    ))
}

/// The cases from the 0.3 spec that would otherwise pass in silence. Each is asked, never fixed:
/// a far-off value that repeats (a missing-value code such as -9999), a column that never falls
/// (a running total), a longitude whose sign differs from the rest, and a compass bearing.
pub fn silent_cases(t: &Table, prof: &[ColumnProfile]) -> Vec<String> {
    let mut q = Vec::new();
    for (j, p) in prof.iter().enumerate() {
        if !p.date_forms.is_empty() || p.numbers < 4 {
            continue;
        }
        let v: Vec<f64> = t
            .rows
            .iter()
            .filter_map(|r| match r[j] {
                Cell::Number(x) => Some(x),
                _ => None,
            })
            .collect();
        let name = &p.name;
        let lname = name.to_lowercase();
        // A repeated value far from the rest.
        let mut s = v.clone();
        s.sort_by(f64::total_cmp);
        if let Some((codes, q1, q3)) = far_codes(&v) {
            for (x, n) in codes {
                q.push(format!(
                    "In {name:?}, {} appears {n} times, far from the rest (half the values are between {} and {}). Is it a code for a missing value?",
                    fmt(x),
                    fmt(q1),
                    fmt(q3)
                ));
            }
        }
        // A column that never falls: a running total?
        let steps: Vec<f64> = v.windows(2).map(|w| w[1] - w[0]).collect();
        let rises = steps.iter().filter(|&&d| d >= 0.0).count();
        let falls = steps.len() - rises;
        let varied = steps.iter().any(|&d| d != steps[0]);
        let (lo, hi) = (s[0], s[s.len() - 1]);
        // A total that restarts (each water year) falls only to near its lowest value.
        let resets = v
            .windows(2)
            .all(|w| w[1] >= w[0] || w[1] <= lo + 0.1 * (hi - lo));
        if v.len() >= 10
            && varied
            && resets
            && falls * 4 <= steps.len()
            && !lname.contains("year")
            && !lname.contains("id")
        {
            q.push(format!(
                "{name:?} never falls{}: is it a running total? If so, the step-by-step difference can be used instead.",
                if falls == 0 { String::new() } else { format!(" except {falls} times") }
            ));
        }
        // Longitude: a sign that differs from most of the column; latitude or longitude out of range.
        if lname.starts_with("lon") || lname == "x" {
            let west = v.iter().filter(|&&x| x < 0.0).count();
            let east = v.len() - west;
            if west > 0 && east > 0 && west.min(east) * 4 <= v.len() {
                let odd_west = west < east;
                let k = t
                    .rows
                    .iter()
                    .position(|r| matches!(r[j], Cell::Number(x) if (x < 0.0) == odd_west))
                    .unwrap_or(0);
                q.push(format!(
                    "In {name:?}, {} {} {} while the others are {}: is a minus sign missing or extra? The first is at {}.",
                    west.min(east),
                    if west.min(east) == 1 { "value is" } else { "values are" },
                    if odd_west { "west (negative)" } else { "east (positive)" },
                    if odd_west { "east" } else { "west" },
                    t.place(k, j)
                ));
            }
        }
        let range = if lname.starts_with("lat") {
            90.0
        } else if lname.starts_with("lon") {
            180.0
        } else {
            f64::INFINITY
        };
        if v.iter().any(|x| x.abs() > range) {
            q.push(format!(
                "{name:?} has values beyond {range} degrees: is it in degrees?"
            ));
        }
        // A compass bearing.
        let bearing = ["dir", "bearing", "azimuth", "aspect"]
            .iter()
            .any(|w| lname.contains(w))
            || lname == "wd";
        if bearing && v.iter().all(|x| (0.0..=360.0).contains(x)) {
            q.push(format!(
                "Is {name:?} a compass bearing? If so, 359 and 1 are neighbours: it has no mean, and Fit is refused on it."
            ));
        }
    }
    q
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_plain_or_not_at_all() {
        let p = |s| parse_number(s, Decimal::Point);
        assert_eq!(p("-12.5"), Some(-12.5));
        assert_eq!(p("1e3"), Some(1000.0));
        assert_eq!(p(".5"), Some(0.5));
        for bad in [
            "1,234",
            "1 234",
            "NaN",
            "inf",
            "12a",
            "-",
            "1e",
            "1.2.3",
            "\u{2212}5",
            "",
        ] {
            assert_eq!(p(bad), None, "{bad:?}");
        }
        assert_eq!(parse_number("2,5", Decimal::Comma), Some(2.5));
        assert_eq!(parse_grouped("1,500"), Some(1500.0));
        assert_eq!(parse_grouped("-12,345.6"), Some(-12345.6));
        for bad in [
            "1,50",
            "1500",
            ",500",
            "1,5000",
            "1,500.",
            "12,34,567",
            "1.500,2",
        ] {
            assert_eq!(parse_grouped(bad), None, "{bad}");
        }
        assert_eq!(parse_number("2.5", Decimal::Comma), None);
    }

    #[test]
    fn dates_say_their_form_or_are_asked() {
        let s = parse_stamp("2026-12-02T06:30Z", DateForm::YearFirst).unwrap();
        assert_eq!(
            (s.year, s.month, s.day, s.seconds, s.offset),
            (2026, 12, 2, Some(23_400), Some(0))
        );
        let s = parse_stamp("2026-12-02 06:30:15-08:00", DateForm::YearFirst).unwrap();
        assert_eq!((s.seconds, s.offset), (Some(23_415), Some(-480)));
        assert!(parse_stamp("2023-02-29", DateForm::YearFirst).is_none());
        assert_eq!(
            parse_stamp("25/12/2026", DateForm::DayFirst).map(|s| s.month),
            Some(12)
        );
        assert!(parse_stamp("25/12/2026", DateForm::MonthFirst).is_none());
        assert!(
            parse_stamp("03/04/26", DateForm::DayFirst).is_none(),
            "two-digit years are not read"
        );
    }
}
