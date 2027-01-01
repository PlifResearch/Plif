use super::*;

#[test]
fn encoded_images_decode_back() {
    let png = encode_png(3, 2, &[7; 3 * 2 * 4]).unwrap();
    let decoder = png::Decoder::new(std::io::Cursor::new(png));
    let reader = decoder.read_info().unwrap();
    assert_eq!((reader.info().width, reader.info().height), (3, 2));
}
