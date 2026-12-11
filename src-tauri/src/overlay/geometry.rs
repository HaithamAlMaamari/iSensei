//! Screen geometry and flight planning. Plain types, no OS calls, fully unit-tested.
//!
//! All coordinates are global physical pixels (the virtual desktop, y down), the same
//! space UI Automation reports in when the process is per-monitor-v2 DPI aware.
//!
//! Each monitor has its own overlay window, so a flight from one monitor to another is
//! split into two legs: to the edge of the start monitor nearest the target, then from
//! the matching edge of the target monitor to the target.
//!
//! Flight planning ported from OpenClicky `CursorFlightPlanner.cs`
//! (prasanthsasikumar/openclicky, MIT, Copyright (c) 2026 Prasanth Sasikumar and
//! OpenClicky contributors). See THIRD_PARTY_NOTICES.md.

use serde::Serialize;

/// A point on the virtual desktop, in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

impl Point {
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }

    pub fn distance_to(self, other: Point) -> f64 {
        (other.x - self.x).hypot(other.y - self.y)
    }
}

/// One monitor: its rectangle in physical pixels and its scale (1.0 = 96 DPI).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MonitorRect {
    pub index: usize,
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub scale: f64,
    pub primary: bool,
}

impl MonitorRect {
    pub fn right(&self) -> f64 {
        f64::from(self.x) + f64::from(self.width)
    }

    pub fn bottom(&self) -> f64 {
        f64::from(self.y) + f64::from(self.height)
    }

    /// Half-open: the right and bottom edges belong to the next monitor.
    pub fn contains(&self, p: Point) -> bool {
        p.x >= f64::from(self.x)
            && p.x < self.right()
            && p.y >= f64::from(self.y)
            && p.y < self.bottom()
    }

    /// The point inside this monitor closest to `p` (`p` itself when it is inside).
    /// The last pixel row and column count as inside.
    pub fn nearest_point(&self, p: Point) -> Point {
        let max_x = (self.right() - 1.0).max(f64::from(self.x));
        let max_y = (self.bottom() - 1.0).max(f64::from(self.y));
        Point::new(
            p.x.clamp(f64::from(self.x), max_x),
            p.y.clamp(f64::from(self.y), max_y),
        )
    }

    pub fn center(&self) -> Point {
        Point::new(
            f64::from(self.x) + f64::from(self.width) / 2.0,
            f64::from(self.y) + f64::from(self.height) / 2.0,
        )
    }

    /// Squared distance from `p` to this monitor (0 when inside).
    fn distance_sq(&self, p: Point) -> f64 {
        let n = self.nearest_point(p);
        (n.x - p.x).powi(2) + (n.y - p.y).powi(2)
    }
}

/// The monitor containing `p`, or the nearest one when `p` falls in a gap between
/// monitors or off-screen. `None` only when there are no monitors.
pub fn monitor_for(p: Point, monitors: &[MonitorRect]) -> Option<&MonitorRect> {
    monitors.iter().find(|m| m.contains(p)).or_else(|| {
        monitors
            .iter()
            .min_by(|a, b| a.distance_sq(p).total_cmp(&b.distance_sq(p)))
    })
}

/// One leg of a flight, drawn by the overlay window of `monitor`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FlightLeg {
    pub monitor: usize,
    pub from: Point,
    pub to: Point,
    /// Milliseconds after the flight starts that this leg starts.
    pub delay_ms: u32,
    pub duration_ms: u32,
    /// True when the leg ends at the target (not at a monitor edge).
    pub is_final: bool,
}

/// Shortest and longest flight, so short hops stay visible and long ones stay quick.
pub const MIN_FLIGHT_MS: u32 = 350;
pub const MAX_FLIGHT_MS: u32 = 900;

/// Flight time for a distance in physical pixels.
pub fn flight_duration_ms(distance: f64) -> u32 {
    let ms = 300.0 + distance * 0.3;
    // Truncation is fine: the value is clamped to a small positive range first.
    ms.clamp(f64::from(MIN_FLIGHT_MS), f64::from(MAX_FLIGHT_MS)) as u32
}

/// Plan a flight from `from` to `to`. Points outside every monitor are moved to the
/// nearest monitor first, so the pointer never flies through a gap it cannot draw in.
pub fn plan_flight(from: Point, to: Point, monitors: &[MonitorRect]) -> Vec<FlightLeg> {
    let Some(dest) = monitor_for(to, monitors) else {
        return Vec::new();
    };
    let to = dest.nearest_point(to);
    let Some(start) = monitor_for(from, monitors) else {
        return Vec::new();
    };
    let from = start.nearest_point(from);

    if start.index == dest.index {
        return vec![FlightLeg {
            monitor: dest.index,
            from,
            to,
            delay_ms: 0,
            duration_ms: flight_duration_ms(from.distance_to(to)),
            is_final: true,
        }];
    }

    let exit = start.nearest_point(to);
    let entry = dest.nearest_point(exit);
    let first_ms = flight_duration_ms(from.distance_to(exit));
    vec![
        FlightLeg {
            monitor: start.index,
            from,
            to: exit,
            delay_ms: 0,
            duration_ms: first_ms,
            is_final: false,
        },
        FlightLeg {
            monitor: dest.index,
            from: entry,
            to,
            delay_ms: first_ms,
            duration_ms: flight_duration_ms(entry.distance_to(to)),
            is_final: true,
        },
    ]
}

/// Test points for the on-PC check: the centre and four corners (inset) of each monitor.
pub fn test_points(monitors: &[MonitorRect], inset: f64) -> Vec<Point> {
    let mut points = Vec::new();
    for m in monitors {
        let (l, t) = (f64::from(m.x) + inset, f64::from(m.y) + inset);
        let (r, b) = (m.right() - 1.0 - inset, m.bottom() - 1.0 - inset);
        points.extend([
            m.center(),
            Point::new(l, t),
            Point::new(r, t),
            Point::new(r, b),
            Point::new(l, b),
        ]);
    }
    points
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mon(index: usize, x: i32, y: i32, width: u32, height: u32, scale: f64) -> MonitorRect {
        MonitorRect {
            index,
            name: format!("m{index}"),
            x,
            y,
            width,
            height,
            scale,
            primary: index == 0,
        }
    }

    /// Primary 4K at 150% plus a 1080p at 100% to its left, top-aligned: a typical mixed-DPI desk.
    fn desk() -> Vec<MonitorRect> {
        vec![
            mon(0, 0, 0, 3840, 2160, 1.5),
            mon(1, -1920, 0, 1920, 1080, 1.0),
        ]
    }

    #[test]
    fn contains_is_half_open() {
        let m = mon(0, 0, 0, 100, 50, 1.0);
        assert!(m.contains(Point::new(0.0, 0.0)));
        assert!(m.contains(Point::new(99.9, 49.9)));
        assert!(!m.contains(Point::new(100.0, 10.0)));
        assert!(!m.contains(Point::new(10.0, 50.0)));
    }

    #[test]
    fn finds_monitor_including_negative_coordinates() {
        let d = desk();
        assert_eq!(monitor_for(Point::new(-5.0, 10.0), &d).unwrap().index, 1);
        assert_eq!(monitor_for(Point::new(5.0, 10.0), &d).unwrap().index, 0);
    }

    #[test]
    fn point_in_gap_goes_to_nearest_monitor() {
        let d = desk();
        // Below the short left monitor, nearer to it than to the primary.
        assert_eq!(
            monitor_for(Point::new(-1000.0, 1300.0), &d).unwrap().index,
            1
        );
        assert!(monitor_for(Point::new(0.0, 0.0), &[]).is_none());
    }

    #[test]
    fn same_monitor_is_one_final_leg() {
        let legs = plan_flight(Point::new(100.0, 100.0), Point::new(1000.0, 800.0), &desk());
        assert_eq!(legs.len(), 1);
        assert!(legs[0].is_final);
        assert_eq!(legs[0].monitor, 0);
        assert_eq!(legs[0].to, Point::new(1000.0, 800.0));
    }

    #[test]
    fn cross_monitor_is_two_legs_meeting_at_the_shared_edge() {
        let to = Point::new(-500.0, 300.0);
        let legs = plan_flight(Point::new(2000.0, 1500.0), to, &desk());
        assert_eq!(legs.len(), 2);
        let (a, b) = (&legs[0], &legs[1]);
        assert_eq!((a.monitor, a.is_final), (0, false));
        assert_eq!((b.monitor, b.is_final), (1, true));
        // Leaves the primary at its left edge, enters the left monitor at its right edge.
        assert_eq!(a.to, Point::new(0.0, 300.0));
        assert_eq!(b.from, Point::new(-1.0, 300.0));
        assert_eq!(b.to, to);
        assert_eq!(b.delay_ms, a.duration_ms);
    }

    #[test]
    fn target_off_screen_is_clamped_onto_a_monitor() {
        let legs = plan_flight(Point::new(10.0, 10.0), Point::new(5000.0, 10.0), &desk());
        let last = legs.last().unwrap();
        assert_eq!(last.to, Point::new(3839.0, 10.0));
    }

    #[test]
    fn duration_is_clamped() {
        assert_eq!(flight_duration_ms(0.0), MIN_FLIGHT_MS);
        assert_eq!(flight_duration_ms(1e6), MAX_FLIGHT_MS);
        let mid = flight_duration_ms(1000.0);
        assert!(mid > MIN_FLIGHT_MS && mid < MAX_FLIGHT_MS);
    }

    #[test]
    fn test_points_stay_on_their_monitor() {
        let d = desk();
        let pts = test_points(&d, 40.0);
        assert_eq!(pts.len(), 10);
        for (i, p) in pts.iter().enumerate() {
            assert_eq!(monitor_for(*p, &d).unwrap().index, i / 5, "point {i} {p:?}");
        }
    }
}
