//! Windows Administrator detection and UAC relaunch.

use std::io;

const ERROR_CANCELLED: i32 = 1223;

/// True when the error reports that the user declined the UAC prompt.
pub fn is_uac_cancelled(error: &io::Error) -> bool {
    error.raw_os_error() == Some(ERROR_CANCELLED)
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

/// Starts a new elevated instance of the current executable through UAC. Returns `Ok` only
/// when Windows reports the elevated process was started; the caller should then exit.
#[cfg(windows)]
pub fn relaunch_as_admin() -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let executable = std::env::current_exe()?;
    let file: Vec<u16> = executable
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let verb: Vec<u16> = "runas".encode_utf16().chain(std::iter::once(0)).collect();

    // SAFETY: both strings are NUL-terminated and outlive the call; null pointers mean no
    // owner window, no parameters, and the default working directory.
    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            file.as_ptr(),
            std::ptr::null(),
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
pub fn relaunch_as_admin() -> io::Result<()> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "relaunching as administrator is only available on Windows",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uac_cancellation_is_identified_by_its_error_code() {
        assert!(is_uac_cancelled(&io::Error::from_raw_os_error(1223)));
        assert!(!is_uac_cancelled(&io::Error::from_raw_os_error(5)));
        assert!(!is_uac_cancelled(&io::Error::other("cancelled")));
    }
}
