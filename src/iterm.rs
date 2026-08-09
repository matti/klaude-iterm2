//! iTerm2's proprietary escape sequences.
//!
//! Sources:
//!   <https://iterm2.com/documentation-badges.html>
//!   <https://iterm2.com/documentation-escape-codes.html>

/// Badge text is an iTerm2 "interpolated string" where `\(...)` is an
/// expression. User data is sanitized so a directory name cannot evaluate.
fn literal(text: &str) -> String {
    text.replace("\\(", "(")
}

/// `OSC 1337 ; SetBadgeFormat=<base64> ST` for text that is not a format.
pub fn badge(text: &str) -> String {
    badge_format(&literal(text))
}

/// Shrinks the badge font by padding it with invisible lines.
///
/// Badge font size is a profile setting with no escape sequence: iTerm2 scales
/// the text to fit the profile's `Badge Max Height`. With more lines, each line
/// gets proportionally less height. So `lines = 3` shrinks a single-line badge
/// to a third without touching the profile.
///
/// The filler line is a space rather than an empty line, so it is not trimmed.
pub fn pad_to(text: &str, lines: usize) -> String {
    let current = text.lines().count();
    if text.is_empty() || current >= lines {
        return text.to_owned();
    }
    let padding = "\n ".repeat(lines - current);
    format!("{text}{padding}")
}

/// Like [`badge`], but keeps `\(...)` expressions intact. Used only for the
/// user's own `KLAUDE_ITERM2_BADGE` format.
pub fn badge_format(format: &str) -> String {
    format!("\x1b]1337;SetBadgeFormat={}\x07", base64(format.as_bytes()))
}

/// `OSC 1337 ; SetUserVar=<key>=<base64> ST`
///
/// The variable is also available in the status bar and the tab title as
/// `\(user.<key>)`, so the same information is reachable without a badge.
pub fn user_var(key: &str, value: &str) -> String {
    format!("\x1b]1337;SetUserVar={}={}\x07", key, base64(value.as_bytes()))
}

/// `OSC 1 ; <text> ST` sets the tab title.
///
/// Claude Code writes the current task description there, which truncates to
/// something unreadable in a narrow tab ("Fix the parse…"). The project name
/// fits and says more.
pub fn tab_title(text: &str) -> String {
    format!("\x1b]1;{}\x07", control_free(text))
}

/// Strips control characters, which would cut the escape sequence short.
fn control_free(text: &str) -> String {
    text.chars().filter(|character| !character.is_control()).collect()
}

/// `OSC 6 ; 1 ; bg ; <channel> ; brightness ; <0-255> ST`
pub fn tab_color((r, g, b): (u8, u8, u8)) -> String {
    format!(
        "\x1b]6;1;bg;red;brightness;{r}\x07\
         \x1b]6;1;bg;green;brightness;{g}\x07\
         \x1b]6;1;bg;blue;brightness;{b}\x07"
    )
}

/// Restores the tab color to the profile default.
pub fn reset_tab_color() -> String {
    "\x1b]6;1;bg;*;default\x07".to_owned()
}

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Standard base64 with padding. Hand-rolled to keep the binary dependency-free.
fn base64(input: &[u8]) -> String {
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);

    for chunk in input.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = u32::from(b[0]) << 16 | u32::from(b[1]) << 8 | u32::from(b[2]);

        for i in 0..4 {
            if i <= chunk.len() {
                let index = (n >> (18 - i * 6)) & 0x3f;
                out.push(ALPHABET[index as usize] as char);
            } else {
                out.push('=');
            }
        }
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_matches_rfc4648_vectors() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foob"), "Zm9vYg==");
        assert_eq!(base64(b"fooba"), "Zm9vYmE=");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn base64_handles_multibyte_utf8() {
        assert_eq!(base64("äö".as_bytes()), "w6TDtg==");
    }

    #[test]
    fn interpolation_is_neutralised() {
        assert_eq!(literal("repo-\\(user.name)"), "repo-(user.name)");
    }

    #[test]
    fn badge_wraps_payload_in_osc_1337() {
        assert_eq!(badge("foo"), "\x1b]1337;SetBadgeFormat=Zm9v\x07");
    }

    #[test]
    fn padding_fills_up_to_the_requested_line_count() {
        assert_eq!(pad_to("one", 3), "one\n \n ");
        assert_eq!(pad_to("one\ntwo", 3), "one\ntwo\n ");
    }

    #[test]
    fn padding_never_shrinks_existing_content() {
        assert_eq!(pad_to("one\ntwo\nthree", 2), "one\ntwo\nthree");
    }

    #[test]
    fn tab_title_wraps_text_in_osc_1() {
        assert_eq!(tab_title("assembly"), "\x1b]1;assembly\x07");
    }

    #[test]
    fn tab_title_drops_control_characters() {
        // A BEL would end the sequence early and the rest would leak to the screen.
        assert_eq!(tab_title("as\x07sem\x1bbly"), "\x1b]1;assembly\x07");
    }

    #[test]
    fn empty_badge_stays_empty() {
        // An empty badge removes the overlay; padding would make it a visible box.
        assert_eq!(pad_to("", 3), "");
    }
}
