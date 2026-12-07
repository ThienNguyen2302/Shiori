use std::path::PathBuf;

#[cfg(windows)]
pub fn pick_folder() -> Result<Option<PathBuf>, String> {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;

    use windows::core::{Error, HRESULT, PWSTR};
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
    use windows::Win32::UI::Shell::{
        FileOpenDialog, IFileOpenDialog, FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS,
        SIGDN_FILESYSPATH,
    };
    use windows_sys::Win32::System::Com::{
        CoInitializeEx, CoTaskMemFree, CoUninitialize, COINIT_APARTMENTTHREADED,
    };

    struct ComApartment;

    impl ComApartment {
        fn initialize() -> Result<Self, String> {
            let result = unsafe {
                CoInitializeEx(
                    std::ptr::null(),
                    COINIT_APARTMENTTHREADED as u32,
                )
            };
            if result < 0 {
                return Err(format!(
                    "CoInitializeEx failed with HRESULT 0x{:08X}",
                    result as u32
                ));
            }
            Ok(Self)
        }
    }

    impl Drop for ComApartment {
        fn drop(&mut self) {
            unsafe {
                CoUninitialize();
            }
        }
    }

    struct CoTaskMemWideString(PWSTR);

    impl Drop for CoTaskMemWideString {
        fn drop(&mut self) {
            unsafe {
                CoTaskMemFree(self.0.0.cast());
            }
        }
    }

    fn com_error(operation: &str, error: Error) -> String {
        format!(
            "{operation} failed with HRESULT 0x{:08X}",
            error.code().0 as u32
        )
    }

    let _apartment = ComApartment::initialize()?;
    let dialog: IFileOpenDialog = unsafe {
        CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)
            .map_err(|error| com_error("CoCreateInstance(IFileOpenDialog)", error))?
    };
    unsafe {
        dialog
            .SetOptions(FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM)
            .map_err(|error| com_error("IFileDialog::SetOptions", error))?;
    }
    if let Err(error) = unsafe { dialog.Show(HWND(0)) } {
        if error.code() == HRESULT(0x8007_04C7u32 as i32) {
            return Ok(None);
        }
        return Err(com_error("IFileDialog::Show", error));
    }

    let item = unsafe {
        dialog
            .GetResult()
            .map_err(|error| com_error("IFileOpenDialog::GetResult", error))?
    };
    let display_name = CoTaskMemWideString(unsafe {
        item.GetDisplayName(SIGDN_FILESYSPATH)
            .map_err(|error| com_error("IShellItem::GetDisplayName", error))?
    });
    if display_name.0.0.is_null() {
        return Err("IShellItem::GetDisplayName returned a null path".to_owned());
    }

    let mut length = 0usize;
    unsafe {
        while *display_name.0.0.add(length) != 0 {
            length += 1;
        }
    }
    let wide_path = unsafe { std::slice::from_raw_parts(display_name.0.0, length) };
    Ok(Some(PathBuf::from(OsString::from_wide(wide_path))))
}

#[cfg(not(windows))]
pub fn pick_folder() -> Result<Option<PathBuf>, String> {
    Err("native folder picking is only supported on Windows".to_owned())
}
