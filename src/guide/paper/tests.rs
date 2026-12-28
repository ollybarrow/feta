use super::*;

#[test]
fn text_must_fit_and_have_glyphs() {
    let mut page = Page::new();
    let width = measure("Shelf", 32, true);
    assert!(width > measure("Shelf", 32, false));
    page.text([WIDTH - width, 0], "Shelf", 32, [0; 3], true)
        .unwrap();
    assert!(page
        .text([WIDTH - width + 1, 0], "Shelf", 32, [0; 3], true)
        .is_err());
    assert!(page.text([0, 0], "a\nb", 32, [0; 3], false).is_err());
    assert!(page.text([0, 0], "\u{10ffff}", 32, [0; 3], false).is_err());
}

#[test]
fn screen_crop_and_searchable_print() {
    let mut page = Page::new();
    page.rect([10, 10, 100, 60], 8, [255; 3], Some(([0; 3], 2)));
    page.line([0, 0], [22, 22], [0; 3], 2);
    page.paste([17, 15, 1, 1], &[1, 2, 3]);
    page.text([24, 20], "M4 × 6", 24, [0; 3], true).unwrap();
    let data = page.crop_png(80).unwrap();
    let mut png = png::Decoder::new(data.as_slice()).read_info().unwrap();
    assert_eq!(png.info().size(), (1200, 80));
    let mut pixels = vec![0; png.output_buffer_size()];
    png.next_frame(&mut pixels).unwrap();
    let i = 3 * (15 * WIDTH + 17);
    assert_eq!(&pixels[i..i + 3], &[1, 2, 3]);
    let bytes = pdf(&[page], "Shelf").unwrap();
    let content = String::from_utf8_lossy(&bytes);
    assert!(content.starts_with("%PDF-1.4"));
    assert!(content.contains("/ActualText <FEFF004D0034002000D700200036>"));
    assert!(content.contains("3 Tr"));
    assert!(content.contains("/ActualText <FEFF00310020002F00200031>"));
}

#[test]
fn print_picture_samples_are_preserved_and_screen_pixels_are_averaged() {
    let mut page = Page::new();
    let picture = [
        100, 20, 255, 0, 10, 254, 20, 30, 40, 40, 20, 30, 200, 50, 255, 100, 0, 254, 40, 30, 20,
        60, 40, 30,
    ];
    page.paste([WIDTH - 2, 1, 2, 1], &picture);
    let mut print = Canvas::new(2, 2);
    page.paint(&mut print).unwrap();
    let end = print.rgb.len();
    let top = end - WIDTH * 6;
    assert_eq!(&print.rgb[top - 12..top], &picture[..12]);
    assert_eq!(&print.rgb[end - 12..end], &picture[12..]);

    let data = page.crop_png(2).unwrap();
    let mut png = png::Decoder::new(data.as_slice()).read_info().unwrap();
    let mut pixels = vec![0; png.output_buffer_size()];
    png.next_frame(&mut pixels).unwrap();
    assert_eq!(&pixels[pixels.len() - 6..], &[100, 20, 255, 40, 30, 30]);
    assert!(print.paste([0, 0, 2, 1], &[1; 12]).is_err());
}
