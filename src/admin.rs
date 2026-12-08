//! Windows Administrator detection and UAC relaunch.

use std::io;

const ERROR_CANCELLED: i32 = 1223;
const SCAN_HANDOFF_TOKEN_HEX_LENGTH: usize = 64;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ScanHandoffArgs {
    pub token: String,
    pub requester_sid: String,
}

/// True when the error reports that the user declined the UAC prompt.
pub fn is_uac_cancelled(error: &io::Error) -> bool {
    error.raw_os_error() == Some(ERROR_CANCELLED)
}

pub fn parse_scan_handoff_args(
    args: impl IntoIterator<Item = std::ffi::OsString>,
) -> Result<Option<ScanHandoffArgs>, String> {
    let args = args
        .into_iter()
        .map(|arg| {
            arg.into_string()
                .map_err(|_| "internal scan handoff arguments must be valid UTF-8".to_owned())
        })
        .collect::<Result<Vec<_>, _>>()?;
    if args.is_empty() {
        return Ok(None);
    }
    if args.len() != 4
        || args[0] != "--shiori-scan-handoff"
        || args[2] != "--shiori-requester-sid"
        || !valid_handoff_token(&args[1])
        || !valid_sid_argument(&args[3])
    {
        return Err("Shiori received malformed internal scan handoff arguments.".to_owned());
    }
    Ok(Some(ScanHandoffArgs {
        token: args[1].clone(),
        requester_sid: args[3].clone(),
    }))
}

fn valid_handoff_token(token: &str) -> bool {
    token.len() == SCAN_HANDOFF_TOKEN_HEX_LENGTH
        && token
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn valid_sid_argument(sid: &str) -> bool {
    let mut parts = sid.split('-');
    let valid_header = parts.next() == Some("S") && parts.next() == Some("1");
    let authority = parts
        .next()
        .and_then(|part| canonical_decimal(part, 0x0000_ffff_ffff_ffff));
    let sub_authorities: Vec<_> = parts.collect();
    valid_header
        && authority.is_some()
        && (1..=15).contains(&sub_authorities.len())
        && sub_authorities
            .iter()
            .all(|part| canonical_decimal(part, u32::MAX as u64).is_some())
}

fn canonical_decimal(value: &str, maximum: u64) -> Option<u64> {
    if value.is_empty()
        || (value.len() > 1 && value.starts_with('0'))
        || !value.bytes().all(|byte| byte.is_ascii_digit())
    {
        return None;
    }
    value
        .parse::<u64>()
        .ok()
        .filter(|number| *number <= maximum)
}

/// Reports whether the current process token is elevated.
#[cfg(windows)]
pub fn is_elevated() -> io::Result<bool> {
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::Security::{
        GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY,
    };
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    let mut token: HANDLE = std::ptr::null_mut();
    // SAFETY: the pseudo handle from GetCurrentProcess needs no closing, and `token` is a valid
    // out pointer.
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) } == 0 {
        return Err(io::Error::last_os_error());
    }

    let mut elevation = TOKEN_ELEVATION { TokenIsElevated: 0 };
    let mut returned = 0u32;
    // SAFETY: `token` is open with TOKEN_QUERY and the buffer is a TOKEN_ELEVATION of the
    // stated size.
    let succeeded = unsafe {
        GetTokenInformation(
            token,
            TokenElevation,
            (&mut elevation as *mut TOKEN_ELEVATION).cast(),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut returned,
        )
    } != 0;
    let query_error = (!succeeded).then(io::Error::last_os_error);
    // SAFETY: `token` was opened above and is closed exactly once.
    unsafe {
        CloseHandle(token);
    }

    match query_error {
        Some(error) => Err(error),
        None => Ok(elevation.TokenIsElevated != 0),
    }
}

#[cfg(not(windows))]
pub fn is_elevated() -> io::Result<bool> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "administrator detection is only available on Windows",
    ))
}

#[cfg(windows)]
struct OwnedToken(windows_sys::Win32::Foundation::HANDLE);

#[cfg(windows)]
impl Drop for OwnedToken {
    fn drop(&mut self) {
        unsafe {
            windows_sys::Win32::Foundation::CloseHandle(self.0);
        }
    }
}

#[cfg(windows)]
struct LocalSidString(*mut u16);

#[cfg(windows)]
impl Drop for LocalSidString {
    fn drop(&mut self) {
        unsafe {
            windows_sys::Win32::Foundation::LocalFree(self.0.cast());
        }
    }
}

#[cfg(windows)]
pub fn current_user_sid() -> io::Result<String> {
    use windows_sys::Win32::Security::Authorization::ConvertSidToStringSidW;
    use windows_sys::Win32::Security::{GetTokenInformation, TokenUser, TOKEN_QUERY, TOKEN_USER};
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    let mut token = std::ptr::null_mut();
    // SAFETY: the process pseudo-handle is valid and `token` is an output pointer.
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let token = OwnedToken(token);
    let mut required = 0u32;
    // SAFETY: the null buffer requests the required size; `required` is a valid output pointer.
    unsafe {
        GetTokenInformation(token.0, TokenUser, std::ptr::null_mut(), 0, &mut required);
    }
    if required == 0 {
        return Err(io::Error::last_os_error());
    }
    let word_count =
        (required as usize + std::mem::size_of::<usize>() - 1) / std::mem::size_of::<usize>();
    let mut buffer = vec![0usize; word_count];
    let mut returned = 0u32;
    // SAFETY: the aligned buffer has `required` bytes and both out-pointers are valid.
    if unsafe {
        GetTokenInformation(
            token.0,
            TokenUser,
            buffer.as_mut_ptr().cast(),
            required,
            &mut returned,
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    if returned < std::mem::size_of::<TOKEN_USER>() as u32 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Windows returned a truncated token user.",
        ));
    }
    // SAFETY: `GetTokenInformation` filled an aligned buffer with a complete TOKEN_USER.
    let sid = unsafe { (*buffer.as_ptr().cast::<TOKEN_USER>()).User.Sid };
    if sid.is_null() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Windows returned a null user SID.",
        ));
    }
    let mut sid_string = std::ptr::null_mut();
    // SAFETY: `sid` points into the live token-information buffer and `sid_string` is an output.
    if unsafe { ConvertSidToStringSidW(sid, &mut sid_string) } == 0 {
        return Err(io::Error::last_os_error());
    }
    if sid_string.is_null() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Windows returned a null string for the user SID.",
        ));
    }
    let sid_string = LocalSidString(sid_string);
    let mut length = 0usize;
    // SAFETY: `ConvertSidToStringSidW` returns a NUL-terminated string owned by `LocalSidString`.
    unsafe {
        while *sid_string.0.add(length) != 0 {
            length += 1;
        }
        String::from_utf16(std::slice::from_raw_parts(sid_string.0, length))
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
    }
}

#[cfg(not(windows))]
pub fn current_user_sid() -> io::Result<String> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "Windows user SID lookup is only available on Windows",
    ))
}

#[cfg(windows)]
pub fn new_scan_handoff_token() -> io::Result<String> {
    use windows_sys::Win32::Security::Cryptography::{
        BCryptGenRandom, BCRYPT_USE_SYSTEM_PREFERRED_RNG,
    };

    let mut random = [0u8; 32];
    // SAFETY: `random` is a writable 256-bit output buffer and the system RNG needs no handle.
    let status = unsafe {
        BCryptGenRandom(
            std::ptr::null_mut(),
            random.as_mut_ptr(),
            random.len() as u32,
            BCRYPT_USE_SYSTEM_PREFERRED_RNG,
        )
    };
    if status < 0 {
        return Err(io::Error::other(format!(
            "BCryptGenRandom failed with NTSTATUS 0x{:08X}",
            status as u32
        )));
    }
    let mut token = String::with_capacity(SCAN_HANDOFF_TOKEN_HEX_LENGTH);
    const HEX: &[u8; 16] = b"0123456789abcdef";
    for byte in random {
        token.push(HEX[(byte >> 4) as usize] as char);
        token.push(HEX[(byte & 0x0f) as usize] as char);
    }
    Ok(token)
}

#[cfg(not(windows))]
pub fn new_scan_handoff_token() -> io::Result<String> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "scan handoff tokens are only generated on Windows",
    ))
}

/// Starts a new elevated instance of the current executable through UAC. Returns `Ok` only
/// when Windows reports the elevated process was started; the caller should then exit.
#[cfg(windows)]
pub fn relaunch_as_admin(token: &str, requester_sid: &str) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    if !valid_handoff_token(token) || !valid_sid_argument(requester_sid) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "scan handoff arguments are malformed",
        ));
    }
    let executable = std::env::current_exe()?;
    let file: Vec<u16> = executable
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let verb: Vec<u16> = "runas".encode_utf16().chain(std::iter::once(0)).collect();
    let parameters =
        format!("--shiori-scan-handoff \"{token}\" --shiori-requester-sid \"{requester_sid}\"");
    let parameters: Vec<u16> = parameters
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();

    // SAFETY: both strings are NUL-terminated and outlive the call; null pointers mean no
    // owner window and the default working directory.
    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            file.as_ptr(),
            parameters.as_ptr(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    let code = result as isize;
    if code > 32 {
        return Ok(());
    }

    // A declined UAC prompt returns SE_ERR_ACCESSDENIED and sets ERROR_CANCELLED as the last
    // error, so the last error is checked first to keep cancellation distinguishable.
    let last_error = io::Error::last_os_error();
    if is_uac_cancelled(&last_error) {
        return Err(last_error);
    }
    Err(match code {
        0 => io::Error::new(
            io::ErrorKind::OutOfMemory,
            "the system is out of memory or resources",
        ),
        2 | 3 | 5 | 8 | 11 => io::Error::from_raw_os_error(code as i32),
        other => io::Error::other(format!("ShellExecute failed with code {other}")),
    })
}

#[cfg(not(windows))]
pub fn relaunch_as_admin(_token: &str, _requester_sid: &str) -> io::Result<()> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "relaunching as administrator is only available on Windows",
    ))
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;

    use super::*;

    #[test]
    fn uac_cancellation_is_identified_by_its_error_code() {
        assert!(is_uac_cancelled(&io::Error::from_raw_os_error(1223)));
        assert!(!is_uac_cancelled(&io::Error::from_raw_os_error(5)));
        assert!(!is_uac_cancelled(&io::Error::other("cancelled")));
    }

    #[test]
    fn scan_handoff_arguments_parse_only_the_complete_internal_argument_set() {
        let token = "a".repeat(64);
        let sid = "S-1-5-21-11-22-33-1001";
        assert_eq!(
            parse_scan_handoff_args([
                OsString::from("--shiori-scan-handoff"),
                OsString::from(token.as_str()),
                OsString::from("--shiori-requester-sid"),
                OsString::from(sid),
            ])
            .unwrap(),
            Some(ScanHandoffArgs {
                token: token.clone(),
                requester_sid: sid.to_owned(),
            })
        );
        assert_eq!(parse_scan_handoff_args([]).unwrap(), None);
        assert!(parse_scan_handoff_args([OsString::from("--shiori-scan-handoff")]).is_err());
        assert!(parse_scan_handoff_args([
            OsString::from("--shiori-scan-handoff"),
            OsString::from("not-a-token"),
            OsString::from("--shiori-requester-sid"),
            OsString::from(sid),
        ])
        .is_err());
        assert!(parse_scan_handoff_args([
            OsString::from("--shiori-scan-handoff"),
            OsString::from(token.as_str()),
            OsString::from("--shiori-requester-sid"),
            OsString::from("not-a-sid"),
            OsString::from("--extra"),
        ])
        .is_err());
    }

    #[test]
    fn scan_handoff_arguments_reject_noncanonical_or_out_of_range_sids() {
        let token = "a".repeat(64);
        for sid in [
            "S-1-5",
            "S-1-05-21",
            "S-1-281474976710656-21",
            "S-1-5-4294967296",
        ] {
            assert!(parse_scan_handoff_args([
                OsString::from("--shiori-scan-handoff"),
                OsString::from(token.as_str()),
                OsString::from("--shiori-requester-sid"),
                OsString::from(sid),
            ])
            .is_err());
        }
    }

    #[cfg(windows)]
    #[test]
    fn scan_handoff_tokens_are_256_bit_lowercase_hex() {
        let token = new_scan_handoff_token().unwrap();
        assert_eq!(token.len(), SCAN_HANDOFF_TOKEN_HEX_LENGTH);
        assert!(valid_handoff_token(&token));
        assert_ne!(token, new_scan_handoff_token().unwrap());
    }
}
