//! Outline dimensions shared by measurement and SVG drawing, in pixels.

use crate::Shape;

pub const SHOULDER_TOP: f64 = 24.0;
pub const BROWSER_BAR: f64 = 22.0;
pub const MOBILE_BEZELS: (f64, f64) = (10.0, 22.0);
pub const RIM_RADIUS: f64 = 10.0;
pub const TAB_WIDTH: f64 = 20.0;
pub const WAVE_HEIGHT: f64 = 14.0;
pub const BUCKET_LEAN: f64 = 12.0;
pub const ANTENNA_HEIGHT: f64 = 16.0;
pub const EAR_OVERHANG: f64 = 8.0;

/// Room excluded from the content area on the left, right, top and bottom.
/// Allow extra clearance beside tabs and sloping sides. At the shallow
/// end of a drum only part of the rim intrudes into the content.
pub(crate) fn insets(shape: Shape) -> [f64; 4] {
    match shape {
        Shape::Rectangle => [0.0; 4],
        Shape::Person => [0.0, 0.0, SHOULDER_TOP + 10.0, 0.0],
        Shape::Browser => [0.0, 0.0, BROWSER_BAR, 0.0],
        Shape::Mobile => [MOBILE_BEZELS.0 + 2.0, MOBILE_BEZELS.1, 0.0, 0.0],
        Shape::Cylinder | Shape::Storage => [0.0, 0.0, 2.0 * RIM_RADIUS, 6.0],
        Shape::Queue => [6.0, 2.0 * RIM_RADIUS + 2.0, 0.0, 0.0],
        Shape::Component => [TAB_WIDTH + 4.0, 0.0, 0.0, 0.0],
        Shape::Document => [0.0, 0.0, 0.0, WAVE_HEIGHT],
        Shape::Bucket => [BUCKET_LEAN + 2.0, BUCKET_LEAN + 2.0, 2.0 * RIM_RADIUS, 6.0],
        Shape::Agent => [EAR_OVERHANG + 2.0, EAR_OVERHANG + 2.0, ANTENNA_HEIGHT, 0.0],
    }
}
