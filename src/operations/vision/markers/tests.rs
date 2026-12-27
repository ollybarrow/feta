use super::*;
use crate::inspect::image::Image;
use base64::{engine::general_purpose::STANDARD, Engine};

fn grid(points: &[(usize, usize)]) -> Value {
    let mut image = Image::new(20, 20, [255; 4]);
    for &(x, y) in points {
        image.pixels[y * image.w + x] = [0, 0, 0, 255];
    }
    let mut png = Vec::new();
    image.encode_png(&mut png, false).unwrap();
    json!({"imageBase64":STANDARD.encode(png),"rows":2,"columns":2})
}

#[test]
fn centres_use_pixel_area_and_survive_column_ordering() {
    let mut input = grid(&[(2, 2), (3, 3), (9, 1), (16, 3), (1, 10), (9, 9), (15, 11)]);
    input["columns"] = json!(3);
    let rows = extract(input.clone()).unwrap();
    assert_eq!(rows[0], [[3., 3.], [9.5, 1.5], [16.5, 3.5]]);
    assert_eq!(rows[1], [[1.5, 10.5], [9.5, 9.5], [15.5, 11.5]]);
    input["order"] = json!("columns");
    assert_eq!(rows, extract(input).unwrap());
}

#[test]
fn reject_extra_missing_clipped_or_ambiguous_dots() {
    assert!(extract(grid(&[(1, 1), (9, 1), (1, 9)])).is_err());
    assert!(extract(grid(&[(1, 1), (9, 1), (1, 9), (9, 9), (8, 14)])).is_err());
    assert!(extract(grid(&[(0, 3), (9, 1), (1, 9), (9, 9)])).is_err());
    assert!(extract(grid(&[(1, 1), (1, 5), (1, 9), (9, 9)])).is_err());
    // No horizontal cut separates these two rows, but the columns are disjoint.
    let mut tilted = grid(&[(1, 1), (9, 5), (1, 5), (9, 9)]);
    assert!(extract(tilted.clone()).is_err());
    tilted["order"] = json!("columns");
    assert_eq!(
        extract(tilted.clone()).unwrap()[1],
        [[1.5, 5.5], [9.5, 9.5]]
    );
    tilted["crop"] = json!([0, 0, 14, 14]);
    assert!(extract(tilted).is_err());
}
