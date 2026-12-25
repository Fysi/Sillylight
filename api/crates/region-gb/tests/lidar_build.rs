//! What a patch and a preview say about made-up places, where the right answers are plain geometry.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "helpers outside #[test] functions, which clippy.toml does not exempt"
)]

mod common;

use common::{
    DECEMBER, GREENWICH, GROUND, HOLYROOD, JUNE, SEAM, STORE, Scans, english, height_at, ready, sun_minutes,
};
use sl_core::{Patch, Preview, Scan, scan::StandingOn};

const EYE_M: f64 = 1.5;
/// Grid bearing minus true bearing at Greenwich: first-order theory, (-2 + 0.0014) * sin(51.4778).
const TO_GRID: f64 = -1.563;

/// A wall 10 m high and 2 m thick from east to west. Its near face is 10.5 m south of the pin.
fn wall(_: f64, north: f64) -> f32 {
    if (-12.5..-10.5).contains(&north) { 10.0 } else { 0.0 }
}

/// An 8 m house, 12 m square, around the pin.
fn house(east: f64, north: f64) -> f32 {
    if east.abs() < 6.0 && north.abs() < 6.0 { 8.0 } else { 0.0 }
}

#[tokio::test]
async fn a_wall_to_the_south_hides_exactly_the_sun_it_should() {
    let patch = Scans::greenwich(wall).build(&GREENWICH.pin(0.0, 0.0)).await;
    assert_eq!(patch.points.len(), 25);
    assert_eq!((patch.version, patch.covered_by_m, patch.coverage), (Patch::VERSION, None, 1.0));
    let blocked = |bearing: f64| {
        let along = -(bearing + TO_GRID).to_radians().cos();
        if along > 0.05 { ((10.0 - EYE_M) * along / 10.5).atan().to_degrees() } else { 0.0 }
    };
    // Grid south is not true south.
    for bearing in [130.0, 150.0, 180.0, 210.0, 230.0] {
        let (got, want) = (height_at(&patch.points[0], bearing), blocked(bearing));
        assert!((got - want).abs() < 0.15, "{bearing}: {got:.2}, expected {want:.2}");
    }
    assert_eq!(height_at(&patch.points[0], 0.0), 0.0);
    assert_eq!(sun_minutes(&patch.points[0], DECEMBER, GREENWICH.lat_lon()), 0);
    // At midsummer the noon sun is at 61.96 degrees, well over a wall that reaches 39.
    assert!(sun_minutes(&patch.points[0], JUNE, GREENWICH.lat_lon()) > 900);
}

/// Four blocks 40 m high and 10 m deep, by the distance to their near faces. The fine scan hands over to the 1 m one
/// between the first two.
#[tokio::test]
async fn tall_buildings_count_at_every_distance_the_scan_covers() {
    let blocks = [(0.0, 94.5), (90.0, 96.5), (180.0, 300.5), (270.0, 480.5)];
    let above = |east: f64, north: f64| {
        let inside =
            |away: f64, across: f64, near: f64| (near..near + 10.0).contains(&away) && across.abs() < 60.0;
        let [n, e, s, w] = blocks.map(|(_, near)| near);
        let any = inside(north, east, n)
            || inside(east, north, e)
            || inside(-north, east, s)
            || inside(-east, north, w);
        if any { 40.0 } else { 0.0 }
    };
    for (scans, spot) in [(Scans::greenwich(above), GREENWICH), (Scans::holyrood(above), HOLYROOD)] {
        let patch = scans.build(&spot.pin(0.0, 0.0)).await;
        for (bearing, near) in blocks {
            let (got, want) =
                (height_at(&patch.points[0], bearing), ((40.0 - EYE_M) / near).atan().to_degrees());
            assert!((got - want).abs() < 0.15, "{near} m away: {got:.2}, expected {want:.2}");
        }
    }
}

#[tokio::test]
async fn half_metre_scans_give_a_sharper_edge() {
    // The near face is 2.75 m away. Cells of 1 m could only put it at 2.25 or 3.25.
    let step = |_: f64, north: f64| if north < -2.75 { 6.0 } else { 0.0 };
    let patch = Scans::holyrood(step).build(&HOLYROOD.pin(0.0, 0.0)).await;
    assert_eq!(patch.survey.cell_m, 0.5);
    let want = ((6.0 - EYE_M) / 2.75).atan().to_degrees();
    let got = height_at(&patch.points[0], 179.0);
    assert!((got - want).abs() < 0.4, "{got:.2}, expected {want:.2}");
}

#[tokio::test]
async fn a_pin_beside_a_house_ignores_the_points_inside_it() {
    let patch =
        Scans::greenwich(|_, n| if n < -1.5 { 8.0 } else { 0.0 }).build(&GREENWICH.pin(0.0, 0.0)).await;
    assert_eq!(patch.covered_by_m, None);
    assert!(patch.points.iter().all(|p| p.north_m > -1.5), "{:?}", patch.points.iter().map(|p| p.north_m));
    assert_eq!((patch.points[0].east_m, patch.points[0].north_m), (0.0, 0.0));
    assert!((15..25).contains(&patch.points.len()), "{}", patch.points.len());
}

#[tokio::test]
async fn a_pin_on_a_roof_says_so_and_can_use_the_roof() {
    let (scans, pin) = (Scans::greenwich(house), GREENWICH.pin(0.0, 0.0));
    let ground = scans.build(&pin).await;
    assert_eq!((ground.covered_by_m, ground.standing_on), (Some(8.0), StandingOn::Ground));
    assert!(ground.points[0].sky_view < 0.2);
    let garage = Scans::greenwich(|e, n| if house(e, n) > 0.0 { 2.5 } else { 0.0 });
    assert_eq!(garage.build(&pin).await.covered_by_m, Some(2.5));
    let roof = ready(scans.maker().build(&scans.ports(), &pin, StandingOn::Roof).await);
    assert_eq!((roof.covered_by_m, roof.standing_on), (Some(8.0), StandingOn::Roof));
    assert!(roof.points.len() == 25 && roof.points.iter().all(|p| p.sky_view > 0.99));
    // Two metres from the edge, the points over the garden do not count as roof.
    let edge = ready(scans.maker().build(&scans.ports(), &GREENWICH.pin(5.0, 0.0), StandingOn::Roof).await);
    assert!(edge.points.len() < 25 && edge.points.iter().all(|p| p.east_m < 1.1));
}

/// A single reading between the eye and 2 m, on the metre the pin is in: a bench, a parked car's roof, a shrub. It
/// is copied to four half-metre cells, and all four are where the person stands.
#[tokio::test]
async fn a_reading_on_the_pins_own_square_metre_hides_nothing() {
    for above in [1.6, 1.99] {
        let own = move |e: f64, n: f64| if e.abs() < 0.5 && n.abs() < 0.5 { above } else { 0.0 };
        for (east, north) in [(0.0, 0.0), (-0.3, -0.3), (0.3, 0.3)] {
            let patch = Scans::greenwich(own).build(&GREENWICH.pin(east, north)).await;
            assert_eq!(patch.covered_by_m, None);
            let middle = &patch.points[0];
            assert!(middle.sky_view > 0.999, "{above} m at {east},{north}: sky view {}", middle.sky_view);
        }
    }
}

#[tokio::test]
async fn a_reading_on_a_ring_points_own_square_metre_hides_nothing() {
    // The ring point 2.5 m north of the pin stands in the cell 3 m north of the middle.
    let own = |e: f64, n: f64| if e.abs() < 0.5 && (n - 3.0).abs() < 0.5 { 1.8 } else { 0.0 };
    let patch = Scans::greenwich(own).build(&GREENWICH.pin(0.0, 0.2)).await;
    let north = patch.points.iter().find(|p| p.north_m == 2.5).unwrap();
    assert!(north.sky_view > 0.999, "{}", north.sky_view);
}

/// Without the ground there is no telling a roof from a lawn, so the roof must not become the lawn.
#[tokio::test]
async fn no_ground_model_is_no_answer() {
    let scans = Scans::greenwich(house);
    let empty = (r#""empty""#.to_owned(), sl_testkit::NOON);
    scans.world.state().db.states.insert(format!("{STORE}TQ3575/ground"), empty);
    let pin = GREENWICH.pin(0.0, 0.0);
    let answer = scans.maker().build(&scans.ports(), &pin, StandingOn::Ground).await;
    assert_eq!(answer, Ok(Scan::NotCovered));
    // The preview still shows the surface, and says which half is missing.
    let preview = scans.preview(&pin).await;
    assert!(preview.ground_cm.iter().all(|cm| *cm == Preview::NO_DATA));
    assert!(preview.heights_cm.iter().all(|cm| *cm != Preview::NO_DATA));
}

#[tokio::test]
async fn a_hedge_one_metre_wide_keeps_its_shade() {
    let hedge = |_: f64, n: f64| if (-4.5..-3.5).contains(&n) { 5.0 } else { 0.0 };
    let patch = Scans::greenwich(hedge).build(&GREENWICH.pin(0.0, 0.0)).await;
    assert_eq!(sun_minutes(&patch.points[0], DECEMBER, GREENWICH.lat_lon()), 0);
}

/// One cell wide in either survey, and gone from the preview too.
#[tokio::test]
async fn a_cable_is_in_neither_the_patch_nor_the_preview() {
    let cable = |cell_m: f64| move |_: f64, n: f64| if (n + 8.0).abs() < cell_m / 2.0 { 14.0 } else { 0.0 };
    for (scans, spot) in [(Scans::greenwich(cable(1.0)), GREENWICH), (Scans::holyrood(cable(0.5)), HOLYROOD)]
    {
        let pin = spot.pin(0.0, 0.0);
        assert!(height_at(&scans.build(&pin).await.points[0], 180.0) < 0.1);
        let preview = scans.preview(&pin).await;
        assert!(preview.heights_cm.iter().all(|cm| f32::from(*cm) / 100.0 + preview.base_m == GROUND));
    }
}

/// The pin is on a lawn, and 1.5 m north of it a terrace is 1.8 m higher. From up there the wall is lower.
#[tokio::test]
async fn each_point_looks_from_its_own_ground() {
    let terrace = |n: f64| if n > 1.5 { 1.8 } else { 0.0 };
    let scans = Scans::greenwich(|_, n| if (-30.5..-20.5).contains(&n) { 6.0 } else { terrace(n) });
    let ground = |_: f64, n: f64| GROUND + terrace(n - GREENWICH.n);
    scans.copied("TQ3575", "ground", english(535_000.0, 175_000.0, GREENWICH, ground));
    let patch = scans.build(&GREENWICH.pin(0.0, 0.0)).await;
    assert_eq!(patch.points.len(), 25);
    for point in &patch.points {
        let north = f64::from(point.north_m);
        let want = ((6.0 - EYE_M - f64::from(terrace(north))) / (20.5 + north)).atan().to_degrees();
        let got = height_at(point, 180.0);
        assert!((got - want).abs() < 0.15, "{north:.2} m north: {got:.2}, expected {want:.2}");
    }
}

/// A 20 m block of flats stands 15 m away, in the next 5 km square.
#[tokio::test]
async fn a_neighbour_in_the_next_square_is_seen_and_never_guessed() {
    let flats = |_: f64, n: f64| if (180_010.0..180_030.0).contains(&n) { GROUND + 20.0 } else { GROUND };
    let scans = Scans::none();
    let lawn = |_: f64, _: f64| GROUND;
    scans.copied("TQ3575", "surface", english(535_000.0, 175_000.0, SEAM, flats));
    scans.copied("TQ3575", "ground", english(535_000.0, 175_000.0, SEAM, lawn));
    scans.copied("TQ3580", "ground", english(535_000.0, 180_000.0, SEAM, lawn));
    let pin = SEAM.pin(0.0, 0.0);
    // Not copied yet: no patch, by any door.
    assert_eq!(scans.check(&pin).await, Ok(Scan::Preparing { retry_after_secs: 30 }));
    let build = scans.maker().build(&scans.ports(), &pin, StandingOn::Ground).await;
    assert_eq!(build, Ok(Scan::Preparing { retry_after_secs: 30 }));

    scans.copied("TQ3580", "surface", english(535_000.0, 180_000.0, SEAM, flats));
    let patch = scans.build(&pin).await;
    let want = ((20.0 - EYE_M) / 14.5_f64).atan().to_degrees();
    let got = height_at(&patch.points[0], -TO_GRID);
    assert!((got - want).abs() < 0.5, "{got:.1}, expected {want:.1}");
    assert_eq!(patch.coverage, 1.0);
}

/// What the Agency says it does not have counts as a gap, and the patch says how much is missing.
#[tokio::test]
async fn a_square_that_does_not_exist_lowers_the_coverage() {
    let scans = Scans::none();
    let lawn = |_: f64, _: f64| GROUND;
    scans.copied("TQ3575", "surface", english(535_000.0, 175_000.0, SEAM, lawn));
    scans.copied("TQ3575", "ground", english(535_000.0, 175_000.0, SEAM, lawn));
    for model in ["surface", "ground"] {
        let key = format!("{STORE}TQ3580/{model}");
        scans.world.state().db.states.insert(key, (r#""empty""#.to_owned(), sl_testkit::NOON));
    }
    let patch = scans.build(&SEAM.pin(0.0, 0.0)).await;
    assert!((patch.coverage - 0.5).abs() < 0.02, "{}", patch.coverage);
}

/// A shrub just under 2 m tall, a metre from the pin. When the pin moves onto it, one spot loses over four hours of
/// June sun. The average over the area hardly notices.
#[tokio::test]
async fn the_answer_holds_when_the_pin_moves_a_metre() {
    let shrub = |e: f64, n: f64| if (1.0..3.0).contains(&e) && n.abs() < 1.0 { 1.95 } else { 0.0 };
    let (scans, at) = (Scans::greenwich(shrub), GREENWICH.lat_lon());
    let mut spot = Vec::new();
    let mut area = Vec::new();
    for (east, north) in [(0.0, 0.0), (1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
        let patch = scans.build(&GREENWICH.pin(east, north)).await;
        let sky: f64 = patch.points.iter().map(|p| f64::from(p.sky_view)).sum();
        let minutes: usize = patch.points.iter().map(|p| sun_minutes(p, JUNE, at)).sum();
        let count = patch.points.len() as f64;
        spot.push((f64::from(patch.points[0].sky_view), sun_minutes(&patch.points[0], JUNE, at) as f64));
        area.push((sky / count, minutes as f64 / count));
    }
    let moved = |all: &[(f64, f64)]| {
        let most =
            |of: fn(&(f64, f64)) -> f64| all.iter().map(|x| (of(x) - of(&all[0])).abs()).fold(0.0, f64::max);
        (most(|x| x.0), most(|x| x.1))
    };
    let (spot, area) = (moved(&spot), moved(&area));
    assert!(spot.0 > 0.05 && spot.1 > 200.0, "sky {} and {} minutes", spot.0, spot.1);
    assert!(area.0 < 0.02 && area.1 < 20.0, "sky {} and {} minutes", area.0, area.1);
}

#[tokio::test]
async fn sources_name_the_survey_under_the_pin_first() {
    let patch = Scans::greenwich(|_, _| 0.0).build(&GREENWICH.pin(0.0, 0.0)).await;
    assert_eq!(patch.survey.id, "gb-eng-composite-2022");
    // The Agency's own survey index lists flights in 2018 and 2020 over this square.
    assert_eq!(patch.survey.flown, "2018 to 2020");
    // Only sea around, so no hills went into it.
    let ids: Vec<&str> = patch.sources.iter().map(|s| s.id.as_ref()).collect();
    assert_eq!(ids, ["gb-eng-composite-2022"]);
    assert_eq!(
        patch.sources[0].credit,
        "\u{a9} Environment Agency copyright and/or database right 2022. All rights reserved."
    );
}

/// The newest survey has a hole beside the pin, and an older one fills it.
#[tokio::test]
async fn an_older_scan_fills_a_hole_and_is_credited() {
    let hole = |e: f64, n: f64| {
        if (10.0..30.0).contains(&e) && n.abs() < 20.0 { f32::NAN } else { 0.0 }
    };
    let scans = Scans::holyrood(hole);
    scans.older_holyrood(|e, _| if (15.0..25.0).contains(&e) { 12.0 } else { 0.0 });
    let patch = scans.build(&HOLYROOD.pin(0.0, 0.0)).await;
    let want = ((12.0 - EYE_M) / 15.0).atan().to_degrees();
    let got = height_at(&patch.points[0], 90.0);
    assert!((got - want).abs() < 1.0, "{got:.1}, expected {want:.1}");
    assert_eq!(patch.coverage, 1.0);
    let ids: Vec<&str> = patch.sources.iter().map(|s| s.id.as_ref()).collect();
    assert_eq!(ids, ["gb-sct-phase-5", "gb-sct-phase-3"]);
    assert_eq!(patch.survey.id, "gb-sct-phase-5");
    // Only the part around the hole: at the coast the sea is a hole in every survey there is.
    let read = |name: &str| -> usize {
        let state = scans.world.state();
        state.requests.iter().filter(|r| r.url.contains(name)).map(|r| r.max_bytes).sum()
    };
    let (newer, older) = (read("DSM_PHASE5"), read("DSM_PHASE3"));
    assert!(older * 8 < newer, "{older} bytes of the older file and {newer} of the newer");
    scans.world.assert_no_strays();
}

#[tokio::test]
async fn places_nobody_has_scanned() {
    let scans = Scans::none();
    for (name, lat, lon) in [
        ("Cardiff Castle", 51.4816, -3.1819),
        ("Belfast City Hall", 54.5966, -5.9302),
        ("St Magnus Cathedral, Kirkwall", 58.9815, -2.9600),
        ("Portree harbour", 57.4125, -6.1920),
        ("the Eiffel Tower", 48.8584, 2.2945),
        ("the North Sea", 56.0, 1.0),
    ] {
        let pin = sl_core::ExactPin::new(lat, lon).unwrap();
        assert_eq!(scans.check(&pin).await, Ok(Scan::NotCovered), "{name}");
        let (maker, ports) = (scans.maker(), scans.ports());
        assert_eq!(maker.build(&ports, &pin, StandingOn::Ground).await, Ok(Scan::NotCovered), "{name}");
        assert_eq!(maker.preview(&ports, &pin).await, Ok(Scan::NotCovered), "{name}");
    }
    assert!(scans.world.state().requests.is_empty() && scans.world.state().jobs.is_empty());
}

#[tokio::test]
async fn a_preview_lands_the_pin_where_it_was_put() {
    for (scans, spot, cells, cell_m) in
        [(Scans::greenwich(wall), GREENWICH, 100, 1.0), (Scans::holyrood(wall), HOLYROOD, 200, 0.5_f64)]
    {
        let preview = scans.preview(&spot.pin(0.0, 0.0)).await;
        assert_eq!((preview.width, preview.height, preview.cell_m), (cells, cells, cell_m as f32));
        assert_eq!(preview.heights_cm.len(), usize::from(cells) * usize::from(cells));
        assert_eq!(preview.ground_cm.len(), preview.heights_cm.len());
        assert!(preview.relief_png.starts_with(b"\x89PNG"));
        // Within a millionth of a degree, which is a tenth of a metre.
        let (col, row) = (f64::from(preview.pin_col), f64::from(preview.pin_row));
        let [a, b, c, d, e, f] = preview.to_lat_lon;
        let (lat, lon) = (a + b * col + c * row, d + e * col + f * row);
        let at = spot.lat_lon();
        assert!((lat - at.lat).abs() < 1e-6 && (lon - at.lon).abs() < 1e-6, "{lat},{lon}");

        // The wall is 10 m high, 10.5 to 12.5 m south of the pin.
        let height = |metres_south: f64| {
            let row = (row + metres_south / cell_m) as usize;
            let i = row * usize::from(cells) + col as usize;
            (f32::from(preview.heights_cm[i]) / 100.0, f32::from(preview.ground_cm[i]) / 100.0)
        };
        assert_eq!(preview.base_m + height(11.5).0, GROUND + 10.0);
        assert_eq!(preview.base_m + height(11.5).1, GROUND);
        assert_eq!(preview.base_m + height(9.0).0, GROUND);
    }
}

/// West of 2 degrees west the grid leans one way and east of it the other.
#[tokio::test]
async fn grid_north_agrees_with_the_previews_own_corners() {
    // First-order theory: (-2 - lon) * sin(lat), the other way round.
    for (scans, spot, theory) in
        [(Scans::greenwich(wall), GREENWICH, 1.563), (Scans::holyrood(wall), HOLYROOD, -0.962)]
    {
        let preview = scans.preview(&spot.pin(0.0, 0.0)).await;
        let [_, _, lat_down, _, _, lon_down] = preview.to_lat_lon;
        let east = -lon_down * spot.lat_lon().lat.to_radians().cos();
        let up = east.atan2(-lat_down).to_degrees();
        let said = f64::from(preview.grid_north_deg);
        assert!((said - up).abs() < 0.02, "{said} is not the {up} its corners give");
        assert!((said - theory).abs() < 0.02, "{said} is not {theory}");
    }
}
