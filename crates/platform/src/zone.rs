//! What time it is somewhere else, from the time zones Windows brings along (ICU). Nobody is asked.
use windows::core::PCSTR;
use windows::Win32::Globalization::*;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

/// Seconds of local time in `zone` (like `Europe/London`) at a moment in UTC. `None` if there is no such zone.
pub fn local(zone: &str, utc: i64) -> Option<i64> {
    let id = wide(zone);
    if id.is_empty() {
        return None;
    }
    unsafe {
        let mut e = UErrorCode(0);
        // A name that is not known would silently mean Greenwich.
        let (mut buf, mut known) = ([0u16; 128], 0i8);
        ucal_getCanonicalTimeZoneID(id.as_ptr(), id.len() as i32, buf.as_mut_ptr(), buf.len() as i32, &mut known, &mut e);
        if e.0 > 0 || known == 0 {
            return None;
        }
        let cal = ucal_open(id.as_ptr(), id.len() as i32, PCSTR::null(), UCAL_GREGORIAN, &mut e);
        if cal.is_null() {
            return None;
        }
        ucal_setMillis(cal, utc as f64 * 1000.0, &mut e);
        let off = ucal_get(cal as _, UCAL_ZONE_OFFSET, &mut e) + ucal_get(cal as _, UCAL_DST_OFFSET, &mut e);
        ucal_close(cal);
        (e.0 <= 0).then_some(utc + off as i64 / 1000)
    }
}

/// `America/New_York` → `New York`.
pub fn city(zone: &str) -> String {
    zone.rsplit('/').next().unwrap_or(zone).replace('_', " ")
}

/// The zone of a city, by its name or how that begins.
pub fn find(name: &str) -> Option<String> {
    let name = name.trim().to_lowercase();
    if name.is_empty() {
        return None;
    }
    let mut all = vec![];
    unsafe {
        let mut e = UErrorCode(0);
        let list = ucal_openTimeZones(&mut e);
        if list.is_null() {
            return None;
        }
        loop {
            let mut n = 0;
            let p = uenum_unext(list, &mut n, &mut e);
            if p.is_null() || e.0 > 0 {
                break;
            }
            all.push(String::from_utf16_lossy(std::slice::from_raw_parts(p, n as usize)));
        }
        uenum_close(list);
    }
    // Places are written `Area/City`; the rest are old names and offsets.
    let places = || all.iter().filter(|z| z.contains('/') && !z.starts_with("Etc/") && !z.starts_with("SystemV/"));
    let exact = places().find(|z| z.to_lowercase() == name || city(z).to_lowercase() == name);
    exact.or_else(|| places().find(|z| city(z).to_lowercase().starts_with(&name))).cloned()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn time_elsewhere() {
        // 2026-12-25 12:00 and 2026-07-01 12:00 UTC: winter, and summer with an hour more.
        let (winter, summer) = (1_798_200_000, 1_782_907_200);
        assert_eq!(local("Europe/London", winter), Some(winter));
        assert_eq!(local("Europe/London", summer), Some(summer + 3600));
        assert_eq!(local("Asia/Kolkata", winter), Some(winter + 19_800));
        assert_eq!((local("Europe/Nowhere", winter), local("", winter)), (None, None));
    }
    #[test]
    fn cities() {
        assert_eq!(find("london").as_deref(), Some("Europe/London"));
        assert_eq!(find(" New York ").as_deref(), Some("America/New_York"));
        assert_eq!((find(""), find("xyzzy")), (None, None));
        assert_eq!(city("America/New_York"), "New York");
    }
}
