#[test]
fn parse_xy_valid() {
    assert_eq!(e2e_core::parse_xy("100,200").unwrap(), (100, 200));
    assert_eq!(e2e_core::parse_xy(" 10 , -20 ").unwrap(), (10, -20));
}

#[test]
fn parse_xy_invalid() {
    assert!(e2e_core::parse_xy("abc").is_err());
    assert!(e2e_core::parse_xy("1,2,3").is_err());
}

#[test]
fn find_missing_window_fails() {
    assert!(e2e_core::find_window_by_title("__e2e_不存在的窗口__").is_err());
}

#[test]
fn invalid_key_spec_fails() {
    assert!(e2e_core::send_keys("CTRL+? ").is_err());
}

#[test]
fn center_ratio_rejects_blank_frame() {
    let white = image::RgbaImage::from_pixel(100, 100, image::Rgba([255, 255, 255, 255]));
    assert_eq!(e2e_core::center_non_white_ratio(&white, 245), 0.0);
}

#[test]
fn center_ratio_accepts_drawn_frame() {
    let mut drawn = image::RgbaImage::from_pixel(100, 100, image::Rgba([255, 255, 255, 255]));
    for y in 20..80 {
        for x in 20..80 {
            drawn.put_pixel(x, y, image::Rgba([10, 10, 10, 255]));
        }
    }
    let ratio = e2e_core::center_non_white_ratio(&drawn, 245);
    assert!(ratio > 0.9, "中心画满深色后比例应接近 1，实际 {ratio}");
}

#[test]
fn center_ratio_threshold_is_inclusive() {
    // 三通道都 >= 245 才算白；244 要算非白。
    let image = image::RgbaImage::from_pixel(100, 100, image::Rgba([244, 244, 244, 255]));
    assert_eq!(e2e_core::center_non_white_ratio(&image, 245), 1.0);
    let image = image::RgbaImage::from_pixel(100, 100, image::Rgba([245, 245, 245, 255]));
    assert_eq!(e2e_core::center_non_white_ratio(&image, 245), 0.0);
}