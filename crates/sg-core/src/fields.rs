//! Take field table and plain-word edit sentences.
//! The table is held as compact text (a main tree plus shared blocks for repeating shapes such as
//! bindings, numbers and faders) and parsed on demand so adding rows stays cheap in wasm size.
use crate::patch::{By, Op, OpRecord};
use serde_json::{Map, Value};

// Row format, one per line, a parent before its children:
//   <depth><segment>|label|kha[|range[|choices[|ro]]]
// Block include (splices a shared block's rows as children of <depth>):
//   <depth>@<block>[|<range>[|<agent>]]
// k (kind): n=number w=whole b=switch c=choice t=text s=step f=field i=id l=list o=object
// h (origin, where a value came from): o=open (fixed by the format or the pack), s=setting (how it
//   sounds, set by a person), c=chosen (dates and counts picked from the data), d=derived (thresholds
//   and ranges in the data's own numbers), t=text (words written).
// a (agent): 1=allowed today in take_op, 0=refused
// A range is the widest the engine takes: a field beside it may narrow it.
// range "$" inherits the enclosing block include's range; ro is a one-letter reason code.
const TABLE: &str = "\
1kind|plan kind|co0||take/1|f
1schema|schema|to0|||f
1id|id|io0|||i
1title|title|tt0
1origin|origin|oo0|||o
1@O||0
1made_with|made with|to0|||o
1shapers|shapers|lo0
2*|shaper|oo0
3kind|kind|co0||snow_course,daily_series,time_series|t
3id|id|io0|||i
3origin|origin|oo0|||o
3@O||0
3source|source|io0
3variable|variable|fo0
3time_variable|time variable|fo0
3voices|voices|lo0
4*|voice|oo0
5id|id|io0|||i
5name|name|tt0
5stations|stations|lo0
6*|station|io0
3texture_station|texture station|io0
3window_days|window days|wc0|0,120
3survey_days|survey days|lo0
4*|survey day|oo0
5id|id|io0|||i
5month|month|wc0|1,12
5day|day|wc0|1,31
3record_first_year|first record year|wc0
3record_last_year|last record year|wc0
3gauges|gauges|lo0
4*|gauge|io0
3year|water year|wc0
3start_month|start month|ws0|1,12
3min_valid|minimum valid|nd0
3usual|usual|cs0||year,record_day
3sites|sites|lo0
4*|site|io0
3fields|fields|lo0
4*|field|oo0
5id|id|io0|||i
5variable|variable|fo0
5stat|statistic|cs0||mean,sum,lowest,highest,last,median
5min_count|minimum count|ws0
3step_minutes|step minutes|ws0
3bucket|bucket|oo0
4by|period|cs0||day,week,month,year
4year_start_month|year start month|ws0|1,12
4around|window|oo0
5month|month|wc0|1,12
5day|day|wc0
5days|days each side|wc0
3from|starts at|sc0
3to|ends at|sc0
3utc_offset_minutes|utc offset|ws0
3derive|derived fields|lo0
4*|derived field|oo0
5op|operation|co0||baseline,ratio,sum,reduce,rescale,smooth,diff,affine,crossings,rank,slice,crowd,bin,on_day|t
5over|over|cs0||all
4@D||0
3align|align|oo0
4hold|hold|bs0
4at|on day|sc0
4year_start_month|year start month|ws0|1,12
1clock|clock|oo1
2step_seconds|step length|ns1|0.05,60
2lead_in_seconds|lead in|ns1|0,60
2play|play window|lc1
3*|play edge|sc1
2measure_steps|steps a measure|ws1|2,64
2pace|pace|oo0
2@F|0.25,4|0
1harmony|harmony|oo1
2root_midi|root note|ws1|0,96
2scale|scale|ls1
3*|scale tone|ws1|0,11
2lead|voice leading|cs1||root,nearest
2changes|mode changes|oo1
3field|field|fo1
3edges|edges|ld1
4*|edge|nd1
3modes|modes|lo1
4*|mode|oo1
5id|id|io1|||i
5root_offset|root offset|ws1|-24,24
5scale|scale|ls1
6*|scale tone|ws1|0,11
5bass_offset|bass offset|ws0|-24,24
2progression|progression|lo1
3*|chord block|oo1
4id|id|io1|||i
4from|starts at|sc1
4root_offset|root offset|ws1|-11,11
4scale|scale|ls1
5*|scale tone|ws1|0,11
4name|name|tt1
4bass_offset|bass offset|ws0|-24,24
2loop|chord loop|oo1
3field|field|fo1
3edges|edges|ld1
4*|edge|nd1
3measures|measures|ws1|1,16
3guard|guard|bs1
3loops|loops|lo1
4*|loop|oo1
5id|id|io1|||i
5degrees|degrees|ls1
6*|degree|ws1
1derive|derived fields|lo1
2*|derived field|oo1
3op|operation|co1||baseline,ratio,sum,reduce,rescale,smooth,diff,affine,crossings,rank,slice,crowd,bin,on_day,measure|t
3over|over|cs1||all,play
3min_count|minimum count|ws1|1,64
2@D||1
1layers|layers|lo1
2*|layer|oo1
3id|id|io1|||i
3name|name|tt1
3of|source field|fo1
3steps|transform steps|lo1
4*|step|oo1
5op|transform|co1||fit,rank,slice,usual,smooth,measure,diff,crowd|t
5log|log scale|bs1
5over|over|cs1||all,play
5above|above|ns1|0,1
5below|below|ns1|0,1
5stat|statistic|cs1||median,mean,min,max,count
5window|window|ws1|1,366
5centred|centred|bs1
5min_count|minimum count|ws1|1,64
5lag|lag|ws1|1,366
5exp|power|ns1|0,2
3loaded|loaded|bs1
3color|colour|ws1|0,5
1tracks|tracks|lo1
2*|track|oo1
3id|id|io1|||i
3name|name|tt1
3kind|instrument|is1
3emitter|emitter|oo1
4type|plays as|co1||series,pattern,events,hold,kernel,drums|t
4gate|gate|fo1
4table|event table|fo1
4field|field|fo1
4register|spacing|oo1
5order|pitch order|cs1||listed,elevation,lon,lat
5spacing_degrees|voices apart|ws1
4degree|pitch|oo1
4@N|0,127|1
4velocity|loudness|oo1
4@N|0,1|1
4level|loudness|oo1
4@N|0,1|1
4bright|brightness|oo1
4@N|0,1|1
4count|notes per step|oo1
4@C|0,16|1
4walk_down_when|walk down when|oo1
4@P||1
4sub_steps|slots per step|ns1|1,64
4stagger|stagger|ns1|0,1
4ring_slots|length|ns1|0.01,16
4ring_seconds|length|ns1|0.01,60
4within|within step|cs0||together,in_order
4tie|carry|bs1
4attack|swell|ns1|0,0.9
4glide|follow|bs1
4hits|hits|oo1
4@C|0,64|1
4grid|slots|ws1|1,64
4rotate|turn|ws1
4rotate_by|turn each|oo0
5*|voice turn|ws0
4hits_read|hits read|cs0||measure,slot
4midi|drone pitch|ws1|0,127
4follow|follows chords|bs1
4bass|plays bass|bs0
4sway|breathing|oo1
5steps|period|ws1|2,512
5depth|depth|ns1|0,1
4variants|variants|lo1
5*|variant|oo1
6id|id|io1|||i
6when|when|oo1
6@P||1
6count|notes|ws1|0,16
6velocity|loudness|ns1|0,1
6ring_slots|length|ns1|0.01,16
6semitones|semitones|ws1|-48,48
6base_degree_only|base degree only|bs1
6kind|instrument|is1
6midi|drone pitch|ws1|0,127
6level|loudness|ns1|0,1
4kernel|kernel|co1||pillow_texture,field_noise|t
4params|parameters|oo1
5curve|curve|fo1
5points|points|ws1|2,1024
5degree|held note|ws1|0,48
5level|loudness|oo1
5@N|0,1|1
5bright|brightness|oo1
5@N|0,1|1
5pan|place|oo1
5@N|-1,1|1
4length|length|ws1|1,64
4cell|one cell|oo1
4@L||1
4kit|kit|cs1||drawn,sampled
4rows|drum rows|lo1
5*|drum row|oo1
6id|id|io1|||i
6drum|drum|cs1||kick,snare,hat,block,shaker,crash,ride,china,tom
6steps|pattern|ts1
6level_db|level|ns1|-24,12
6pan|pan|ns1|-1,1
6mute|mute|bs1
4accent|accent|oo1
4@N|-24,0|1
4decay|decay|oo1
4@N|0.02,1|1
4chance|hit chance|oo1
4@N|0,1|1
4tuning|tuning|oo1
4@N|-12,12|1
4seed|draw|ws1
3octave|octave|ws1|-4,4
3strip|strip|oo1
4level|level|ns1|0,4
4pan|pan|oo1
5fixed|fixed|ns1|-1,1
5spread|spread|oo1
6order|order|cs1||listed,elevation,lon,lat
6width|width|ns1|0,1
4mute|mute|bs1
4solo|solo|bs1
4fade|fade|oo0
4@G|0,2|0
4bright|brightness over the take|oo0
4@G|0,1|0
3when|when|oo1
3@P||1
3cap|cap|oo1
4min_gap_seconds|minimum gap|ns1|0,60
4max_per_step|most per step|ws1
4per_voice|per voice|bs1
3sampler|rhythm|oo1
4by|pattern|oo1
5kind|rhythm kind|co1||spread,grid,chance,event,every|t
5hits|hits|oo1
5@C|0,64|1
5grid|slots|ws1|1,64
5rotate|turn|ws1
5rotate_by|turn each|oo0
6*|voice turn|ws0
5hits_read|hits read|cs0||measure,slot
5steps|grid|ts1
5cell|one cell|oo1
5@L||1
5chance|chance|oo1
5@N|0,1|1
5seed|draw|ws1
5on|events|os1
6rises|rises past|ns1|0,1
6falls|falls past|ns1|0,1
6jumps|jumps|ns1|0,1
5every|every|ws1|1,366
5offset|starting|ws1
4between|between hits|cs1||rest,hold
4figure|figure|oo0
5notes|figure notes|lo0
6*|figure note|ws0|0,28
5restart|each measure|bs0
5sounding|notes sounding|oo0
5@C|0,32|0
5chord|played together|oo0
6gap_seconds|between strings|ns0|0,0.15
6stroke|stroke|cs0||down,up,both
3jitter|timing|oo0
4seconds|scatter|oo0
4@N|0,0.25|0
4bias_seconds|lean|ns0|-0.1,0.1
4seed|draw|ws0
3origin|origin|oo1|||o
3@O||1
3layer|layer|io1
3color|colour|ws1|0,5
3regions|regions|lo1
4*|region|oo1
5id|id|io1|||i
5name|name|tt1
5from|starts at|sc1
5to|ends at|sc1
5mute|mute|bs1
5level|level|ns1|0,4
5kind|instrument|is1
5harmony|key|oo1
6root_offset|root offset|ws1|-11,11
6scale|scale|ls1
7*|scale tone|ws1|0,11
5octave|octave|ws0|-4,4
1bars|bars|oo1
2values|values|fo1
2coverage|coverage|fo1
2summary|summary|fo1
2baselines|baselines|fo1
1exhibit|exhibit|oo0
2*|field|fo0
1words|words|oo0
2value|value words|tt0
2summary|summary words|tt0
2voice_noun|voice noun|tt0
1map|map|oo0
2layers|map layers|lo0
3*|map layer|oo0
4id|id|io0|||i
4on|shown|bs0
4lit_by|lit by track|io0
4size|size|cs0||value,fixed
4radius|radius|ns0|2,40
4shape|shape|cs0||circle,square,triangle,diamond
4color|colour|ws0|0,5
4opacity|opacity|ns0|0,1
4labels|labels|bs0
4lit|light when sounding|bs0
1sources|sources|lo0|||d
2*|source|oo0|||d
3id|id|io0|||d
3hash|hash|to0|||d
1loops|loops|lo0
2*|loop|oo0
3id|id|io0|||i
3name|name|tt0
3from|starts at|sc0
3to|ends at|sc0
1scenes|scenes|lo0
2*|scene|oo0
3id|id|io0|||i
3name|name|tt0
3mute|muted tracks|ls0
4*|muted track|is0
3from|starts at|sc0
3to|ends at|sc0
1opening|opening|oo0
1@S||0
1ending|ending|oo0
1@S||0
1mix|mix|oo0
2filter|filter|oo0
2@G|0,1|0
2resonance|resonance|ns0|0,1
2space|space|oo0
2@G|0,1|0
3density|density|oo0
4flip|direction|bs0
4range|range|ls0
5*|range end|ns0|0,1
4smooth_steps|smoothing|ws0|0,16
1loop_span|loop span|lc0
2*|loop edge|sc0
1loop_on|loop on|bs0
";

fn block(id: u8) -> &'static str {
    match id {
        b'O' => {
            "\
1pack|pack|io1|||o
1take|take|io1|||o
1by|made by|tt1|||o
"
        }
        b'B' => {
            "\
1field|field|fo1
1domain|domain|ld1
2*|domain end|nd1
1range|range|ls1
2*|range end|ns1|$
1flip|direction|bs1
1round|round|bs1
1levels|levels|ws1|2,12
1curve|curve|ns1|0.2,5
"
        }
        b'N' => {
            "\
1fixed|fixed|ns1|$
1bind|mapping|oo1
1@B|$|1
"
        }
        b'F' => {
            "\
1bind|mapping|oo1
1@B|$|1
1drawn|drawn|oo1
2points|points|lo1
3*|point|lo1
40|step|sc1
41|value|ns1|$
2ease|between points|cs1||linear,step,smooth
"
        }
        b'G' => {
            "\
0@F|$|1
1gate|gate|oo1
2open|opens above|ns1|0,1
2close|shuts below|ns1|0,1
2ramp_seconds|ramp in|ns1|0,30
"
        }
        b'P' => {
            "\
1field|field|fo1
1op|comparison|cs1||<,<=,>,>=,==,!=
1value|threshold|nd1
"
        }
        b'C' => {
            "\
1fixed|fixed|ws1|$
1levels|levels|oo1
2field|field|fo1
2edges|edges|ld1
3*|edge|nd1
2base|base|ws1
"
        }
        b'L' => {
            "\
1steps|steps per cell|ws1|1,64
1per_step|cells per step|ws1|2,16
"
        }
        b'S' => {
            "\
1seconds|length|ns0|1,30
1chord|chord|ls0
2*|chord tone|ws0|0,36
"
        }
        b'D' => {
            "\
1id|id|io1|||i
1of|field|fo1
1stat|statistic|cs1||median,mean,min,max,count
1to|other field|fo1
1on_zero|on zero|ls1
2*|fallback|ns1
1mul|scale|ns1
1log|log scale|bs1
1digits|digits|ws1|0,12
1window|window|ws1|1,366
1centred|centred|bs1
1lag|lag|ws1|1,366
1add|offset|ns1
1above|above|nd1
1below|below|ns1|0,1
1refractory|cooldown|ws1|0,366
1exp|power|ns1|0,2
1events|events|fo1
1month|month|wc1|1,12
1day|day|wc1|1,31
"
        }
        _ => "",
    }
}

fn ro_text(code: &str) -> &'static str {
    match code {
        "f" => "format version",
        "i" => "identifies this element",
        "o" => "recorded when the take was made",
        "d" => "matches the take to its source data",
        "t" => "chooses which fields exist",
        _ => "",
    }
}

#[derive(Clone, Copy)]
struct Row {
    depth: usize,
    seg: &'static str,
    label: &'static str,
    kind: u8,
    origin: u8,
    agent: bool,
    range: &'static str,
    choices: &'static str,
    read_only: &'static str,
}

#[derive(Clone, Copy)]
struct Frame {
    src: &'static str,
    base: usize,
    range: &'static str,
    agent: bool,
}

struct Rows {
    stack: [Frame; 5],
    top: usize,
}

impl Rows {
    fn new() -> Self {
        let empty = Frame {
            src: "",
            base: 0,
            range: "",
            agent: true,
        };
        let mut stack = [empty; 5];
        stack[0].src = TABLE;
        Self { stack, top: 1 }
    }

    #[inline(never)]
    fn next(&mut self) -> Option<Row> {
        while self.top > 0 {
            let f = &mut self.stack[self.top - 1];
            let Some(mut line) = next_seg(&mut f.src, b'\n') else {
                self.top -= 1;
                continue;
            };
            let b = line.as_bytes();
            if b.len() >= 3 && b[1] == b'@' {
                let d = usize::from(b[0] - b'0');
                let id = b[2];
                let _ = next_seg(&mut line, b'|');
                let r = next_seg(&mut line, b'|').unwrap_or("");
                let a = next_seg(&mut line, b'|').unwrap_or("1");
                let parent = self.stack[self.top - 1];
                let range = if r == "$" { parent.range } else { r };
                let agent = parent.agent && a != "0";
                self.stack[self.top] = Frame {
                    src: block(id),
                    base: parent.base + d,
                    range,
                    agent,
                };
                self.top += 1;
                continue;
            }
            let parent = self.stack[self.top - 1];
            if let Some(mut r) = parse_row(line) {
                r.depth += parent.base;
                r.agent = r.agent && parent.agent;
                if r.range == "$" {
                    r.range = parent.range;
                }
                return Some(r);
            }
        }
        None
    }
}

#[inline(never)]
fn push(out: &mut String, s: &str) {
    out.push_str(s);
}

#[inline(never)]
fn push_usize(out: &mut String, mut n: usize) {
    let mut buf = [0u8; 20];
    let mut i = buf.len();
    loop {
        i -= 1;
        buf[i] = b'0' + (n % 10) as u8;
        n /= 10;
        if n == 0 {
            break;
        }
    }
    if let Ok(s) = std::str::from_utf8(&buf[i..]) {
        push(out, s);
    }
}

#[inline(never)]
fn push_kv(out: &mut String, k: &str, v: &str) {
    push(out, k);
    push(out, ":\"");
    push(out, v);
    push(out, "\"");
}

#[inline(never)]
fn put(m: &mut Map<String, Value>, k: &str, v: Value) {
    m.insert(k.to_owned(), v);
}

#[inline(never)]
fn next_seg<'a>(s: &mut &'a str, sep: u8) -> Option<&'a str> {
    if s.is_empty() {
        return None;
    }
    for (i, &b) in s.as_bytes().iter().enumerate() {
        if b == sep {
            let head = &s[..i];
            *s = &s[i + 1..];
            return Some(head);
        }
    }
    let head = *s;
    *s = "";
    Some(head)
}

#[inline(never)]
fn parse_row(mut line: &'static str) -> Option<Row> {
    let head = next_seg(&mut line, b'|')?;
    let label = next_seg(&mut line, b'|')?;
    let flags = next_seg(&mut line, b'|')?.as_bytes();
    if head.len() < 2 || flags.len() != 3 {
        return None;
    }
    Some(Row {
        depth: usize::from(head.as_bytes()[0] - b'0'),
        seg: &head[1..],
        label,
        kind: flags[0],
        origin: flags[1],
        agent: flags[2] == b'1',
        range: next_seg(&mut line, b'|').unwrap_or(""),
        choices: next_seg(&mut line, b'|').unwrap_or(""),
        read_only: next_seg(&mut line, b'|').unwrap_or(""),
    })
}

fn kind_name(k: u8) -> &'static str {
    match k {
        b'n' => "number",
        b'w' => "whole",
        b'b' => "switch",
        b'c' => "choice",
        b't' => "text",
        b's' => "step",
        b'f' => "field",
        b'i' => "id",
        b'l' => "list",
        _ => "object",
    }
}

fn origin_name(h: u8) -> &'static str {
    match h {
        b'o' => "open",
        b's' => "setting",
        b'c' => "chosen",
        b'd' => "derived",
        _ => "text",
    }
}

/// The schema table for `take.schema`: `{"parts": [...], "rows": [...]}` in table order.
#[inline(never)]
pub fn schema() -> Value {
    let mut parts: Vec<&'static str> = Vec::new();
    let mut path: Vec<&'static str> = Vec::new();
    let mut out = String::new();
    push(&mut out, "{\"rows\":[");
    let mut rows = Rows::new();
    let mut sep = "";
    while let Some(r) = rows.next() {
        if r.depth == 1 {
            parts.push(r.seg);
        }
        path.truncate(r.depth - 1);
        path.push(r.seg);
        push(&mut out, sep);
        sep = ",";
        push(&mut out, "{\"path\":\"");
        for p in &path {
            push(&mut out, "/");
            push(&mut out, p);
        }
        push(&mut out, "\"");
        push_kv(&mut out, ",\"label\"", r.label);
        push_kv(&mut out, ",\"kind\"", kind_name(r.kind));
        push_kv(&mut out, ",\"origin\"", origin_name(r.origin));
        push(
            &mut out,
            if r.agent {
                ",\"agent\":true"
            } else {
                ",\"agent\":false"
            },
        );
        if !r.range.is_empty() {
            push(&mut out, ",\"range\":[");
            push(&mut out, r.range);
            push(&mut out, "]");
        }
        if !r.choices.is_empty() {
            push(&mut out, ",\"choices\":[");
            let mut cs = r.choices;
            let mut csep = "";
            while let Some(c) = next_seg(&mut cs, b',') {
                push(&mut out, csep);
                push(&mut out, "\"");
                push(&mut out, c);
                push(&mut out, "\"");
                csep = ",";
            }
            push(&mut out, "]");
        }
        let ro = ro_text(r.read_only);
        if !ro.is_empty() {
            push_kv(&mut out, ",\"read_only\"", ro);
        }
        push(&mut out, "}");
    }
    push(&mut out, "],\"parts\":[");
    for (i, p) in parts.iter().enumerate() {
        if i > 0 {
            push(&mut out, ",");
        }
        push(&mut out, "\"");
        push(&mut out, p);
        push(&mut out, "\"");
    }
    push(&mut out, "]}");
    serde_json::from_str(&out).unwrap_or(Value::Null)
}

/// Compares a pattern segment to a JSON pointer segment (with `~0`/`~1` unescaping) without
/// allocating.
fn seg_eq(pat: &str, seg: &str) -> bool {
    if pat == "*" {
        return !seg.is_empty();
    }
    let (pb, sb) = (pat.as_bytes(), seg.as_bytes());
    let (mut i, mut j) = (0, 0);
    while let (Some(&p), Some(&s)) = (pb.get(i), sb.get(j)) {
        let b = if s == b'~'
            && let Some(&next) = sb.get(j + 1)
            && (next == b'0' || next == b'1')
        {
            j += 2;
            if next == b'0' { b'~' } else { b'/' }
        } else {
            j += 1;
            s
        };
        if p != b {
            return false;
        }
        i += 1;
    }
    i == pb.len() && j == sb.len()
}

/// The row for a path. Reading down the tree, `at` is how many of the path's segments the rows
/// above have matched: a row counts only one step below that.
#[inline(never)]
fn lookup(path: &str) -> Option<Row> {
    if path.ends_with('/') {
        return None; // an empty key: no row names it
    }
    let mut rest = path.strip_prefix('/')?;
    let mut seg = next_seg(&mut rest, b'/')?;
    let mut at = 1;
    let mut rows = Rows::new();
    while let Some(r) = rows.next() {
        if r.depth < at {
            return None;
        }
        if r.depth == at && seg_eq(r.seg, seg) {
            let Some(next) = next_seg(&mut rest, b'/') else {
                return Some(r);
            };
            seg = next;
            at += 1;
        }
    }
    None
}

#[inline(never)]
fn push_cap(out: &mut String, s: &str, replace_under: bool) {
    let mut buf = [0u8; 1];
    let mut first = true;
    for &b in s.as_bytes() {
        buf[0] = if replace_under && b == b'_' {
            b' '
        } else if first && b.is_ascii_lowercase() {
            b - 32
        } else {
            b
        };
        first = false;
        if let Ok(ch) = std::str::from_utf8(&buf) {
            push(out, ch);
        }
    }
}

fn is_plain(v: &Value) -> bool {
    match v {
        Value::Object(_) => false,
        Value::Array(a) => a
            .iter()
            .all(|x| !matches!(x, Value::Object(_) | Value::Array(_))),
        _ => true,
    }
}

#[inline(never)]
fn push_scalar(out: &mut String, v: &Value) {
    match v {
        Value::Null => push(out, "none"),
        Value::String(s) => push(out, if s.is_empty() { "none" } else { s }),
        _ => {
            // A whole number held as a decimal reads as the whole number.
            let n = v.to_string();
            push(out, n.strip_suffix(".0").unwrap_or(&n));
        }
    }
}

#[inline(never)]
fn push_plain(out: &mut String, v: &Value) {
    match v {
        Value::Array(a) => {
            if a.is_empty() {
                push(out, "none");
            } else {
                for (i, x) in a.iter().enumerate() {
                    if i > 0 {
                        push(out, " ");
                    }
                    push_scalar(out, x);
                }
            }
        }
        _ => push_scalar(out, v),
    }
}

fn obj_str<'a>(v: Option<&'a Value>, key: &str) -> Option<&'a str> {
    v.and_then(Value::as_object)
        .and_then(|o| o.get(key))
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
}

#[inline(never)]
fn step_doc<'a>(doc: Option<&'a Value>, seg: &str) -> Option<&'a Value> {
    match doc? {
        Value::Array(a) => match seg.strip_prefix('@') {
            Some(id) => a.iter().find(|x| obj_str(Some(*x), "id") == Some(id)),
            None => seg.parse::<usize>().ok().and_then(|i| a.get(i)),
        },
        Value::Object(m) => {
            if seg.as_bytes().contains(&b'~') {
                m.iter().find(|(k, _)| seg_eq(k, seg)).map(|(_, v)| v)
            } else {
                m.get(seg)
            }
        }
        _ => None,
    }
}

fn at_path<'a>(doc: &'a Value, path: &str) -> Option<&'a Value> {
    let mut rest = path.strip_prefix('/')?;
    let mut at = Some(doc);
    while let Some(seg) = next_seg(&mut rest, b'/') {
        at = step_doc(at, seg);
    }
    at
}

#[inline(never)]
fn push_op_sentence(
    out: &mut String,
    op: &Op,
    before: &Value,
    new_val: Option<&Value>,
    old_val: Option<&Value>,
) {
    let path = op.path();
    let Some(mut rest) = path.strip_prefix('/') else {
        push(out, "Take changed.");
        return;
    };
    if lookup(path).is_none() {
        let first = next_seg(&mut rest, b'/').unwrap_or("take");
        push_cap(out, first, true);
        push(out, " changed.");
        return;
    }

    if path == "/id" && new_val.is_some() && new_val == old_val {
        // How a reversal is written where the edit changed nothing that is held.
        push(out, "Nothing changed.");
        return;
    }
    let start_len = out.len();
    let mut in_list = false;
    let mut prefix = String::new();
    let mut cur = Some(before);
    let mut parent_seg = "";
    while let Some(seg) = next_seg(&mut rest, b'/') {
        push(&mut prefix, "/");
        push(&mut prefix, seg);
        cur = step_doc(cur, seg);
        let Some(r) = lookup(&prefix) else {
            parent_seg = seg;
            continue;
        };
        let is_last = rest.is_empty();
        let list_above = std::mem::replace(&mut in_list, r.kind == b'l');
        // Omit lists and track-internal wrappers when descending into their fields.
        if !is_last && (r.kind == b'l' || matches!(r.seg, "strip" | "emitter")) {
            parent_seg = seg;
            continue;
        }
        if out.len() > start_len {
            push(out, ", ");
            push(out, r.label);
        } else {
            push_cap(out, r.label, false);
        }
        if r.seg == "*" {
            // What is added is named by itself, not by what stands in its place now.
            let el = if is_last && matches!(op, Op::Add { .. }) {
                new_val
            } else {
                cur.or(if is_last { old_val } else { None })
            };
            let named = matches!(parent_seg, "tracks" | "layers" | "regions" | "scenes");
            let tag = if named {
                obj_str(el, "name").or_else(|| obj_str(el, "id"))
            } else {
                obj_str(el, "id")
            };
            if let Some(t) = tag.or_else(|| seg.strip_prefix('@')) {
                push(out, " ");
                push(out, t);
            } else if list_above && let Ok(n) = seg.parse::<usize>() {
                push(out, " ");
                push_usize(out, n + 1);
            } else if seg != "-" {
                push(out, " ");
                push(out, seg);
            }
        }
        parent_seg = seg;
    }

    match op {
        Op::Remove { .. } => push(out, " removed."),
        Op::Add { .. } => {
            if let Some(v) = new_val
                && is_plain(v)
            {
                push(out, " added: ");
                push_plain(out, v);
                push(out, ".");
            } else {
                push(out, " added.");
            }
        }
        Op::Replace { .. } => {
            if let Some(nv) = new_val
                && is_plain(nv)
                && old_val.is_none_or(is_plain)
            {
                push(out, ": ");
                if let Some(ov) = old_val {
                    push_plain(out, ov);
                    push(out, " to ");
                }
                push_plain(out, nv);
                push(out, ".");
            } else {
                push(out, " changed.");
            }
        }
    }
}

#[inline(never)]
fn truncate_160(s: &mut String) {
    let mut cut = 0;
    let mut last_sp = 0;
    let mut over = false;
    for (n, (i, ch)) in s.char_indices().enumerate() {
        if n == 159 {
            cut = if ch == ' ' || last_sp == 0 {
                i
            } else {
                last_sp
            };
        }
        if n == 160 {
            over = true;
            break;
        }
        if ch == ' ' {
            last_sp = i;
        }
    }
    if !over {
        return;
    }
    while cut > 0 && matches!(s.as_bytes().get(cut - 1), Some(b' ' | b',' | b':')) {
        cut -= 1;
    }
    s.truncate(cut);
    push(s, "…");
}

fn op_val(op: &Op) -> Option<&Value> {
    match op {
        Op::Replace { value, .. } | Op::Add { value, .. } => Some(value),
        Op::Remove { .. } => None,
    }
}

#[inline(never)]
fn op_line(op: &Op) -> Value {
    let verb = match op {
        Op::Replace { .. } => "replace ",
        Op::Add { .. } => "add ",
        Op::Remove { .. } => "remove ",
    };
    let mut line = String::new();
    push(&mut line, verb);
    push(&mut line, op.path());
    if let Some(v) = op_val(op) {
        push(&mut line, " ");
        push(&mut line, &v.to_string());
    }
    Value::String(line)
}

/// Formats one `OpRecord` for `take.edits`: `{rev, by, undo_of?, undone?, text, lines}`.
/// `before` is the take as the entry found it, for its elements' names/ids.
#[inline(never)]
fn edit_entry(rec: &OpRecord, before: &Value) -> Value {
    let lines = rec.ops.iter().map(op_line).collect();
    // What stood at the first op's place, read from the take itself: a reversal need not name the
    // same places in the same order. Without the take, the reversal of that very place.
    let old = match rec.ops.first() {
        None | Some(Op::Add { .. }) => None,
        Some(op) => at_path(before, op.path()).or_else(|| {
            rec.inverse
                .iter()
                .find(|r| r.path() == op.path())
                .and_then(op_val)
        }),
    };
    let first_new = rec.ops.first().and_then(op_val);

    let mut text = String::new();
    if rec.undo_of.is_some() {
        push(&mut text, "Undo: ");
    }
    if let Some(op0) = rec.ops.first() {
        push_op_sentence(&mut text, op0, before, first_new, old);
        if rec.ops.len() > 1 {
            if text.ends_with('.') {
                text.pop();
            }
            let more = rec.ops.len() - 1;
            push(&mut text, ", and ");
            push_usize(&mut text, more);
            push(
                &mut text,
                if more == 1 {
                    " more change."
                } else {
                    " more changes."
                },
            );
        }
    } else {
        push(&mut text, "No changes.");
    }
    truncate_160(&mut text);

    let mut m = Map::new();
    put(&mut m, "rev", Value::Number(rec.rev.into()));
    put(
        &mut m,
        "by",
        Value::String(
            match rec.by {
                By::Person => "person",
                By::Agent => "agent",
            }
            .to_owned(),
        ),
    );
    if let Some(u) = rec.undo_of {
        put(&mut m, "undo_of", Value::Number(u.into()));
    }
    if rec.undone {
        put(&mut m, "undone", Value::Bool(true));
    }
    put(&mut m, "text", Value::String(text));
    put(&mut m, "lines", Value::Array(lines));
    Value::Object(m)
}

/// Builds the full `take.edits` reply for `Session`: `{"take", "rev", "entries"}`. `doc` is the
/// take now: the log is walked back from it, each entry's inverse giving the take before it.
#[inline(never)]
pub fn edits_reply(take: &str, mut doc: Value, rev: u64, after: u64, log: &[OpRecord]) -> Value {
    let mut entries = Vec::new();
    for r in log.iter().rev().take_while(|r| r.rev > after) {
        if crate::patch::apply_held(&mut doc, &r.inverse).is_err() {
            doc = Value::Null; // no names rather than another take's
        }
        entries.push(edit_entry(r, &doc));
    }
    entries.reverse();
    let mut root = Map::new();
    put(&mut root, "take", Value::String(take.to_owned()));
    put(&mut root, "rev", Value::Number(rev.into()));
    put(&mut root, "entries", Value::Array(entries));
    Value::Object(root)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn push_esc(out: &mut String, s: &str) {
        push(out, &s.replace('~', "~0").replace('/', "~1"));
    }

    fn matches_pattern(pat: &str, path: &str) -> bool {
        let (p, q): (Vec<&str>, Vec<&str>) = (pat.split('/').collect(), path.split('/').collect());
        p.len() == q.len()
            && p.iter()
                .zip(&q)
                .all(|(a, b)| seg_eq(a, b) || (a.is_empty() && b.is_empty()))
    }

    fn collect_leaves(v: &Value, path: &str, out: &mut Vec<String>) {
        match v {
            Value::Object(m) if !m.is_empty() => {
                for (k, child) in m {
                    let mut next = String::from(path);
                    next.push('/');
                    push_esc(&mut next, k);
                    collect_leaves(child, &next, out);
                }
            }
            Value::Array(a) if !a.is_empty() => {
                for (i, child) in a.iter().enumerate() {
                    collect_leaves(child, &format!("{path}/{i}"), out);
                }
            }
            _ => out.push(String::from(path)),
        }
    }

    fn collect_all_paths(v: &Value, path: &str, out: &mut Vec<String>) {
        if !path.is_empty() {
            out.push(String::from(path));
        }
        match v {
            Value::Object(m) => {
                for (k, child) in m {
                    let mut next = String::from(path);
                    next.push('/');
                    push_esc(&mut next, k);
                    collect_all_paths(child, &next, out);
                }
            }
            Value::Array(a) => {
                for (i, child) in a.iter().enumerate() {
                    collect_all_paths(child, &format!("{path}/{i}"), out);
                }
            }
            _ => {}
        }
    }

    fn full_harmony_take() -> Value {
        json!({
            "kind": "take/1",
            "schema": "sg-take/4",
            "id": "made",
            "title": "public title",
            "harmony": {
                "root_midi": 57,
                "scale": [0, 2, 4, 5, 7, 9, 11],
                "lead": "nearest",
                "changes": {
                    "field": "temp",
                    "edges": [1.5, 3.5],
                    "modes": [
                        {"id": "m1", "root_offset": -2, "scale": [0, 2, 3, 5, 7, 8, 10], "bass_offset": -5},
                        {"id": "m2", "root_offset": 0, "scale": [0, 2, 4, 5, 7, 9, 11]},
                        {"id": "m3", "root_offset": 2, "scale": [0, 2, 4, 7, 9]}
                    ]
                },
                "progression": [
                    {"id": "c1", "from": "2024-01-01", "root_offset": 0, "scale": [0, 2, 4, 7, 9], "name": "opening", "bass_offset": -7}
                ],
                "loop": {
                    "field": "phase",
                    "edges": [2.5],
                    "measures": 2,
                    "guard": true,
                    "loops": [
                        {"id": "a", "degrees": [0, 3, 4]},
                        {"id": "b", "degrees": [5, 3, 0]}
                    ]
                }
            },
            "clock": {"step_seconds": 0.5, "play": ["2024-01-01", "2024-06-01"]},
            "mix": {"filter": {"drawn": {"points": [["2024-01-01", 0.5]]}}, "resonance": 0.2},
            "zz_unlisted": {"secret": 42}
        })
    }

    #[test]
    fn every_harmony_leaf_and_container_matches_uniquely() {
        let doc = full_harmony_take();
        let sch = schema();
        let all_rows: Vec<&str> = sch["rows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["path"].as_str().unwrap())
            .collect();
        let mut leaves = Vec::new();
        collect_leaves(&doc["harmony"], "/harmony", &mut leaves);
        for p in &leaves {
            let hits: Vec<_> = all_rows.iter().filter(|r| matches_pattern(r, p)).collect();
            assert_eq!(hits.len(), 1, "leaf {p} matched {} rows", hits.len());
        }
        let mut all = Vec::new();
        collect_all_paths(&doc["harmony"], "/harmony", &mut all);
        for p in &all {
            let hits: Vec<_> = all_rows.iter().filter(|r| matches_pattern(r, p)).collect();
            assert_eq!(hits.len(), 1, "path {p} matched {} rows", hits.len());
        }
        for r in all_rows
            .iter()
            .filter(|r| **r == "/harmony" || r.starts_with("/harmony/"))
        {
            assert!(
                all.iter().any(|p| matches_pattern(r, p)),
                "row {} never matched",
                r
            );
        }
    }

    #[test]
    fn sentences_and_lines_match_spec() {
        let rec = OpRecord {
            rev: 1,
            by: By::Person,
            ops: vec![Op::Replace {
                path: "/harmony/root_midi".into(),
                value: json!(62),
            }],
            inverse: vec![Op::Replace {
                path: "/harmony/root_midi".into(),
                value: json!(57),
            }],
            undo_of: None,
            undone: false,
        };
        let open = edit_entry(&rec, &Value::Null);
        assert_eq!(open["text"], "Harmony, root note: 57 to 62.");
        assert_eq!(open["lines"], json!(["replace /harmony/root_midi 62"]));

        let chosen = OpRecord {
            rev: 2,
            by: By::Person,
            ops: vec![Op::Replace {
                path: "/harmony/progression/@c1/from".into(),
                value: json!("2024-03-01"),
            }],
            inverse: vec![Op::Replace {
                path: "/harmony/progression/0/from".into(),
                value: json!("2024-01-01"),
            }],
            undo_of: None,
            undone: false,
        };
        let was = json!({"harmony": {"progression": [{"id": "c1", "from": "2024-01-01"}]}});
        let open = edit_entry(&chosen, &was);
        assert_eq!(
            open["text"],
            "Harmony, chord block c1, starts at: 2024-01-01 to 2024-03-01."
        );
        let scale = OpRecord {
            rev: 3,
            by: By::Person,
            ops: vec![Op::Replace {
                path: "/harmony/scale".into(),
                value: json!([0, 2, 3, 5, 7, 8, 10]),
            }],
            inverse: vec![Op::Replace {
                path: "/harmony/scale".into(),
                value: json!([0, 2, 4, 5, 7, 9, 11]),
            }],
            undo_of: None,
            undone: false,
        };
        assert_eq!(
            edit_entry(&scale, &Value::Null)["text"],
            "Harmony, scale: 0 2 4 5 7 9 11 to 0 2 3 5 7 8 10."
        );

        let track_doc =
            json!({"tracks": [{"id": "lake_cover", "name": "Lake cover", "strip": {"level": 1}}]});
        let track_level = OpRecord {
            rev: 4,
            by: By::Person,
            ops: vec![Op::Replace {
                path: "/tracks/@lake_cover/strip/level".into(),
                value: json!(0.8),
            }],
            inverse: vec![Op::Replace {
                path: "/tracks/0/strip/level".into(),
                value: json!(1),
            }],
            undo_of: None,
            undone: false,
        };
        let te = edit_entry(&track_level, &track_doc);
        assert_eq!(te["text"], "Track Lake cover, level: 1 to 0.8.");
        assert_eq!(
            te["lines"],
            json!(["replace /tracks/@lake_cover/strip/level 0.8"])
        );

        let unlisted = OpRecord {
            rev: 4,
            by: By::Agent,
            ops: vec![Op::Replace {
                path: "/zz_future/0/value".into(),
                value: json!(0.5),
            }],
            inverse: vec![Op::Replace {
                path: "/zz_future/0/value".into(),
                value: json!(1.0),
            }],
            undo_of: None,
            undone: false,
        };
        let e = edit_entry(&unlisted, &Value::Null);
        assert_eq!(e["text"], "Zz future changed.");
        assert_eq!(e["lines"], json!(["replace /zz_future/0/value 0.5"]));

        let add_loop = OpRecord {
            rev: 5,
            by: By::Person,
            ops: vec![Op::Add {
                path: "/harmony/loop".into(),
                value: json!({
                    "field": "phase",
                    "edges": [1234.5],
                    "measures": 2,
                    "guard": true,
                    "loops": [{"id": "a", "degrees": [0]}, {"id": "b", "degrees": [3]}]
                }),
            }],
            inverse: vec![Op::Remove {
                path: "/harmony/loop".into(),
            }],
            undo_of: None,
            undone: false,
        };
        let al_open = edit_entry(&add_loop, &Value::Null);
        assert_eq!(al_open["text"], "Harmony, chord loop added.");
        assert!(al_open["lines"][0].as_str().unwrap().contains("1234.5"));

        let rm_block = OpRecord {
            rev: 6,
            by: By::Person,
            ops: vec![Op::Remove {
                path: "/harmony/progression/@c2".into(),
            }],
            inverse: vec![Op::Add {
                path: "/harmony/progression/1".into(),
                value: json!({"id": "c2", "from": "SENTINEL_STEP", "root_offset": 5}),
            }],
            undo_of: None,
            undone: false,
        };
        assert_eq!(
            edit_entry(&rm_block, &Value::Null)["text"],
            "Harmony, chord block c2 removed."
        );

        let multi = OpRecord {
            rev: 7,
            by: By::Person,
            ops: vec![
                Op::Replace {
                    path: "/harmony/root_midi".into(),
                    value: json!(62),
                },
                Op::Replace {
                    path: "/harmony/lead".into(),
                    value: json!("nearest"),
                },
                Op::Replace {
                    path: "/harmony/scale".into(),
                    value: json!([0, 2, 4, 7, 9]),
                },
            ],
            inverse: vec![
                Op::Replace {
                    path: "/harmony/scale".into(),
                    value: json!([0, 2, 4, 5, 7, 9, 11]),
                },
                Op::Replace {
                    path: "/harmony/lead".into(),
                    value: json!("root"),
                },
                Op::Replace {
                    path: "/harmony/root_midi".into(),
                    value: json!(57),
                },
            ],
            undo_of: None,
            undone: false,
        };
        assert_eq!(
            edit_entry(&multi, &Value::Null)["text"],
            "Harmony, root note: 57 to 62, and 2 more changes."
        );

        let undo_rec = OpRecord {
            rev: 8,
            by: By::Person,
            ops: vec![Op::Replace {
                path: "/harmony/progression/0/from".into(),
                value: json!("SENTINEL_OLD"),
            }],
            inverse: vec![Op::Replace {
                path: "/harmony/progression/0/from".into(),
                value: json!("SENTINEL_NEW"),
            }],
            undo_of: Some(2),
            undone: false,
        };
        let u_open = edit_entry(&undo_rec, &Value::Null);
        assert_eq!(u_open["undo_of"], 2);
        assert!(u_open["text"].as_str().unwrap().starts_with("Undo: "));
        assert!(u_open["text"].as_str().unwrap().contains("SENTINEL_OLD"));
    }

    #[test]
    fn schema_has_expected_parts_and_optional_keys() {
        let s = schema();
        assert_eq!(
            s["parts"],
            json!([
                "kind",
                "schema",
                "id",
                "title",
                "origin",
                "made_with",
                "shapers",
                "clock",
                "harmony",
                "derive",
                "layers",
                "tracks",
                "bars",
                "exhibit",
                "words",
                "map",
                "sources",
                "loops",
                "scenes",
                "opening",
                "ending",
                "mix",
                "loop_span",
                "loop_on"
            ])
        );
        let rows = s["rows"].as_array().unwrap();
        let root = rows
            .iter()
            .find(|r| r["path"] == "/harmony/root_midi")
            .unwrap();
        assert_eq!(root["range"], json!([0, 96]));
        assert!(root.get("choices").is_none());
        assert!(root.get("read_only").is_none());
        let lead = rows.iter().find(|r| r["path"] == "/harmony/lead").unwrap();
        assert_eq!(lead["choices"], json!(["root", "nearest"]));
        assert!(lead.get("range").is_none());
        let deg = rows
            .iter()
            .find(|r| r["path"] == "/harmony/loop/loops/*/degrees/*")
            .unwrap();
        assert!(deg.get("range").is_none());
        let drawn_step = rows
            .iter()
            .find(|r| r["path"] == "/mix/filter/drawn/points/*/0")
            .unwrap();
        assert_eq!(drawn_step["origin"], "chosen");
        let drawn_val = rows
            .iter()
            .find(|r| r["path"] == "/mix/filter/drawn/points/*/1")
            .unwrap();
        assert_eq!(drawn_val["origin"], "setting");
        assert_eq!(drawn_val["range"], json!([0, 1]));
    }

    #[test]
    fn sentence_truncates_at_word_to_160_chars() {
        let long_name = "word ".repeat(50);
        let rec = OpRecord {
            rev: 1,
            by: By::Person,
            ops: vec![Op::Replace {
                path: "/harmony/progression/@c1/name".into(),
                value: json!(long_name.trim()),
            }],
            inverse: vec![Op::Replace {
                path: "/harmony/progression/0/name".into(),
                value: json!("short"),
            }],
            undo_of: None,
            undone: false,
        };
        let text = edit_entry(&rec, &Value::Null)["text"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(text.chars().count() <= 160, "len={}", text.chars().count());
        assert!(text.ends_with('…'), "{text}");
    }
}
