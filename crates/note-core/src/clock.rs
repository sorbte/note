use chrono::{DateTime, NaiveDate, Utc};

/// Injectable time source. Tests use `FixedClock`; production uses `SystemClock`.
pub trait Clock: Send + Sync {
    fn now_utc(&self) -> DateTime<Utc>;
}

#[derive(Debug, Default, Clone, Copy)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now_utc(&self) -> DateTime<Utc> {
        Utc::now()
    }
}

/// A clock frozen at one instant, useful for date-boundary tests.
#[derive(Debug, Clone)]
pub struct FixedClock {
    instant: DateTime<Utc>,
}

impl FixedClock {
    pub fn new(instant: DateTime<Utc>) -> Self {
        Self { instant }
    }

    pub fn from_rfc3339(value: &str) -> Result<Self, chrono::ParseError> {
        Ok(Self::new(
            DateTime::parse_from_rfc3339(value)?.with_timezone(&Utc),
        ))
    }
}

impl Clock for FixedClock {
    fn now_utc(&self) -> DateTime<Utc> {
        self.instant
    }
}

/// Serialized system timestamps use RFC 3339 UTC with whole seconds.
pub fn format_utc(instant: DateTime<Utc>) -> String {
    instant.to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

pub fn parse_utc(value: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(value)
        .ok()
        .map(|dt| dt.with_timezone(&Utc))
}

/// Calendar date in an explicit IANA time zone. This is the only place that
/// decides "today" for freshness semantics.
pub fn today_in_timezone(clock: &dyn Clock, timezone: &str) -> crate::Result<NaiveDate> {
    let tz = jiff::tz::TimeZone::get(timezone).map_err(|_| {
        crate::CoreError::invalid_input(format!("unknown IANA timezone: {timezone}"))
    })?;
    let now = clock.now_utc();
    let ts = jiff::Timestamp::new(now.timestamp(), now.timestamp_subsec_nanos() as i32)
        .map_err(|_| crate::CoreError::internal("current time is outside supported range"))?;
    let zoned = ts.to_zoned_datetime(tz);
    let text = zoned.date().to_string();
    NaiveDate::parse_from_str(&text, "%Y-%m-%d")
        .map_err(|_| crate::CoreError::internal("failed to convert local date"))
}

pub fn system_timezone() -> String {
    jiff::tz::TimeZone::system()
        .iana_name()
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| "UTC".to_string())
}
