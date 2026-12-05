use crate::error::AppError;

/// Normalise a Pakistani mobile number to E.164 (`+923XXXXXXXXX`).
/// Accepts `+923XXXXXXXXX`, `923XXXXXXXXX`, `03XXXXXXXXX` (spaces and dashes ignored).
pub fn normalize_pk_mobile(input: &str) -> Result<String, AppError> {
    let cleaned: String = input
        .chars()
        .filter(|c| !matches!(c, ' ' | '-' | '(' | ')'))
        .collect();
    let digits = if let Some(rest) = cleaned.strip_prefix("+92") {
        rest.to_string()
    } else if let Some(rest) = cleaned.strip_prefix("0092") {
        rest.to_string()
    } else if cleaned.len() == 12 && cleaned.starts_with("92") {
        cleaned[2..].to_string()
    } else if let Some(rest) = cleaned.strip_prefix('0') {
        rest.to_string()
    } else {
        return Err(invalid());
    };
    // Mobile numbers: 3XXXXXXXXX (10 digits, starting with 3).
    if digits.len() == 10 && digits.starts_with('3') && digits.chars().all(|c| c.is_ascii_digit()) {
        Ok(format!("+92{digits}"))
    } else {
        Err(invalid())
    }
}

fn invalid() -> AppError {
    AppError::InvalidPhone("Enter a Pakistani mobile number like 03001234567".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_valid_formats() {
        for s in [
            "+923001234567",
            "03001234567",
            "923001234567",
            "0300-1234567",
            "+92 300 1234567",
            "00923001234567",
        ] {
            assert_eq!(
                normalize_pk_mobile(s).ok().as_deref(),
                Some("+923001234567"),
                "{s}"
            );
        }
    }

    #[test]
    fn rejects_invalid() {
        for s in [
            "",
            "3001234567",
            "+922134567890",
            "0300123456",
            "030012345678",
            "+14155550100",
            "0300abc4567",
            "02134567890",
        ] {
            assert!(normalize_pk_mobile(s).is_err(), "{s}");
        }
    }
}
