//! Finding a place by name or postcode, and knowing where Britain stops.

use sl_core::{
    Cell, Ports, Result,
    region::{Credited, Place},
};

/// Whether a cell inside the box is the UK's rather than Ireland's, France's or the open sea.
pub fn is_british(_cell: Cell) -> bool {
    true
}

pub async fn find(_ports: &Ports, _text: &str) -> Result<Credited<Place>> {
    Ok(Credited::default())
}
