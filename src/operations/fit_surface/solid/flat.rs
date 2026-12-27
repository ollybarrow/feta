//! A flat rear edge inherits subdivisions from a curved front.
use crate::inspect::image::Image;
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::json;

#[test]
fn straight_back_triangulates_in_both_directions() {
    for n in [5, 9, 17] {
        let mut image = Image::new(n + 2, 100, [255; 4]);
        for i in 0..n {
            let x = i * 16 / (n - 1);
            for y in (70 - x * (16 - x))..80 {
                image.pixels[y * (n + 2) + 1 + i] = [0, 0, 0, 255];
            }
        }
        let mut bytes = vec![];
        image.encode_png(&mut bytes, false).unwrap();
        let data = STANDARD.encode(bytes);
        let dx = 16. / (n - 1) as f64;
        for stations in [[0, 30], [30, 0]] {
            let sections = stations.map(|y| {
                json!({"imageBase64":data,
                "origin":[-1.5*dx,y,100],"right":[dx,0,0],"down":[0,0,-0.1]})
            });
            let args = json!({"sections":sections,"name":"Rib","tolerance":0.1,
                "minWallMm":0.5,"unit":"mm"});
            let result = super::run(args).unwrap();
            assert_eq!(result["pass"], true, "{result}");
        }
    }
}
