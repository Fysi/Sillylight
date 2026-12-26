//! Who made the data and what their licence lets us do with it.

use serde::{Deserialize, Serialize};
use std::borrow::Cow;

/// Licences sorted by what they stop us mixing.
///
/// - `share_alike`: CC BY-SA. Anything built from it goes out on the same terms.
/// - `weather_next`: Google's WeatherNext terms: never raw for a future time, and not everywhere.
/// - `open`: credit is all it asks for.
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LicenceClass {
    ShareAlike,
    WeatherNext,
    Open,
}

impl LicenceClass {
    /// Whether two values may be combined into one number. They may always sit side by side.
    pub const fn mixes_with(self, other: Self) -> bool {
        !matches!(
            (self, other),
            (Self::ShareAlike, Self::WeatherNext) | (Self::WeatherNext, Self::ShareAlike)
        )
    }
}

type Text = Cow<'static, str>;

/// One data source as every response must credit it.
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Source {
    /// Stable id, such as `met-office-spot`.
    #[cfg_attr(feature = "openapi", schema(value_type = String))]
    pub id: Text,
    #[cfg_attr(feature = "openapi", schema(value_type = String))]
    pub name: Text,
    /// The exact credit line its licence asks for.
    #[cfg_attr(feature = "openapi", schema(value_type = String))]
    pub credit: Text,
    #[cfg_attr(feature = "openapi", schema(value_type = String))]
    pub licence: Text,
    #[cfg_attr(feature = "openapi", schema(value_type = String))]
    pub licence_url: Text,
    #[cfg_attr(feature = "openapi", schema(value_type = String))]
    pub url: Text,
    pub class: LicenceClass,
    /// Whether what we show was changed from what they published.
    pub modified: bool,
}

/// Adds `more` to `list`, skipping sources already in it.
pub fn credit(list: &mut Vec<Source>, more: impl IntoIterator<Item = Source>) {
    for source in more {
        if !list.iter().any(|known| known.id == source.id) {
            list.push(source);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::LicenceClass::{Open, ShareAlike, WeatherNext};

    #[test]
    fn met_office_and_weathernext_never_share_a_number() {
        assert!(!ShareAlike.mixes_with(WeatherNext));
        assert!(!WeatherNext.mixes_with(ShareAlike));
        for class in [Open, ShareAlike, WeatherNext] {
            assert!(class.mixes_with(class) && class.mixes_with(Open) && Open.mixes_with(class));
        }
    }
}
