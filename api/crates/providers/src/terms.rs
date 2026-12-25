//! Where Google's terms let us show WeatherNext 3.

/// Section 1(c) of the terms, read on 25 December 2026, leaves out Japan, South Korea, Indonesia, Cuba, Iran, North
/// Korea, and the Crimea, Donetsk and Luhansk regions. A country code cannot tell those regions apart, so Ukraine
/// and Russia are left out whole.
const LEFT_OUT: [&str; 8] = ["JP", "KR", "ID", "CU", "IR", "KP", "UA", "RU"];

/// Whether a caller from `country` may get a blend with WeatherNext 3 in it. Not when nobody knows where they are:
/// Cloudflare says `XX` for that and `T1` for Tor.
pub(crate) fn allow_weathernext(country: Option<&str>) -> bool {
    country.is_some_and(|code| {
        let is_code = code.len() == 2 && code.bytes().all(|b| b.is_ascii_alphabetic());
        is_code
            && !code.eq_ignore_ascii_case("XX")
            && !LEFT_OUT.iter().any(|out| code.eq_ignore_ascii_case(out))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn countries() {
        for code in ["GB", "gb", "IE", "US", "FR"] {
            assert!(allow_weathernext(Some(code)), "{code}");
        }
        let left_out = ["JP", "KR", "ID", "CU", "IR", "KP", "UA", "RU", "jp", "Kr"];
        let nobody_knows = ["", "XX", "xx", "T1", "GBR", "G", "é"];
        for code in left_out.into_iter().chain(nobody_knows) {
            assert!(!allow_weathernext(Some(code)), "{code}");
        }
        assert!(!allow_weathernext(None));
    }
}
