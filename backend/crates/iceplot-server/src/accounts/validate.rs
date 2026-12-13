//! Rules for what people may type: usernames, passwords, and saved-chart fields.
//! Each rule returns the message shown to the person, written as guidance.

pub const USERNAME_MIN: usize = 3;
pub const USERNAME_MAX: usize = 32;
/// NIST SP 800-63B: at least 8 characters, and allow at least 64.
pub const PASSWORD_MIN: usize = 8;
pub const PASSWORD_MAX: usize = 256;
pub const TITLE_MAX: usize = 120;
pub const QUERY_MAX: usize = 2_000;

pub fn username(raw: &str) -> Result<&str, String> {
    let name = raw.trim();
    let len = name.chars().count();
    let allowed = name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'));
    let starts_well = name
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphanumeric());
    if (USERNAME_MIN..=USERNAME_MAX).contains(&len) && allowed && starts_well {
        Ok(name)
    } else {
        Err(format!(
            "Choose a username of {USERNAME_MIN} to {USERNAME_MAX} characters, using letters, \
             numbers, dots, dashes or underscores, and starting with a letter or number."
        ))
    }
}

/// Passwords are taken exactly as typed (no trimming), so what was chosen is what is checked.
pub fn password<'a>(password: &'a str, username: &str) -> Result<&'a str, String> {
    let len = password.chars().count();
    if len < PASSWORD_MIN {
        return Err(format!(
            "Use a password of at least {PASSWORD_MIN} characters."
        ));
    }
    if len > PASSWORD_MAX {
        return Err(format!(
            "Use a password of at most {PASSWORD_MAX} characters."
        ));
    }
    if password.trim().eq_ignore_ascii_case(username.trim()) {
        return Err("Use a password that is different from your username.".into());
    }
    Ok(password)
}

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
    fn usernames() {
        assert_eq!(username("  jfresh_fan "), Ok("jfresh_fan"));
        assert_eq!(username("a.b-c"), Ok("a.b-c"));
        for bad in ["ab", "_leading", "has space", "émile", "", &"x".repeat(33)] {
            assert!(username(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn passwords() {
        assert!(password("correct horse", "sam").is_ok());
        assert!(password("short", "sam").is_err());
        assert!(password(&"p".repeat(PASSWORD_MAX + 1), "sam").is_err());
        assert!(password("Samantha99", "samantha99").is_err());
        // Length counts characters, not bytes.
        assert!(password("ééééééé", "sam").is_err());
        assert!(password("éééééééé", "sam").is_ok());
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
