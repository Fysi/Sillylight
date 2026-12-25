//! Ordnance Survey tile names such as `NT27`, `NT27SE`, `NT2673` and `TQ37ne`.

const LETTERS: &[u8; 25] = b"ABCDEFGHJKLMNOPQRSTUVWXYZ";

/// How a survey cuts the country into files.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TileSize {
    /// `NT27`
    Km10,
    /// `NT27SE`
    Km5,
    /// `NT2673`
    Km1,
}

impl TileSize {
    #[must_use]
    pub const fn metres(self) -> u32 {
        match self {
            Self::Km10 => 10_000,
            Self::Km5 => 5_000,
            Self::Km1 => 1_000,
        }
    }
}

/// Name of the tile whose south-west corner is at `col`, `row` in units of the tile size.
/// `None` outside the lettered grid.
#[must_use]
pub fn name(size: TileSize, col: u32, row: u32) -> Option<String> {
    let (e, n) = (col.checked_mul(size.metres())?, row.checked_mul(size.metres())?);
    let square = square(e, n)?;
    let (x, y) = (e % 100_000, n % 100_000);
    Some(match size {
        TileSize::Km10 => format!("{square}{}{}", x / 10_000, y / 10_000),
        TileSize::Km5 => {
            let ns = if y % 10_000 >= 5_000 { 'N' } else { 'S' };
            let ew = if x % 10_000 >= 5_000 { 'E' } else { 'W' };
            format!("{square}{}{}{ns}{ew}", x / 10_000, y / 10_000)
        }
        TileSize::Km1 => format!("{square}{:02}{:02}", x / 1_000, y / 1_000),
    })
}

/// The Environment Agency's download name for a 5 km square, for example `TQ3575`.
#[must_use]
pub fn environment_agency_name(col: u32, row: u32) -> Option<String> {
    let (e, n) = (col.checked_mul(5_000)?, row.checked_mul(5_000)?);
    let square = square(e, n)?;
    Some(format!("{square}{:02}{:02}", e % 100_000 / 1_000, n % 100_000 / 1_000))
}

fn square(e: u32, n: u32) -> Option<String> {
    let (e100, n100) = (e / 100_000, n / 100_000);
    if e100 > 6 || n100 > 12 {
        return None;
    }
    let down = 19 - n100;
    let first = (down - down % 5) + (e100 + 10) / 5;
    let second = down * 5 % 25 + e100 % 5;
    let letter = |i: u32| LETTERS.get(i as usize).map(|b| char::from(*b));
    Some([letter(first)?, letter(second)?].iter().collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(size: TileSize, e: u32, n: u32) -> String {
        name(size, e / size.metres(), n / size.metres()).unwrap()
    }

    #[test]
    fn edinburgh_castle_and_friends() {
        assert_eq!(at(TileSize::Km10, 325_160, 673_490), "NT27");
        assert_eq!(at(TileSize::Km5, 325_160, 673_490), "NT27SE");
        assert_eq!(at(TileSize::Km1, 325_160, 673_490), "NT2573");
        assert_eq!(at(TileSize::Km5, 538_890, 177_330), "TQ37NE");
        assert_eq!(at(TileSize::Km10, 447_000, 1_141_000), "HU44");
        assert_eq!(environment_agency_name(107, 35).unwrap(), "TQ3575");
        assert_eq!(environment_agency_name(76, 79).unwrap(), "SJ8095");
    }

    #[test]
    fn off_the_lettered_grid() {
        assert_eq!(name(TileSize::Km10, 90, 5), None);
        assert_eq!(name(TileSize::Km1, u32::MAX, u32::MAX), None);
    }
}
