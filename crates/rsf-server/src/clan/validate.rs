//! `ClanValidator`: clan and role names, MOTDs, player notes and chat lines, normalized
//! (trimmed, whitespace runs collapsed, at most N lines) and checked. Unicode normalization
//! (`NormalizationForm.FormC`) is not applied.

use super::ClanResult;

const MIN_NAME: usize = 3;
const MAX_NAME: usize = 32;
const MAX_MOTD: usize = 4096;
const MAX_NOTE: usize = 256;
const MAX_CHAT: usize = 128;

/// port: ClanValidator.Normalize — each whitespace run one space, newlines kept up to
/// `max_lines - 1`. Lengths count UTF-16 units, as C# does.
fn normalize(value: &str, max_lines: usize) -> String {
    let mut lines_left = max_lines.saturating_sub(1);
    let mut out = String::with_capacity(value.len());
    let mut prev_space = false;
    for c in value.trim().chars() {
        if c == '\n' && lines_left > 0 {
            lines_left -= 1;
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
    out
}

fn units(s: &str) -> usize {
    s.encode_utf16().count()
}

/// port: ClanValidator.ValidateClanName (also role names) — 3–32 chars of letters, digits,
/// spaces, `'` and `-`.
pub fn name(raw: &str) -> Result<String, ClanResult> {
    let s = normalize(raw, 1);
    if s.trim().is_empty() {
        return Err(ClanResult::InvalidTextEmpty);
    }
    if units(&s) < MIN_NAME {
        return Err(ClanResult::InvalidTextTooShort);
    }
    if units(&s) > MAX_NAME {
        return Err(ClanResult::InvalidTextTooLong);
    }
    if !s.chars().all(|c| c == ' ' || c == '\'' || c == '-' || c.is_alphanumeric()) {
        return Err(ClanResult::InvalidTextInvalidCharacters);
    }
    Ok(s)
}

/// port: ClanValidator.ValidateMotd — up to 30 lines, 4096 chars, not empty.
pub fn motd(raw: &str) -> Result<String, ClanResult> {
    let s = normalize(raw, 30);
    if s.trim().is_empty() {
        return Err(ClanResult::InvalidTextEmpty);
    }
    if units(&s) > MAX_MOTD {
        return Err(ClanResult::InvalidTextTooLong);
    }
    Ok(s)
}

/// port: ClanValidator.ValidatePlayerNote — up to 3 lines, 256 chars.
pub fn player_note(raw: &str) -> Result<String, ClanResult> {
    let s = normalize(raw, 3);
    if units(&s) > MAX_NOTE {
        return Err(ClanResult::InvalidTextTooLong);
    }
    Ok(s)
}

/// port: ClanValidator.ValidateChatMessage — one line, 128 chars, not empty.
pub fn chat_message(raw: &str) -> Result<String, ClanResult> {
    let s = normalize(raw, 1);
    if s.trim().is_empty() {
        return Err(ClanResult::InvalidTextEmpty);
    }
    if units(&s) > MAX_CHAT {
        return Err(ClanResult::InvalidTextTooLong);
    }
    Ok(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_collapse_spaces_and_refuse_symbols() {
        assert_eq!(name("  rsf   bot "), Ok("rsf bot".into()));
        assert_eq!(name("ab"), Err(ClanResult::InvalidTextTooShort));
        assert_eq!(name("a$b"), Err(ClanResult::InvalidTextInvalidCharacters));
        assert_eq!(name("   "), Err(ClanResult::InvalidTextEmpty));
        assert_eq!(motd("a\n\nb"), Ok("a\n\nb".into()));
        assert_eq!(chat_message("a\nb"), Ok("a b".into()));
    }
}
