//! The whole pipeline over an invented world, where the right answers are plain geometry.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "helpers outside #[test] functions, which clippy.toml does not exempt"
)]

mod common;

use common::geotiff;
use futures_executor::block_on;
use sl_patch::PatchError;
use sl_patch::shelter::{Shelter, shelter};
use sl_patch::source::RangeSource;
use sl_patch::sunlight::{Certainty, Day, sun_track, sun_windows};
use sl_region_gb::lidar::coords::{GridPoint, grid_convergence, to_latlon};
use sl_region_gb::lidar::pipeline::{EYE_M, Files, StandingOn, build, preview};
use sl_region_gb::lidar::survey::ObjectKey;
use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;

const WEST: f64 = 538_200.0;
const NORTH: f64 = 178_000.0;
/// In Greenwich Park, inside the made-up scan.
const PIN: GridPoint = GridPoint { e: 538_888.5, n: 177_320.0 };
const GROUND: f32 = 30.0;
const MIDSUMMER: Day = Day { start_unix: 1_813_532_400, minutes: 1440 };
const MIDWINTER: Day = Day { start_unix: 1_829_347_200, minutes: 1440 };

struct World {
    files: HashMap<String, Rc<Vec<u8>>>,
    fault: Option<PatchError>,
}

struct Open(Option<Rc<Vec<u8>>>, Option<PatchError>);

impl RangeSource for Open {
    async fn read(&self, ranges: Vec<Range<u64>>) -> Result<Vec<Vec<u8>>, PatchError> {
        if let Some(e) = &self.1 {
            return Err(e.clone());
        }
        let file = self.0.as_ref().ok_or(PatchError::NotFound)?;
        file.as_slice().read(ranges).await
    }
}

impl Files for World {
    type Source = Open;
    fn open(&self, key: &ObjectKey) -> Open {
        Open(self.files.get(&key.key).cloned(), self.fault.clone())
    }
}

fn world(surface: impl Fn(f64, f64) -> f32) -> World {
    let tif = |f: &dyn Fn(f64, f64) -> f32| Rc::new(geotiff(WEST, NORTH, 1.0, 1300, 1300, f));
    let files = HashMap::from([
        ("ea/2022/dsm/TQ3575.tif".to_owned(), tif(&surface)),
        ("ea/2022/dtm/TQ3575.tif".to_owned(), tif(&|_, _| GROUND)),
    ]);
    World { files, fault: None }
}

/// A wall 10 m high and 2 m thick, running east to west, its near face `gap` metres south.
fn wall(gap: f64) -> impl Fn(f64, f64) -> f32 {
    move |_, n| {
        let south = PIN.n - n;
        if south > gap && south < gap + 2.0 { GROUND + 10.0 } else { GROUND }
    }
}

#[test]
fn a_wall_to_the_south_hides_exactly_the_sun_it_should() {
    let patch = block_on(build(&world(wall(10.0)), PIN, StandingOn::Ground)).unwrap();
    assert_eq!(patch.skylines.len(), 9);
    assert_eq!(patch.survey.id, "gb-eng-composite-2022");
    assert!((patch.ground_m - f64::from(GROUND)).abs() < 1e-6);
    assert_eq!(patch.covered_by_m, None);
    assert!((patch.scan_coverage - 1.0).abs() < 1e-9);

    let at = to_latlon(PIN).unwrap();
    let gamma = grid_convergence(at).unwrap();
    let blocked = |grid_bearing: f64| {
        let along = -grid_bearing.to_radians().cos();
        if along > 0.02 { ((10.0 - EYE_M) * along / 10.0).atan().to_degrees() } else { 0.0 }
    };
    // Grid south is not true south: at Greenwich they differ by 1.6 degrees.
    for bearing in [130.0, 150.0, 180.0, 210.0, 230.0] {
        let (got, want) = (patch.skylines[0].at(bearing), blocked(bearing + gamma));
        assert!((got - want).abs() < 0.05, "{bearing}: {got:.2}, expected {want:.2}");
    }
    let track = sun_track(MIDSUMMER, at);
    let expected = track.iter().filter(|s| s.altitude > blocked(s.azimuth + gamma).max(0.0)).count() as i64;
    let said = sun_windows(&patch.skylines, &track);
    let firm: u32 = said.iter().filter(|w| w.certainty == Certainty::Firm).map(|w| w.to - w.from).sum();
    let all: u32 = said.iter().map(|w| w.to - w.from).sum();
    assert!(i64::from(firm) <= expected + 5 && i64::from(all) >= expected - 5, "{said:?}");
    assert!(sun_windows(&patch.skylines, &sun_track(MIDWINTER, at)).is_empty());

    assert_eq!(shelter(&patch.nearby, 180.0), Shelter::Good);
    assert_eq!(shelter(&patch.nearby, 0.0), Shelter::Exposed);
}

#[test]
fn a_pin_beside_a_house_ignores_the_points_inside_it() {
    // Forty centimetres from the wall: the three points to the south fall inside it.
    let patio = GridPoint { n: PIN.n + 0.4, ..PIN };
    let patch = block_on(build(&world(wall(0.0)), patio, StandingOn::Ground)).unwrap();
    assert_eq!(patch.skylines.len(), 6);
    assert_eq!(patch.covered_by_m, None);
}

#[test]
fn a_pin_on_a_roof_says_so_and_can_use_the_roof() {
    let house = |e: f64, n: f64| {
        let near = (e - PIN.e).abs() < 6.0 && (n - PIN.n).abs() < 6.0;
        if near { GROUND + 8.0 } else { GROUND }
    };
    let w = world(house);
    let ground = block_on(build(&w, PIN, StandingOn::Ground)).unwrap();
    assert_eq!(ground.covered_by_m, Some(8.0));
    assert!(ground.skylines[0].sky_view_factor() < 0.2);
    let roof = block_on(build(&w, PIN, StandingOn::Surface)).unwrap();
    assert!(roof.skylines[0].sky_view_factor() > 0.99);
}

#[test]
fn an_overhead_cable_casts_no_shade() {
    let cable = |_: f64, n: f64| if (n - (PIN.n - 8.5)).abs() < 0.5 { 44.0 } else { GROUND };
    let patch = block_on(build(&world(cable), PIN, StandingOn::Ground)).unwrap();
    assert!(patch.skylines[0].at(180.0) < 0.1);
}

#[test]
fn places_we_cannot_answer_for() {
    let w = world(|_, _| GROUND);
    let liverpool_pier_head = GridPoint { e: 333_900.5, n: 390_400.5 };
    let far = block_on(build(&w, liverpool_pier_head, StandingOn::Ground));
    assert_eq!(far.err(), Some(PatchError::NoCoverage));
    let sea = block_on(build(&w, GridPoint { e: -5.0, n: 2.0 }, StandingOn::Ground));
    assert_eq!(sea.err(), Some(PatchError::OutsideGreatBritain));
    // A refusal upstream must not turn into "no scan here".
    let refused = World { fault: Some(PatchError::Upstream { status: 429 }), ..w };
    let got = block_on(build(&refused, PIN, StandingOn::Ground));
    assert_eq!(got.err(), Some(PatchError::Upstream { status: 429 }));
}

#[test]
fn preview_says_exactly_where_its_corner_is() {
    let w = world(wall(10.0));
    let p = block_on(preview(&w, PIN, 256.0, 0.5)).unwrap();
    // English scans are 1 m, so half-metre pictures are not invented.
    assert_eq!((p.cell_m, p.width, p.height), (1.0, 256, 256));
    assert!((p.west + 128.0 - PIN.e).abs() <= 1.0 && (p.north - 128.0 - PIN.n).abs() <= 1.0);
    assert!(p.png.starts_with(b"\x89PNG"));
    assert!(block_on(preview(&w, PIN, 1e9, 1.0)).is_err());
    assert!(block_on(preview(&w, PIN, f64::NAN, 1.0)).is_err());
}
