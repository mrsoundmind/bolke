//! Names from the call (design/wireframes/MeetingNames.dc.html).
//!
//! The Bolke browser add-on watches a Google Meet call and tells Bolke who is
//! in it and whose tile lights up while they talk. Bolke listens for that on
//! 127.0.0.1 only, keeps it while a meeting is recording, and saves it beside
//! the recording. After the meeting, each voice gets the name whose talking
//! lines up with it (see `managers::notes::name_from_call`).

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use log::{debug, info, warn};
use serde::{Deserialize, Serialize};

/// The add-on sends its news here.
pub const PORT: u16 = 47_213;
/// Nothing the add-on sends is anywhere near this big.
const MAX_BODY: usize = 256 * 1024;
const SIDECAR_SUFFIX: &str = ".call-names.json";

/// One stretch of someone talking, in ms from the recording's start.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Speech {
    pub name: String,
    pub start_ms: i64,
    pub end_ms: i64,
}

/// What the call showed during one meeting.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CallNames {
    /// "meet" for Google Meet.
    pub platform: String,
    /// Everyone the call listed, in the order first seen.
    pub people: Vec<String>,
    /// The name the call shows for this computer's user.
    pub self_name: Option<String>,
    pub speaking: Vec<Speech>,
}

/// What the add-on sends, every couple of seconds during a call.
#[derive(Debug, Deserialize)]
struct Report {
    platform: String,
    #[serde(default)]
    people: Vec<String>,
    #[serde(default, rename = "self")]
    self_name: Option<String>,
    /// Finished stretches of talking, in ms since the Unix epoch.
    #[serde(default)]
    speaking: Vec<ReportSpeech>,
}

/// What the add-on sends when it starts: the names its browser gives itself.
#[derive(Debug, Default, Deserialize)]
struct Hello {
    #[serde(default)]
    brands: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct ReportSpeech {
    name: String,
    start: i64,
    end: i64,
}

struct Collecting {
    /// Unix ms when the recording started.
    started_ms: i64,
    sidecar: PathBuf,
    names: CallNames,
}

static COLLECTING: Mutex<Option<Collecting>> = Mutex::new(None);

fn collecting() -> std::sync::MutexGuard<'static, Option<Collecting>> {
    COLLECTING.lock().unwrap_or_else(|e| e.into_inner())
}

/// Where a recording's names are kept.
pub fn sidecar_for(wav: &Path) -> PathBuf {
    let name = wav
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    wav.with_file_name(format!("{name}{SIDECAR_SUFFIX}"))
}

/// Starts keeping what the add-on reports, for the recording at `wav`.
pub fn begin(wav: &Path, started_ms: i64) {
    *collecting() = Some(Collecting {
        started_ms,
        sidecar: sidecar_for(wav),
        names: CallNames::default(),
    });
}

/// Stops keeping reports. What came in is already on disk.
pub fn end() {
    let ended = collecting().take();
    let from_addon = ended
        .as_ref()
        .is_some_and(|c| !c.names.platform.is_empty() && !c.names.platform.starts_with("screen"));
    crate::browser_addon::meeting_ended(from_addon);
    if let Some(c) = ended {
        if !c.names.people.is_empty() {
            let tidied = tidy(&c.names);
            info!(
                "Names from the call: {} people ({} readings), {} stretches of talking",
                tidied.people.len(),
                c.names.people.len(),
                c.names.speaking.len()
            );
        }
    }
}

/// The names saved beside a recording, if the add-on sent any.
pub fn load(wav: &Path) -> Option<CallNames> {
    let text = std::fs::read_to_string(sidecar_for(wav)).ok()?;
    serde_json::from_str(&text).ok()
}

/// The same call, with each person under one name.
///
/// Names read off the call window come in pieces and misspellings:
/// "ita Kapoor" and "Anita Kap or" for one Anita Kapoor. Each
/// reading is put with the longer name it is a piece of, or nearly is, and
/// the group takes its most-read full spelling. A piece that fits two
/// different people ("Kapoor" for two Kapoors) stays apart. Names
/// nobody was seen talking under are dropped when they came off the screen,
/// where they may be any text on it.
pub fn tidy(call: &CallNames) -> CallNames {
    // Every reading, with how often it was read and how long it talked.
    struct Reading {
        name: String,
        plain: String,
        votes: u32,
        talk_ms: i64,
    }
    let mut readings: Vec<Reading> = Vec::new();
    let mut add = |name: &str, votes: u32, talk_ms: i64| {
        let name = name.trim();
        let plain = plain(name);
        if plain.chars().filter(|c| c.is_alphabetic()).count() < 2 {
            return;
        }
        match readings.iter_mut().find(|r| r.name == name) {
            Some(r) => {
                r.votes += votes;
                r.talk_ms += talk_ms;
            }
            None => readings.push(Reading {
                name: name.to_string(),
                plain,
                votes,
                talk_ms,
            }),
        }
    };
    for name in call.people.iter().chain(call.self_name.iter()) {
        add(name, 1, 0);
    }
    for s in &call.speaking {
        add(&s.name, 1, (s.end_ms - s.start_ms).max(0));
    }

    // Names seen talking first, longest first, so pieces find the full
    // names already grouped. Names only seen (any text on the screen, when
    // it came from the screen) may then lend a group a better spelling,
    // never start one others join.
    let len = |r: &Reading| r.plain.chars().count();
    readings.sort_by(|a, b| {
        (b.talk_ms > 0)
            .cmp(&(a.talk_ms > 0))
            .then(len(b).cmp(&len(a)))
            .then(b.votes.cmp(&a.votes))
    });
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for (i, r) in readings.iter().enumerate() {
        let fits: Vec<usize> = groups
            .iter()
            .enumerate()
            .filter(|(_, g)| {
                let talked = readings[g[0]].talk_ms > 0;
                let longest = g.iter().map(|&j| len(&readings[j])).max().unwrap_or(0);
                talked
                    && (r.talk_ms > 0 || len(r) <= longest + 4)
                    && g.iter().any(|&j| same_name(&r.plain, &readings[j].plain))
            })
            .map(|(k, _)| k)
            .collect();
        match fits.as_slice() {
            [one] => groups[*one].push(i),
            _ => groups.push(vec![i]),
        }
    }

    // Each group's spelling: a full one, not a piece of another, read
    // most often.
    let from_screen = call.platform.starts_with("screen");
    let mut spelling: Vec<(String, String)> = Vec::new(); // reading -> name
    let mut people: Vec<String> = Vec::new();
    for g in &groups {
        let talked: i64 = g.iter().map(|&j| readings[j].talk_ms).sum();
        if from_screen && talked == 0 {
            continue;
        }
        let longest = g.iter().map(|&j| len(&readings[j])).max().unwrap_or(0);
        let full: Vec<usize> = g
            .iter()
            .copied()
            .filter(|&j| len(&readings[j]) * 100 >= longest * 85)
            .collect();
        let whole = |j: usize| {
            !full
                .iter()
                .any(|&k| k != j && readings[k].plain.contains(&readings[j].plain))
        };
        let Some(best) = full
            .iter()
            .copied()
            .max_by_key(|&j| (whole(j), readings[j].votes, readings[j].talk_ms))
        else {
            continue;
        };
        let name = readings[best].name.clone();
        for &j in g {
            spelling.push((readings[j].name.clone(), name.clone()));
        }
        people.push(name);
    }
    let renamed = |name: &str| {
        spelling
            .iter()
            .find(|(from, _)| from == name.trim())
            .map(|(_, to)| to.clone())
    };

    // Keep the call's own order of people.
    let mut ordered: Vec<String> = Vec::new();
    let in_order = call
        .people
        .iter()
        .chain(call.speaking.iter().map(|s| &s.name));
    for name in in_order {
        if let Some(to) = renamed(name) {
            if !ordered.contains(&to) {
                ordered.push(to);
            }
        }
    }
    for name in people {
        if !ordered.contains(&name) {
            ordered.push(name);
        }
    }

    // Two readings of one person talking at once count once.
    let mut speaking: Vec<Speech> = call
        .speaking
        .iter()
        .filter_map(|s| {
            Some(Speech {
                name: renamed(&s.name)?,
                start_ms: s.start_ms,
                end_ms: s.end_ms,
            })
        })
        .collect();
    speaking.sort_by(|a, b| a.name.cmp(&b.name).then(a.start_ms.cmp(&b.start_ms)));
    let mut joined: Vec<Speech> = Vec::new();
    for s in speaking {
        match joined.last_mut() {
            Some(last) if last.name == s.name && s.start_ms <= last.end_ms => {
                last.end_ms = last.end_ms.max(s.end_ms);
            }
            _ => joined.push(s),
        }
    }
    joined.sort_by_key(|s| s.start_ms);
    let joined = without_crowds(joined);

    CallNames {
        platform: call.platform.clone(),
        self_name: call.self_name.as_deref().and_then(renamed),
        people: ordered,
        speaking: joined,
    }
}

/// More people than this "talking" at once is the call's layout lighting
/// every tile, not talk.
const MAX_TALKING: usize = 3;

/// Drops stretches spent mostly in a crowd: when more than `MAX_TALKING`
/// people "talk" at once, the call framed every tile (an older add-on, or a
/// layout it didn't know), and those moments say nothing about who talked.
fn without_crowds(speaking: Vec<Speech>) -> Vec<Speech> {
    let crowded_ms = |s: &Speech| -> i64 {
        // Every moment another person starts or stops inside this stretch.
        let mut edges: Vec<i64> = vec![s.start_ms, s.end_ms];
        for o in &speaking {
            for t in [o.start_ms, o.end_ms] {
                if t > s.start_ms && t < s.end_ms {
                    edges.push(t);
                }
            }
        }
        edges.sort_unstable();
        edges.dedup();
        edges
            .windows(2)
            .filter(|w| {
                let mid = (w[0] + w[1]) / 2;
                let mut names: Vec<&str> = speaking
                    .iter()
                    .filter(|o| o.start_ms <= mid && mid < o.end_ms)
                    .map(|o| o.name.as_str())
                    .collect();
                names.sort_unstable();
                names.dedup();
                names.len() > MAX_TALKING
            })
            .map(|w| w[1] - w[0])
            .sum()
    };
    let keep: Vec<bool> = speaking
        .iter()
        .map(|s| crowded_ms(s) * 2 < (s.end_ms - s.start_ms).max(1))
        .collect();
    speaking
        .into_iter()
        .zip(keep)
        .filter_map(|(s, keep)| keep.then_some(s))
        .collect()
}

/// A name lower-cased, with only letters, digits and single spaces.
fn plain(name: &str) -> String {
    name.chars()
        .map(|c| {
            if c.is_alphanumeric() {
                c.to_lowercase().next().unwrap_or(c)
            } else {
                ' '
            }
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Fewest letters to change, add or drop to make `piece` match some
/// stretch of `whole`.
fn edits_to_fit(piece: &str, whole: &str) -> usize {
    let piece: Vec<char> = piece.chars().collect();
    let whole: Vec<char> = whole.chars().collect();
    // Row j: cost of matching all of `piece` so far, ending at whole[j].
    let mut row = vec![0usize; whole.len() + 1];
    for (i, &p) in piece.iter().enumerate() {
        let mut next = vec![i + 1; whole.len() + 1];
        for (j, &w) in whole.iter().enumerate() {
            let swap = row[j] + usize::from(p != w);
            next[j + 1] = swap.min(row[j + 1] + 1).min(next[j] + 1);
        }
        row = next;
    }
    row.into_iter().min().unwrap_or(0)
}

/// Whether two plain readings are one name: nearly the same throughout, or
/// the shorter nearly a piece of the longer.
fn same_name(a: &str, b: &str) -> bool {
    let (short, long) = if a.chars().count() <= b.chars().count() {
        (a, b)
    } else {
        (b, a)
    };
    let (n, m) = (short.chars().count(), long.chars().count());
    if n < 3 {
        return false;
    }
    // About one wrong letter in six.
    if strsim::levenshtein(short, long) * 6 <= m {
        return true;
    }
    // A short piece only as whole words ("Priya" of "Priya Sharma", not
    // "Dev" of "Devika"), save the first letter or two the screen may cut
    // off ("nita" of "Anita"). A longer piece may be cut anywhere.
    if n < 6 {
        return whole_words_in(short, long);
    }
    edits_to_fit(short, long) * 6 <= n
}

/// Whether `piece` sits in `whole` ending where a word ends and starting
/// at most two letters into a word.
fn whole_words_in(piece: &str, whole: &str) -> bool {
    let piece: Vec<char> = piece.chars().collect();
    let whole: Vec<char> = format!(" {whole} ").chars().collect();
    (1..whole.len().saturating_sub(piece.len()))
        .filter(|&i| whole[i..i + piece.len()] == piece[..])
        .any(|i| {
            whole[i + piece.len()] == ' ' && (1..=3).any(|back| i >= back && whole[i - back] == ' ')
        })
}

/// Deletes the names saved beside a recording.
pub fn remove(wav: &Path) {
    let _ = std::fs::remove_file(sidecar_for(wav));
}

/// Whether a meeting is recording and nothing but the screen has told
/// Bolke names yet (the add-on, when there, is better).
pub fn wants_screen() -> bool {
    collecting()
        .as_ref()
        .is_some_and(|c| c.names.platform.is_empty() || c.names.platform.starts_with("screen"))
}

/// Adds what Bolke saw in the call window: `speaking` holds stretches of
/// talking in ms since the Unix epoch.
pub fn add_from_screen(app: &str, people: Vec<String>, speaking: Vec<(String, i64, i64)>) -> bool {
    take_report(Report {
        platform: format!("screen-{app}"),
        people,
        self_name: None,
        speaking: speaking
            .into_iter()
            .map(|(name, start, end)| ReportSpeech { name, start, end })
            .collect(),
    })
}

/// Adds a report to the meeting being recorded. Returns whether one is.
fn take_report(report: Report) -> bool {
    let mut guard = collecting();
    let Some(c) = guard.as_mut() else {
        return false;
    };
    let names = &mut c.names;
    names.platform = report.platform;
    if let Some(me) = report.self_name.filter(|n| !n.trim().is_empty()) {
        names.self_name = Some(me);
    }
    for person in report.people {
        let person = person.trim().to_string();
        if !person.is_empty() && !names.people.contains(&person) {
            names.people.push(person);
        }
    }
    for s in report.speaking {
        let start_ms = s.start - c.started_ms;
        let end_ms = s.end - c.started_ms;
        // Talk from before the recording started doesn't count.
        if end_ms <= 0 || end_ms <= start_ms || s.name.trim().is_empty() {
            continue;
        }
        let name = s.name.trim().to_string();
        if !names.people.contains(&name) {
            names.people.push(name.clone());
        }
        names.speaking.push(Speech {
            name,
            start_ms: start_ms.max(0),
            end_ms,
        });
    }
    match serde_json::to_string(names) {
        Ok(json) => {
            if let Err(e) = std::fs::write(&c.sidecar, json) {
                warn!("Couldn't save the names from the call: {e}");
            }
        }
        Err(e) => warn!("Couldn't save the names from the call: {e}"),
    }
    true
}

/// Listens for the add-on on 127.0.0.1, for as long as Bolke runs.
pub fn listen() {
    std::thread::spawn(|| {
        let listener = match TcpListener::bind(("127.0.0.1", PORT)) {
            Ok(l) => l,
            Err(e) => {
                warn!("Names from the call are off: can't listen on port {PORT}: {e}");
                return;
            }
        };
        debug!("Listening for the Bolke add-on on 127.0.0.1:{PORT}");
        for stream in listener.incoming().flatten() {
            if let Err(e) = answer(stream) {
                debug!("A request from the add-on failed: {e}");
            }
        }
    });
}

/// Handles one request. Only the Bolke add-on (an extension page, never a
/// website) may report; anyone may ask if Bolke is there.
fn answer(stream: TcpStream) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut request_line = String::new();
    reader.read_line(&mut request_line)?;
    let mut length = 0usize;
    let mut origin = String::new();
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line)? == 0 || line.trim().is_empty() {
            break;
        }
        if let Some((key, value)) = line.split_once(':') {
            match key.trim().to_ascii_lowercase().as_str() {
                "content-length" => length = value.trim().parse().unwrap_or(0),
                "origin" => origin = value.trim().to_string(),
                _ => {}
            }
        }
    }
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let path = parts.next().unwrap_or("");
    let from_addon =
        origin.starts_with("chrome-extension://") || origin.starts_with("moz-extension://");

    let (status, body) = match (method, path) {
        ("GET", "/bolke") => ("200 OK", status_json()),
        ("POST", "/call" | "/hello") if !from_addon => ("403 Forbidden", "{}".to_string()),
        ("POST", "/call" | "/hello") if length > MAX_BODY => {
            ("413 Payload Too Large", "{}".to_string())
        }
        ("POST", "/hello") => {
            let mut body = vec![0u8; length];
            reader.read_exact(&mut body)?;
            let hello: Hello = serde_json::from_slice(&body).unwrap_or_default();
            crate::browser_addon::hello(&hello.brands);
            ("200 OK", status_json())
        }
        ("POST", "/call") => {
            let mut body = vec![0u8; length];
            reader.read_exact(&mut body)?;
            match serde_json::from_slice::<Report>(&body) {
                Ok(report) => {
                    crate::browser_addon::hello(&[]);
                    take_report(report);
                    ("200 OK", status_json())
                }
                Err(_) => ("400 Bad Request", "{}".to_string()),
            }
        }
        _ => ("404 Not Found", "{}".to_string()),
    };
    let mut stream = stream;
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )?;
    stream.flush()
}

fn status_json() -> String {
    let recording = collecting().is_some();
    format!(r#"{{"app":"bolke","recording":{recording}}}"#)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_are_kept_relative_to_the_recording() {
        let dir = std::env::temp_dir().join(format!("bolke-call-names-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let wav = dir.join("m.wav");
        begin(&wav, 10_000);
        let report: Report = serde_json::from_str(
            r#"{"platform":"meet","self":"Sam","people":["Sam","Priya"],
                "speaking":[{"name":"Priya","start":9000,"end":12000},
                            {"name":"Rahul","start":13000,"end":15000},
                            {"name":"Priya","start":5000,"end":8000}]}"#,
        )
        .unwrap();
        assert!(take_report(report));
        end();
        let names = load(&wav).unwrap();
        assert_eq!(names.self_name.as_deref(), Some("Sam"));
        assert_eq!(names.people, vec!["Sam", "Priya", "Rahul"]);
        assert_eq!(
            names.speaking,
            vec![
                Speech {
                    name: "Priya".into(),
                    start_ms: 0,
                    end_ms: 2000
                },
                Speech {
                    name: "Rahul".into(),
                    start_ms: 3000,
                    end_ms: 5000
                },
            ]
        );
        remove(&wav);
        assert!(load(&wav).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn speech(name: &str, start_ms: i64, end_ms: i64) -> Speech {
        Speech {
            name: name.into(),
            start_ms,
            end_ms,
        }
    }

    #[test]
    fn misread_names_become_one_person() {
        let call = CallNames {
            platform: "screen-meet".into(),
            people: vec![
                "Priya Sharma".into(),
                "iya Sharma".into(),
                "Priya Sh rma".into(),
                "Rahul Sharma".into(),
                "Sharma".into(),
                "Anita".into(),
                "nita".into(),
                "Present now".into(),
            ],
            self_name: None,
            speaking: vec![
                speech("Priya Sharma", 0, 2_000),
                speech("iya Sharma", 1_500, 3_000),
                speech("Priya Sh rma", 4_000, 5_000),
                speech("Priya Sharma", 6_000, 7_000),
                speech("Rahul Sharma", 8_000, 9_000),
                // Fits both Sharmas: stays apart.
                speech("Sharma", 10_000, 11_000),
                speech("nita", 12_000, 13_000),
                speech("Anita", 13_000, 14_000),
            ],
        };
        let t = tidy(&call);
        assert_eq!(
            t.people,
            vec!["Priya Sharma", "Rahul Sharma", "Sharma", "Anita"]
        );
        assert_eq!(
            t.speaking,
            vec![
                speech("Priya Sharma", 0, 3_000),
                speech("Priya Sharma", 4_000, 5_000),
                speech("Priya Sharma", 6_000, 7_000),
                speech("Rahul Sharma", 8_000, 9_000),
                speech("Sharma", 10_000, 11_000),
                speech("Anita", 12_000, 14_000),
            ]
        );
    }

    /// `BOLKE_CALL_NAMES=<sidecar> cargo test --lib tidy_a_saved_call -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn tidy_a_saved_call() {
        let path = std::env::var("BOLKE_CALL_NAMES").unwrap();
        let call: CallNames =
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let t = tidy(&call);
        println!(
            "{} readings -> {} people",
            call.people.len(),
            t.people.len()
        );
        for name in &t.people {
            let talk: i64 = t
                .speaking
                .iter()
                .filter(|s| &s.name == name)
                .map(|s| s.end_ms - s.start_ms)
                .sum();
            println!("  {name}: {talk} ms");
        }
    }

    #[test]
    fn a_name_seen_on_screen_fixes_a_cut_off_one() {
        let call = CallNames {
            platform: "screen-meet".into(),
            people: vec![
                "ahul Verma".into(),
                "Dev Rao".into(),
                "Rahul Verma".into(),
                "Dev Rao and Rahul Verma".into(),
                "Raise hand".into(),
            ],
            self_name: None,
            speaking: vec![
                speech("ahul Verma", 0, 2_000),
                speech("Dev Rao", 3_000, 4_000),
            ],
        };
        let t = tidy(&call);
        assert_eq!(t.people, vec!["Rahul Verma", "Dev Rao"]);
        assert_eq!(t.speaking[0], speech("Rahul Verma", 0, 2_000));
    }

    #[test]
    fn everyone_lit_at_once_is_not_talking() {
        let talk = |name: &str, start_ms, end_ms| Speech {
            name: name.into(),
            start_ms,
            end_ms,
        };
        let names = [
            "Priya Sharma",
            "Rahul Verma",
            "Anita Rao",
            "Dev Rao",
            "Sam Lee",
        ];
        let mut speaking: Vec<Speech> = Vec::new();
        // The layout lit every tile together, twice.
        for (start, end) in [(0, 4000), (10_000, 15_000)] {
            for n in names {
                speaking.push(talk(n, start, end));
            }
        }
        // Real talk: one at a time, and two over each other for a moment.
        speaking.push(talk("Priya Sharma", 20_000, 25_000));
        speaking.push(talk("Rahul Verma", 24_000, 30_000));
        let call = CallNames {
            platform: "meet".into(),
            people: names.iter().map(|n| n.to_string()).collect(),
            self_name: None,
            speaking,
        };
        let tidied = tidy(&call);
        assert_eq!(tidied.people.len(), 5);
        assert_eq!(
            tidied
                .speaking
                .iter()
                .map(|s| (s.name.as_str(), s.start_ms))
                .collect::<Vec<_>>(),
            vec![("Priya Sharma", 20_000), ("Rahul Verma", 24_000)]
        );
    }

    #[test]
    fn different_people_stay_apart() {
        for (a, b) in [
            ("dev", "devika rao"),
            ("sam lee", "sam roy"),
            ("rahul", "rohan"),
            ("vik", "vikram"),
            ("anita rao", "amit rao"),
        ] {
            assert!(!same_name(a, b), "{a} / {b}");
        }
        for (a, b) in [
            ("ita kapoor", "anita kapoor"),
            ("anita kap or", "anita kapoor"),
            ("rya mehr", "arya mehra"),
            ("priya", "priya sharma"),
            ("nita", "anita"),
        ] {
            assert!(same_name(a, b), "{a} / {b}");
        }
    }
}
