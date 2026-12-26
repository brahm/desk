// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The clock that the formulas and the dates typed go by.

/// The date and time now where the user is, in days from 30 December 1899,
/// for TODAY and NOW and for the fields of a text.
pub fn now() -> f64 {
    let Ok(now) = glib::DateTime::now_local().or_else(|_| glib::DateTime::now_utc()) else {
        return 0.0;
    };
    let seconds = now.to_unix() as f64 + now.utc_offset().as_seconds() as f64;
    desk_formula::days_from_date(1970, 1, 1) as f64 + seconds / 86_400.0
}

#[cfg(test)]
mod tests {
    #[test]
    fn b_207_now_is_by_the_clock_of_the_user() {
        let local = glib::DateTime::now_local().unwrap();
        let day = desk_formula::days_from_date(local.year(), local.month(), local.day_of_month());
        let seconds = (local.hour() * 3_600 + local.minute() * 60) as f64 + local.seconds();
        // Counted in seconds, as a minute or a day may pass between the two.
        let apart = (super::now() - day as f64) * 86_400.0 - seconds;
        assert!(apart.abs() < 60.0, "{apart} seconds");
    }
}
