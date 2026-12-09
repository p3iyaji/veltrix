//! Sets of versions as sorted, disjoint intervals (Catalogue Spec §9.2).

use std::cmp::Ordering;

/// One end of an interval.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Bound<V> {
    Unbounded,
    Included(V),
    Excluded(V),
}

/// A non-empty range of versions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Interval<V> {
    pub lo: Bound<V>,
    pub hi: Bound<V>,
}

/// A set of versions: sorted, disjoint, non-adjacent intervals, so equal sets are equal values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IntervalSet<V> {
    parts: Vec<Interval<V>>,
}

/// Compares two lower bounds: which starts first.
fn cmp_lo<V: Ord>(a: &Bound<V>, b: &Bound<V>) -> Ordering {
    match (a, b) {
        (Bound::Unbounded, Bound::Unbounded) => Ordering::Equal,
        (Bound::Unbounded, _) => Ordering::Less,
        (_, Bound::Unbounded) => Ordering::Greater,
        (Bound::Included(x), Bound::Included(y)) | (Bound::Excluded(x), Bound::Excluded(y)) => {
            x.cmp(y)
        }
        (Bound::Included(x), Bound::Excluded(y)) => x.cmp(y).then(Ordering::Less),
        (Bound::Excluded(x), Bound::Included(y)) => x.cmp(y).then(Ordering::Greater),
    }
}

/// Compares two upper bounds: which ends first.
fn cmp_hi<V: Ord>(a: &Bound<V>, b: &Bound<V>) -> Ordering {
    match (a, b) {
        (Bound::Unbounded, Bound::Unbounded) => Ordering::Equal,
        (Bound::Unbounded, _) => Ordering::Greater,
        (_, Bound::Unbounded) => Ordering::Less,
        (Bound::Included(x), Bound::Included(y)) | (Bound::Excluded(x), Bound::Excluded(y)) => {
            x.cmp(y)
        }
        (Bound::Included(x), Bound::Excluded(y)) => x.cmp(y).then(Ordering::Greater),
        (Bound::Excluded(x), Bound::Included(y)) => x.cmp(y).then(Ordering::Less),
    }
}

/// Whether an interval from `lo` to `hi` holds any version.
fn non_empty<V: Ord>(lo: &Bound<V>, hi: &Bound<V>) -> bool {
    match (lo, hi) {
        (Bound::Unbounded, _) | (_, Bound::Unbounded) => true,
        (Bound::Included(a), Bound::Included(b)) => a <= b,
        (Bound::Included(a), Bound::Excluded(b))
        | (Bound::Excluded(a), Bound::Included(b))
        | (Bound::Excluded(a), Bound::Excluded(b)) => a < b,
    }
}

/// Whether an interval ending at `hi` touches or overlaps one starting at `lo` (so they merge).
fn touches<V: Ord>(hi: &Bound<V>, lo: &Bound<V>) -> bool {
    match (hi, lo) {
        (Bound::Unbounded, _) | (_, Bound::Unbounded) => true,
        (Bound::Included(a), Bound::Included(b))
        | (Bound::Included(a), Bound::Excluded(b))
        | (Bound::Excluded(a), Bound::Included(b)) => b <= a,
        (Bound::Excluded(a), Bound::Excluded(b)) => b < a,
    }
}

impl<V: Ord + Clone> Interval<V> {
    pub fn contains(&self, v: &V) -> bool {
        let above = match &self.lo {
            Bound::Unbounded => true,
            Bound::Included(l) => v >= l,
            Bound::Excluded(l) => v > l,
        };
        let below = match &self.hi {
            Bound::Unbounded => true,
            Bound::Included(h) => v <= h,
            Bound::Excluded(h) => v < h,
        };
        above && below
    }
}

impl<V: Ord + Clone> IntervalSet<V> {
    pub fn empty() -> Self {
        Self { parts: Vec::new() }
    }

    pub fn all() -> Self {
        Self::range(Bound::Unbounded, Bound::Unbounded)
    }

    /// The versions between `lo` and `hi` (empty if there are none).
    pub fn range(lo: Bound<V>, hi: Bound<V>) -> Self {
        if non_empty(&lo, &hi) {
            Self {
                parts: vec![Interval { lo, hi }],
            }
        } else {
            Self::empty()
        }
    }

    pub fn exactly(v: V) -> Self {
        Self::range(Bound::Included(v.clone()), Bound::Included(v))
    }

    /// Every version except `v`.
    pub fn except(v: V) -> Self {
        Self::range(Bound::Unbounded, Bound::Excluded(v.clone()))
            .union(&Self::range(Bound::Excluded(v), Bound::Unbounded))
    }

    pub fn parts(&self) -> &[Interval<V>] {
        &self.parts
    }

    pub fn is_empty(&self) -> bool {
        self.parts.is_empty()
    }

    pub fn contains(&self, v: &V) -> bool {
        self.parts.iter().any(|p| p.contains(v))
    }

    pub fn union(&self, other: &Self) -> Self {
        let mut all: Vec<Interval<V>> = self.parts.iter().chain(&other.parts).cloned().collect();
        all.sort_by(|a, b| cmp_lo(&a.lo, &b.lo));
        let mut out: Vec<Interval<V>> = Vec::with_capacity(all.len());
        for p in all {
            match out.last_mut() {
                Some(last) if touches(&last.hi, &p.lo) => {
                    if cmp_hi(&p.hi, &last.hi) == Ordering::Greater {
                        last.hi = p.hi;
                    }
                }
                _ => out.push(p),
            }
        }
        Self { parts: out }
    }

    pub fn intersect(&self, other: &Self) -> Self {
        let mut out = Vec::new();
        let (mut i, mut j) = (0, 0);
        while i < self.parts.len() && j < other.parts.len() {
            let (a, b) = (&self.parts[i], &other.parts[j]);
            let lo = if cmp_lo(&a.lo, &b.lo) == Ordering::Greater {
                a.lo.clone()
            } else {
                b.lo.clone()
            };
            let hi = if cmp_hi(&a.hi, &b.hi) == Ordering::Less {
                a.hi.clone()
            } else {
                b.hi.clone()
            };
            if non_empty(&lo, &hi) {
                out.push(Interval { lo, hi });
            }
            if cmp_hi(&a.hi, &b.hi) == Ordering::Less {
                i += 1;
            } else {
                j += 1;
            }
        }
        Self { parts: out }
    }

    /// Whether every version in `self` is in `other`.
    pub fn is_subset(&self, other: &Self) -> bool {
        &self.intersect(other) == self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Bound::*;

    fn r(lo: Bound<u32>, hi: Bound<u32>) -> IntervalSet<u32> {
        IntervalSet::range(lo, hi)
    }

    #[test]
    fn unions_merge_touching_intervals_and_intersections_keep_the_overlap() {
        let a = r(Included(1), Excluded(3));
        let b = r(Included(3), Included(5));
        assert_eq!(a.union(&b), r(Included(1), Included(5)));
        // (1, 3) and (3, 5) don't touch: 3 is in neither.
        let gap = r(Excluded(1), Excluded(3)).union(&r(Excluded(3), Excluded(5)));
        assert_eq!(gap.parts().len(), 2);
        assert!(!gap.contains(&3));
        assert_eq!(
            gap,
            IntervalSet::except(3).intersect(&r(Excluded(1), Excluded(5)))
        );
        assert_eq!(a.intersect(&b), IntervalSet::empty());
        assert_eq!(
            r(Included(1), Included(4)).intersect(&r(Excluded(2), Unbounded)),
            r(Excluded(2), Included(4))
        );
        assert!(r(Excluded(2), Excluded(2)).is_empty());
        assert!(r(Included(2), Included(2)).contains(&2));
        assert!(r(Included(2), Excluded(4)).is_subset(&IntervalSet::all()));
    }
}
