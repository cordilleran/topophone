//! A computed source: the sun's altitude by site and time step, and day length by site and day.
//! The solar position is NOAA's low-precision series (Meeus, Astronomical Algorithms, ch. 25),
//! written here, no new crate. Every field says it is computed, not observed. Geometric altitude
//! of the sun's centre: no refraction, no terrain. Sunrise and sunset are the centre crossing
//! -0.833 degrees (refraction 0.567 plus the sun's half-width 0.266). Times are UTC.
use crate::{cal, check};
use serde_json::{Value, json};

/// The most time-stamped steps a take takes (the studio's limit).
pub const MAX_TAKE_STEPS: usize = 8_192;
pub const SUNRISE: f64 = -0.833;
const METHOD: &str = "Meeus ch. 25 low-precision solar position, as NOAA; geometric altitude, no refraction, no terrain";
/// Day length is timed at the standard -0.833 degree horizon, which allows for refraction and the
/// sun's half-width; there is still no terrain.
const DAYLENGTH_METHOD: &str = "Meeus ch. 25 low-precision solar position, as NOAA; sunrise and sunset at -0.833 degrees (refraction and the sun's half-width), no terrain";
const LICENCE: &str = "CC BY 4.0 (this project)";
const CREDIT: &str = "Computed by the Topophone data utility (sgu sun); not observed";

/// Declination (degrees) and equation of time (minutes) at a Julian date.
pub fn position(jd: f64) -> (f64, f64) {
    let t = (jd - 2_451_545.0) / 36_525.0;
    let l0 = (280.46646 + t * (36000.76983 + 0.0003032 * t)).rem_euclid(360.0);
    let m = 357.52911 + t * (35999.05029 - 0.0001537 * t);
    let e = 0.016708634 - t * (0.000042037 + 0.0000001267 * t);
    let mr = m.to_radians();
    let c = mr.sin() * (1.914602 - t * (0.004817 + 0.000014 * t))
        + (2.0 * mr).sin() * (0.019993 - 0.000101 * t)
        + (3.0 * mr).sin() * 0.000289;
    let omega = 125.04 - 1934.136 * t;
    let lam = l0 + c - 0.00569 - 0.00478 * omega.to_radians().sin();
    let eps0 = 23.0 + (26.0 + (21.448 - t * (46.815 + t * (0.00059 - t * 0.001813))) / 60.0) / 60.0;
    let eps = eps0 + 0.00256 * omega.to_radians().cos();
    let decl = (eps.to_radians().sin() * lam.to_radians().sin())
        .asin()
        .to_degrees();
    let y = (eps.to_radians() / 2.0).tan().powi(2);
    let l0r = l0.to_radians();
    let eot = 4.0
        * (y * (2.0 * l0r).sin() - 2.0 * e * mr.sin() + 4.0 * e * y * mr.sin() * (2.0 * l0r).cos()
            - 0.5 * y * y * (4.0 * l0r).sin()
            - 1.25 * e * e * (2.0 * mr).sin())
        .to_degrees();
    (decl, eot)
}

/// Julian date of a UTC instant given in minutes since 1970-01-01 00:00.
fn jd(minutes: f64) -> f64 {
    2_440_587.5 + minutes / 1440.0
}

/// The sun's altitude in degrees at a site and a UTC instant (minutes since 1970).
pub fn altitude(lat: f64, lon: f64, minutes: f64) -> f64 {
    altitude_from(lat, lon, minutes, position(jd(minutes)))
}

/// The altitude from the sun's declination and equation of time at that instant, so a run over
/// many sites computes the sun's position once a time step, not once a site and step.
fn altitude_from(lat: f64, lon: f64, minutes: f64, (decl, eot): (f64, f64)) -> f64 {
    let tst = (minutes.rem_euclid(1440.0) + eot + 4.0 * lon).rem_euclid(1440.0);
    let h = (tst / 4.0 - 180.0).to_radians();
    let (la, de) = (lat.to_radians(), decl.to_radians());
    let s = la.sin() * de.sin() + la.cos() * de.cos() * h.cos();
    s.clamp(-1.0, 1.0).asin().to_degrees()
}

/// Apparent solar time in hours (0 to 24) at a UTC instant and longitude.
pub fn solar_hours(lon: f64, minutes: f64) -> f64 {
    let (_, eot) = position(jd(minutes));
    (minutes.rem_euclid(1440.0) + eot + 4.0 * lon).rem_euclid(1440.0) / 60.0
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum State {
    Normal,
    PolarDay,
    PolarNight,
    /// The sun crosses on one side only within the day's window (the edge of polar day or night).
    Edge,
}

#[derive(Debug, Clone, Copy)]
pub struct Day {
    /// UTC minutes since 1970 of sunrise and sunset; None when the sun does not cross.
    pub rise: Option<f64>,
    pub set: Option<f64>,
    pub state: State,
    /// Hours the sun's centre is above -0.833 degrees within the 24 h around solar noon.
    pub hours: f64,
}

fn bisect(lat: f64, lon: f64, mut lo: f64, mut hi: f64) -> f64 {
    // The sign of (altitude - SUNRISE) differs at the two ends.
    let up_lo = altitude(lat, lon, lo) > SUNRISE;
    for _ in 0..50 {
        let mid = 0.5 * (lo + hi);
        if (altitude(lat, lon, mid) > SUNRISE) == up_lo {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    0.5 * (lo + hi)
}

/// Sunrise, sunset and day length for the day (a day number since 1970) around the site's solar
/// noon: the 24 hours from solar midnight to solar midnight.
pub fn day(lat: f64, lon: f64, z: i64) -> Day {
    let mut noon = z as f64 * 1440.0 + 720.0 - 4.0 * lon;
    for _ in 0..3 {
        noon = z as f64 * 1440.0 + 720.0 - 4.0 * lon - position(jd(noon)).1;
    }
    let (a, b) = (noon - 720.0, noon + 720.0);
    let (up_noon, up_a, up_b) = (
        altitude(lat, lon, noon) > SUNRISE,
        altitude(lat, lon, a) > SUNRISE,
        altitude(lat, lon, b) > SUNRISE,
    );
    if !up_noon {
        // Near the poles on a day the declination crosses the horizon, the sun can be up at a
        // solar midnight and down at noon: time the crossing on that side.
        let set = up_a.then(|| bisect(lat, lon, a, noon));
        let rise = up_b.then(|| bisect(lat, lon, noon, b));
        let hours = (set.map_or(0.0, |s| s - a) + rise.map_or(0.0, |r| b - r)) / 60.0;
        return Day {
            rise,
            set,
            state: if up_a || up_b {
                State::Edge
            } else {
                State::PolarNight
            },
            hours,
        };
    }
    let rise = (!up_a).then(|| bisect(lat, lon, a, noon));
    let set = (!up_b).then(|| bisect(lat, lon, noon, b));
    let (state, hours) = match (rise, set) {
        (None, None) => (State::PolarDay, 24.0),
        (r, s) => (
            if r.is_some() && s.is_some() {
                State::Normal
            } else {
                State::Edge
            },
            (s.unwrap_or(b) - r.unwrap_or(a)) / 60.0,
        ),
    };
    Day {
        rise,
        set,
        state,
        hours,
    }
}

#[derive(Debug, Clone)]
pub struct Site {
    pub id: String,
    pub name: String,
    pub lat: f64,
    pub lon: f64,
}

fn site_id(lat: f64, lon: f64) -> String {
    let f = |v: f64, p: char, n: char| {
        format!(
            "{}{}",
            if v < 0.0 { n } else { p },
            format!("{:.2}", v.abs())
                .trim_end_matches('0')
                .trim_end_matches('.')
                .replace('.', "p")
        )
    };
    format!("sun_{}_{}", f(lat, 'n', 's'), f(lon, 'e', 'w'))
}

fn make_site(lat: f64, lon: f64, id: Option<&str>, name: Option<&str>) -> Result<Site, String> {
    if !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lon) {
        return Err(format!(
            "site {lat},{lon}: latitude within 90, longitude within 180"
        ));
    }
    let id = id.map_or_else(|| site_id(lat, lon), str::to_string);
    let name = name.map_or_else(
        || {
            let h =
                |v: f64, p: char, n: char| format!("{} {}", v.abs(), if v < 0.0 { n } else { p });
            format!(
                "Sun at {}, {} (computed)",
                h(lat, 'N', 'S'),
                h(lon, 'E', 'W')
            )
        },
        str::to_string,
    );
    Ok(Site { id, name, lat, lon })
}

/// Sites from a list `lat,lon;lat,lon` or a file: a JSON array of `{id, name, lat, lon}`, a
/// source file (its descriptor's sites), or text lines `lat,lon`.
pub fn sites(arg: &str) -> Result<Vec<Site>, String> {
    let text = if std::path::Path::new(arg).is_file() {
        std::fs::read_to_string(arg).map_err(|e| format!("{arg}: {e}"))?
    } else {
        arg.replace(';', "\n")
    };
    let t = text.trim_start();
    let mut out = Vec::new();
    if t.starts_with('[') || t.starts_with('{') {
        let v: Value = serde_json::from_str(&text).map_err(|e| format!("{arg}: {e}"))?;
        let arr = if v.is_array() {
            &v
        } else {
            &v["descriptor"]["sites"]
        };
        for s in arr.as_array().ok_or("no sites array in the file")? {
            let (Some(la), Some(lo)) = (s["lat"].as_f64(), s["lon"].as_f64()) else {
                return Err("every site needs a numeric lat and lon".into());
            };
            out.push(make_site(la, lo, s["id"].as_str(), s["name"].as_str())?);
        }
    } else {
        for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
            let p: Vec<&str> = line.split(',').map(str::trim).collect();
            let num = |i: usize| p.get(i).and_then(|x| x.parse::<f64>().ok());
            let (Some(la), Some(lo), 2) = (num(0), num(1), p.len()) else {
                return Err(format!("{line:?} is not a site like 49.5,-100"));
            };
            out.push(make_site(la, lo, None, None)?);
        }
    }
    if out.is_empty() {
        return Err("no sites".into());
    }
    let mut seen = std::collections::BTreeSet::new();
    for s in &out {
        if !seen.insert(s.id.clone()) {
            return Err(format!("site id {:?} is used twice", s.id));
        }
    }
    Ok(out)
}

/// The flags `sgu sun` takes, each followed by its value.
const FLAGS: [&str; 7] = [
    "--sites",
    "--start",
    "--end",
    "--step",
    "--out",
    "--id",
    "--daylength",
];

/// Every argument after `sun` is a known flag followed by its value: an unknown flag, or a flag
/// with no value, is an error naming it.
pub fn check_flags(args: &[String]) -> Result<(), String> {
    let mut k = 0;
    while k < args.len() {
        if !FLAGS.contains(&args[k].as_str()) {
            return Err(format!("sgu sun does not take {}", args[k]));
        }
        if args.get(k + 1).is_none_or(|v| v.starts_with("--")) {
            return Err(format!("{} needs a value", args[k]));
        }
        k += 2;
    }
    Ok(())
}

/// A UTC instant `YYYY-MM-DD` or `YYYY-MM-DDTHH:MM` to minutes since 1970.
pub fn parse_time(s: &str) -> Result<i64, String> {
    let bad = || format!("{s:?} is not a time like 2026-06-21 or 2026-06-21T06:30 (UTC)");
    let (d, t) = s.split_once('T').unwrap_or((s, "00:00"));
    let z = cal::parse_date(d)?;
    let (h, m) = t.split_once(':').ok_or_else(bad)?;
    let (h, m): (i64, i64) = (h.parse().map_err(|_| bad())?, m.parse().map_err(|_| bad())?);
    if !(0..24).contains(&h) || !(0..60).contains(&m) {
        return Err(bad());
    }
    Ok(z * 1440 + h * 60 + m)
}

/// A step in minutes: a number of minutes, `hour` or `day`.
pub fn parse_step(s: &str) -> Result<i64, String> {
    match s {
        "hour" => Ok(60),
        "day" => Ok(1440),
        _ => s
            .parse::<i64>()
            .ok()
            .filter(|m| *m >= 1)
            .ok_or_else(|| format!("step is a number of minutes, hour or day, not {s:?}")),
    }
}

/// The number of steps from `start` (included) to `end` (not), in minutes.
pub fn steps(start: i64, end: i64, step: i64) -> usize {
    ((end - start + step - 1) / step).max(0) as usize
}

pub struct Request {
    pub sites: Vec<Site>,
    pub start: i64,
    pub end: i64,
    pub step: i64,
    pub out: String,
    pub id: String,
    pub daylength: Option<String>,
}

fn attrs(long_name: &str, inputs: &str, made: &str, method: &str) -> Value {
    json!({"long_name": long_name, "licence": LICENCE, "credit": CREDIT, "made": made,
           "method": method, "inputs": inputs})
}

fn r4(x: f64) -> f64 {
    (x * 1e4).round() / 1e4
}

/// Writes the source (and the day-length source), checks each as the studio will, and returns the
/// reports and a line on polar days and nights.
pub fn sun(r: &Request) -> Result<Vec<Value>, String> {
    if r.end <= r.start {
        return Err("--end is after --start (the end instant is not included)".into());
    }
    let steps = steps(r.start, r.end, r.step);
    if steps > 5_000_000 / r.sites.len() {
        return Err(format!(
            "{steps} steps by {} sites is more than the studio takes in a file",
            r.sites.len()
        ));
    }
    let origin = r.start.div_euclid(1440);
    let origin_min = origin * 1440;
    let times: Vec<i64> = (0..steps as i64).map(|k| r.start + k * r.step).collect();
    let when = format!(
        "{} to {} UTC, every {} min",
        fmt(r.start),
        fmt(r.end),
        r.step
    );
    // Site-major, flat: the file's [site, time] layout. The sun's position depends on the time
    // only, so it is computed once a step.
    let pos: Vec<(f64, f64)> = times.iter().map(|t| position(jd(*t as f64))).collect();
    let alt: Vec<Value> = r
        .sites
        .iter()
        .flat_map(|s| {
            times
                .iter()
                .zip(&pos)
                .map(|(t, p)| json!(r4(altitude_from(s.lat, s.lon, *t as f64, *p))))
        })
        .collect();
    let site_json: Vec<Value> = r
        .sites
        .iter()
        .map(|s| json!({"id": s.id, "name": s.name, "lat": s.lat, "lon": s.lon}))
        .collect();
    let write = |path: &str, file: Value| -> Result<Value, String> {
        let tmp = std::path::Path::new(path).with_extension("checking.json");
        std::fs::write(
            &tmp,
            serde_json::to_string(&file).map_err(|e| e.to_string())?,
        )
        .map_err(|e| format!("{}: {e}", tmp.display()))?;
        let report = check::check(&[tmp.to_string_lossy().to_string()]);
        if report["ok"] != json!(true) {
            let _ = std::fs::remove_file(&tmp);
            return Err(format!(
                "the studio would refuse the result, so nothing was written:\n{}",
                check::words(&report)
            ));
        }
        std::fs::rename(&tmp, path).map_err(|e| e.to_string())?;
        let mut report = report;
        report["files"][0]["path"] = json!(path);
        Ok(report)
    };
    let mut reports = Vec::new();
    let about = format!(
        "Computed, not observed: the sun's altitude in degrees above the horizon at {} sites, {when}. Modelled from latitude, longitude and UTC time by `sgu sun` ({METHOD}). Negative is below the horizon.",
        r.sites.len()
    );
    let file = json!({"schema": "sg-source-json/2", "about": about, "descriptor": {
        "id": r.id, "kind": "sg-source-json", "dims": {"site": r.sites.len(), "time": steps},
        "variables": {
            "time": {"dims": ["time"], "dtype": "f64", "units": format!("minutes since {}", cal::ymd(origin)), "attributes": {"calendar": "standard"}},
            "sun_altitude": {"dims": ["site", "time"], "dtype": "f64", "units": "degree",
                "attributes": attrs("sun altitude above the horizon (computed, modelled, not observed)",
                    "latitude, longitude, UTC time", "sun_altitude", METHOD)}},
        "site_dim": "site", "sites": site_json},
        "arrays": {"time": times.iter().map(|t| json!(t - origin_min)).collect::<Vec<_>>(), "sun_altitude": alt}});
    let mut report = write(&r.out, file)?;
    if steps > MAX_TAKE_STEPS {
        report["notes"] = json!([format!(
            "{steps} steps: a take takes at most {MAX_TAKE_STEPS} time-stamped steps, so use a longer step or a shorter window for one take"
        )]);
    }
    reports.push(report);
    if let Some(dl) = &r.daylength {
        let last = (r.end - 1).div_euclid(1440);
        let days: Vec<i64> = (origin..=last).collect();
        let mut notes = Vec::new();
        let mut vals = Vec::new();
        for s in &r.sites {
            let mut row = Vec::new();
            let (mut pd, mut pn, mut ed) = (0, 0, 0);
            for z in &days {
                let d = day(s.lat, s.lon, *z);
                match d.state {
                    State::PolarDay => pd += 1,
                    State::PolarNight => pn += 1,
                    State::Edge => ed += 1,
                    State::Normal => {}
                }
                row.push(json!(r4(d.hours)));
            }
            if pd + pn + ed > 0 {
                notes.push(format!(
                    "latitude {}: {pd} polar-day, {pn} polar-night, {ed} edge days",
                    s.lat
                ));
            }
            vals.extend(row);
        }
        let mut about = format!(
            "Computed, not observed: hours the sun's centre is above -0.833 degrees at {} sites, {} to {} (UTC dates), in the 24 h from solar midnight to solar midnight, by `sgu sun` ({DAYLENGTH_METHOD}). 24 is polar day, 0 is polar night.",
            r.sites.len(),
            cal::ymd(origin),
            cal::ymd(last)
        );
        if !notes.is_empty() {
            about.push_str(&format!(" No crossing on some days: {}.", notes.join("; ")));
        }
        let file = json!({"schema": "sg-source-json/2", "about": about, "descriptor": {
            "id": format!("{}_daylength", r.id), "kind": "sg-source-json", "dims": {"site": r.sites.len(), "time": days.len()},
            "variables": {
                "time": {"dims": ["time"], "dtype": "f64", "units": format!("days since {}", cal::ymd(origin)), "attributes": {"calendar": "standard"}},
                "daylength": {"dims": ["site", "time"], "dtype": "f64", "units": "h",
                    "attributes": attrs("modelled day length (computed, not observed)",
                        "latitude, longitude, date", "daylength", DAYLENGTH_METHOD)}},
            "site_dim": "site", "sites": r.sites.iter().map(|s| json!({"id": s.id, "name": s.name, "lat": s.lat, "lon": s.lon})).collect::<Vec<_>>()},
            "arrays": {"time": (0..days.len()).map(|k| json!(k)).collect::<Vec<_>>(), "daylength": vals}});
        reports.push(write(dl, file)?);
    }
    Ok(reports)
}

fn fmt(minutes: i64) -> String {
    let z = minutes.div_euclid(1440);
    let m = minutes.rem_euclid(1440);
    format!("{}T{:02}:{:02}", cal::ymd(z), m / 60, m % 60)
}
