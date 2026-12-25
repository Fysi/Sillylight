//! The bundled list of places, from GeoNames.

use sl_core::{
    Cell, LatLon, LicenceClass, Source, distance_km,
    region::{Credited, Place, PlaceKind},
};
use std::sync::LazyLock;

/// Biggest place first. Each line has the name, a longer name if there are several of the same, the nation, the
/// position in hundredths of a degree, and other names. `api/scripts/places.py` makes it.
static LIST: &str = include_str!("../../assets/places.tsv");
const SHOWN: usize = 10;
/// Nobody looks for Southend-on-Sea under "on".
const JOINING: [&str; 10] = ["and", "by", "in", "le", "near", "of", "on", "the", "under", "upon"];

struct Entry {
    shown: &'static str,
    nation: &'static str,
    middle: LatLon,
    /// The name as words to compare.
    name: String,
    /// What else can follow the name: the longer name, or the nation.
    context: String,
    others: Vec<String>,
}

static ENTRIES: LazyLock<Vec<Entry>> = LazyLock::new(|| LIST.lines().filter_map(entry).collect());

fn entry(line: &'static str) -> Option<Entry> {
    let mut parts = line.split('\t');
    let (name, longer, nation) = (parts.next()?, parts.next()?, parts.next()?);
    let mut degrees = || Some(f64::from(parts.next()?.parse::<i32>().ok()?) / 100.0);
    Some(Entry {
        shown: if longer.is_empty() { name } else { longer },
        nation,
        middle: LatLon { lat: degrees()?, lon: degrees()? },
        name: plain(name),
        context: plain(if longer.is_empty() { nation } else { longer }),
        others: parts.map(plain).collect(),
    })
}

/// Places whose name fits, the best match first, and among equals the biggest.
pub fn find(text: &str) -> Credited<Place> {
    let text = plain(text);
    let words: Vec<&str> = text.split(' ').filter(|w| !w.is_empty() && !JOINING.contains(w)).collect();
    if words.is_empty() {
        return Credited::default();
    }
    let ranked = ENTRIES.iter().filter_map(|entry| Some((entry.rank(&text, &words)?, entry)));
    let mut found: Vec<_> = ranked.collect();
    found.sort_by_key(|(rank, _)| *rank);
    let items: Vec<_> = found.into_iter().take(SHOWN).map(|(_, entry)| entry.place()).collect();
    let sources = if items.is_empty() { Vec::new() } else { vec![source()] };
    Credited { items, sources }
}

impl Entry {
    /// 0 for the name itself, 1 when it starts like that or has all of those words, 2 when words start like that.
    fn rank(&self, text: &str, words: &[&str]) -> Option<u8> {
        let own = || self.name.split(' ').filter(|w| !JOINING.contains(w));
        let all = || self.context.split(' ').chain(own());
        if self.name == text || self.others.iter().any(|other| other == text) {
            Some(0)
        } else if self.name.starts_with(text) || words.iter().all(|word| own().any(|w| w == *word)) {
            Some(1)
        } else if words.iter().all(|word| all().any(|w| w.starts_with(word)))
            && words.iter().any(|word| own().any(|w| w.starts_with(word)))
            || self.others.iter().any(|other| other.starts_with(text))
        {
            Some(2)
        } else {
            None
        }
    }

    fn place(&self) -> Place {
        Place {
            name: self.shown.to_owned(),
            kind: PlaceKind::Settlement,
            cell: Cell::containing(self.middle),
            centre: None,
        }
    }
}

/// Lower case, without accents or punctuation, and one space between words. "Saint" becomes "st".
fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars().flat_map(char::to_lowercase) {
        match c {
            '\'' | '’' | '‘' | '.' => {}
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' => out.push('a'),
            'è' | 'é' | 'ê' | 'ë' | 'ē' => out.push('e'),
            'ì' | 'í' | 'î' | 'ï' | 'ī' => out.push('i'),
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' => out.push('o'),
            'ù' | 'ú' | 'û' | 'ü' | 'ū' => out.push('u'),
            'ŵ' | 'ẁ' | 'ẃ' | 'ẅ' => out.push('w'),
            'ý' | 'ŷ' | 'ÿ' | 'ỳ' => out.push('y'),
            c if c.is_alphanumeric() => out.push(c),
            _ => out.push(' '),
        }
    }
    let words = out.split_whitespace().map(|word| if word == "saint" { "st" } else { word });
    words.collect::<Vec<_>>().join(" ")
}

/// The nation of the nearest place in the list. Within a few kilometres of a border it can be the wrong one.
pub fn nation(cell: Cell) -> &'static str {
    let distance = |entry: &&Entry| distance_km(entry.middle, cell.centre());
    let nearest = ENTRIES.iter().min_by(|a, b| distance(a).total_cmp(&distance(b)));
    nearest.map_or("England", |entry| entry.nation)
}

fn source() -> Source {
    Source {
        id: "geonames".into(),
        name: "GeoNames".into(),
        credit: "Place names from GeoNames, licensed under CC BY 4.0".into(),
        licence: "CC BY 4.0".into(),
        licence_url: "https://creativecommons.org/licenses/by/4.0/".into(),
        url: "https://www.geonames.org/".into(),
        class: LicenceClass::Open,
        modified: true,
    }
}
