/// Handles Chinese full-width punctuation mapping and cross-language auto-pairing.
#[derive(Debug, Clone, Default)]
pub struct PunctuationAndPairState {
    double_quote_open: bool,
    single_quote_open: bool,
    /// Tracks the last auto-inserted closing delimiter so typing it immediately skips over it.
    pending_closing: Option<char>,
    /// Tracks last committed char for decimal-point context (`3.14` stays `.`).
    last_committed_char: Option<char>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PunctuationOutcome {
    /// Insert the given text and move the cursor left by `move_cursor_left` characters.
    Insert { text: String, move_cursor_left: u32 },
    /// User typed the matching closing delimiter immediately after auto-pair: advance cursor right (skip).
    SkipClosing { closing: char },
    /// Backspace inside an empty auto-pair: delete left (handled by host) + delete 1 forward char.
    DeleteAutoPair,
    /// Not a punctuation/pair trigger; pass through normally.
    PassThrough,
}

impl PunctuationAndPairState {
    pub fn record_committed(&mut self, text: &str) {
        self.last_committed_char = text.chars().last();
        self.pending_closing = None;
    }

    pub fn clear_pending_pair(&mut self) {
        self.pending_closing = None;
    }

    pub fn handle_backspace(&mut self, auto_pair_enabled: bool) -> PunctuationOutcome {
        if auto_pair_enabled && self.pending_closing.take().is_some() {
            return PunctuationOutcome::DeleteAutoPair;
        }
        PunctuationOutcome::PassThrough
    }

    /// Process a single punctuation/symbol character when NOT composing pinyin.
    pub fn handle_char(
        &mut self,
        ch: char,
        is_chinese_mode: bool,
        full_width_punct: bool,
        auto_pair_enabled: bool,
    ) -> PunctuationOutcome {
        // 1. Check skip-over if user explicitly types the pending closing delimiter
        if auto_pair_enabled {
            let mapped_closing = if is_chinese_mode && full_width_punct {
                map_closing_for_zh(ch)
            } else {
                ch
            };
            if self.pending_closing == Some(mapped_closing) || self.pending_closing == Some(ch) {
                let closing = self.pending_closing.take().unwrap();
                self.last_committed_char = Some(closing);
                return PunctuationOutcome::SkipClosing { closing };
            }
        }

        // 2. Smart decimal point: keep ASCII `.` right after a digit even in Chinese mode
        if ch == '.' && self.last_committed_char.map(|c| c.is_ascii_digit()).unwrap_or(false) {
            self.pending_closing = None;
            self.last_committed_char = Some('.');
            return PunctuationOutcome::Insert {
                text: ".".to_string(),
                move_cursor_left: 0,
            };
        }

        // 3. Auto-pairing across ALL languages (when enabled)
        if auto_pair_enabled {
            if let Some((open, close)) = pair_for_char(ch, is_chinese_mode && full_width_punct) {
                self.pending_closing = Some(close);
                self.last_committed_char = Some(open);
                return PunctuationOutcome::Insert {
                    text: format!("{}{}", open, close),
                    move_cursor_left: 1,
                };
            }
        }

        // 4. Chinese full-width punctuation mapping (for non-paired punctuation or when auto-pair is OFF)
        self.pending_closing = None;
        if is_chinese_mode && full_width_punct {
            if let Some(mapped) = self.map_zh_punctuation(ch) {
                self.last_committed_char = mapped.chars().last();
                return PunctuationOutcome::Insert {
                    text: mapped,
                    move_cursor_left: 0,
                };
            }
        }

        PunctuationOutcome::PassThrough
    }

    fn map_zh_punctuation(&mut self, ch: char) -> Option<String> {
        let s = match ch {
            ',' => "，",
            '.' => "。",
            '?' => "？",
            '!' => "！",
            ':' => "：",
            ';' => "；",
            '(' => "（",
            ')' => "）",
            '[' => "【",
            ']' => "】",
            '<' => "《",
            '>' => "》",
            '\\' => "、",
            '^' => "……",
            '_' => "——",
            '~' => "～",
            '"' => {
                self.double_quote_open = !self.double_quote_open;
                if self.double_quote_open { "“" } else { "”" }
            }
            '\'' => {
                self.single_quote_open = !self.single_quote_open;
                if self.single_quote_open { "‘" } else { "’" }
            }
            _ => return None,
        };
        Some(s.to_string())
    }
}

fn pair_for_char(ch: char, zh_full_width: bool) -> Option<(char, char)> {
    if zh_full_width {
        match ch {
            '(' | '（' => Some(('（', '）')),
            '[' | '【' => Some(('【', '】')),
            '<' | '《' => Some(('《', '》')),
            '{' => Some(('{', '}')),
            '"' | '“' => Some(('“', '”')),
            '\'' | '‘' => Some(('‘', '’')),
            _ => None,
        }
    } else {
        match ch {
            '(' => Some(('(', ')')),
            '[' => Some(('[', ']')),
            '{' => Some(('{', '}')),
            '"' => Some(('"', '"')),
            '\'' => Some(('\'', '\'')),
            '（' => Some(('（', '）')),
            '【' => Some(('【', '】')),
            '《' => Some(('《', '》')),
            '“' => Some(('“', '”')),
            '‘' => Some(('‘', '’')),
            _ => None,
        }
    }
}

fn map_closing_for_zh(ch: char) -> char {
    match ch {
        ')' => '）',
        ']' => '】',
        '>' => '》',
        '"' => '”',
        '\'' => '’',
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_chinese_punctuation_and_respects_decimals() {
        let mut st = PunctuationAndPairState::default();
        assert_eq!(
            st.handle_char(',', true, true, true),
            PunctuationOutcome::Insert {
                text: "，".into(),
                move_cursor_left: 0
            }
        );
        assert_eq!(
            st.handle_char('.', true, true, true),
            PunctuationOutcome::Insert {
                text: "。".into(),
                move_cursor_left: 0
            }
        );
        // Decimal point after digit stays ASCII '.'
        st.record_committed("3");
        assert_eq!(
            st.handle_char('.', true, true, true),
            PunctuationOutcome::Insert {
                text: ".".into(),
                move_cursor_left: 0
            }
        );
    }

    #[test]
    fn auto_pairs_across_all_languages_with_skip_and_toggle() {
        let mut st = PunctuationAndPairState::default();
        // Chinese mode auto-pair '(' -> '（）' with cursor inside
        assert_eq!(
            st.handle_char('(', true, true, true),
            PunctuationOutcome::Insert {
                text: "（）".into(),
                move_cursor_left: 1
            }
        );
        // Typing ')' immediately skips closing
        assert_eq!(
            st.handle_char(')', true, true, true),
            PunctuationOutcome::SkipClosing { closing: '）' }
        );

        // English mode auto-pair '(' -> '()'
        assert_eq!(
            st.handle_char('(', false, true, true),
            PunctuationOutcome::Insert {
                text: "()".into(),
                move_cursor_left: 1
            }
        );
        // Backspace deletes pair
        assert_eq!(st.handle_backspace(true), PunctuationOutcome::DeleteAutoPair);

        // Disabled auto-pair falls back to single char
        assert_eq!(
            st.handle_char('(', true, true, false),
            PunctuationOutcome::Insert {
                text: "（".into(),
                move_cursor_left: 0
            }
        );
        assert_eq!(
            st.handle_char('(', false, true, false),
            PunctuationOutcome::PassThrough
        );
    }
}
