//! The Start menu launches the home screen. Sign-in still uses --tray.
use crate::{notifications, settings};
use std::{
    ffi::OsString,
    os::windows::ffi::OsStringExt,
    path::{Path, PathBuf},
};
use windows::{
    core::{w, Interface, HSTRING},
    Win32::{
        Storage::EnhancedStorage::PKEY_AppUserModel_ID,
        System::Com::{
            CoCreateInstance, CoTaskMemFree, IPersistFile, CLSCTX_INPROC_SERVER, STGM_READWRITE,
        },
        UI::Shell::{
            FOLDERID_Programs, IShellLinkW, PropertiesSystem::IPropertyStore, SHChangeNotify,
            SHGetKnownFolderPath, ShellLink, KF_FLAG_CREATE, SHCNE_CREATE, SHCNE_UPDATEITEM,
            SHCNF_PATHW,
        },
    },
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const TARGET: &str = "StartMenuTarget";

unsafe fn path() -> Result<PathBuf> {
    let folder = SHGetKnownFolderPath(&FOLDERID_Programs, KF_FLAG_CREATE, None)?;
    let dir = OsString::from_wide(folder.as_wide());
    CoTaskMemFree(Some(folder.0.cast()));
    Ok(PathBuf::from(dir).join("Snapink.lnk"))
}

unsafe fn save(link_path: &Path, exe: &Path) -> Result<()> {
    let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
    let file: IPersistFile = link.cast()?;
    let name = HSTRING::from(link_path.as_os_str());
    let exists = link_path.try_exists()?;
    if exists {
        // Leave unrelated shortcuts with the same display name alone.
        file.Load(&name, STGM_READWRITE)?;
        let props: IPropertyStore = link.cast()?;
        if props.GetValue(&PKEY_AppUserModel_ID)?.to_string() != notifications::ID {
            return Err("Another Start menu shortcut already uses this name".into());
        }
    }
    let target = HSTRING::from(exe.as_os_str());
    link.SetPath(&target)?;
    link.SetArguments(w!("--show"))?;
    link.SetDescription(w!("Capture, annotate and record your screen"))?;
    link.SetIconLocation(&target, 0)?;
    let props: IPropertyStore = link.cast()?;
    props.SetValue(&PKEY_AppUserModel_ID, &notifications::ID.into())?;
    props.Commit()?;
    file.Save(&name, true)?;
    SHChangeNotify(
        if exists {
            SHCNE_UPDATEITEM
        } else {
            SHCNE_CREATE
        },
        SHCNF_PATHW,
        Some(name.as_ptr().cast()),
        None,
    );
    Ok(())
}

pub unsafe fn register(explicit: bool, restarted: bool) -> Result<()> {
    let exe = std::env::current_exe()?;
    let previous = settings::read(settings::SETTINGS, TARGET);
    if !explicit && !restarted && previous.as_deref().map(Path::new) == Some(&exe) {
        return Ok(());
    }
    let shortcut = path()?;
    // Respect a shortcut removed by the user, even after an in-place update.
    if !explicit && previous.is_some() && !shortcut.try_exists()? {
        return Ok(());
    }
    save(&shortcut, &exe)?;
    settings::write(settings::SETTINGS, TARGET, Some(&exe.to_string_lossy()))?;
    Ok(())
}

#[test]
fn shortcut_roundtrip() {
    use windows::Win32::System::Com::{
        CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED, STGM_READ,
    };
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
        let exe = std::env::current_exe().unwrap();
        let path = exe.with_file_name(format!("Snapink test {}.lnk", std::process::id()));
        save(&path, &exe.with_file_name("old Snapink.exe")).unwrap();
        save(&path, &exe).unwrap();
        {
            let shortcut: IShellLinkW =
                CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
            let file: IPersistFile = shortcut.cast().unwrap();
            file.Load(&HSTRING::from(path.as_os_str()), STGM_READ)
                .unwrap();
            let mut args = [0; 32];
            shortcut.GetArguments(&mut args).unwrap();
            assert_eq!(&args[..7], crate::wide("--show"));
            let mut icon = [0; 512];
            let mut index = 0;
            shortcut.GetIconLocation(&mut icon, &mut index).unwrap();
            let end = icon.iter().position(|ch| *ch == 0).unwrap();
            assert_eq!(PathBuf::from(OsString::from_wide(&icon[..end])), exe);
        }
        std::fs::remove_file(path).unwrap();
        CoUninitialize();
    }
}
