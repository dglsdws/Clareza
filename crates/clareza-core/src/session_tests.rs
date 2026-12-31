use super::*;

#[test]
fn dates_are_shown_in_local_time() {
    // In the computer's time zone: the same instant in local time.
    let local = "2026-12-20T13:05:00Z"
        .parse::<Timestamp>()
        .unwrap()
        .to_zoned_datetime(TimeZone::system())
        .strftime("%Y-%m-%d %H:%M")
        .to_string();
    assert_eq!(short_date("2026-12-20T13:05:00Z"), local);
    assert!(!short_date("2026-12-20T13:05:00Z").contains("UTC"));
}

#[test]
fn png_round_trip_and_thumbnail() {
    let (w, h) = (8usize, 4usize);
    let rgba: Vec<u8> = (0..w * h).flat_map(|i| [i as u8, 0, 255, 255]).collect();
    let png = encode_png(w as u32, h as u32, &rgba).unwrap();
    assert_eq!(decode_png(&png).unwrap(), (w, h, rgba.clone()));
    let (tw, th, t) = thumbnail([w, h], &rgba, [0, 0, 8, 4], 4);
    assert_eq!((tw, th), (4, 2));
    assert_eq!(t.len(), 4 * 2 * 4);
}

#[test]
fn a_png_that_declares_a_giant_size_is_refused() {
    // Only the header is real; it is enough to make a program reserve 14 GB.
    let mut png = Vec::new();
    let mut enc = png::Encoder::new(&mut png, 60_000, 60_000);
    enc.set_color(png::ColorType::Rgba);
    drop(enc.write_header().unwrap());
    png.truncate(33);
    png.extend(b"\0\0\0\x01IDAT\0\0\0\0\0");
    let real = png::Decoder::new(std::io::Cursor::new(&png)).read_info();
    assert_eq!(real.unwrap().info().size(), (60_000, 60_000));
    assert!(decode_image(&png).is_none());
    assert!(reasonable(8192, 8192) && !reasonable(20_000, 20_000));
}

#[test]
fn a_16_bit_png_comes_out_in_8() {
    let mut png = Vec::new();
    let mut enc = png::Encoder::new(&mut png, 2, 1);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Sixteen);
    let mut w = enc.write_header().unwrap();
    w.write_image_data(&[7; 16]).unwrap();
    drop(w);
    assert_eq!(decode_png(&png).unwrap(), (2, 1, vec![7; 8]));
}

#[test]
fn paths_are_relative_to_the_session() {
    let root = if cfg!(windows) { "C:/" } else { "/" };
    let to = |file: &str| {
        let dir = format!("{root}proj/sessoes");
        relative_path(Path::new(&dir), Path::new(file)).map(|p| slashes(&p))
    };
    let inside = |file: &str| to(&format!("{root}proj/{file}")).unwrap();
    assert_eq!(inside("modelos/a.ifc"), "../modelos/a.ifc");
    assert_eq!(inside("sessoes/b.ifc"), "b.ifc");
    if cfg!(windows) {
        assert_eq!(to(r"D:\x.ifc"), None);
    }
}
