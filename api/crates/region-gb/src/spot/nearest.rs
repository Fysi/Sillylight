//! Which forecast site stands for a place.

use sl_core::LatLon;
use sl_metoffice::site::{Site, SiteTable};

/// Closer than this, the site is the place, however high it is: somebody on Ben Nevis wants the summit.
const SAME_PLACE_KM: f64 = 1.0;
/// Temperature falls by about 6.5 °C per kilometre of height, far faster than it changes along the ground. So 100 m of
/// height counts like one more kilometre of distance.
const KM_PER_METRE_UP: f64 = 0.01;
const NEIGHBOURS: usize = 8;

/// The site to use, its row in the table, and how far away it is in kilometres.
///
/// We know where a place is but not how high. Many sites are summits, and people live at the bottom, so beyond a
/// kilometre a higher site counts as further away. Checked against terrain heights and compared with taking the
/// nearest: on 5,932 British towns and villages, sites more than 200 m off went from 17 to 7, and on 1,000 points on
/// valley floors, sites more than 300 m off went from 267 to 42.
pub fn choose(sites: &SiteTable, place: LatLon) -> Option<(usize, Site, f64)> {
    let near = sites.nearest(place, NEIGHBOURS);
    if let Some(here) = near.first().filter(|(_, _, km)| *km <= SAME_PLACE_KM) {
        return Some(*here);
    }
    let cost = |(_, site, km): &(usize, Site, f64)| km + KM_PER_METRE_UP * f64::from(site.altitude);
    near.into_iter().min_by(|a, b| cost(a).total_cmp(&cost(b)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use sl_metoffice::spot::SpotFile;

    /// All 8,667 real sites.
    fn sites() -> SiteTable {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../metoffice/fixtures/spot/temperature_full.nc");
        SpotFile::parse(&std::fs::read(path).unwrap(), &mut Vec::new()).unwrap().sites().unwrap()
    }

    fn chosen(sites: &SiteTable, lat: f64, lon: f64) -> (f32, f64) {
        let (row, site, km) = choose(sites, LatLon { lat, lon }).unwrap();
        assert_eq!(sites.row(site.id), Some(row));
        (site.altitude, km)
    }

    #[test]
    fn a_summit_stands_for_itself_and_not_for_the_glen() {
        let sites = sites();
        // The nearest site to the summit cell of Ben Nevis is the mountain itself.
        let (height, km) = chosen(&sites, 56.80, -5.00);
        assert!(height > 1300.0 && km < 1.0, "{height} m, {km} km");
        // Glen Nevis visitor centre, on the valley floor, among seven sites from 650 to 1,344 m.
        assert_eq!(chosen(&sites, 56.81, -5.07).0, 44.0);
        // Further up the glen the summit is the nearest site of all, but not within a kilometre.
        assert_eq!(chosen(&sites, 56.78, -5.02).0, 44.0);
    }

    #[test]
    fn flat_country_gets_the_nearest() {
        let sites = sites();
        let observatory = LatLon { lat: 51.48, lon: 0.0 };
        let (row, site, km) = choose(&sites, observatory).unwrap();
        assert_eq!((row, km), (sites.nearest(observatory, 1)[0].0, sites.nearest(observatory, 1)[0].2));
        assert_eq!(site.id.to_string(), "00352533");
        assert_eq!(choose(&SiteTable::default(), observatory), None);
    }
}
