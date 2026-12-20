//! These five routines only compare operands, select them, or return labels.
//! Every weak ordering of at most four inputs has a representative here.
use geometry::{axis, contains, lower, triangle, upper};

fn main() {
    let values = [0, 1, 0x8000_0000, u32::MAX];
    for a in values {
        for b in values {
            assert_eq!(lower(a, b), a.min(b));
            assert_eq!(upper(a, b), a.max(b));
            for c in values {
                assert_eq!(contains(a, b, c), (a..b).contains(&c));
                for d in values {
                    assert_eq!(triangle(a, b, c, d), a.max(b).max(c) < d);
                    let class = if a > b || c > d || b < c || d < a {
                        0
                    } else if a == b || c == d || a == d || b == c {
                        1
                    } else {
                        2
                    };
                    assert_eq!(axis(a, b, c, d), class);
                }
            }
        }
    }
}
