//! Token classification used to bias random walks toward tokens that straddle
//! grammar boundaries, where mask bugs cluster (`":`, `"},{"`, ` "`, escapes, ...).

use rand::Rng;

use crate::{TokenId, TokenSet, Tokenizer};

/// Why a token is interesting for fuzzing. Ordered by priority: the first matching class wins.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum TokenClass {
    /// Contains a quote fused with other structural bytes, e.g. `":`, `",`, `"}`, `{"`, `"},{"`.
    Boundary,
    /// Starts with a space (or other whitespace) followed by content, e.g. ` "`, ` true`.
    LeadingSpace,
    /// Contains a backslash escape or `\u` sequence.
    Escape,
    /// Consists only of structural bytes `{}[]:,`.
    Structural,
    /// Contains non-ASCII bytes (possibly an incomplete UTF-8 sequence).
    NonAscii,
    /// Digits, signs, exponents and decimal points.
    Numeric,
    /// Pure whitespace.
    Whitespace,
    /// Anything else.
    Plain,
}

const STRUCT: &[u8] = b"{}[]:,";

pub fn classify(bytes: &[u8]) -> TokenClass {
    let has_quote = bytes.contains(&b'"');
    let has_struct = bytes.iter().any(|b| STRUCT.contains(b));
    if has_quote
        && (has_struct || bytes.len() > 1 && bytes.starts_with(b"\"") || bytes.len() > 1 && bytes.ends_with(b"\""))
    {
        return TokenClass::Boundary;
    }
    if bytes.len() > 1 && bytes[0].is_ascii_whitespace() && !bytes.iter().all(|b| b.is_ascii_whitespace()) {
        return TokenClass::LeadingSpace;
    }
    if bytes.contains(&b'\\') {
        return TokenClass::Escape;
    }
    if !bytes.is_empty() && bytes.iter().all(|b| STRUCT.contains(b)) {
        return TokenClass::Structural;
    }
    if bytes.iter().any(|b| !b.is_ascii()) {
        return TokenClass::NonAscii;
    }
    if !bytes.is_empty() && bytes.iter().all(|b| b.is_ascii_whitespace()) {
        return TokenClass::Whitespace;
    }
    if !bytes.is_empty() && bytes.iter().all(|b| b.is_ascii_digit() || matches!(b, b'-' | b'+' | b'.' | b'e' | b'E')) {
        return TokenClass::Numeric;
    }
    TokenClass::Plain
}

/// Per-token sampling weights for one tokenizer.
#[derive(Clone, Debug)]
pub struct Weights {
    w: Vec<f32>,
}

impl Weights {
    pub fn for_tokenizer(tok: &Tokenizer) -> Self {
        let w = (0..tok.vocab_size() as TokenId)
            .map(|id| match tok.text_bytes(id) {
                None => 1.0,
                Some(b) => match classify(b) {
                    TokenClass::Boundary => 12.0,
                    TokenClass::LeadingSpace => 6.0,
                    TokenClass::Escape => 6.0,
                    TokenClass::Structural => 3.0,
                    TokenClass::NonAscii => 3.0,
                    TokenClass::Numeric => 2.0,
                    TokenClass::Whitespace => 0.5,
                    TokenClass::Plain => 1.0,
                },
            })
            .collect();
        Self { w }
    }

    pub fn weight(&self, t: TokenId) -> f32 {
        self.w.get(t as usize).copied().unwrap_or(1.0)
    }

    /// Weighted draw of one token from `mask`; `None` when the mask is empty.
    pub fn sample<R: Rng>(&self, mask: &TokenSet, rng: &mut R) -> Option<TokenId> {
        let total: f64 = mask.iter().map(|t| self.weight(t) as f64).sum();
        if total <= 0.0 {
            return None;
        }
        let mut target = rng.gen::<f64>() * total;
        let mut last = None;
        for t in mask.iter() {
            target -= self.weight(t) as f64;
            last = Some(t);
            if target <= 0.0 {
                break;
            }
        }
        last
    }

    /// Up to `n` distinct weighted draws (without replacement) from `mask`.
    pub fn sample_many<R: Rng>(&self, mask: &TokenSet, n: usize, rng: &mut R) -> Vec<TokenId> {
        if mask.count() <= n {
            return mask.iter().collect();
        }
        let mut rest = mask.clone();
        let mut out = Vec::with_capacity(n);
        for _ in 0..n {
            match self.sample(&rest, rng) {
                Some(t) => {
                    rest.remove(t);
                    out.push(t);
                }
                None => break,
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::{rngs::StdRng, SeedableRng};

    #[test]
    fn classification() {
        assert_eq!(classify(b"\":"), TokenClass::Boundary);
        assert_eq!(classify(b"\"},{\""), TokenClass::Boundary);
        assert_eq!(classify(b"{\""), TokenClass::Boundary);
        assert_eq!(classify(b" \""), TokenClass::Boundary);
        assert_eq!(classify(b" true"), TokenClass::LeadingSpace);
        assert_eq!(classify(b"\\u"), TokenClass::Escape);
        assert_eq!(classify(b"},"), TokenClass::Structural);
        assert_eq!(classify("é".as_bytes()), TokenClass::NonAscii);
        assert_eq!(classify(b"\xe4"), TokenClass::NonAscii);
        assert_eq!(classify(b"123"), TokenClass::Numeric);
        assert_eq!(classify(b"  "), TokenClass::Whitespace);
        assert_eq!(classify(b"name"), TokenClass::Plain);
        assert_eq!(classify(b"\""), TokenClass::Plain);
    }

    #[test]
    fn boundary_tokens_are_oversampled() {
        let tok = Tokenizer::synthetic();
        let w = Weights::for_tokenizer(&tok);
        let all = TokenSet::from_iter_with_len(tok.vocab_size(), 0..tok.eos);
        let mut rng = StdRng::seed_from_u64(7);
        let boundary = (0..4000)
            .filter_map(|_| w.sample(&all, &mut rng))
            .filter(|t| classify(&tok.tokens[*t as usize]) == TokenClass::Boundary)
            .count();
        let uniform = (0..tok.eos).filter(|t| classify(&tok.tokens[*t as usize]) == TokenClass::Boundary).count()
            as f64
            / tok.eos as f64;
        let observed = boundary as f64 / 4000.0;
        assert!(observed > 3.0 * uniform, "observed {observed:.3} vs uniform {uniform:.3}");
    }

    #[test]
    fn sample_many_is_distinct_and_bounded() {
        let tok = Tokenizer::synthetic();
        let w = Weights::for_tokenizer(&tok);
        let all = TokenSet::from_iter_with_len(tok.vocab_size(), 0..tok.eos);
        let mut rng = StdRng::seed_from_u64(1);
        let v = w.sample_many(&all, 16, &mut rng);
        assert_eq!(v.len(), 16);
        let mut d = v.clone();
        d.sort();
        d.dedup();
        assert_eq!(d.len(), 16);
        let small = TokenSet::from_iter_with_len(10, [1, 2]);
        assert_eq!(w.sample_many(&small, 5, &mut rng), vec![1, 2]);
        assert!(w.sample(&TokenSet::new(10), &mut rng).is_none());
    }
}
