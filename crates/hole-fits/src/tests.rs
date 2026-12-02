use super::*;

#[test]
fn clearance_classes_and_iso_grades() {
    for (class, diameter) in [("close", 3.2), ("normal", 3.4), ("loose", 3.6)] {
        assert_eq!(clearance_diameter("M3", class), Some(diameter));
    }
    for (grade, upper) in [(6, 0.008), (7, 0.012), (8, 0.018), (9, 0.030), (10, 0.048), (11, 0.075)] {
        assert_eq!(it_mm(grade, 6.0), Some(upper));
        assert!(Purpose::parse(&format!("iso H{grade} 6")).is_ok());
    }
    for text in ["tap M3", "press", "slip", "clearance close M3", "clearance normal M3", "clearance loose M3", "iso H7 6"] {
        assert!(Purpose::parse(text).unwrap().fdm_allowance() > 0.0);
    }
}

#[test]
fn positive_diameter_compensation_removes_material() {
    use solidcraft_kernel::{BoolOp, api::Vec3, boolean, box_solid, cylinder};
    let plate = box_solid(Vec3::ZERO, Vec3::new(30.0, 30.0, 10.0)).unwrap();
    let tool = cylinder(Vec3::new(15.0, 15.0, -1.0), Vec3::Z, 3.0, 12.0).unwrap();
    let body = boolean(&plate, &tool, BoolOp::Cut).unwrap().unwrap();
    let hole = (0..body.face_count()).find_map(|f| hole_at(&body, f)).unwrap();
    let wider = compensate(&body, &hole, 0.2, 0.8).unwrap();
    // A through hole increases from radius 3 to 3.1 across 10 mm of plate.
    let removed = body.volume_at(1e-6).unwrap() - wider.volume_at(1e-6).unwrap();
    let expected = std::f64::consts::PI * (3.1_f64.powi(2) - 9.0) * 10.0;
    assert!((removed - expected).abs() < 1e-4, "{removed} vs {expected}");
    assert!(compensate(&body, &hole, 0.2, 20.0).is_err());
    assert!(compensate(&body, &hole, f64::NAN, 0.0).is_err());
}
