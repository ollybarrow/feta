use super::unique;

#[test]
fn all_three_dot_four_station_graphs_agree_with_exhaustive_assignment() {
    for mask in 0..4096 {
        let options: Vec<Vec<_>> = (0..3)
            .map(|i| (0..4).filter(|j| mask & (1 << (i * 4 + j)) != 0).collect())
            .collect();
        let mut solutions = vec![];
        for &a in &options[0] {
            for &b in &options[1] {
                for &c in &options[2] {
                    if a != b && b != c && a != c {
                        solutions.push(vec![a, b, c]);
                    }
                }
            }
        }
        let expected = if solutions.len() == 1 {
            solutions.pop()
        } else {
            None
        };
        assert_eq!(unique(&options, 4).ok(), expected, "{options:?}");
    }
}
