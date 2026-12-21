//! Multilingual quick inputs for dates, times, datetimes, weekdays, and timestamps.
//! Pure in-memory, zero external dependencies, < 10 µs per query.

use serde::{Deserialize, Serialize};

/// Wall-clock local date & time with UTC offset.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalDateTime {
    pub year: i32,
    pub month: u32,       // 1..=12
    pub day: u32,         // 1..=31
    pub weekday: u32,     // 0 = Sunday .. 6 = Saturday
    pub hour: u32,        // 0..=23
    pub minute: u32,      // 0..=59
    pub second: u32,      // 0..=59
    pub utc_offset_secs: i32,
    pub unix_secs: i64,
}

impl LocalDateTime {
    /// Convert a Unix timestamp (`now_secs`) into the host OS's local timezone date & time.
    pub fn from_unix_secs(now_secs: u64) -> Self {
        let unix_secs = now_secs as i64;
        #[cfg(unix)]
        {
            if let Some(local) = unix_localtime(unix_secs) {
                return local;
            }
        }
        Self::from_unix_utc(unix_secs)
    }

    /// Deterministic constructor for unit tests and non-Unix fallback.
    pub fn from_unix_utc(unix_secs: i64) -> Self {
        let days = unix_secs.div_euclid(86_400);
        let secs_of_day = unix_secs.rem_euclid(86_400) as u32;
        let (year, month, day) = civil_from_days(days);
        // 1970-01-01 was Thursday (4)
        let weekday = (days + 4).rem_euclid(7) as u32;
        Self {
            year,
            month,
            day,
            weekday,
            hour: secs_of_day / 3600,
            minute: (secs_of_day % 3600) / 60,
            second: secs_of_day % 60,
            utc_offset_secs: 0,
            unix_secs,
        }
    }

    /// Return a new `LocalDateTime` shifted by `delta_days` (e.g. `-1` yesterday, `+1` tomorrow).
    pub fn add_days(&self, delta_days: i64) -> Self {
        let cur_days = days_from_civil(self.year, self.month, self.day);
        let new_days = cur_days + delta_days;
        let (year, month, day) = civil_from_days(new_days);
        let weekday = (new_days + 4).rem_euclid(7) as u32;
        Self {
            year,
            month,
            day,
            weekday,
            hour: self.hour,
            minute: self.minute,
            second: self.second,
            utc_offset_secs: self.utc_offset_secs,
            unix_secs: self.unix_secs + delta_days * 86_400,
        }
    }

    pub fn iso_date(&self) -> String {
        format!("{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }

    pub fn iso_datetime(&self) -> String {
        let sign = if self.utc_offset_secs >= 0 { '+' } else { '-' };
        let abs = self.utc_offset_secs.unsigned_abs();
        let off_h = abs / 3600;
        let off_m = (abs % 3600) / 60;
        format!(
            "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}{}{:02}:{:02}",
            self.year, self.month, self.day, self.hour, self.minute, self.second, sign, off_h, off_m
        )
    }

    fn hour12(&self) -> (u32, bool) {
        let is_pm = self.hour >= 12;
        let h = match self.hour % 12 {
            0 => 12,
            other => other,
        };
        (h, is_pm)
    }
}

#[cfg(unix)]
fn unix_localtime(unix_secs: i64) -> Option<LocalDateTime> {
    #[repr(C)]
    #[cfg(any(target_os = "macos", target_os = "ios", target_os = "freebsd", target_os = "linux"))]
    struct Tm {
        tm_sec: i32,
        tm_min: i32,
        tm_hour: i32,
        tm_mday: i32,
        tm_mon: i32,
        tm_year: i32,
        tm_wday: i32,
        tm_yday: i32,
        tm_isdst: i32,
        tm_gmtoff: isize,
        tm_zone: *const i8,
    }

    extern "C" {
        fn localtime_r(timep: *const i64, result: *mut Tm) -> *mut Tm;
    }

    let mut tm = std::mem::MaybeUninit::<Tm>::zeroed();
    let ptr = unsafe { localtime_r(&unix_secs as *const i64, tm.as_mut_ptr()) };
    if ptr.is_null() {
        return None;
    }
    let tm = unsafe { tm.assume_init() };
    Some(LocalDateTime {
        year: tm.tm_year + 1900,
        month: (tm.tm_mon + 1).clamp(1, 12) as u32,
        day: tm.tm_mday.clamp(1, 31) as u32,
        weekday: tm.tm_wday.rem_euclid(7) as u32,
        hour: tm.tm_hour.clamp(0, 23) as u32,
        minute: tm.tm_min.clamp(0, 59) as u32,
        second: tm.tm_sec.clamp(0, 59) as u32,
        utc_offset_secs: tm.tm_gmtoff as i32,
        unix_secs,
    })
}

/// Howard Hinnant's civil-from-days algorithm (days since 1970-01-01).
fn civil_from_days(z: i64) -> (i32, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = (y + if m <= 2 { 1 } else { 0 }) as i32;
    (year, m as u32, d as u32)
}

fn days_from_civil(y: i32, m: u32, d: u32) -> i64 {
    let y = y as i64 - if m <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u64;
    let m = m as u64;
    let d = d as u64;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe as i64 - 719_468
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuickLocale {
    ZhHans,
    ZhHant,
    En,
    Ja,
    Ko,
    Fr,
    De,
    Es,
    Ru,
}

impl QuickLocale {
    pub fn from_code(code: &str) -> Option<Self> {
        match code.trim().to_ascii_lowercase().as_str() {
            "zh" | "zh-cn" | "zh-hans" | "cn" => Some(Self::ZhHans),
            "zh-tw" | "zh-hk" | "zh-hant" | "tw" => Some(Self::ZhHant),
            "en" | "en-us" | "en-gb" => Some(Self::En),
            "ja" | "jp" => Some(Self::Ja),
            "ko" | "kr" => Some(Self::Ko),
            "fr" => Some(Self::Fr),
            "de" => Some(Self::De),
            "es" => Some(Self::Es),
            "ru" => Some(Self::Ru),
            _ => None,
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Self::ZhHans => "中文",
            Self::ZhHant => "繁體",
            Self::En => "EN",
            Self::Ja => "日本語",
            Self::Ko => "한국어",
            Self::Fr => "FR",
            Self::De => "DE",
            Self::Es => "ES",
            Self::Ru => "RU",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuickKind {
    Date,
    Tomorrow,
    Yesterday,
    Time,
    DateTime,
    Weekday,
    Year,
    Timestamp,
    Iso,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum QuickBadge {
    None,
    Unix,
    Iso,
    ZhHans,
    ZhHant,
    En,
    Ja,
    Ko,
    Fr,
    De,
    Es,
    Ru,
}

impl QuickBadge {
    pub fn from_locale(loc: QuickLocale) -> Self {
        match loc {
            QuickLocale::ZhHans => Self::ZhHans,
            QuickLocale::ZhHant => Self::ZhHant,
            QuickLocale::En => Self::En,
            QuickLocale::Ja => Self::Ja,
            QuickLocale::Ko => Self::Ko,
            QuickLocale::Fr => Self::Fr,
            QuickLocale::De => Self::De,
            QuickLocale::Es => Self::Es,
            QuickLocale::Ru => Self::Ru,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "",
            Self::Unix => "Unix",
            Self::Iso => "ISO",
            Self::ZhHans => "中文",
            Self::ZhHant => "繁體",
            Self::En => "EN",
            Self::Ja => "日本語",
            Self::Ko => "한국어",
            Self::Fr => "FR",
            Self::De => "DE",
            Self::Es => "ES",
            Self::Ru => "RU",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuickInputItem {
    pub text: String,
    pub badge: QuickBadge,
    /// When `true`, this came from a dedicated command/abbreviation (e.g. `datetime`, `rqsj`, `:date`, `timestamp`)
    /// and should appear at #1; when `false` (e.g. `date`, `time`, `riqi`), keep normal word at #1 and place right after it.
    pub top_priority: bool,
}

/// Format all standard candidates for a given `(locale, kind)` following that language's authentic conventions.
pub fn format_for_locale(dt: &LocalDateTime, locale: QuickLocale, kind: QuickKind) -> Vec<String> {
    match kind {
        QuickKind::Tomorrow => return format_for_locale(&dt.add_days(1), locale, QuickKind::Date),
        QuickKind::Yesterday => return format_for_locale(&dt.add_days(-1), locale, QuickKind::Date),
        QuickKind::Timestamp => {
            return vec![dt.unix_secs.to_string(), dt.iso_datetime()];
        }
        QuickKind::Iso => {
            return vec![dt.iso_datetime(), dt.iso_date()];
        }
        QuickKind::Year => {
            return match locale {
                QuickLocale::ZhHans | QuickLocale::ZhHant | QuickLocale::Ja => {
                    vec![format!("{}年", dt.year), dt.year.to_string()]
                }
                QuickLocale::Ko => vec![format!("{}년", dt.year), dt.year.to_string()],
                QuickLocale::Ru => vec![format!("{} г.", dt.year), dt.year.to_string()],
                _ => vec![dt.year.to_string()],
            };
        }
        _ => {}
    }

    match (locale, kind) {
        // --- Simplified Chinese ---
        (QuickLocale::ZhHans, QuickKind::Date) => vec![
            format!("{}年{}月{}日", dt.year, dt.month, dt.day),
            dt.iso_date(),
            format!("{:04}/{:02}/{:02}", dt.year, dt.month, dt.day),
            format_zh_hanzi_date(dt.year, dt.month, dt.day),
        ],
        (QuickLocale::ZhHans, QuickKind::Time) => vec![
            format!("{:02}:{:02}", dt.hour, dt.minute),
            format!("{:02}:{:02}:{:02}", dt.hour, dt.minute, dt.second),
            format!("{}点{:02}分", dt.hour, dt.minute),
        ],
        (QuickLocale::ZhHans, QuickKind::DateTime) => vec![
            format!("{}年{}月{}日 {:02}:{:02}", dt.year, dt.month, dt.day, dt.hour, dt.minute),
            format!("{} {:02}:{:02}:{:02}", dt.iso_date(), dt.hour, dt.minute, dt.second),
            dt.iso_datetime(),
        ],
        (QuickLocale::ZhHans, QuickKind::Weekday) => {
            let w = ZH_WEEKDAYS[dt.weekday as usize];
            let s = ZH_WEEKDAYS_SHORT[dt.weekday as usize];
            vec![
                w.to_string(),
                s.to_string(),
                format!("{}年{}月{}日 {}", dt.year, dt.month, dt.day, w),
            ]
        }

        // --- Traditional Chinese ---
        (QuickLocale::ZhHant, QuickKind::Date) => {
            let mut v = vec![
                format!("{}年{}月{}日", dt.year, dt.month, dt.day),
                format!("{:04}/{:02}/{:02}", dt.year, dt.month, dt.day),
                dt.iso_date(),
            ];
            if dt.year >= 1912 {
                v.push(format!("民國{}年{}月{}日", dt.year - 1911, dt.month, dt.day));
            }
            v
        }
        (QuickLocale::ZhHant, QuickKind::Time) => vec![
            format!("{:02}:{:02}", dt.hour, dt.minute),
            format!("{:02}:{:02}:{:02}", dt.hour, dt.minute, dt.second),
            format!("{}時{:02}分", dt.hour, dt.minute),
        ],
        (QuickLocale::ZhHant, QuickKind::DateTime) => vec![
            format!("{}年{}月{}日 {:02}:{:02}", dt.year, dt.month, dt.day, dt.hour, dt.minute),
            format!("{:04}/{:02}/{:02} {:02}:{:02}:{:02}", dt.year, dt.month, dt.day, dt.hour, dt.minute, dt.second),
        ],
        (QuickLocale::ZhHant, QuickKind::Weekday) => {
            let w = ZH_WEEKDAYS[dt.weekday as usize];
            let s = ZH_TW_WEEKDAYS_SHORT[dt.weekday as usize];
            vec![
                w.to_string(),
                s.to_string(),
                format!("{}年{}月{}日 {}", dt.year, dt.month, dt.day, w),
            ]
        }

        // --- English ---
        (QuickLocale::En, QuickKind::Date) => {
            let mon = EN_MONTHS[(dt.month - 1) as usize];
            let mon_s = EN_MONTHS_SHORT[(dt.month - 1) as usize];
            vec![
                format!("{} {}, {}", mon, dt.day, dt.year),
                dt.iso_date(),
                format!("{:02}/{:02}/{:04}", dt.month, dt.day, dt.year),
                format!("{} {}, {}", mon_s, dt.day, dt.year),
            ]
        }
        (QuickLocale::En, QuickKind::Time) => {
            let (h12, pm) = dt.hour12();
            let ampm = if pm { "PM" } else { "AM" };
            vec![
                format!("{}:{:02} {}", h12, dt.minute, ampm),
                format!("{:02}:{:02}", dt.hour, dt.minute),
                format!("{:02}:{:02}:{:02}", dt.hour, dt.minute, dt.second),
            ]
        }
        (QuickLocale::En, QuickKind::DateTime) => {
            let mon = EN_MONTHS[(dt.month - 1) as usize];
            let (h12, pm) = dt.hour12();
            let ampm = if pm { "PM" } else { "AM" };
            vec![
                format!("{} {}, {} {}:{:02} {}", mon, dt.day, dt.year, h12, dt.minute, ampm),
                format!("{} {:02}:{:02}:{:02}", dt.iso_date(), dt.hour, dt.minute, dt.second),
                dt.iso_datetime(),
            ]
        }
        (QuickLocale::En, QuickKind::Weekday) => {
            let w = EN_WEEKDAYS[dt.weekday as usize];
            let mon = EN_MONTHS[(dt.month - 1) as usize];
            vec![
                w.to_string(),
                format!("{}, {} {}, {}", w, mon, dt.day, dt.year),
            ]
        }

        // --- Japanese ---
        (QuickLocale::Ja, QuickKind::Date) => {
            let w_short = JA_WEEKDAYS_SHORT[dt.weekday as usize];
            let mut v = vec![
                format!("{}年{}月{}日", dt.year, dt.month, dt.day),
                format!("{}年{}月{}日({})", dt.year, dt.month, dt.day, w_short),
                format!("{:04}/{:02}/{:02}", dt.year, dt.month, dt.day),
            ];
            if let Some(era) = format_ja_era_date(dt.year, dt.month, dt.day) {
                v.insert(1, era);
            }
            v
        }
        (QuickLocale::Ja, QuickKind::Time) => vec![
            format!("{}時{:02}分", dt.hour, dt.minute),
            format!("{:02}:{:02}", dt.hour, dt.minute),
            format!("{:02}:{:02}:{:02}", dt.hour, dt.minute, dt.second),
        ],
        (QuickLocale::Ja, QuickKind::DateTime) => {
            let w_short = JA_WEEKDAYS_SHORT[dt.weekday as usize];
            vec![
                format!("{}年{}月{}日({}) {:02}:{:02}", dt.year, dt.month, dt.day, w_short, dt.hour, dt.minute),
                format!("{}年{}月{}日 {}時{:02}分", dt.year, dt.month, dt.day, dt.hour, dt.minute),
            ]
        }
        (QuickLocale::Ja, QuickKind::Weekday) => {
            let w = JA_WEEKDAYS[dt.weekday as usize];
            let s = JA_WEEKDAYS_SHORT[dt.weekday as usize];
            vec![
                w.to_string(),
                format!("({})", s),
                format!("{}年{}月{}日({})", dt.year, dt.month, dt.day, s),
            ]
        }

        // --- Korean ---
        (QuickLocale::Ko, QuickKind::Date) => vec![
            format!("{}년 {}월 {}일", dt.year, dt.month, dt.day),
            format!("{:04}. {:02}. {:02}.", dt.year, dt.month, dt.day),
            dt.iso_date(),
        ],
        (QuickLocale::Ko, QuickKind::Time) => {
            let (h12, pm) = dt.hour12();
            let ampm = if pm { "오후" } else { "오전" };
            vec![
                format!("{} {}:{:02}", ampm, h12, dt.minute),
                format!("{}시 {:02}분", dt.hour, dt.minute),
                format!("{:02}:{:02}", dt.hour, dt.minute),
            ]
        }
        (QuickLocale::Ko, QuickKind::DateTime) => {
            let (h12, pm) = dt.hour12();
            let ampm = if pm { "오후" } else { "오전" };
            vec![
                format!("{}년 {}월 {}일 {} {}:{:02}", dt.year, dt.month, dt.day, ampm, h12, dt.minute),
                format!("{:04}. {:02}. {:02}. {:02}:{:02}", dt.year, dt.month, dt.day, dt.hour, dt.minute),
            ]
        }
        (QuickLocale::Ko, QuickKind::Weekday) => {
            let w = KO_WEEKDAYS[dt.weekday as usize];
            let s = KO_WEEKDAYS_SHORT[dt.weekday as usize];
            vec![
                w.to_string(),
                format!("({})", s),
                format!("{}년 {}월 {}일 {}", dt.year, dt.month, dt.day, w),
            ]
        }

        // --- French ---
        (QuickLocale::Fr, QuickKind::Date) => {
            let mon = FR_MONTHS[(dt.month - 1) as usize];
            let day_str = if dt.day == 1 { "1er".to_string() } else { dt.day.to_string() };
            vec![
                format!("{} {} {}", day_str, mon, dt.year),
                format!("{:02}/{:02}/{:04}", dt.day, dt.month, dt.year),
                dt.iso_date(),
            ]
        }
        (QuickLocale::Fr, QuickKind::Time) => vec![
            format!("{:02} h {:02}", dt.hour, dt.minute),
            format!("{:02}:{:02}", dt.hour, dt.minute),
            format!("{:02}:{:02}:{:02}", dt.hour, dt.minute, dt.second),
        ],
        (QuickLocale::Fr, QuickKind::DateTime) => {
            let mon = FR_MONTHS[(dt.month - 1) as usize];
            let day_str = if dt.day == 1 { "1er".to_string() } else { dt.day.to_string() };
            vec![
                format!("{} {} {} à {:02} h {:02}", day_str, mon, dt.year, dt.hour, dt.minute),
                format!("{:02}/{:02}/{:04} {:02}:{:02}", dt.day, dt.month, dt.year, dt.hour, dt.minute),
            ]
        }
        (QuickLocale::Fr, QuickKind::Weekday) => {
            let w = FR_WEEKDAYS[dt.weekday as usize];
            let mon = FR_MONTHS[(dt.month - 1) as usize];
            let day_str = if dt.day == 1 { "1er".to_string() } else { dt.day.to_string() };
            vec![
                w.to_string(),
                format!("{} {} {} {}", w, day_str, mon, dt.year),
            ]
        }

        // --- German ---
        (QuickLocale::De, QuickKind::Date) => {
            let mon = DE_MONTHS[(dt.month - 1) as usize];
            vec![
                format!("{:02}.{:02}.{:04}", dt.day, dt.month, dt.year),
                format!("{}. {} {}", dt.day, mon, dt.year),
                dt.iso_date(),
            ]
        }
        (QuickLocale::De, QuickKind::Time) => vec![
            format!("{:02}:{:02} Uhr", dt.hour, dt.minute),
            format!("{:02}:{:02}", dt.hour, dt.minute),
            format!("{:02}:{:02}:{:02}", dt.hour, dt.minute, dt.second),
        ],
        (QuickLocale::De, QuickKind::DateTime) => {
            let mon = DE_MONTHS[(dt.month - 1) as usize];
            vec![
                format!("{:02}.{:02}.{:04}, {:02}:{:02} Uhr", dt.day, dt.month, dt.year, dt.hour, dt.minute),
                format!("{}. {} {}, {:02}:{:02}", dt.day, mon, dt.year, dt.hour, dt.minute),
            ]
        }
        (QuickLocale::De, QuickKind::Weekday) => {
            let w = DE_WEEKDAYS[dt.weekday as usize];
            let mon = DE_MONTHS[(dt.month - 1) as usize];
            vec![
                w.to_string(),
                format!("{}, {}. {} {}", w, dt.day, mon, dt.year),
            ]
        }

        // --- Spanish ---
        (QuickLocale::Es, QuickKind::Date) => {
            let mon = ES_MONTHS[(dt.month - 1) as usize];
            vec![
                format!("{} de {} de {}", dt.day, mon, dt.year),
                format!("{:02}/{:02}/{:04}", dt.day, dt.month, dt.year),
                dt.iso_date(),
            ]
        }
        (QuickLocale::Es, QuickKind::Time) => vec![
            format!("{:02}:{:02}", dt.hour, dt.minute),
            format!("{:02}:{:02}:{:02}", dt.hour, dt.minute, dt.second),
        ],
        (QuickLocale::Es, QuickKind::DateTime) => {
            let mon = ES_MONTHS[(dt.month - 1) as usize];
            vec![
                format!("{} de {} de {}, {:02}:{:02}", dt.day, mon, dt.year, dt.hour, dt.minute),
                format!("{:02}/{:02}/{:04} {:02}:{:02}", dt.day, dt.month, dt.year, dt.hour, dt.minute),
            ]
        }
        (QuickLocale::Es, QuickKind::Weekday) => {
            let w = ES_WEEKDAYS[dt.weekday as usize];
            let mon = ES_MONTHS[(dt.month - 1) as usize];
            vec![
                w.to_string(),
                format!("{}, {} de {} de {}", w, dt.day, mon, dt.year),
            ]
        }

        // --- Russian ---
        (QuickLocale::Ru, QuickKind::Date) => {
            let mon = RU_MONTHS_GEN[(dt.month - 1) as usize];
            vec![
                format!("{:02}.{:02}.{:04}", dt.day, dt.month, dt.year),
                format!("{} {} {} г.", dt.day, mon, dt.year),
                dt.iso_date(),
            ]
        }
        (QuickLocale::Ru, QuickKind::Time) => vec![
            format!("{:02}:{:02}", dt.hour, dt.minute),
            format!("{:02}:{:02}:{:02}", dt.hour, dt.minute, dt.second),
        ],
        (QuickLocale::Ru, QuickKind::DateTime) => {
            let mon = RU_MONTHS_GEN[(dt.month - 1) as usize];
            vec![
                format!("{:02}.{:02}.{:04}, {:02}:{:02}", dt.day, dt.month, dt.year, dt.hour, dt.minute),
                format!("{} {} {} г., {:02}:{:02}", dt.day, mon, dt.year, dt.hour, dt.minute),
            ]
        }
        (QuickLocale::Ru, QuickKind::Weekday) => {
            let w = RU_WEEKDAYS[dt.weekday as usize];
            let mon = RU_MONTHS_GEN[(dt.month - 1) as usize];
            vec![
                w.to_string(),
                format!("{}, {} {} {} г.", w, dt.day, mon, dt.year),
            ]
        }

        (_, QuickKind::Tomorrow | QuickKind::Yesterday | QuickKind::Timestamp | QuickKind::Iso | QuickKind::Year) => {
            unreachable!()
        }
    }
}

/// Resolve quick inputs in Chinese mode (supports full Pinyin, Jianpin, Shuangpin top-word matching,
/// plus optional target-language quick format when `target_lang` is a different language).
pub fn lookup_chinese_quick_inputs(
    joined_pinyin: &str,
    top_word: Option<&str>,
    target_lang: Option<&str>,
    now_secs: u64,
) -> Vec<QuickInputItem> {
    let dt = LocalDateTime::from_unix_secs(now_secs);
    lookup_chinese_quick_inputs_at(joined_pinyin, top_word, target_lang, &dt)
}

pub fn lookup_chinese_quick_inputs_at(
    joined_pinyin: &str,
    top_word: Option<&str>,
    target_lang: Option<&str>,
    dt: &LocalDateTime,
) -> Vec<QuickInputItem> {
    let key = joined_pinyin.trim().to_ascii_lowercase();

    // 1. Explicit locale-qualified Chinese shortcuts (e.g. `rqja`, `sjde`, `rqsjfr`, `xqko`, `rqen`, `rqtw`, `rqes`, `rqru`)
    for (prefix, kind) in [
        ("rqsj", QuickKind::DateTime),
        ("rq", QuickKind::Date),
        ("sj", QuickKind::Time),
        ("xq", QuickKind::Weekday),
    ] {
        if let Some(suffix) = key.strip_prefix(prefix) {
            if !suffix.is_empty() {
                if let Some(loc) = QuickLocale::from_code(suffix) {
                    let badge = QuickBadge::from_locale(loc);
                    return format_for_locale(dt, loc, kind)
                        .into_iter()
                        .map(|text| QuickInputItem {
                            text,
                            badge,
                            top_priority: true,
                        })
                        .collect();
                }
            }
        }
    }

    // 2. Standard Chinese shortcuts + Shuangpin top-word fallback
    let matched: Option<(QuickKind, bool)> = match key.as_str() {
        "rq" | "riqi" | "jintian" | "jt" | "date" => Some((QuickKind::Date, false)),
        "mingtian" | "mt" => Some((QuickKind::Tomorrow, false)),
        "zuotian" | "zt" => Some((QuickKind::Yesterday, false)),
        "sj" | "shijian" | "xianzai" | "time" => Some((QuickKind::Time, false)),
        "rqsj" | "riqishijian" | "datetime" => Some((QuickKind::DateTime, true)),
        "xq" | "xingqi" | "zhouji" | "week" => Some((QuickKind::Weekday, false)),
        "jinnian" => Some((QuickKind::Year, false)),
        "sjc" | "shijianchuo" | "timestamp" => Some((QuickKind::Timestamp, true)),
        _ => match top_word {
            Some("日期" | "今天") => Some((QuickKind::Date, false)),
            Some("明天") => Some((QuickKind::Tomorrow, false)),
            Some("昨天") => Some((QuickKind::Yesterday, false)),
            Some("时间" | "现在") => Some((QuickKind::Time, false)),
            Some("日期时间") => Some((QuickKind::DateTime, true)),
            Some("星期" | "周几" | "星期几") => Some((QuickKind::Weekday, false)),
            Some("时间戳") => Some((QuickKind::Timestamp, true)),
            _ => None,
        },
    };

    let Some((kind, top_priority)) = matched else {
        return Vec::new();
    };

    let mut out = Vec::new();
    let zh_items = format_for_locale(dt, QuickLocale::ZhHans, kind);
    for (i, text) in zh_items.into_iter().enumerate() {
        let badge = if kind == QuickKind::Timestamp && i == 0 {
            QuickBadge::Unix
        } else if text.contains('T') && text.contains(':') {
            QuickBadge::Iso
        } else {
            QuickBadge::None
        };
        out.push(QuickInputItem {
            text,
            badge,
            top_priority,
        });
    }

    // Also include the first distinct formatted value in the user's configured learning target language
    if let Some(tl) = target_lang.and_then(QuickLocale::from_code) {
        if tl != QuickLocale::ZhHans
            && !matches!(kind, QuickKind::Timestamp | QuickKind::Iso)
        {
            if let Some(target_text) = format_for_locale(dt, tl, kind)
                .into_iter()
                .find(|t| !out.iter().any(|item| item.text == *t))
            {
                out.push(QuickInputItem {
                    text: target_text,
                    badge: QuickBadge::from_locale(tl),
                    top_priority,
                });
            }
        }
    }

    out
}

/// Resolve quick inputs in English / Multilingual Latin mode.
/// Supports:
/// - English words (`date`, `today`, `tomorrow`, `yesterday`, `time`, `now`, `datetime`, `week`, `weekday`, `timestamp`, `iso`)
/// - Native words for Japanese, Korean, French, German, Spanish, Russian (`hiduke`, `jikan`, `nichiji`, `youbi`, `naljja`, `sigan`, `ilsi`, `yoil`, `datum`, `heute`, `uhrzeit`, `wochentag`, `fecha`, `hoy`, `hora`, `fechahora`, `heure`, `aujourdhui`, `dateheure`, `vremya`, `segodnya`, ...)
/// - Explicit colon commands with optional language code: `:date`, `:time`, `:datetime`, `:week`, `:timestamp`, `:iso`, `:date-ja`, `:date ja`, `:time-de`, `:datetime-fr`, `:week-ko`, `:date-ru`, `:date-es`, `:date-zh`, `:date-tw`!
pub fn lookup_latin_quick_inputs(
    raw_input: &str,
    target_lang: Option<&str>,
    now_secs: u64,
) -> Vec<QuickInputItem> {
    let dt = LocalDateTime::from_unix_secs(now_secs);
    lookup_latin_quick_inputs_at(raw_input, target_lang, &dt)
}

pub fn lookup_latin_quick_inputs_at(
    raw_input: &str,
    target_lang: Option<&str>,
    dt: &LocalDateTime,
) -> Vec<QuickInputItem> {
    let trimmed = raw_input.trim().to_ascii_lowercase();
    if trimmed.is_empty() {
        return Vec::new();
    }

    // 1. Explicit colon command (`:date`, `:date ja`, `:date-fr`, `:time_de`, `:datetime-ko`, `:timestamp`, `:iso`)
    if let Some(rest) = trimmed.strip_prefix(':') {
        let rest = rest.trim();
        let (cmd, lang_opt) = split_command_and_locale(rest);
        let kind = match cmd {
            "date" | "today" | "rq" => Some(QuickKind::Date),
            "tomorrow" | "tmr" => Some(QuickKind::Tomorrow),
            "yesterday" | "ytd" => Some(QuickKind::Yesterday),
            "time" | "now" | "sj" => Some(QuickKind::Time),
            "datetime" | "dt" | "rqsj" => Some(QuickKind::DateTime),
            "week" | "weekday" | "xq" => Some(QuickKind::Weekday),
            "year" => Some(QuickKind::Year),
            "timestamp" | "ts" | "unix" => Some(QuickKind::Timestamp),
            "iso" => Some(QuickKind::Iso),
            _ => None,
        };
        if let Some(kind) = kind {
            let locale = lang_opt.unwrap_or(QuickLocale::En);
            let mut out = Vec::new();
            for (i, text) in format_for_locale(dt, locale, kind).into_iter().enumerate() {
                let badge = if kind == QuickKind::Timestamp && i == 0 {
                    QuickBadge::Unix
                } else if kind == QuickKind::Iso || (text.contains('T') && text.contains(':')) {
                    QuickBadge::Iso
                } else if lang_opt.is_some() {
                    QuickBadge::from_locale(locale)
                } else {
                    QuickBadge::None
                };
                out.push(QuickInputItem {
                    text,
                    badge,
                    top_priority: true,
                });
            }
            if lang_opt.is_none() && !matches!(kind, QuickKind::Timestamp | QuickKind::Iso) {
                if let Some(tl) = target_lang.and_then(QuickLocale::from_code) {
                    if tl != locale {
                        if let Some(t) = format_for_locale(dt, tl, kind)
                            .into_iter()
                            .find(|t| !out.iter().any(|x| x.text == *t))
                        {
                            out.push(QuickInputItem {
                                text: t,
                                badge: QuickBadge::from_locale(tl),
                                top_priority: true,
                            });
                        }
                    }
                }
            }
            return out;
        }
        return Vec::new();
    }

    // 2. Direct multilingual trigger words (English, Japanese, Korean, French, German, Spanish, Russian, Chinese Pinyin)
    let matched: Option<(QuickLocale, QuickKind, bool)> = match trimmed.as_str() {
        // English
        "date" | "today" => Some((QuickLocale::En, QuickKind::Date, false)),
        "tomorrow" => Some((QuickLocale::En, QuickKind::Tomorrow, false)),
        "yesterday" => Some((QuickLocale::En, QuickKind::Yesterday, false)),
        "time" | "now" => Some((QuickLocale::En, QuickKind::Time, false)),
        "datetime" => Some((QuickLocale::En, QuickKind::DateTime, true)),
        "week" | "weekday" => Some((QuickLocale::En, QuickKind::Weekday, false)),
        "year" => Some((QuickLocale::En, QuickKind::Year, false)),
        "timestamp" | "unixtime" => Some((QuickLocale::En, QuickKind::Timestamp, true)),
        "isodate" | "isotime" => Some((QuickLocale::En, QuickKind::Iso, true)),

        // Japanese (Romaji)
        "hiduke" | "kyou" => Some((QuickLocale::Ja, QuickKind::Date, true)),
        "ashita" => Some((QuickLocale::Ja, QuickKind::Tomorrow, true)),
        "kinou" => Some((QuickLocale::Ja, QuickKind::Yesterday, true)),
        "jikan" | "jikoku" => Some((QuickLocale::Ja, QuickKind::Time, true)),
        "nichiji" => Some((QuickLocale::Ja, QuickKind::DateTime, true)),
        "youbi" => Some((QuickLocale::Ja, QuickKind::Weekday, true)),

        // Korean (Romanized)
        "naljja" | "oneul" => Some((QuickLocale::Ko, QuickKind::Date, true)),
        "naeil" => Some((QuickLocale::Ko, QuickKind::Tomorrow, true)),
        "eoje" => Some((QuickLocale::Ko, QuickKind::Yesterday, true)),
        "sigan" => Some((QuickLocale::Ko, QuickKind::Time, true)),
        "ilsi" => Some((QuickLocale::Ko, QuickKind::DateTime, true)),
        "yoil" => Some((QuickLocale::Ko, QuickKind::Weekday, true)),

        // French
        "aujourdhui" => Some((QuickLocale::Fr, QuickKind::Date, true)),
        "demain" => Some((QuickLocale::Fr, QuickKind::Tomorrow, false)),
        "hier" => Some((QuickLocale::Fr, QuickKind::Yesterday, false)),
        "heure" => Some((QuickLocale::Fr, QuickKind::Time, false)),
        "dateheure" => Some((QuickLocale::Fr, QuickKind::DateTime, true)),

        // German
        "datum" | "heute" => Some((QuickLocale::De, QuickKind::Date, false)),
        "morgen" => Some((QuickLocale::De, QuickKind::Tomorrow, false)),
        "gestern" => Some((QuickLocale::De, QuickKind::Yesterday, false)),
        "uhrzeit" => Some((QuickLocale::De, QuickKind::Time, true)),
        "datumzeit" => Some((QuickLocale::De, QuickKind::DateTime, true)),
        "wochentag" => Some((QuickLocale::De, QuickKind::Weekday, true)),

        // Spanish
        "fecha" | "hoy" => Some((QuickLocale::Es, QuickKind::Date, false)),
        "manana" => Some((QuickLocale::Es, QuickKind::Tomorrow, false)),
        "ayer" => Some((QuickLocale::Es, QuickKind::Yesterday, false)),
        "hora" => Some((QuickLocale::Es, QuickKind::Time, false)),
        "fechahora" => Some((QuickLocale::Es, QuickKind::DateTime, true)),

        // Russian (Latin transliteration)
        "segodnya" => Some((QuickLocale::Ru, QuickKind::Date, true)),
        "zavtra" => Some((QuickLocale::Ru, QuickKind::Tomorrow, true)),
        "vchera" => Some((QuickLocale::Ru, QuickKind::Yesterday, true)),
        "vremya" => Some((QuickLocale::Ru, QuickKind::Time, true)),
        "datavremya" => Some((QuickLocale::Ru, QuickKind::DateTime, true)),
        "dennedeli" => Some((QuickLocale::Ru, QuickKind::Weekday, true)),

        _ => None,
    };

    let Some((locale, kind, top_priority)) = matched else {
        return Vec::new();
    };

    let mut out = Vec::new();
    let show_locale_badge = locale != QuickLocale::En;
    for (i, text) in format_for_locale(dt, locale, kind).into_iter().enumerate() {
        let badge = if kind == QuickKind::Timestamp && i == 0 {
            QuickBadge::Unix
        } else if kind == QuickKind::Iso || (text.contains('T') && text.contains(':')) {
            QuickBadge::Iso
        } else if show_locale_badge {
            QuickBadge::from_locale(locale)
        } else {
            QuickBadge::None
        };
        out.push(QuickInputItem {
            text,
            badge,
            top_priority,
        });
    }

    // For English triggers, also include the user's configured learning target language format!
    if locale == QuickLocale::En && !matches!(kind, QuickKind::Timestamp | QuickKind::Iso) {
        if let Some(tl) = target_lang.and_then(QuickLocale::from_code) {
            if tl != QuickLocale::En {
                if let Some(target_text) = format_for_locale(dt, tl, kind)
                    .into_iter()
                    .find(|t| !out.iter().any(|item| item.text == *t))
                {
                    out.push(QuickInputItem {
                        text: target_text,
                        badge: QuickBadge::from_locale(tl),
                        top_priority,
                    });
                }
            }
        }
    }

    out
}

fn split_command_and_locale(rest: &str) -> (&str, Option<QuickLocale>) {
    for sep in ['-', '_', ' ', '.'] {
        if let Some((cmd, lang)) = rest.split_once(sep) {
            if let Some(loc) = QuickLocale::from_code(lang) {
                return (cmd.trim(), Some(loc));
            }
        }
    }
    for prefix in ["datetime", "weekday", "date", "time", "week"] {
        if let Some(suffix) = rest.strip_prefix(prefix) {
            if !suffix.is_empty() {
                if let Some(loc) = QuickLocale::from_code(suffix) {
                    return (prefix, Some(loc));
                }
            }
        }
    }
    (rest, None)
}

fn format_ja_era_date(year: i32, month: u32, day: u32) -> Option<String> {
    // Reiwa started 2019-05-01
    if (year, month, day) >= (2019, 5, 1) {
        let reiwa_year = year - 2018;
        let y_str = if reiwa_year == 1 {
            "元".to_string()
        } else {
            reiwa_year.to_string()
        };
        return Some(format!("令和{}年{}月{}日", y_str, month, day));
    }
    None
}

fn format_zh_hanzi_date(year: i32, month: u32, day: u32) -> String {
    const DIGITS: [char; 10] = ['〇', '一', '二', '三', '四', '五', '六', '七', '八', '九'];
    let y_str: String = year
        .to_string()
        .chars()
        .map(|c| {
            c.to_digit(10)
                .map(|d| DIGITS[d as usize])
                .unwrap_or(c)
        })
        .collect();
    format!("{}年{}月{}日", y_str, to_zh_num(month), to_zh_num(day))
}

fn to_zh_num(n: u32) -> String {
    const DIGITS: [&str; 10] = ["〇", "一", "二", "三", "四", "五", "六", "七", "八", "九"];
    match n {
        0..=9 => DIGITS[n as usize].to_string(),
        10 => "十".to_string(),
        11..=19 => format!("十{}", DIGITS[(n - 10) as usize]),
        20 => "二十".to_string(),
        21..=29 => format!("二十{}", DIGITS[(n - 20) as usize]),
        30 => "三十".to_string(),
        31 => "三十一".to_string(),
        _ => n.to_string(),
    }
}

const ZH_WEEKDAYS: [&str; 7] = [
    "星期日", "星期一", "星期二", "星期三", "星期四", "星期五", "星期六",
];
const ZH_WEEKDAYS_SHORT: [&str; 7] = ["周日", "周一", "周二", "周三", "周四", "周五", "周六"];
const ZH_TW_WEEKDAYS_SHORT: [&str; 7] = ["週日", "週一", "週二", "週三", "週四", "週五", "週六"];

const EN_MONTHS: [&str; 12] = [
    "January", "February", "March", "April", "May", "June",
    "July", "August", "September", "October", "November", "December",
];
const EN_MONTHS_SHORT: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun",
    "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];
const EN_WEEKDAYS: [&str; 7] = [
    "Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday",
];

const JA_WEEKDAYS: [&str; 7] = [
    "日曜日", "月曜日", "火曜日", "水曜日", "木曜日", "金曜日", "土曜日",
];
const JA_WEEKDAYS_SHORT: [&str; 7] = ["日", "月", "火", "水", "木", "金", "土"];

const KO_WEEKDAYS: [&str; 7] = [
    "일요일", "월요일", "화요일", "수요일", "목요일", "금요일", "토요일",
];
const KO_WEEKDAYS_SHORT: [&str; 7] = ["일", "월", "화", "수", "목", "금", "토"];

const FR_MONTHS: [&str; 12] = [
    "janvier", "février", "mars", "avril", "mai", "juin",
    "juillet", "août", "septembre", "octobre", "novembre", "décembre",
];
const FR_WEEKDAYS: [&str; 7] = [
    "dimanche", "lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi",
];

const DE_MONTHS: [&str; 12] = [
    "Januar", "Februar", "März", "April", "Mai", "Juni",
    "Juli", "August", "September", "Oktober", "November", "Dezember",
];
const DE_WEEKDAYS: [&str; 7] = [
    "Sonntag", "Montag", "Dienstag", "Mittwoch", "Donnerstag", "Freitag", "Samstag",
];

const ES_MONTHS: [&str; 12] = [
    "enero", "febrero", "marzo", "abril", "mayo", "junio",
    "julio", "agosto", "septiembre", "octubre", "noviembre", "diciembre",
];
const ES_WEEKDAYS: [&str; 7] = [
    "domingo", "lunes", "martes", "miércoles", "jueves", "viernes", "sábado",
];

const RU_MONTHS_GEN: [&str; 12] = [
    "января", "февраля", "марта", "апреля", "мая", "июня",
    "июля", "августа", "сентября", "октября", "ноября", "декабря",
];
const RU_WEEKDAYS: [&str; 7] = [
    "воскресенье", "понедельник", "вторник", "среда", "четверг", "пятница", "суббота",
];

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_dt() -> LocalDateTime {
        LocalDateTime {
            year: 2026,
            month: 12,
            day: 21,
            weekday: 1, // Monday
            hour: 14,
            minute: 5,
            second: 9,
            utc_offset_secs: 8 * 3600,
            unix_secs: 1_797_833_109,
        }
    }

    #[test]
    fn formats_dates_and_times_for_all_common_languages() {
        let dt = sample_dt();

        let zh = format_for_locale(&dt, QuickLocale::ZhHans, QuickKind::Date);
        assert_eq!(zh[0], "2026年12月21日");
        assert_eq!(zh[1], "2026-12-21");
        assert_eq!(zh[3], "二〇二六年十二月二十一日");

        let tw = format_for_locale(&dt, QuickLocale::ZhHant, QuickKind::Date);
        assert!(tw.contains(&"民國115年12月21日".to_string()));

        let en = format_for_locale(&dt, QuickLocale::En, QuickKind::Date);
        assert_eq!(en[0], "December 21, 2026");
        assert_eq!(en[2], "12/21/2026");
        let en_t = format_for_locale(&dt, QuickLocale::En, QuickKind::Time);
        assert_eq!(en_t[0], "2:05 PM");

        let ja = format_for_locale(&dt, QuickLocale::Ja, QuickKind::Date);
        assert_eq!(ja[0], "2026年12月21日");
        assert_eq!(ja[1], "令和8年12月21日");
        assert_eq!(ja[2], "2026年12月21日(月)");

        let ko = format_for_locale(&dt, QuickLocale::Ko, QuickKind::Date);
        assert_eq!(ko[0], "2026년 12월 21일");
        let ko_t = format_for_locale(&dt, QuickLocale::Ko, QuickKind::Time);
        assert_eq!(ko_t[0], "오후 2:05");

        let fr = format_for_locale(&dt, QuickLocale::Fr, QuickKind::Date);
        assert_eq!(fr[0], "21 décembre 2026");
        let fr_t = format_for_locale(&dt, QuickLocale::Fr, QuickKind::Time);
        assert_eq!(fr_t[0], "14 h 05");

        let de = format_for_locale(&dt, QuickLocale::De, QuickKind::Date);
        assert_eq!(de[0], "21.12.2026");
        assert_eq!(de[1], "21. Dezember 2026");
        let de_t = format_for_locale(&dt, QuickLocale::De, QuickKind::Time);
        assert_eq!(de_t[0], "14:05 Uhr");

        let es = format_for_locale(&dt, QuickLocale::Es, QuickKind::Date);
        assert_eq!(es[0], "21 de diciembre de 2026");

        let ru = format_for_locale(&dt, QuickLocale::Ru, QuickKind::Date);
        assert_eq!(ru[0], "21.12.2026");
        assert_eq!(ru[1], "21 декабря 2026 г.");
    }

    #[test]
    fn resolves_chinese_english_and_multilingual_triggers() {
        let dt = sample_dt();

        // Chinese rq / riqi / rqsj + target lang ja
        let zh_rq = lookup_chinese_quick_inputs_at("rq", Some("日期"), Some("ja"), &dt);
        assert_eq!(zh_rq[0].text, "2026年12月21日");
        assert!(!zh_rq[0].top_priority);
        let zh_rqsj = lookup_chinese_quick_inputs_at("rqsj", None, Some("en"), &dt);
        assert_eq!(zh_rqsj[0].text, "2026年12月21日 14:05");
        assert!(zh_rqsj[0].top_priority);
        assert!(zh_rqsj.iter().any(|x| x.badge == QuickBadge::En));

        // Locale-qualified Chinese quick inputs
        let zh_rqja = lookup_chinese_quick_inputs_at("rqja", None, None, &dt);
        assert_eq!(zh_rqja[1].text, "令和8年12月21日");
        assert_eq!(zh_rqja[0].badge, QuickBadge::Ja);
        let zh_sjde = lookup_chinese_quick_inputs_at("sjde", None, None, &dt);
        assert_eq!(zh_sjde[0].text, "14:05 Uhr");

        // English date / datetime + target lang de
        let en_date = lookup_latin_quick_inputs_at("date", Some("de"), &dt);
        assert_eq!(en_date[0].text, "December 21, 2026");
        assert!(en_date.iter().any(|x| x.text == "21.12.2026" && x.badge == QuickBadge::De));

        // Native triggers in other languages
        assert_eq!(lookup_latin_quick_inputs_at("hiduke", None, &dt)[1].text, "令和8年12月21日");
        assert_eq!(lookup_latin_quick_inputs_at("naljja", None, &dt)[0].text, "2026년 12월 21일");
        assert_eq!(lookup_latin_quick_inputs_at("datum", None, &dt)[0].text, "21.12.2026");
        assert_eq!(lookup_latin_quick_inputs_at("fecha", None, &dt)[0].text, "21 de diciembre de 2026");
        assert_eq!(lookup_latin_quick_inputs_at("heure", None, &dt)[0].text, "14 h 05");
        assert_eq!(lookup_latin_quick_inputs_at("segodnya", None, &dt)[1].text, "21 декабря 2026 г.");

        // Explicit colon locale commands
        let cmd_fr = lookup_latin_quick_inputs_at(":datetime-fr", None, &dt);
        assert_eq!(cmd_fr[0].text, "21 décembre 2026 à 14 h 05");
        assert!(cmd_fr[0].top_priority);

        let cmd_ko = lookup_latin_quick_inputs_at(":date ko", None, &dt);
        assert_eq!(cmd_ko[0].text, "2026년 12월 21일");
    }
}
