/// Pure integer Gregorian calendar math for Light Island's Home date header,
/// 7-day Monday-first week strip, and 7x6 inline month calendar grid.
/// Zero external crates; safe across year boundaries and leap years.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WeekDay {
    pub short_label: &'static str,
    pub year: i32,
    pub month: u32,
    pub day: u32,
    pub is_today: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CalendarDay {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    pub in_month: bool,
    pub is_today: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CalendarSnapshot {
    pub today_year: i32,
    pub today_month: u32,
    pub today_day: u32,
    pub view_year: i32,
    pub view_month: u32,
    /// e.g. `"Monday, November 30"`
    pub header_label: String,
    /// e.g. `"November 2026"`
    pub month_year_label: String,
    pub week_strip: [WeekDay; 7],
    pub grid: [CalendarDay; 42],
}

pub const SHORT_DOW: [&str; 7] = ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"];

const DAY_LABELS: [&str; 32] = [
    "", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14", "15", "16",
    "17", "18", "19", "20", "21", "22", "23", "24", "25", "26", "27", "28", "29", "30", "31",
];

#[inline]
pub fn day_label(day: u32) -> &'static str {
    DAY_LABELS.get(day as usize).copied().unwrap_or("1")
}

pub fn is_leap_year(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0)
}

pub fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap_year(year) {
                29
            } else {
                28
            }
        }
        _ => 30,
    }
}

pub fn weekday_name_monday0(mon0: u32) -> &'static str {
    match mon0 % 7 {
        0 => "Monday",
        1 => "Tuesday",
        2 => "Wednesday",
        3 => "Thursday",
        4 => "Friday",
        5 => "Saturday",
        _ => "Sunday",
    }
}

pub fn month_name(month: u32) -> &'static str {
    match month {
        1 => "January",
        2 => "February",
        3 => "March",
        4 => "April",
        5 => "May",
        6 => "June",
        7 => "July",
        8 => "August",
        9 => "September",
        10 => "October",
        11 => "November",
        12 => "December",
        _ => "Month",
    }
}

pub fn short_month_name(month: u32) -> &'static str {
    match month {
        1 => "Jan",
        2 => "Feb",
        3 => "Mar",
        4 => "Apr",
        5 => "May",
        6 => "Jun",
        7 => "Jul",
        8 => "Aug",
        9 => "Sep",
        10 => "Oct",
        11 => "Nov",
        12 => "Dec",
        _ => "Mon",
    }
}

#[inline]
pub fn date_key(year: i32, month: u32, day: u32) -> String {
    format!("{year:04}-{month:02}-{day:02}")
}

#[inline]
pub fn short_date_label(year: i32, month: u32, day: u32) -> String {
    let mon0 = weekday_mon0(year, month, day);
    format!("{} {} {}", SHORT_DOW[mon0 as usize], short_month_name(month), day)
}

/// Howard Hinnant's Euclidean civil-to-days algorithm (days since 1970-01-01).
pub fn days_from_civil(y: i32, m: u32, d: u32) -> i64 {
    let m = m.clamp(1, 12) as i64;
    let d = d.clamp(1, 31) as i64;
    let y = (y as i64) - if m <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Inverse of `days_from_civil` -> `(year, month, day)`.
pub fn civil_from_days(z: i64) -> (i32, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    let year = y + if m <= 2 { 1 } else { 0 };
    (year as i32, m as u32, d as u32)
}

/// Monday = 0, ..., Sunday = 6 (1970-01-01 was Thursday = 3).
pub fn weekday_mon0(year: i32, month: u32, day: u32) -> u32 {
    let days = days_from_civil(year, month, day);
    (days + 3).rem_euclid(7) as u32
}

pub fn shift_year_month(year: i32, month: u32, month_offset: i32) -> (i32, u32) {
    let total_months = (year as i64) * 12 + ((month.clamp(1, 12) - 1) as i64) + (month_offset as i64);
    let target_y = total_months.div_euclid(12) as i32;
    let target_m = (total_months.rem_euclid(12) + 1) as u32;
    (target_y, target_m)
}

pub fn build_calendar_snapshot(
    today_year: i32,
    today_month: u32,
    today_day: u32,
    month_offset: i32,
) -> CalendarSnapshot {
    let today_month = today_month.clamp(1, 12);
    let max_today = days_in_month(today_year, today_month);
    let today_day = today_day.clamp(1, max_today);

    let today_mon0 = weekday_mon0(today_year, today_month, today_day);
    let header_label = format!(
        "{}, {} {}",
        weekday_name_monday0(today_mon0),
        month_name(today_month),
        today_day
    );

    let today_days = days_from_civil(today_year, today_month, today_day);
    let week_start_days = today_days - (today_mon0 as i64);
    let mut week_strip = [WeekDay {
        short_label: "Mo",
        year: today_year,
        month: today_month,
        day: today_day,
        is_today: false,
    }; 7];
    for (idx, slot) in week_strip.iter_mut().enumerate() {
        let (wy, wm, wd) = civil_from_days(week_start_days + (idx as i64));
        *slot = WeekDay {
            short_label: SHORT_DOW[idx],
            year: wy,
            month: wm,
            day: wd,
            is_today: wy == today_year && wm == today_month && wd == today_day,
        };
    }

    let (view_year, view_month) = shift_year_month(today_year, today_month, month_offset);
    let month_year_label = format!("{} {}", month_name(view_month), view_year);

    let first_days = days_from_civil(view_year, view_month, 1);
    let first_mon0 = weekday_mon0(view_year, view_month, 1);
    let grid_start_days = first_days - (first_mon0 as i64);

    let mut grid = [CalendarDay {
        year: view_year,
        month: view_month,
        day: 1,
        in_month: false,
        is_today: false,
    }; 42];
    for (idx, cell) in grid.iter_mut().enumerate() {
        let (cy, cm, cd) = civil_from_days(grid_start_days + (idx as i64));
        *cell = CalendarDay {
            year: cy,
            month: cm,
            day: cd,
            in_month: cy == view_year && cm == view_month,
            is_today: cy == today_year && cm == today_month && cd == today_day,
        };
    }

    CalendarSnapshot {
        today_year,
        today_month,
        today_day,
        view_year,
        view_month,
        header_label,
        month_year_label,
        week_strip,
        grid,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calendar_nov_30_2026_is_monday_and_42_cell_grid_valid() {
        let snap = build_calendar_snapshot(2026, 11, 30, 0);
        assert_eq!(snap.header_label, "Monday, November 30");
        assert_eq!(snap.month_year_label, "November 2026");

        // Week strip starts Monday Nov 30 and crosses smoothly into December 1..6.
        assert_eq!(snap.week_strip[0].short_label, "Mo");
        assert_eq!(snap.week_strip[0].day, 30);
        assert!(snap.week_strip[0].is_today);
        assert_eq!(snap.week_strip[1].short_label, "Tu");
        assert_eq!(snap.week_strip[1].month, 12);
        assert_eq!(snap.week_strip[1].day, 1);
        assert!(!snap.week_strip[1].is_today);
        assert_eq!(snap.week_strip[6].day, 6);

        // November 1, 2026 was a Sunday (mon0 == 6), so 6 leading October days (26..31).
        assert_eq!(snap.grid[0].month, 10);
        assert_eq!(snap.grid[0].day, 26);
        assert!(!snap.grid[0].in_month);
        assert_eq!(snap.grid[6].month, 11);
        assert_eq!(snap.grid[6].day, 1);
        assert!(snap.grid[6].in_month);

        let today_cells: Vec<_> = snap.grid.iter().filter(|c| c.is_today).collect();
        assert_eq!(today_cells.len(), 1);
        assert_eq!(today_cells[0].day, 30);
        assert_eq!(today_cells[0].month, 11);

        // Month shifting forward wraps into 2027 cleanly, backward wraps leap-year Feb 2024.
        let dec = build_calendar_snapshot(2026, 11, 30, 2);
        assert_eq!(dec.view_year, 2027);
        assert_eq!(dec.view_month, 1);
        assert_eq!(dec.month_year_label, "January 2027");
        assert!(dec.grid.iter().all(|c| !c.is_today));

        assert_eq!(days_in_month(2024, 2), 29);
        assert_eq!(days_in_month(2100, 2), 28);
        assert_eq!(days_in_month(2000, 2), 29);
    }
}
