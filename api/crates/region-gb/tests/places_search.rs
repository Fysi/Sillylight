//! Finding places, and where Britain stops.

#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]

use sl_core::{
    Cell, Error, Fault, LatLon, Region, Result,
    ports::Method,
    region::{Credited, Place, PlaceKind},
};
use sl_region_gb::Gb;
use sl_testkit::{World, reply};

async fn find(world: &World, text: &str) -> Result<Credited<Place>> {
    Gb::default().find_places(&world.ports(), text).await
}

/// What a name search shows. It must not ask anybody.
async fn names(text: &str) -> Vec<String> {
    let world = World::new();
    let found = find(&world, text).await.unwrap();
    assert!(world.state().requests.is_empty(), "names stay here");
    assert!(found.items.iter().all(|p| p.kind == PlaceKind::Settlement && p.centre.is_none()));
    let credits: Vec<_> = found.sources.iter().map(|s| s.id.as_ref()).collect();
    assert_eq!(credits, if found.items.is_empty() { vec![] } else { vec!["geonames"] });
    found.items.into_iter().map(|p| p.name).collect()
}

async fn first(text: &str) -> String {
    names(text).await.first().cloned().unwrap_or_default()
}

fn covers(lat: f64, lon: f64) -> bool {
    Gb::default().covers(Cell::containing(LatLon { lat, lon }))
}

#[tokio::test]
async fn names_are_found_however_they_are_typed() {
    for (typed, name) in [
        ("greenwich", "Greenwich"),
        ("  KING'S lynn", "King's Lynn"),
        ("kings lynn", "King's Lynn"),
        ("bo’ness", "Bo'ness"),
        ("stoke on trent", "Stoke-on-Trent"),
        ("Saint Albans", "St Albans"),
        ("st. albans", "St Albans"),
        // By a word that is not the first, or by several.
        ("hull", "Kingston upon Hull"),
        ("newcastle on tyne", "Newcastle upon Tyne"),
        // The biggest place that starts like this.
        ("edinb", "Edinburgh"),
        ("manch", "Manchester"),
        // Its other names.
        ("Caerdydd", "Cardiff"),
        ("Londonderry", "Derry"),
        ("steornabhagh", "Stornoway"),
        ("Steòrnabhagh", "Stornoway"),
    ] {
        assert_eq!(first(typed).await, name, "{typed}");
    }
}

#[tokio::test]
async fn the_name_itself_comes_before_bigger_places_that_only_start_like_it() {
    let found = names("bath").await;
    assert_eq!(found[0], "Bath");
    assert!(found.len() > 1 && found.len() <= 10);
    assert_eq!(names("zzyzx").await, Vec::<String>::new());
    assert_eq!(names("--").await, Vec::<String>::new());
    // Not the "on" of Southend-on-Sea.
    assert!(names("on").await.is_empty());
    assert_eq!(first("onc").await, "Onchan");
}

#[tokio::test]
async fn namesakes_can_be_told_apart() {
    let mut found = names("newport").await;
    // People there call it Newport too.
    found.retain(|name| name != "Newport-on-Tay");
    let wanted = [
        "Newport, Wales",
        "Newport, England",
        "Newport near Telford, England",
        "Newport near Bishops Stortford, England",
        "Newport near Goole, England",
        "Newport near Cardigan, Wales",
    ];
    assert_eq!(found[..6], wanted);
    // What we show can be typed.
    for name in wanted {
        assert_eq!(first(name).await, name);
    }
    assert_eq!(first("bangor wales").await, "Bangor, Wales");
    assert_eq!(first("telford").await, "Telford");
    // A place with a name of its own does not need more.
    assert_eq!(first("lerwick").await, "Lerwick");
}

#[tokio::test]
async fn everything_that_is_found_has_a_forecast() {
    let world = World::new();
    for letter in 'a'..='z' {
        for second in ["a", "e", "i", "o", "u", "r", "h"] {
            for place in find(&world, &format!("{letter}{second}")).await.unwrap().items {
                assert!(Gb::default().covers(place.cell), "{}", place.name);
            }
        }
    }
}

/// People say Newcastle, Shoreham or Weston for the big one, and got a village at the other end of the country with
/// nothing to show it.
#[tokio::test]
async fn a_small_place_does_not_pass_for_a_bigger_one_with_a_longer_name() {
    for (typed, small, big) in [
        ("newcastle", "Newcastle, Northern Ireland", "Newcastle upon Tyne"),
        ("shoreham", "Shoreham near ", "Shoreham-by-Sea"),
        ("weston", "Weston near ", "Weston-super-Mare"),
        ("stoke", "Stoke near ", "Stoke-on-Trent"),
        ("clapham", "Clapham near Bedford, England", "Clapham Junction"),
    ] {
        let found = names(typed).await;
        assert!(found[0].starts_with(small) && found.iter().any(|n| n == big), "{found:?}");
    }
    // Pembroke Dock is next to it.
    assert_eq!(first("pembroke").await, "Pembroke");
    assert_eq!(first("stratford").await, "Stratford");
}

const GREENWICH: &str = r#"{"status":200,"result":[{"query":"SE10 8XJ","result":{"postcode":"SE10 8XJ",
    "longitude":-0.001467,"latitude":51.477811,"country":"England","outcode":"SE10","incode":"8XJ"}}]}"#;

/// The reply is hand-made, after the example in the documentation of postcodes.io.
#[tokio::test]
async fn a_postcode_goes_to_one_service_in_a_body() {
    let world = World::new();
    world.serve("https://api.postcodes.io/postcodes", 200, GREENWICH);
    for typed in ["SE10 8XJ", "se108xj", " Se10  8xJ "] {
        let found = find(&world, typed).await.unwrap();
        let [place] = &found.items[..] else { panic!("{typed}") };
        assert_eq!((place.name.as_str(), place.kind), ("SE10 8XJ", PlaceKind::Postcode));
        assert_eq!(place.cell.key(), "51.48,0.00");
        let middle = place.centre.unwrap().expose();
        assert_eq!((middle.lat, middle.lon), (51.477811, -0.001467));
        let [source] = &found.sources[..] else { panic!("one source") };
        for owner in ["Ordnance Survey data", "Royal Mail data", "National Statistics data"] {
            assert!(source.credit.contains(owner));
        }
    }
    let state = world.state();
    assert_eq!(state.requests.len(), 3);
    for request in &state.requests {
        assert_eq!(request.url, "https://api.postcodes.io/postcodes");
        let Method::Post(body) = &request.method else { panic!("a URL would name the postcode") };
        assert_eq!(body.as_ref(), br#"{"postcodes":["SE10 8XJ"]}"#);
    }
}

/// A home postcode or a name must leave no trace, whatever happens to the lookup.
#[tokio::test]
async fn nothing_typed_is_kept_or_logged() {
    let world = World::new();
    let answers: [fn() -> Result<sl_core::ports::HttpReply, Fault>; 5] = [
        || Ok(reply(200, GREENWICH)),
        || Ok(reply(404, r#"{"status":404,"error":"SE10 8XJ not found"}"#)),
        || Ok(reply(200, "SE10 8XJ")),
        || Err(Fault::Timeout),
        || Ok(reply(503, "SE10 8XJ")),
    ];
    for answer in answers {
        world.on("https://api.postcodes.io/", move |_| answer());
        if let Err(error) = find(&world, "SE10 8XJ").await {
            assert!(!format!("{error:?} {error}").contains("8XJ"));
        }
        find(&world, "Llanfairpwllgwyngyll").await.unwrap();
        assert!(find(&world, "SE10 8X").await.is_err());
    }
    let state = world.state();
    assert!(state.blobs.is_empty() && state.db.states.is_empty() && state.jobs.is_empty());
    assert_eq!(state.faults.len(), 4);
    drop(state);
    // The bodies that went to the service are the only place for it.
    let said = world.everything_said().to_uppercase();
    let said: Vec<_> =
        said.lines().filter(|l| !l.starts_with("HTTP HTTPS://API.POSTCODES.IO/POSTCODES ")).collect();
    assert!(said.iter().any(|line| line.contains("GB.POSTCODE")), "the faults are in there");
    for typed in ["8XJ", "SE10", "LLANFAIR"] {
        assert!(!said.iter().any(|line| line.contains(typed)), "{typed} in {said:?}");
    }
}

#[tokio::test]
async fn a_service_that_is_down_is_busy_and_a_wrong_postcode_is_nothing() {
    let world = World::new();
    world.serve("https://api.postcodes.io/", 502, "bad gateway");
    assert_eq!(find(&world, "SE10 8XJ").await, Err(Error::Busy { retry_after_secs: 60 }));
    world.serve(
        "https://api.postcodes.io/",
        200,
        r#"{"status":200,"result":[{"query":"ZZ9 9ZZ","result":null}]}"#,
    );
    assert_eq!(find(&world, "ZZ9 9ZZ").await.unwrap(), Credited::default());
    // The Isle of Man's have no position.
    world.serve(
        "https://api.postcodes.io/",
        200,
        r#"{"status":200,"result":[{"query":"IM1 2QD","result":{"latitude":null,"longitude":null}}]}"#,
    );
    assert_eq!(find(&world, "IM1 2QD").await.unwrap(), Credited::default());
}

#[tokio::test]
async fn half_a_postcode_gets_advice() {
    let world = World::new();
    for typed in ["SE10", "se1", "M1", "W1A", "EC1A", "SE10 8", "SE10 8X"] {
        let Err(Error::InvalidInput(advice)) = find(&world, typed).await else { panic!("{typed}") };
        assert!(advice.contains("whole postcode") && advice.contains("town"));
    }
    assert!(world.state().requests.is_empty());
}

#[test]
fn britain_stops_at_the_border_and_in_the_channel() {
    let inside = [
        ("Belfast", 54.60, -5.93),
        ("Derry", 55.00, -7.31),
        ("Newry", 54.18, -6.34),
        ("Enniskillen", 54.34, -7.64),
        ("Crossmaglen", 54.08, -6.61),
        ("Belleek", 54.48, -8.09),
        ("Lerwick", 60.15, -1.14),
        ("Unst", 60.75, -0.88),
        ("St Kilda", 57.81, -8.57),
        ("Barra", 56.98, -7.46),
        ("St Mary's, Scilly", 49.91, -6.31),
        ("Dover", 51.13, 1.31),
        ("Lowestoft", 52.48, 1.75),
        ("Douglas", 54.15, -4.48),
        ("Lundy", 51.18, -4.67),
        ("the middle of the Bristol Channel", 51.35, -3.60),
    ];
    for (name, lat, lon) in inside {
        assert!(covers(lat, lon), "{name} is covered");
    }
    let outside = [
        ("Dublin", 53.35, -6.26),
        ("Dundalk", 54.00, -6.40),
        ("Letterkenny", 54.95, -7.73),
        ("Monaghan", 54.25, -6.97),
        ("Cavan", 53.99, -7.36),
        ("Dieppe", 49.92, 1.08),
        ("Calais", 50.95, 1.85),
        ("Cap Gris-Nez", 50.87, 1.58),
        ("Cherbourg", 49.64, -1.62),
        ("St Helier", 49.19, -2.10),
        ("the North Sea off Aberdeen", 57.15, -1.00),
        ("the Atlantic west of Skye", 57.30, -8.60),
    ];
    for (name, lat, lon) in outside {
        assert!(!covers(lat, lon), "{name} is not covered");
    }
}
