//! Postcodes. One can be somebody's home, so it is never logged, cached or put in a URL.

use serde::Deserialize;
use sl_core::{
    Error, ExactPin, Fault, LicenceClass, Ports, Result, Source,
    ports::HttpRequest,
    region::{Credited, Place, PlaceKind},
};

/// Looks up several postcodes at a time, which is the only call that takes them in a body.
const URL: &str = "https://api.postcodes.io/postcodes";

/// What somebody typed into the search box.
pub enum Typed {
    /// Written the usual way: `SE10 8XJ`.
    Whole(String),
    /// `SE10`, or `SE10 8` on the way to the whole of it.
    Part,
    Name,
}

/// Outward halves: A is a letter and 9 a digit.
const OUTWARD: [&str; 6] = ["A9", "A99", "AA9", "AA99", "A9A", "AA9A"];

pub fn read(text: &str) -> Typed {
    let code = text.split_whitespace().collect::<String>().to_ascii_uppercase();
    let shape: String = code.chars().map(kind).collect();
    let ends_in = |inward| shape.strip_suffix(inward).is_some_and(|outward| OUTWARD.contains(&outward));
    if ends_in("9AA") {
        let (outward, inward) = code.split_at_checked(code.len() - 3).unwrap_or_default();
        Typed::Whole(format!("{outward} {inward}"))
    } else if ["", "9", "9A"].into_iter().any(ends_in) {
        Typed::Part
    } else {
        Typed::Name
    }
}

fn kind(c: char) -> char {
    match c {
        'A'..='Z' => 'A',
        '0'..='9' => '9',
        _ => '-',
    }
}

#[derive(Deserialize)]
struct Reply {
    result: Vec<Answer>,
}

#[derive(Deserialize)]
struct Answer {
    /// Nothing for a postcode that does not exist.
    result: Option<Position>,
}

/// Nothing in either for the Channel Islands and the Isle of Man.
#[derive(Deserialize)]
struct Position {
    latitude: Option<f64>,
    longitude: Option<f64>,
}

/// The middle of a postcode, or nothing if there is no such postcode.
pub async fn find(ports: &Ports, code: &str) -> Result<Credited<Place>> {
    let position = match look_up(ports, code).await {
        Ok(position) => position,
        Err(fault) => {
            ports.telemetry.fault("gb.postcode", &Error::upstream("postcodes-io", fault));
            return Err(Error::Busy { retry_after_secs: 60 });
        }
    };
    let Some(centre) = position.and_then(|p| ExactPin::new(p.latitude?, p.longitude?).ok()) else {
        return Ok(Credited::default());
    };
    let place =
        Place { name: code.to_owned(), kind: PlaceKind::Postcode, cell: centre.cell(), centre: Some(centre) };
    Ok(Credited { items: vec![place], sources: vec![source()] })
}

async fn look_up(ports: &Ports, code: &str) -> Result<Option<Position>, Fault> {
    let body = serde_json::json!({ "postcodes": [code] }).to_string();
    let reply = ports.http.send(HttpRequest::post_json(URL, body).limits(5_000, 64 << 10)).await?;
    let reply: Reply = serde_json::from_slice(&reply.ok()?).map_err(|_| Fault::Unreadable("postcode"))?;
    reply.result.into_iter().next().map(|answer| answer.result).ok_or(Fault::Unreadable("postcode"))
}

/// The three lines that <https://postcodes.io/docs/licences> asks for.
fn source() -> Source {
    Source {
        id: "postcodes-io".into(),
        name: "Postcodes.io".into(),
        credit: "Contains Ordnance Survey data © Crown copyright and database right 2025. \
                 Contains Royal Mail data © Royal Mail copyright and database right 2025. \
                 Contains National Statistics data © Crown copyright and database right 2025."
            .into(),
        licence: "Open Government Licence v3.0".into(),
        licence_url: "https://www.nationalarchives.gov.uk/doc/open-government-licence/version/3/".into(),
        url: "https://postcodes.io/".into(),
        class: LicenceClass::Open,
        modified: false,
    }
}
