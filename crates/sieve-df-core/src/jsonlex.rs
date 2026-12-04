//! Minimal JSON lexical state tracking, just enough to tell whether bytes fall
//! inside a string literal.

/// Lexer state after consuming some bytes of a JSON document.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LexState {
    pub in_string: bool,
    escaped: bool,
}

impl LexState {
    pub fn advance(&mut self, b: u8) {
        if self.in_string {
            if self.escaped {
                self.escaped = false;
            } else if b == b'\\' {
                self.escaped = true;
            } else if b == b'"' {
                self.in_string = false;
            }
        } else if b == b'"' {
            self.in_string = true;
        }
    }

    pub fn advance_all(&mut self, bytes: &[u8]) {
        for b in bytes {
            self.advance(*b);
        }
    }
}

fn is_json_ws(b: u8) -> bool {
    matches!(b, b' ' | b'\n' | b'\r' | b'\t')
}

/// True when `token`, appended to `prefix`, places JSON whitespace outside any string.
/// Engines legitimately differ on how much insignificant whitespace they permit, so
/// disputes over such tokens are policy, not bugs.
pub fn uses_structural_whitespace(prefix: &[u8], token: &[u8]) -> bool {
    let mut st = LexState::default();
    st.advance_all(prefix);
    for b in token {
        if !st.in_string && is_json_ws(*b) {
            return true;
        }
        st.advance(*b);
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tracks_strings_and_escapes() {
        let mut s = LexState::default();
        s.advance_all(br#"{"a\"b": "x"#);
        assert!(s.in_string);
        s.advance_all(br#"\"y"#);
        assert!(s.in_string, "escaped quote does not close");
        s.advance(b'"');
        assert!(!s.in_string);
    }

    #[test]
    fn structural_whitespace_detection() {
        assert!(uses_structural_whitespace(b"{", b"\n"));
        assert!(uses_structural_whitespace(b"{\"a\":", b" 1"));
        assert!(!uses_structural_whitespace(b"{\"a\": \"x", b" y"), "inside a string");
        assert!(uses_structural_whitespace(b"{\"a\": \"x", b"\", \""), "closes the string, then a space");
        assert!(!uses_structural_whitespace(b"[", b"1"));
    }
}
