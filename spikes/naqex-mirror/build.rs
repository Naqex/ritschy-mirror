use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

fn on_path(name: &str) -> Option<PathBuf> {
    env::var_os("PATH").and_then(|paths| {
        env::split_paths(&paths)
            .map(|p| p.join(name))
            .find(|p| p.is_file())
    })
}
fn resource_compiler() -> PathBuf {
    if let Some(path) = env::var_os("RC") {
        return path.into();
    }
    if let Some(path) = on_path("rc.exe") {
        return path;
    }
    let sdk = PathBuf::from(env::var_os("ProgramFiles(x86)").expect("Windows SDK is required"))
        .join("Windows Kits/10/bin");
    let mut versions: Vec<_> = fs::read_dir(sdk)
        .expect("Install Windows 10/11 SDK to embed app resources")
        .filter_map(Result::ok)
        .map(|v| v.path())
        .collect();
    versions.sort();
    versions
        .into_iter()
        .rev()
        .map(|v| v.join("x64/rc.exe"))
        .find(|v| v.is_file())
        .expect("Windows SDK rc.exe was not found; set RC explicitly")
}
fn run(program: &Path, args: &[&std::ffi::OsStr]) {
    let mut command = Command::new(program);
    command.args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    let output = command
        .output()
        .expect("Cannot launch Windows resource compiler");
    assert!(
        output.status.success(),
        "Resource compilation failed: {}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}
fn main() {
    println!("cargo:rerun-if-changed=../../assets/app.ico");
    println!("cargo:rerun-if-env-changed=RC");
    println!("cargo:rerun-if-env-changed=CVTRES");
    let root = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap());
    let icon = root
        .join("../../assets/app.ico")
        .canonicalize()
        .unwrap()
        .to_string_lossy()
        .replace('\\', "/");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let version = env::var("CARGO_PKG_VERSION").unwrap();
    let numeric = format!("{},0", version.replace('.', ","));
    let script = out.join("app.rc");
    fs::write(
        &script,
        format!(
            r#"
101 ICON "{icon}"
1 VERSIONINFO
FILEVERSION {numeric}
PRODUCTVERSION {numeric}
FILEFLAGSMASK 0x3fL
FILEFLAGS 0
FILEOS 0x40004L
FILETYPE 1
FILESUBTYPE 0
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904b0"
    BEGIN
      VALUE "CompanyName", "Naqex\0"
      VALUE "FileDescription", "Naqex Mirror - display and audio bridge\0"
      VALUE "FileVersion", "{version}\0"
      VALUE "InternalName", "naqex-mirror\0"
      VALUE "LegalCopyright", "Copyright (c) 2026 RitschyRigz; Naqex. MIT License.\0"
      VALUE "OriginalFilename", "naqex-mirror.exe\0"
      VALUE "ProductName", "Naqex Mirror\0"
      VALUE "ProductVersion", "{version}\0"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#
        ),
    )
    .unwrap();
    let res = out.join("app.res");
    run(
        &resource_compiler(),
        &[
            "/nologo".as_ref(),
            "/fo".as_ref(),
            res.as_os_str(),
            script.as_os_str(),
        ],
    );
    let resource = if env::var("CARGO_CFG_TARGET_ENV").unwrap() == "msvc" {
        res
    } else {
        let converter = env::var_os("CVTRES")
            .map(PathBuf::from)
            .or_else(|| on_path("cvtres.exe"))
            .unwrap_or_else(|| {
                PathBuf::from(env::var_os("WINDIR").unwrap())
                    .join("Microsoft.NET/Framework64/v4.0.30319/cvtres.exe")
            });
        let object = out.join("app-resource.o");
        let output = format!("/out:{}", object.display());
        run(
            &converter,
            &[
                "/nologo".as_ref(),
                "/machine:x64".as_ref(),
                output.as_ref(),
                res.as_os_str(),
            ],
        );
        object
    };
    println!("cargo:rustc-link-arg={}", resource.display());
}
