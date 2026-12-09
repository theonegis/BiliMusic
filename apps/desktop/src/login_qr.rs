pub(crate) struct LoginQr {
    pub(crate) width: usize,
    pub(crate) runs: Vec<(usize, usize, usize)>,
}

impl LoginQr {
    pub(crate) fn from_rows(rows: &[String]) -> Option<Self> {
        let width = rows.len();
        if !(21..=177).contains(&width) || (width - 21) % 4 != 0 {
            return None;
        }

        let mut runs = Vec::new();
        for (y, row) in rows.iter().enumerate() {
            if row.len() != width {
                return None;
            }
            let mut start = None;
            for (x, module) in row.bytes().chain([b'0']).enumerate() {
                match module {
                    b'1' => {
                        start.get_or_insert(x);
                    }
                    b'0' => {
                        if let Some(start) = start.take() {
                            runs.push((start, y, x - start));
                        }
                    }
                    _ => return None,
                }
            }
        }
        (!runs.is_empty()).then_some(Self { width, runs })
    }
}

#[cfg(test)]
mod tests {
    use super::LoginQr;

    #[test]
    fn accepts_a_square_qr_and_combines_adjacent_dark_modules() {
        let rows: Vec<_> = (0..21)
            .map(|row| {
                if row == 0 {
                    "011000001000000000000".to_string()
                } else {
                    "0".repeat(21)
                }
            })
            .collect();
        let code = LoginQr::from_rows(&rows).expect("valid version 1 matrix");
        assert_eq!(code.width, 21);
        assert_eq!(code.runs, vec![(1, 0, 2), (8, 0, 1)]);
    }

    #[test]
    fn rejects_malformed_or_unreasonably_large_matrices() {
        assert!(LoginQr::from_rows(&["1".repeat(20); 1]).is_none());
        assert!(LoginQr::from_rows(&vec!["2".repeat(21); 21]).is_none());
        assert!(LoginQr::from_rows(&vec!["1".repeat(180); 180]).is_none());
    }
}
