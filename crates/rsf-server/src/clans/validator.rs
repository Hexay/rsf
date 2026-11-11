//! port: ClanValidator (Rust.Clans) — what names, MOTDs and notes the backend accepts, after
//! `Normalize` (trimmed, whitespace runs collapsed to one space, extra lines folded, NFC).

use unicode_normalization::UnicodeNormalization;

use super::ClanResult;

pub const MIN_NAME_LENGTH: usize = 3;
pub const MAX_NAME_LENGTH: usize = 32;
pub const MAX_MOTD_LENGTH: usize = 4096;
pub const MAX_PLAYER_NOTE_LENGTH: usize = 256;
pub const MAX_CHAT_LENGTH: usize = 128;

/// `ClanValidatorError` as the `ClanResult` `ToClanResult` maps it to.
pub type Validated = Result<String, ClanResult>;

/// port: ClanValidator.ValidateClanName (also `ValidateRoleName`)
#[crate::probe::hit]
pub fn clan_name(name: &str) -> Validated {
    let text = normalize(name, 1);
    if is_null_or_white_space(&text) {
        return Err(ClanResult::InvalidTextEmpty);
    }
    let len = utf16_len(&text);
    if len < MIN_NAME_LENGTH {
        return Err(ClanResult::InvalidTextTooShort);
    }
    if len > MAX_NAME_LENGTH {
        return Err(ClanResult::InvalidTextTooLong);
    }
    if !alphanumeric_only(&text) {
        return Err(ClanResult::InvalidTextInvalidCharacters);
    }
    Ok(text)
}

/// port: ClanValidator.ValidateMotd
#[crate::probe::hit]
pub fn motd(motd: &str) -> Validated {
    let text = normalize(motd, 30);
    if is_null_or_white_space(&text) {
        return Err(ClanResult::InvalidTextEmpty);
    }
    if utf16_len(&text) > MAX_MOTD_LENGTH {
        return Err(ClanResult::InvalidTextTooLong);
    }
    Ok(text)
}

/// port: ClanValidator.ValidatePlayerNote
#[crate::probe::hit]
pub fn player_note(note: &str) -> Validated {
    let text = normalize(note, 3);
    if utf16_len(&text) > MAX_PLAYER_NOTE_LENGTH {
        return Err(ClanResult::InvalidTextTooLong);
    }
    Ok(text)
}

/// port: ClanValidator.ValidateChatMessage
#[crate::probe::hit]
pub fn chat_message(message: &str) -> Validated {
    let text = normalize(message, 1);
    if is_null_or_white_space(&text) {
        return Err(ClanResult::InvalidTextEmpty);
    }
    if utf16_len(&text) > MAX_CHAT_LENGTH {
        return Err(ClanResult::InvalidTextTooLong);
    }
    Ok(text)
}

/// port: ClanValidator.Normalize — a `\n` is kept while lines remain (it does not end a whitespace
/// run); any other whitespace run becomes one space.
#[crate::probe::hit]
pub fn normalize(value: &str, max_lines: usize) -> String {
    let mut lines = max_lines.saturating_sub(1);
    let mut prev_space = false;
    let mut out = String::with_capacity(value.len());
    for c in value.trim().chars() {
        if c == '\n' && lines > 0 {
            lines -= 1;
            out.push('\n');
            continue;
        }
        let space = c.is_whitespace();
        if !space {
            out.push(c);
        } else if !prev_space {
            out.push(' ');
        }
        prev_space = space;
    }
    out.nfc().collect()
}

/// port: ClanValidator.ValidateAlphanumericOnly — `char.IsLetterOrDigit` (Unicode letters and
/// decimal digits; Rust's alphabetic also admits a few combining marks C# rejects).
#[crate::probe::hit]
fn alphanumeric_only(value: &str) -> bool {
    value.chars().all(|c| matches!(c, ' ' | '\'' | '-') || c.is_alphabetic() || c.is_numeric())
}

pub fn utf16_len(s: &str) -> usize {
    s.encode_utf16().count()
}

pub fn is_null_or_white_space(s: &str) -> bool {
    s.chars().all(char::is_whitespace)
}
