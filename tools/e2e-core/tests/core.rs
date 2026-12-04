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

#[test]
fn region_ink_counts_pixels_differing_from_background() {
    let blank = image::RgbaImage::from_pixel(100, 100, image::Rgba([36, 36, 36, 255]));
    assert_eq!(e2e_core::region_ink_ratio(&blank, 10, 10, 50, 50), Some(0.0));

    // 100x100 的右上 10x10 画成白色：区域 20..60 里 20x10=200 像素非背景，
    // 200 / (40*40) = 0.125。
    let mut image = image::RgbaImage::from_pixel(100, 100, image::Rgba([36, 36, 36, 255]));
    for y in 0..10 {
        for x in 0..10 {
            image.put_pixel(x, y, image::Rgba([255, 255, 255, 255]));
        }
    }
    let ink = e2e_core::region_ink_ratio(&image, 20, 20, 40, 40).unwrap();
    assert!((ink - 0.0).abs() < 1e-9, "区域 20..60 不含白点，ink 应为 0，实际 {ink}");
    let ink = e2e_core::region_ink_ratio(&image, 0, 0, 20, 20).unwrap();
    assert!((ink - 0.25).abs() < 1e-9, "20x20 区域里 10x10 非背景 = 0.25，实际 {ink}");
}

#[test]
fn region_ink_rejects_empty_and_out_of_bounds() {
    let image = image::RgbaImage::from_pixel(10, 10, image::Rgba([0, 0, 0, 255]));
    assert_eq!(e2e_core::region_ink_ratio(&image, 0, 0, 0, 5), None);
    assert_eq!(e2e_core::region_ink_ratio(&image, 10, 0, 5, 5), None);
    assert_eq!(e2e_core::region_ink_ratio(&image, 0, 10, 5, 5), None);
    // 越界部分被夹到图像内，不会 panic。
    assert_eq!(e2e_core::region_ink_ratio(&image, 5, 5, 100, 100), Some(0.0));
}

#[test]
fn parse_drag_requires_four_numbers() {
    assert_eq!(e2e_core::parse_drag("1,2,3,4").unwrap(), (1, 2, 3, 4));
    assert!(e2e_core::parse_drag("1,2,3").is_err());
    assert!(e2e_core::parse_drag("1,2,3,x").is_err());
}