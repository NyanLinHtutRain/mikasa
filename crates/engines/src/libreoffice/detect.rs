use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

/// Finds LibreOffice's `soffice`: the settings override, then the standard install paths, then `PATH`.
/// The override can also name `LibreOffice.app` or the install folder.
pub fn find_soffice(override_path: Option<&Path>) -> Option<PathBuf> {
    find(
        override_path,
        std::env::consts::OS,
        |name| std::env::var_os(name),
        &Disk,
    )
}

trait Files {
    fn is_file(&self, path: &Path) -> bool;
    fn subfolders(&self, folder: &Path) -> Vec<PathBuf>;
}

struct Disk;

impl Files for Disk {
    fn is_file(&self, path: &Path) -> bool {
        path.is_file()
    }

    fn subfolders(&self, folder: &Path) -> Vec<PathBuf> {
        let Ok(entries) = fs::read_dir(folder) else {
            return Vec::new();
        };
        entries
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .filter(|path| path.is_dir())
            .collect()
    }
}

fn find(
    override_path: Option<&Path>,
    os: &str,
    var: impl Fn(&str) -> Option<OsString>,
    files: &impl Files,
) -> Option<PathBuf> {
    let suffix = exe_suffix(os);
    let overrides = override_path.into_iter().flat_map(|path| {
        [
            path.to_path_buf(),
            path.join("Contents/MacOS/soffice"),
            path.join("program").join(format!("soffice{suffix}")),
        ]
    });
    overrides
        .chain(install_paths(os, &var, files))
        .chain(path_entries(os, &var))
        .find(|path| files.is_file(path))
}

fn install_paths(
    os: &str,
    var: &impl Fn(&str) -> Option<OsString>,
    files: &impl Files,
) -> Vec<PathBuf> {
    match os {
        "macos" => {
            let home = var("HOME").map(|home| PathBuf::from(home).join("Applications"));
            [Some(PathBuf::from("/Applications")), home]
                .into_iter()
                .flatten()
                .map(|apps| apps.join("LibreOffice.app/Contents/MacOS/soffice"))
                .collect()
        }
        "windows" => ["ProgramFiles", "ProgramFiles(x86)"]
            .into_iter()
            .filter_map(var)
            .map(|root| {
                PathBuf::from(root)
                    .join("LibreOffice")
                    .join("program")
                    .join("soffice.exe")
            })
            .collect(),
        _ => {
            let mut opt: Vec<PathBuf> = files
                .subfolders(Path::new("/opt"))
                .into_iter()
                .filter(|folder| {
                    folder
                        .file_name()
                        .is_some_and(|name| name.to_string_lossy().starts_with("libreoffice"))
                })
                .collect();
            opt.sort();
            ["/usr/lib/libreoffice", "/usr/lib64/libreoffice"]
                .map(PathBuf::from)
                .into_iter()
                .chain(opt)
                .map(|folder| folder.join("program/soffice"))
                .collect()
        }
    }
}

fn path_entries(os: &str, var: &impl Fn(&str) -> Option<OsString>) -> Vec<PathBuf> {
    let suffix = exe_suffix(os);
    let Some(path) = var("PATH") else {
        return Vec::new();
    };
    std::env::split_paths(&path)
        .flat_map(|folder| {
            ["soffice", "libreoffice"].map(|name| folder.join(format!("{name}{suffix}")))
        })
        .collect()
}

fn exe_suffix(os: &str) -> &'static str {
    if os == "windows" { ".exe" } else { "" }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    struct Fake(BTreeSet<PathBuf>);

    impl Fake {
        fn new(files: &[&Path]) -> Self {
            Self(files.iter().map(|file| file.to_path_buf()).collect())
        }
    }

    impl Files for Fake {
        fn is_file(&self, path: &Path) -> bool {
            self.0.contains(path)
        }

        fn subfolders(&self, folder: &Path) -> Vec<PathBuf> {
            let found: BTreeSet<PathBuf> = self
                .0
                .iter()
                .flat_map(|file| file.ancestors())
                .filter(|ancestor| ancestor.parent() == Some(folder))
                .map(Path::to_path_buf)
                .collect();
            found.into_iter().collect()
        }
    }

    fn env(vars: &[(&'static str, OsString)]) -> impl Fn(&str) -> Option<OsString> + use<> {
        let vars = vars.to_vec();
        move |name| {
            vars.iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| value.clone())
        }
    }

    const MAC_APP: &str = "/Applications/LibreOffice.app/Contents/MacOS/soffice";

    #[test]
    fn an_existing_override_wins() {
        let custom = Path::new("/custom/soffice");
        let files = Fake::new(&[custom, Path::new(MAC_APP)]);
        let found = find(Some(custom), "macos", env(&[]), &files);
        assert_eq!(found.as_deref(), Some(custom));
    }

    #[test]
    fn an_override_can_name_the_app_or_install_folder() {
        let files = Fake::new(&[Path::new(MAC_APP)]);
        let app = Path::new("/Applications/LibreOffice.app");
        assert_eq!(
            find(Some(app), "macos", env(&[]), &files).as_deref(),
            Some(Path::new(MAC_APP))
        );
        let folder = PathBuf::from(r"D:\LibreOffice");
        let soffice = folder.join("program").join("soffice.exe");
        let files = Fake::new(&[&soffice]);
        assert_eq!(
            find(Some(&folder), "windows", env(&[]), &files),
            Some(soffice)
        );
    }

    #[test]
    fn a_missing_override_falls_back_to_the_install_paths() {
        let files = Fake::new(&[Path::new(MAC_APP)]);
        let found = find(Some(Path::new("/gone/soffice")), "macos", env(&[]), &files);
        assert_eq!(found.as_deref(), Some(Path::new(MAC_APP)));
    }

    #[test]
    fn macos_also_looks_in_the_home_applications_folder() {
        let home_app = Path::new("/Users/me/Applications/LibreOffice.app/Contents/MacOS/soffice");
        let files = Fake::new(&[home_app]);
        let found = find(None, "macos", env(&[("HOME", "/Users/me".into())]), &files);
        assert_eq!(found.as_deref(), Some(home_app));
    }

    #[test]
    fn windows_looks_in_both_program_files_folders() {
        let x86 = PathBuf::from(r"C:\Program Files (x86)");
        let soffice = x86.join("LibreOffice").join("program").join("soffice.exe");
        let files = Fake::new(&[&soffice]);
        let vars = env(&[
            ("ProgramFiles", r"C:\Program Files".into()),
            ("ProgramFiles(x86)", x86.into()),
        ]);
        assert_eq!(find(None, "windows", vars, &files), Some(soffice));
    }

    #[test]
    fn linux_finds_packaged_and_opt_installs() {
        let packaged = Path::new("/usr/lib/libreoffice/program/soffice");
        let opt = Path::new("/opt/libreoffice24.8/program/soffice");
        let both = Fake::new(&[packaged, opt]);
        assert_eq!(
            find(None, "linux", env(&[]), &both).as_deref(),
            Some(packaged)
        );
        let only_opt = Fake::new(&[opt, Path::new("/opt/other/program/soffice")]);
        assert_eq!(
            find(None, "linux", env(&[]), &only_opt).as_deref(),
            Some(opt)
        );
    }

    #[test]
    fn path_is_searched_last() {
        let bin = Path::new("/home/me/bin");
        let path = std::env::join_paths([Path::new("/usr/local/bin"), bin]).unwrap();
        let files = Fake::new(&[&bin.join("libreoffice")]);
        let found = find(None, "linux", env(&[("PATH", path)]), &files);
        assert_eq!(found, Some(bin.join("libreoffice")));
    }

    #[test]
    fn nothing_installed_finds_nothing() {
        let files = Fake::new(&[Path::new("/usr/bin/other")]);
        let vars = env(&[("PATH", "/usr/bin".into()), ("HOME", "/home/me".into())]);
        for os in ["macos", "windows", "linux"] {
            assert_eq!(find(None, os, &vars, &files), None);
        }
    }
}
