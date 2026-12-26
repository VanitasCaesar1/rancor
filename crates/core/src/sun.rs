//! When the sun rises and sets.
use crate::date::Date;

/// In seconds of world time, for a place and a day there. `None` where it does not do both on that day.
pub fn rise_and_set(day: Date, lat: f64, lon: f64) -> Option<(i64, i64)> {
    // The equations of the almanac, to about a minute.
    let n = (day.days() - Date::new(2000, 1, 1).days()) as f64 - lon / 360.0;
    let m = (357.5291 + 0.98560028 * n).rem_euclid(360.0).to_radians();
    let c = 1.9148 * m.sin() + 0.02 * (2.0 * m).sin() + 0.0003 * (3.0 * m).sin();
    let l = (m.to_degrees() + c + 180.0 + 102.9372).rem_euclid(360.0).to_radians();
    // Noon there, in days since noon of the first of January 2000.
    let noon = n + 0.0053 * m.sin() - 0.0069 * (2.0 * l).sin();
    let tilt = (l.sin() * 23.4397_f64.to_radians().sin()).asin();
    let lat = lat.to_radians();
    let h = ((-0.833_f64).to_radians().sin() - lat.sin() * tilt.sin()) / (lat.cos() * tilt.cos());
    if h.abs() > 1.0 {
        return None;
    }
    let half = h.acos().to_degrees() / 360.0;
    let at = |d: f64| Date::new(2000, 1, 1).at(12 * 60) + (d * 86400.0).round() as i64;
    Some((at(noon - half), at(noon + half)))
}

/// Whether it is day at a place, or by the clock where nobody knows the place.
pub fn up(world: i64, local: i64, place: Option<(f64, f64)>) -> bool {
    match place.and_then(|(lat, lon)| rise_and_set(Date::of(local), lat, lon)) {
        Some((rise, set)) => (rise..set).contains(&world),
        None => (7 * 60..19 * 60).contains(&crate::date::minutes(local)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn agrees_with_the_almanac() {
        let near = |a: i64, y, m, d, h: i64, min: i64| (a - Date::new(y, m, d).at(h * 60 + min)).abs() <= 180;
        // Greenwich on the longest day: 3:43 and 20:21 of world time.
        let (r, s) = rise_and_set(Date::new(2025, 6, 21), 51.48, 0.0).unwrap();
        assert!(near(r, 2025, 6, 21, 3, 43) && near(s, 2025, 6, 21, 20, 21), "{r} {s}");
        // Warsaw on the shortest one: 6:43 and 14:25.
        let (r, s) = rise_and_set(Date::new(2025, 12, 21), 52.23, 21.01).unwrap();
        assert!(near(r, 2025, 12, 21, 6, 43) && near(s, 2025, 12, 21, 14, 25), "{r} {s}");
        // The sun is up all day.
        assert!(rise_and_set(Date::new(2025, 6, 21), 78.0, 15.0).is_none());
        // In Warsaw, at noon and at eleven at night of its summer.
        let day = Date::new(2025, 7, 1);
        let at = |h: i64| up(day.at(0) + (h - 2) * 3600, day.at(0) + h * 3600, Some((52.23, 21.01)));
        assert!(!at(3) && at(5) && at(12) && at(20) && !at(23));
        // By the clock.
        let by = |h: i64| up(0, day.at(0) + h * 3600, None);
        assert!(!by(6) && by(7) && by(18) && !by(19));
        // Far from Greenwich the day begins on another one there.
        let (r, s) = rise_and_set(Date::new(2025, 3, 20), 0.0, 170.0).unwrap();
        assert!(s - r > 12 * 3600 - 600 && s - r < 12 * 3600 + 1200);
    }
}
