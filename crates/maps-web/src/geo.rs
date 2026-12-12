//! `AlbersUsa` composite equal-area projection (50 states + DC, including Alaska antimeridian)
//! plus O(1) axial hex picking and viewport bounding-box culling.

use std::f64::consts::PI;

/// Disclosed linear scale factor for the Alaska inset (`0.35x` linear).
pub const ALASKA_INSET_LINEAR_SCALE: f64 = 0.35;
/// Disclosed area scale factor for the Alaska inset (`0.35^2 = 0.1225x` area).
pub const ALASKA_INSET_AREA_SCALE: f64 = ALASKA_INSET_LINEAR_SCALE * ALASKA_INSET_LINEAR_SCALE;
/// Mandatory human-readable inset disclosure string.
pub const ALASKA_INSET_DISCLOSURE: &str = "Alaska 0.35x linear (0.1225x area) inset";

const SQRT3: f64 = 1.732_050_807_568_877_2;

/// Sub-region of the composite US projection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubRegion {
    Lower48,
    Alaska,
    Hawaii,
}

/// Projected 2D point in normalized canvas-friendly map units (`x` in `[0, 1]`, `y` in `[0, 0.62]`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProjectedPoint {
    pub x: f64,
    pub y: f64,
    pub region: SubRegion,
}

#[derive(Debug, Clone, Copy)]
struct AlbersConic {
    n: f64,
    c: f64,
    rho0: f64,
    lam0: f64,
}

impl AlbersConic {
    fn new(phi1_deg: f64, phi2_deg: f64, phi0_deg: f64, lam0_deg: f64) -> Self {
        let phi1 = phi1_deg * PI / 180.0;
        let phi2 = phi2_deg * PI / 180.0;
        let phi0 = phi0_deg * PI / 180.0;
        let lam0 = lam0_deg * PI / 180.0;
        let s1 = phi1.sin();
        let s2 = phi2.sin();
        let n = 0.5 * (s1 + s2);
        let c = phi1.cos().powi(2) + 2.0 * n * s1;
        let rho0 = (c - 2.0 * n * phi0.sin()).sqrt() / n;
        Self { n, c, rho0, lam0 }
    }

    fn project_raw(&self, lat_deg: f64, lon_deg: f64) -> (f64, f64) {
        let phi = lat_deg * PI / 180.0;
        let mut dlam = lon_deg * PI / 180.0 - self.lam0;
        if dlam > PI {
            dlam -= 2.0 * PI;
        } else if dlam < -PI {
            dlam += 2.0 * PI;
        }
        let theta = self.n * dlam;
        let rho = (self.c - 2.0 * self.n * phi.sin()).max(0.0).sqrt() / self.n;
        let x = rho * theta.sin();
        let y = self.rho0 - rho * theta.cos();
        (x, y)
    }
}

/// Composite Albers Equal-Area Conic projection for all 50 US states + DC.
#[derive(Debug, Clone, Copy)]
pub struct AlbersUsa {
    lower48: AlbersConic,
    alaska: AlbersConic,
    hawaii: AlbersConic,
}

impl Default for AlbersUsa {
    fn default() -> Self {
        Self::new()
    }
}

impl AlbersUsa {
    /// Construct the standard USGS/D3-style `AlbersUsa` composite projection.
    pub fn new() -> Self {
        Self {
            lower48: AlbersConic::new(29.5, 45.5, 37.5, -96.0),
            alaska: AlbersConic::new(55.0, 65.0, 50.0, -154.0),
            hawaii: AlbersConic::new(8.0, 18.0, 13.0, -157.0),
        }
    }

    /// Classify a WGS84 `(lat, lon)` coordinate into one of the three `AlbersUsa` sub-regions.
    ///
    /// Alaska longitude covers `[-180.0, -129.0] U [170.0, 180.0]` so Aleutians West (`02016`)
    /// across the antimeridian never drops out of bounds.
    pub fn classify(&self, lat_deg: f64, lon_deg: f64) -> Option<SubRegion> {
        if !lat_deg.is_finite() || !lon_deg.is_finite() {
            return None;
        }
        if (51.0..=72.0).contains(&lat_deg)
            && ((-180.0..=-129.0).contains(&lon_deg) || (170.0..=180.0).contains(&lon_deg))
        {
            return Some(SubRegion::Alaska);
        }
        if (18.5..=23.0).contains(&lat_deg) && (-161.0..=-154.0).contains(&lon_deg) {
            return Some(SubRegion::Hawaii);
        }
        if (24.0..=50.5).contains(&lat_deg) && (-125.5..=-66.0).contains(&lon_deg) {
            return Some(SubRegion::Lower48);
        }
        None
    }

    /// Project WGS84 `(lat, lon)` to normalized map coordinates (`x` in `[0, 1]`, `y` in `[0, 0.62]`,
    /// y pointing downward for Canvas2D).
    pub fn project(&self, lat_deg: f64, lon_deg: f64) -> Option<ProjectedPoint> {
        let region = self.classify(lat_deg, lon_deg)?;
        let scale = 1.08;
        let (x, y) = match region {
            SubRegion::Lower48 => {
                let (rx, ry) = self.lower48.project_raw(lat_deg, lon_deg);
                (0.51 + rx * scale, 0.31 - ry * scale)
            }
            SubRegion::Alaska => {
                let (rx, ry) = self.alaska.project_raw(lat_deg, lon_deg);
                let s = scale * ALASKA_INSET_LINEAR_SCALE;
                (0.15 + rx * s, 0.56 - ry * s)
            }
            SubRegion::Hawaii => {
                let (rx, ry) = self.hawaii.project_raw(lat_deg, lon_deg);
                (0.31 + rx * scale, 0.62 - ry * scale)
            }
        };
        Some(ProjectedPoint { x, y, region })
    }
}

/// Pointy-top axial hexagon coordinate `(q, r)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct AxialCoord {
    pub q: i16,
    pub r: i16,
}

impl AxialCoord {
    pub const fn new(q: i16, r: i16) -> Self {
        Self { q, r }
    }

    /// Convert pointy-top axial `(q, r)` to pixel center `(cx, cy)` for hex circumradius `radius`.
    pub fn to_pixel(self, radius: f64) -> (f64, f64) {
        let q = f64::from(self.q);
        let r = f64::from(self.r);
        let x = radius * SQRT3 * (q + 0.5 * r);
        let y = radius * 1.5 * r;
        (x, y)
    }

    /// O(1) inverse mapping from pixel `(px, py)` to nearest pointy-top axial hex via cube rounding.
    pub fn from_pixel(px: f64, py: f64, radius: f64) -> Self {
        let inv_r = if radius > 1e-9 { 1.0 / radius } else { 1.0 };
        let qf = ((SQRT3 / 3.0) * px - (1.0 / 3.0) * py) * inv_r;
        let rf = ((2.0 / 3.0) * py) * inv_r;
        let sf = -qf - rf;

        let mut rq = qf.round();
        let mut rr = rf.round();
        let rs = sf.round();

        let dq = (rq - qf).abs();
        let dr = (rr - rf).abs();
        let ds = (rs - sf).abs();

        if dq > dr && dq > ds {
            rq = -rr - rs;
        } else if dr > ds {
            rr = -rq - rs;
        }
        Self {
            q: rq as i16,
            r: rr as i16,
        }
    }
}

/// Pan/zoom viewport transform with O(1) bounding-box culling.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Viewport {
    pub width: f64,
    pub height: f64,
    pub pan_x: f64,
    pub pan_y: f64,
    pub zoom: f64,
}

impl Viewport {
    pub fn new(width: f64, height: f64) -> Self {
        Self {
            width: width.max(1.0),
            height: height.max(1.0),
            pan_x: 0.0,
            pan_y: 0.0,
            zoom: 1.0,
        }
    }

    /// Map normalized world coordinate `(wx, wy)` in `[0, 1] x [0, 0.62]` to screen pixels.
    pub fn world_to_screen(&self, wx: f64, wy: f64) -> (f64, f64) {
        let base_scale = (self.width / 1.0).min(self.height / 0.62);
        let ox = 0.5 * (self.width - base_scale);
        let oy = 0.5 * (self.height - 0.62 * base_scale);
        let sx =
            (ox + wx * base_scale - 0.5 * self.width) * self.zoom + 0.5 * self.width + self.pan_x;
        let sy =
            (oy + wy * base_scale - 0.5 * self.height) * self.zoom + 0.5 * self.height + self.pan_y;
        (sx, sy)
    }

    /// Map screen pixel `(sx, sy)` back to normalized world coordinates.
    pub fn screen_to_world(&self, sx: f64, sy: f64) -> (f64, f64) {
        let base_scale = (self.width / 1.0).min(self.height / 0.62);
        let ox = 0.5 * (self.width - base_scale);
        let oy = 0.5 * (self.height - 0.62 * base_scale);
        let inv_z = 1.0 / self.zoom.max(1e-6);
        let ux = (sx - self.pan_x - 0.5 * self.width) * inv_z + 0.5 * self.width;
        let uy = (sy - self.pan_y - 0.5 * self.height) * inv_z + 0.5 * self.height;
        ((ux - ox) / base_scale, (uy - oy) / base_scale)
    }

    /// O(1) bounding-box cull check for a hex centered at `(sx, sy)` with pixel `radius`
    /// against the viewport expanded by `margin` pixels.
    pub fn hex_visible(&self, sx: f64, sy: f64, radius: f64, margin: f64) -> bool {
        let pad = radius + margin;
        sx >= -pad && sx <= self.width + pad && sy >= -pad && sy <= self.height + pad
    }

    /// Clamp zoom to `[1.0, 8.0]` and update pan smoothly.
    pub fn set_zoom(&mut self, zoom: f64) {
        self.zoom = zoom.clamp(1.0, 8.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn albers_usa_projects_lower48_alaska_antimeridian_and_hawaii() {
        let proj = AlbersUsa::default();

        // Lower 48: Washington DC & Seattle
        let dc = proj.project(38.9072, -77.0369).expect("DC");
        assert_eq!(dc.region, SubRegion::Lower48);
        assert!(dc.x > 0.6 && dc.x < 1.0 && dc.y > 0.1 && dc.y < 0.5);

        let sea = proj.project(47.6062, -122.3321).expect("Seattle");
        assert_eq!(sea.region, SubRegion::Lower48);
        assert!(sea.x < dc.x);

        // Alaska mainland + Aleutians West across the antimeridian (+174.1 deg E)
        let anc = proj.project(61.2181, -149.9003).expect("Anchorage");
        assert_eq!(anc.region, SubRegion::Alaska);
        let aleutian_west = proj.project(52.8, 173.2).expect("Aleutians West +173.2E");
        assert_eq!(aleutian_west.region, SubRegion::Alaska);
        assert!(aleutian_west.x < anc.x);

        // Exercise positive-wrap branch (dlam > PI) directly
        let ak_east = proj.project(55.0, -130.0).expect("SE Alaska");
        assert_eq!(ak_east.region, SubRegion::Alaska);
        // Exercise dlam < -PI branch directly on AlbersConic
        let conic = AlbersConic::new(55.0, 65.0, 50.0, 170.0);
        let (rx, ry) = conic.project_raw(55.0, -170.0);
        assert!(rx.is_finite() && ry.is_finite());

        // Hawaii: Honolulu
        let hnl = proj.project(21.3069, -157.8583).expect("Honolulu");
        assert_eq!(hnl.region, SubRegion::Hawaii);
        assert!(hnl.x > anc.x);

        // Out of bounds & non-finite rejected
        assert!(proj.project(f64::NAN, -100.0).is_none());
        assert!(proj.project(40.0, f64::INFINITY).is_none());
        assert!(proj.project(0.0, 0.0).is_none());
        assert!(proj.project(60.0, 10.0).is_none());
        assert!((ALASKA_INSET_AREA_SCALE - 0.1225).abs() < 1e-12);
    }

    #[test]
    fn axial_hex_roundtrip_and_cube_rounding_branches() {
        let radius = 12.0;
        for q in -4..=4 {
            for r in -4..=4 {
                let c = AxialCoord::new(q, r);
                let (px, py) = c.to_pixel(radius);
                assert_eq!(AxialCoord::from_pixel(px, py, radius), c);
                // Slightly perturbed inside hex still picks same hex
                assert_eq!(AxialCoord::from_pixel(px + 2.0, py - 1.5, radius), c);
            }
        }
        // Explicitly exercise all three cube-rounding branches (dq max, dr max, ds max)
        let _ = AxialCoord::from_pixel(10.3, 0.1, radius);
        let _ = AxialCoord::from_pixel(0.1, 10.3, radius);
        let _ = AxialCoord::from_pixel(-10.3, 10.3, radius);
        // Zero radius guard
        let _ = AxialCoord::from_pixel(0.0, 0.0, 0.0);
    }

    #[test]
    fn viewport_transform_and_culling() {
        let mut vp = Viewport::new(960.0, 600.0);
        vp.pan_x = 24.0;
        vp.pan_y = -12.0;
        vp.set_zoom(2.5);
        assert!((vp.zoom - 2.5).abs() < 1e-9);
        vp.set_zoom(99.0);
        assert!((vp.zoom - 8.0).abs() < 1e-9);

        let (sx, sy) = vp.world_to_screen(0.5, 0.31);
        let (wx, wy) = vp.screen_to_world(sx, sy);
        assert!((wx - 0.5).abs() < 1e-9);
        assert!((wy - 0.31).abs() < 1e-9);

        assert!(vp.hex_visible(100.0, 100.0, 10.0, 160.0));
        assert!(!vp.hex_visible(-300.0, 100.0, 10.0, 160.0));
        assert!(!vp.hex_visible(1300.0, 100.0, 10.0, 160.0));
    }
}

#[cfg(test)]
mod albers_usa_classify_box_edges {
    use super::*;

    #[test]
    fn classify_pins_each_box_edge_and_the_point_just_outside() {
        let proj = AlbersUsa::new();
        // Lower 48 top edge (lat 50.5 inclusive) and 53.0 (outside every box).
        assert_eq!(proj.classify(50.5, -100.0), Some(SubRegion::Lower48));
        assert_eq!(proj.classify(53.0, -100.0), None);
        // Lower 48 bottom edge (lat 24.0 inclusive) and 22.8 (outside every box).
        assert_eq!(proj.classify(24.0, -100.0), Some(SubRegion::Lower48));
        assert_eq!(proj.classify(22.8, -100.0), None);
        // Lower 48 east edge (lon -66.0 inclusive) and -62.7 (outside every box).
        assert_eq!(proj.classify(40.0, -66.0), Some(SubRegion::Lower48));
        assert_eq!(proj.classify(40.0, -62.7), None);
        // Alaska lon edge (-129.0 inclusive) and -127.5 (outside every box).
        assert_eq!(proj.classify(60.0, -129.0), Some(SubRegion::Alaska));
        assert_eq!(proj.classify(60.0, -127.5), None);
        // Hawaii lat edge (18.5 inclusive) and 17.6 (outside every box).
        assert_eq!(proj.classify(18.5, -157.0), Some(SubRegion::Hawaii));
        assert_eq!(proj.classify(17.6, -157.0), None);
        // Alaska lat edge (51.0 inclusive) and 48.5 (below the Lower 48 top, outside the 50.5-51.0 gap).
        assert_eq!(proj.classify(51.0, -150.0), Some(SubRegion::Alaska));
        assert_eq!(proj.classify(48.5, -150.0), None);
    }
}

#[cfg(test)]
mod albers_usa_lower48_west_edge {
    use super::*;

    #[test]
    fn classify_pins_lower48_west_edge_inclusive_and_just_outside() {
        let proj = AlbersUsa::new();
        // Lower 48 west edge (lon -125.5 inclusive), an interior point at -120.5,
        // -125.8 just outside (kills a westward edge move), and -130.5 far outside.
        assert_eq!(proj.classify(40.0, -125.5), Some(SubRegion::Lower48));
        assert_eq!(proj.classify(40.0, -120.5), Some(SubRegion::Lower48));
        assert_eq!(proj.classify(40.0, -125.8), None);
        assert_eq!(proj.classify(40.0, -130.5), None);
    }
}
