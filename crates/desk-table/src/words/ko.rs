// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Korean.

use super::{Words, one_form};

#[rustfmt::skip]
pub static WORDS: Words = Words {
    code: "ko",
    name: "Korean",
    regions: &["KR", "KP"],
    months: ["1월", "2월", "3월", "4월", "5월", "6월", "7월", "8월", "9월", "10월", "11월", "12월"],
    months_of: ["1월", "2월", "3월", "4월", "5월", "6월", "7월", "8월", "9월", "10월", "11월", "12월"],
    short_months: ["1월", "2월", "3월", "4월", "5월", "6월", "7월", "8월", "9월", "10월", "11월", "12월"],
    weekdays: ["일요일", "월요일", "화요일", "수요일", "목요일", "금요일", "토요일"],
    short_weekdays: ["일", "월", "화", "수", "목", "금", "토"],
    long: "{y}년 {month} {d}일",
    medium: "{y}년 {mon} {d}일",
    full: "{y}년 {month} {d}일 {weekday}",
    month_year: "{y}년 {month}",
    mon_year: "{y}년 {mon}",
    day_month: "{month} {d}일",
    day_mon: "{mon} {d}일",
    weekday_day: "{mon} {d}일 ({wd})",
    weekday_date: "{y}년 {mon} {d}일 ({wd})",
    clock: "{ap} {h}:{min}",
    day_periods: ["오전", "오후"],
    eras: ["BC", "AD"],
    true_word: "TRUE",
    false_word: "FALSE",
    plural: one_form,
    units: [
        ("주", &["주"]),
        ("일", &["일"]),
        ("시간", &["시간"]),
        ("분", &["분"]),
        ("초", &["초"]),
        ("ms", &["밀리초"]),
    ],
    currency_after: false,
    currency_space: false,
};
