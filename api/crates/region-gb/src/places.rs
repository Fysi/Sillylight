//! Finding a place by name or postcode.

use sl_core::{Ports, Result, region::Place};

pub async fn find(_ports: &Ports, _text: &str) -> Result<Vec<Place>> {
    Ok(Vec::new())
}
