//! Finding a place by name or postcode, and knowing where Britain stops.

mod gazetteer;
mod postcode;

pub use gazetteer::nation;

use postcode::Typed;
use sl_core::{
    Cell, Error, Ports, Result,
    region::{Credited, Place},
};

/// Names are looked up in the bundled list and go nowhere. A postcode goes to one service, in the body of a request.
pub async fn find(ports: &Ports, text: &str) -> Result<Credited<Place>> {
    match postcode::read(text) {
        Typed::Whole(code) => postcode::find(ports, &code).await,
        // The service can look up the first half of a postcode, but only from a URL.
        Typed::Part => Err(Error::InvalidInput(
            "Type the whole postcode, such as SE10 8XJ, or the name of a town or village",
        )),
        Typed::Name => Ok(gazetteer::find(text)),
    }
}

/// One count per row of cells from the south: how often it changes between out and in. Then the columns where it does.
/// `api/scripts/places.py` makes it.
static MASK: &[u8] = include_bytes!("../assets/places_mask.bin");
const ROWS: usize = 1116;
/// The south-west corner of the box, in hundredths of a degree.
const SOUTH: f64 = 4980.0;
const WEST: f64 = -870.0;

/// Whether a cell inside the box is the UK's or the Isle of Man's, or the sea around them, rather than Ireland's,
/// France's or the open sea.
///
/// It is when British land is within 25 km, and not more than 1 km further than Irish or French land. The kilometre
/// is for homes in cells whose middle is across the border, and lets in Lifford, opposite Strabane, and the shore
/// opposite Magilligan Point.
pub fn is_british(cell: Cell) -> bool {
    let middle = cell.centre();
    let steps = |degrees: f64, from: f64| (degrees * 100.0).round() - from;
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "negative numbers become 0")]
    let (row, column) = (steps(middle.lat, SOUTH) as usize, steps(middle.lon, WEST) as u16);
    let (counts, changes) = MASK.split_at_checked(ROWS).unwrap_or_default();
    let before: usize = counts.iter().take(row).map(|n| usize::from(*n)).sum();
    let count = counts.get(row).map_or(0, |n| usize::from(*n));
    let row = changes.as_chunks::<2>().0.iter().skip(before).take(count);
    row.filter(|at| u16::from_le_bytes(**at) <= column).count() % 2 == 1
}
