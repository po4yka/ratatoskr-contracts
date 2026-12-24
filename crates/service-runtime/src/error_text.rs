//! Error text for a log line.

use std::error::Error;

/// The longest text of one logged error.
const LIMIT: usize = 500;

/// The error and its sources on one bounded line.
///
/// A source is left out when the text already ends with it, because many errors repeat it.
pub(crate) fn describe(error: &(dyn Error + 'static)) -> String {
    let mut text = error.to_string();
    let mut source = error.source();
    while let Some(cause) = source {
        let cause_text = cause.to_string();
        if !text.ends_with(&cause_text) {
            text.push_str(": ");
            text.push_str(&cause_text);
        }
        source = cause.source();
    }
    one_line(&text)
}

/// Replaces control characters and cuts the text to the limit.
pub(crate) fn one_line(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(LIMIT)
        .collect()
}
