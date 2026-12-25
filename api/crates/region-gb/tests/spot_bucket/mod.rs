//! The Met Office's two spot buckets as they were on 24 and 25 December 2026.
//!
//! Which files exist comes from recorded listings. What is in them comes from one recorded file per parameter, cut to
//! 28 sites, with its times changed to those asked for.

#![allow(dead_code)] // Each test binary uses part of this.
#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]

use sl_core::{Fault, UnixTime, ports::HttpReply, time::HOUR};
use sl_testkit::{World, reply};
use std::{
    collections::{BTreeMap, HashMap},
    fmt::Write,
    sync::{Arc, Mutex},
};

pub const GREENWICH_SITE: &str = "00352533";
/// The summit. It has rain, snow and fog in the recorded files.
pub const BEN_NEVIS_SITE: &str = "00350377";
/// When the recorded listings end.
pub const NOW: &str = "20261225T1045Z";

type Answer = Result<HttpReply, Fault>;
type Trouble = Box<dyn Fn(&str) -> Option<Answer> + Send>;
type Shared<T> = Arc<Mutex<T>>;

pub fn fixture(name: &str) -> Vec<u8> {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../metoffice/fixtures/");
    std::fs::read(format!("{root}{name}")).unwrap()
}

pub fn at_greenwich(file: &str) -> Vec<(f64, f64)> {
    at_site(GREENWICH_SITE, file)
}

/// What h5py read from the recorded files: level (percentile, or threshold in metres) and value.
pub fn at_site(site: &str, file: &str) -> Vec<(f64, f64)> {
    let index: serde_json::Value = serde_json::from_slice(&fixture("spot/index.json")).unwrap();
    let entry = index.as_array().unwrap().iter().find(|f| f["file"] == file).unwrap();
    let numbers = |v: &serde_json::Value| -> Vec<f64> {
        v.as_array().unwrap().iter().map(|n| n.as_f64().unwrap()).collect()
    };
    let (axis, values) = (numbers(&entry["expected"]["axis"]), numbers(&entry["expected"]["values"][site]));
    if axis.is_empty() { vec![(0.0, values[0])] } else { axis.into_iter().zip(values).collect() }
}

/// A recorded file, and where its times are.
struct Template {
    bytes: Vec<u8>,
    valid: Vec<usize>,
    blend: Vec<usize>,
}

impl Template {
    fn new(bytes: Vec<u8>, valid: i64, blend: i64) -> Self {
        let find = |t: i64| {
            let found: Vec<_> =
                (0..bytes.len() - 7).filter(|i| bytes[*i..*i + 8] == t.to_le_bytes()).collect();
            assert!((1..=2).contains(&found.len()), "a time and perhaps the end of its bounds");
            found
        };
        Self { valid: find(valid), blend: find(blend), bytes }
    }

    fn at(&self, valid: UnixTime, blend: UnixTime) -> Vec<u8> {
        let mut out = self.bytes.clone();
        for (places, t) in [(&self.valid, valid), (&self.blend, blend)] {
            for at in places {
                out[*at..*at + 8].copy_from_slice(&t.0.to_le_bytes());
            }
        }
        out
    }
}

/// One line of the recorded listing.
struct Listed {
    param: String,
    published: UnixTime,
    valid: Vec<UnixTime>,
}

pub struct Bucket {
    trouble: Shared<Trouble>,
    clock: Shared<UnixTime>,
    renamed: Shared<Option<(&'static str, &'static str)>>,
}

impl Bucket {
    /// Answers every request to the two buckets.
    pub fn open(world: &World) -> Self {
        let (listing, templates) = (listing(), templates());
        let bucket = Self {
            trouble: Arc::new(Mutex::new(Box::new(|_| None))),
            clock: Arc::new(Mutex::new(UnixTime(i64::MAX))),
            renamed: Shared::default(),
        };
        let ask = Arc::clone(&bucket.trouble);
        let (clock, renamed) = (Arc::clone(&bucket.clock), Arc::clone(&bucket.renamed));
        world.on("https://met-office-uk-spot-", move |request| {
            if let Some(answer) = ask.lock().unwrap()(&request.url) {
                return answer;
            }
            let path = request.url.split_once(".com/").unwrap().1;
            match path.split_once("&prefix=") {
                Some((_, prefix)) => {
                    let by = *clock.lock().unwrap();
                    Ok(reply(200, list(&listing, &prefix.replace("%2F", "/"), by)))
                }
                None => Ok(reply(200, rename(file(&templates, path), *renamed.lock().unwrap()))),
            }
        });
        bucket
    }

    /// Lists only what had been published by then. Without this, everything recorded is there.
    pub fn as_it_was_at(&self, now: UnixTime) {
        *self.clock.lock().unwrap() = now;
    }

    /// From now on every file has a site under another ID.
    pub fn rename_site(&self, old: &'static str, new: &'static str) {
        *self.renamed.lock().unwrap() = Some((old, new));
    }

    /// From now on, `answer` gets to see every URL first.
    pub fn trouble(&self, answer: impl Fn(&str) -> Option<Answer> + Send + 'static) {
        *self.trouble.lock().unwrap() = Box::new(answer);
    }
}

fn listing() -> HashMap<(String, String), Vec<Listed>> {
    let mut out: HashMap<_, Vec<_>> = HashMap::new();
    for line in String::from_utf8(fixture("spot/listing.tsv")).unwrap().lines() {
        let [product, param, base, published, hours] = line.split('\t').collect::<Vec<_>>()[..] else {
            panic!("{line}")
        };
        let from = UnixTime::parse(base).unwrap().hour_floor();
        let valid = hours.split(',').flat_map(|run| {
            let (first, last) = run.split_once('-').unwrap_or((run, run));
            first.parse::<i64>().unwrap()..=last.parse().unwrap()
        });
        out.entry((product.to_owned(), base.to_owned())).or_default().push(Listed {
            param: param.to_owned(),
            published: UnixTime::parse(published).unwrap(),
            valid: valid.map(|h| from.plus(h * HOUR)).collect(),
        });
    }
    out
}

/// `prefix` looks like `uk-spot-percentiles/2026/12/25/T0930Z/`.
fn list(listing: &HashMap<(String, String), Vec<Listed>>, prefix: &str, by: UnixTime) -> String {
    let [folder, year, month, day, time, ""] = prefix.split('/').collect::<Vec<_>>()[..] else {
        panic!("{prefix}")
    };
    let product = folder.strip_prefix("uk-spot-").unwrap();
    let base = format!("{year}{month}{day}{time}");
    let mut xml = String::from("<ListBucketResult>");
    let files = listing.get(&(product.to_owned(), base.clone())).into_iter().flatten();
    for l in files.filter(|l| l.published <= by) {
        let published = l.published.rfc3339().replace('Z', ".000Z");
        for valid in &l.valid {
            let key = format!("{prefix}{}-B{base}-{}.nc", valid.stamp(), l.param);
            write!(xml, "<Contents><Key>{key}</Key><LastModified>{published}</LastModified></Contents>")
                .unwrap();
        }
    }
    xml + "</ListBucketResult>"
}

fn templates() -> BTreeMap<(String, String), Template> {
    let index: serde_json::Value = serde_json::from_slice(&fixture("spot/index.json")).unwrap();
    let mut out = BTreeMap::new();
    for f in index.as_array().unwrap().iter().filter(|f| f["expected"]["sites"] == 28) {
        let text = |name: &str| f[name].as_str().unwrap().to_owned();
        let time = |name: &str| f["expected"][name].as_i64().unwrap();
        let bytes = fixture(&format!("spot/{}", text("file")));
        out.insert((text("product"), text("param")), Template::new(bytes, time("valid"), time("blend")));
    }
    out
}

/// `path` looks like `uk-spot-percentiles/2026/12/25/T0930Z/20261227T1200Z-B20261225T0930Z-uv_index.nc`.
fn file(templates: &BTreeMap<(String, String), Template>, path: &str) -> Vec<u8> {
    let (product, name) = (path.split('/').next().unwrap(), path.rsplit('/').next().unwrap());
    let (valid, rest) = name.strip_suffix(".nc").unwrap().split_once("-B").unwrap();
    let (base, param) = rest.split_once('-').unwrap();
    let key = (product.strip_prefix("uk-spot-").unwrap().to_owned(), param.to_owned());
    let (valid, base) = (UnixTime::parse(valid).unwrap(), UnixTime::parse(base).unwrap());
    templates[&key].at(valid, base)
}

fn rename(mut bytes: Vec<u8>, site: Option<(&str, &str)>) -> Vec<u8> {
    if let Some((old, new)) = site {
        let at = bytes.windows(8).position(|id| id == old.as_bytes()).unwrap();
        bytes[at..at + 8].copy_from_slice(new.as_bytes());
    }
    bytes
}
