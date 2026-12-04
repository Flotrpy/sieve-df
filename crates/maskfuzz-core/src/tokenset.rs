use crate::TokenId;

/// Fixed-size bitset over the vocabulary, used as the engine-independent mask type.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct TokenSet {
    bits: Vec<u64>,
    len: usize,
}

impl TokenSet {
    /// Empty set over a vocabulary of `len` tokens.
    pub fn new(len: usize) -> Self {
        Self { bits: vec![0; len.div_ceil(64)], len }
    }

    /// Vocabulary size this set is defined over.
    pub fn vocab_size(&self) -> usize {
        self.len
    }

    /// Insert a token; ids outside the vocabulary are ignored.
    pub fn insert(&mut self, t: TokenId) {
        let i = t as usize;
        if i < self.len {
            self.bits[i / 64] |= 1 << (i % 64);
        }
    }

    pub fn remove(&mut self, t: TokenId) {
        let i = t as usize;
        if i < self.len {
            self.bits[i / 64] &= !(1 << (i % 64));
        }
    }

    pub fn contains(&self, t: TokenId) -> bool {
        let i = t as usize;
        i < self.len && self.bits[i / 64] & (1 << (i % 64)) != 0
    }

    pub fn count(&self) -> usize {
        self.bits.iter().map(|w| w.count_ones() as usize).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.bits.iter().all(|w| *w == 0)
    }

    /// Iterate set tokens in ascending order.
    pub fn iter(&self) -> impl Iterator<Item = TokenId> + '_ {
        self.bits.iter().enumerate().flat_map(|(wi, &w)| {
            let mut w = w;
            std::iter::from_fn(move || {
                if w == 0 {
                    return None;
                }
                let b = w.trailing_zeros() as usize;
                w &= w - 1;
                Some((wi * 64 + b) as TokenId)
            })
        })
    }

    pub fn from_iter_with_len(len: usize, it: impl IntoIterator<Item = TokenId>) -> Self {
        let mut s = Self::new(len);
        for t in it {
            s.insert(t);
        }
        s
    }

    /// Tokens present in `self` but not in `other`.
    pub fn difference(&self, other: &TokenSet) -> TokenSet {
        let mut out = self.clone();
        for (a, b) in out.bits.iter_mut().zip(&other.bits) {
            *a &= !*b;
        }
        out
    }

    pub fn intersection(&self, other: &TokenSet) -> TokenSet {
        let mut out = self.clone();
        for (a, b) in out.bits.iter_mut().zip(&other.bits) {
            *a &= *b;
        }
        out
    }

    /// Build from a raw little-endian `u32` bitmask as produced by llguidance/xgrammar.
    pub fn from_u32_words(len: usize, words: &[u32]) -> Self {
        let mut s = Self::new(len);
        for (i, w) in words.iter().enumerate() {
            let base = i * 32;
            if base >= len {
                break;
            }
            let mut w = *w;
            while w != 0 {
                let b = w.trailing_zeros() as usize;
                w &= w - 1;
                s.insert((base + b) as TokenId);
            }
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn insert_contains_remove() {
        let mut s = TokenSet::new(130);
        assert!(s.is_empty());
        s.insert(0);
        s.insert(64);
        s.insert(129);
        s.insert(500); // ignored
        assert_eq!(s.count(), 3);
        assert!(s.contains(64) && !s.contains(65) && !s.contains(500));
        s.remove(64);
        assert_eq!(s.iter().collect::<Vec<_>>(), vec![0, 129]);
    }

    #[test]
    fn set_algebra() {
        let a = TokenSet::from_iter_with_len(100, [1, 2, 3, 70]);
        let b = TokenSet::from_iter_with_len(100, [2, 70, 99]);
        assert_eq!(a.difference(&b).iter().collect::<Vec<_>>(), vec![1, 3]);
        assert_eq!(a.intersection(&b).iter().collect::<Vec<_>>(), vec![2, 70]);
    }

    #[test]
    fn from_u32_words_matches_bits() {
        let s = TokenSet::from_u32_words(70, &[0b101, 1 << 31, u32::MAX]);
        assert_eq!(s.iter().collect::<Vec<_>>(), vec![0, 2, 63, 64, 65, 66, 67, 68, 69]);
    }
}
