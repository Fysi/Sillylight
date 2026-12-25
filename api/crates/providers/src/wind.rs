//! Average wind speed from what the open models publish.

use core::f64::consts::PI;

/// Average speed from the speed of the averaged arrow and the reported spread.
///
/// The ECMWF and NCEP means give the speed of the *averaged arrow*, not the average speed. When members disagree
/// about direction the arrows cancel and the wind looks too light: at Greenwich on 25 December 2026 it was 16 to 27
/// percent low from day six on. Their spread matches the scatter of one wind component, so the average speed is the
/// mean of a Rice distribution. Against real members that was 0.05 to 0.2 m/s out, where the uncorrected value was
/// up to 1.2 m/s low. The Met Office and WeatherNext 3 publish the true average and need none of this.
pub(crate) fn average_speed(arrow: f64, spread: f64) -> Option<f64> {
    if !(arrow.is_finite() && spread.is_finite()) || arrow < 0.0 || spread < 0.0 {
        return None;
    }
    if spread < 1e-6 || arrow > 6.0 * spread {
        // Members agree on direction: only a small correction is left.
        return Some(if arrow > 0.0 { arrow + spread * spread / (2.0 * arrow) } else { 0.0 });
    }
    let x = (arrow / spread).powi(2) / 4.0;
    // Midpoint sums for the scaled Bessel functions exp(-x) I0(x) and exp(-x) I1(x). The integrand
    // is periodic, so 32 points are exact to rounding for x up to 9.
    let (mut i0, mut i1) = (0.0, 0.0);
    for k in 0..32 {
        let c = (PI * (f64::from(k) + 0.5) / 32.0).cos();
        let e = (x * (c - 1.0)).exp() / 32.0;
        i0 += e;
        i1 += e * c;
    }
    Some(spread * (PI / 2.0).sqrt() * ((1.0 + 2.0 * x) * i0 + 2.0 * x * i1))
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn known_rice_means() {
        // Rayleigh: sqrt(pi/2). Rice(1,1) = 1.548572, from I0(1/4) = 1.015686 and I1(1/4) = 0.125979.
        assert!((average_speed(0.0, 1.0).unwrap() - 1.253_314_137).abs() < 1e-8);
        assert!((average_speed(1.0, 1.0).unwrap() - 1.548_572).abs() < 1e-5);
        assert_eq!(average_speed(5.0, 0.0), Some(5.0));
        assert_eq!(average_speed(0.0, 0.0), Some(0.0));
        assert_eq!(average_speed(-1.0, 1.0), None);
        assert_eq!(average_speed(1.0, f64::NAN), None);
    }

    /// 51 real members of ECMWF's AIFS, hour by hour. The correction brings the average error under a third.
    #[test]
    fn closer_to_the_real_members_than_the_arrow() {
        let recorded: serde_json::Value =
            serde_json::from_str(include_str!("../tests/fixtures/aifs_wind.json")).unwrap();
        let (mut before, mut after) = (0.0, 0.0);
        for hour in recorded["hours"].as_array().unwrap() {
            let members: Vec<f64> = serde_json::from_value(hour["members"].clone()).unwrap();
            let truth = members.iter().sum::<f64>() / members.len() as f64;
            let arrow = hour["arrow"].as_f64().unwrap();
            before += (arrow - truth).abs();
            after += (average_speed(arrow, hour["spread"].as_f64().unwrap()).unwrap() - truth).abs();
        }
        assert!(after < before / 3.0, "{after} {before}");
    }

    proptest! {
        #[test]
        fn never_slower_than_the_arrow(arrow in 0.0f64..60.0, spread in 0.0f64..20.0) {
            let s = average_speed(arrow, spread).unwrap();
            prop_assert!(s >= arrow - 1e-9);
            // Root mean square speed is an upper bound for the average.
            prop_assert!(s <= (arrow * arrow + 2.0 * spread * spread).sqrt() + 1e-9);
        }

        #[test]
        fn smooth_where_the_two_formulas_meet(spread in 0.1f64..10.0) {
            let below = average_speed(6.0 * spread * 0.999_999, spread).unwrap();
            let above = average_speed(6.0 * spread * 1.000_001, spread).unwrap();
            prop_assert!((below - above).abs() < 2e-3 * spread);
        }
    }
}
