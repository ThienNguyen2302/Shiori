//! Human-readable rendering of indexed file metadata.

use std::io;

pub fn format_size(bytes: u64) -> String {
    const KIB: f64 = 1024.0;
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let (value, unit) = if bytes < 1024 * 1024 {
        (bytes as f64 / KIB, "KB")
    } else if bytes < 1024 * 1024 * 1024 {
        (bytes as f64 / KIB.powi(2), "MB")
    } else {
        (bytes as f64 / KIB.powi(3), "GB")
    };
    format!("{value:.1} {unit}")
}

/// Formats Unix seconds as local `YYYY-MM-DD HH:MM`. Returns an error rather than a fabricated
/// date when the timestamp cannot be represented or converted.
#[cfg(windows)]
pub fn format_modified(unix_seconds: i64) -> io::Result<String> {
    use windows_sys::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows_sys::Win32::System::Time::{
        FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime,
    };

    const UNIX_EPOCH_AS_FILETIME_SECONDS: i64 = 11_644_473_600;
    const FILETIME_TICKS_PER_SECOND: i64 = 10_000_000;

    let ticks = unix_seconds
        .checked_add(UNIX_EPOCH_AS_FILETIME_SECONDS)
        .and_then(|seconds| seconds.checked_mul(FILETIME_TICKS_PER_SECOND))
        .filter(|ticks| *ticks >= 0)
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("timestamp {unix_seconds} is outside the representable range"),
            )
        })?;
    let ticks = ticks as u64;
    let file_time = FILETIME {
        dwLowDateTime: ticks as u32,
        dwHighDateTime: (ticks >> 32) as u32,
    };
    let empty = SYSTEMTIME {
        wYear: 0,
        wMonth: 0,
        wDayOfWeek: 0,
        wDay: 0,
        wHour: 0,
        wMinute: 0,
        wSecond: 0,
        wMilliseconds: 0,
    };
    let mut utc = empty;
    let mut local = empty;
    // SAFETY: both pointers reference valid, properly aligned stack values for the call.
    if unsafe { FileTimeToSystemTime(&file_time, &mut utc) } == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: a null time-zone pointer selects the active zone; the other pointers are valid.
    if unsafe { SystemTimeToTzSpecificLocalTime(std::ptr::null(), &utc, &mut local) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(format!(
        "{:04}-{:02}-{:02} {:02}:{:02}",
        local.wYear, local.wMonth, local.wDay, local.wHour, local.wMinute
    ))
}

#[cfg(not(windows))]
pub fn format_modified(_unix_seconds: i64) -> io::Result<String> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "local time formatting is only implemented on Windows",
    ))
}

#[cfg(test)]
mod tests {
    use super::{format_modified, format_size};

    #[test]
    fn sizes_use_readable_binary_units() {
        assert_eq!(format_size(0), "0 B");
        assert_eq!(format_size(1023), "1023 B");
        assert_eq!(format_size(1024), "1.0 KB");
        assert_eq!(format_size(1536), "1.5 KB");
        assert_eq!(format_size(1024 * 1024), "1.0 MB");
        assert_eq!(format_size(1024 * 1024 * 1024), "1.0 GB");
        assert_eq!(format_size(5 * 1024 * 1024 * 1024), "5.0 GB");
    }

    #[cfg(windows)]
    #[test]
    fn valid_timestamp_formats_as_local_date_and_time() {
        // 2024-07-01 12:00:00 UTC: far from a year boundary in every time zone.
        let text = format_modified(1_719_835_200).unwrap();
        assert!(text.starts_with("2024-07-0"), "unexpected date: {text}");
        let bytes = text.as_bytes();
        assert_eq!(text.len(), 16);
        assert_eq!(bytes[4], b'-');
        assert_eq!(bytes[7], b'-');
        assert_eq!(bytes[10], b' ');
        assert_eq!(bytes[13], b':');
    }

    #[cfg(windows)]
    #[test]
    fn unrepresentable_timestamps_return_errors() {
        assert!(format_modified(i64::MAX).is_err());
        assert!(format_modified(i64::MIN).is_err());
        assert!(format_modified(-11_644_473_601).is_err());
    }

    #[cfg(not(windows))]
    #[test]
    fn non_windows_modified_time_is_explicitly_unsupported() {
        let error = format_modified(0).unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::Unsupported);
    }
}
