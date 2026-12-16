//! Rules for what people may type in saved-chart fields, and for the profile details
//! Google sends. Each chart rule returns the message shown to the person, written as
//! guidance.

pub const TITLE_MAX: usize = 120;
pub const QUERY_MAX: usize = 2_000;
pub const NAME_MAX: usize = 100;
pub const EMAIL_MAX: usize = 320;
/// OpenID Connect caps the subject identifier at 255 ASCII characters.
pub const SUBJECT_MAX: usize = 255;

pub fn title(raw: &str) -> Result<String, String> {
    let title = raw.trim();
    let len = title.chars().count();
    if len == 0 || len > TITLE_MAX || title.chars().any(char::is_control) {
        return Err(format!(
            "Give the chart a name of 1 to {TITLE_MAX} characters."
        ));
    }
    Ok(title.to_owned())
}

/// A display name as shown in the page header: control characters removed, spaces
/// collapsed, and cut to [`NAME_MAX`] characters. Empty when nothing is left.
pub fn display_name(raw: &str) -> String {
    raw.split(|c: char| c.is_whitespace() || c.is_control())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(NAME_MAX)
        .collect()
}

/// A chart's settings, as the query string of its studio URL without the leading `?`.
pub fn query(raw: &str) -> Result<&str, String> {
    let ok = raw.len() <= QUERY_MAX
        && !raw.starts_with('?')
        && raw.bytes().all(|b| b.is_ascii_graphic() && b != b'#');
    if ok {
        Ok(raw)
    } else {
        Err(format!(
            "Chart settings must be a URL query string of at most {QUERY_MAX} characters."
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_names() {
        assert_eq!(display_name("  Sam \t Reinhart\n"), "Sam Reinhart");
        assert_eq!(display_name("\u{7}"), "");
        assert_eq!(
            display_name(&"é".repeat(NAME_MAX + 5)).chars().count(),
            NAME_MAX
        );
    }

    #[test]
    fn titles() {
        assert_eq!(title("  McDavid card "), Ok("McDavid card".into()));
        assert!(title("   ").is_err());
        assert!(title("tab\tinside").is_err());
        assert!(title(&"t".repeat(TITLE_MAX + 1)).is_err());
        assert!(title(&"é".repeat(TITLE_MAX)).is_ok());
    }

    #[test]
    fn queries() {
        assert_eq!(
            query("season=2024&players=1,2"),
            Ok("season=2024&players=1,2")
        );
        assert_eq!(query(""), Ok(""));
        for bad in ["?season=2024", "a=b#frag", "a=b c", "a=\u{e9}"] {
            assert!(query(bad).is_err(), "{bad}");
        }
        assert!(query(&"a".repeat(QUERY_MAX + 1)).is_err());
    }
}
