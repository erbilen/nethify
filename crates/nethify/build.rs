fn git(args: &[&str]) -> Option<String> {
    let out = std::process::Command::new("git").args(args).output().ok()?;
    let text = String::from_utf8(out.stdout).ok()?.trim().to_owned();
    (out.status.success() && !text.is_empty()).then_some(text)
}

/// `branch (commit)` for Settings and bug reports. A build without git just says less.
fn build_id() {
    println!("cargo:rerun-if-env-changed=NETHIFY_COMMIT");
    println!("cargo:rerun-if-env-changed=GITHUB_REF_TYPE");
    // An unpacked source archive can lie inside someone else's repository.
    let ours = git(&["rev-parse", "--show-prefix"]).as_deref() == Some("crates/nethify/");
    let git = |args: &[&str]| ours.then(|| git(args)).flatten();
    // HEAD moves with a checkout, its log with every commit. In a worktree git knows where they are.
    for file in ["HEAD", "logs/HEAD"] {
        if let Some(path) = git(&["rev-parse", "--git-path", file]).filter(|p| std::path::Path::new(p).exists()) {
            println!("cargo:rerun-if-changed={path}");
        }
    }
    // Nix builds without a repository and passes the commit.
    let commit = std::env::var("NETHIFY_COMMIT").ok().filter(|c| !c.is_empty()).or_else(|| git(&["rev-parse", "HEAD"]));
    let commit = commit.map(|c| format!("({})", c.chars().take(7).collect::<String>()));
    // CI checks a release tag out without a branch. The tag would only repeat the version.
    let release = ours && std::env::var("GITHUB_REF_TYPE").as_deref() == Ok("tag");
    let branch = git(&["symbolic-ref", "--short", "-q", "HEAD"]).or_else(|| release.then(|| "release".into()));
    let id: Vec<String> = branch.into_iter().chain(commit).collect();
    println!("cargo:rustc-env=NETHIFY_BUILD={}", id.join(" "));
}

fn main() {
    build_id();
    println!("cargo:rerun-if-changed=src/connect/wire.proto");
    protobuf_codegen::Codegen::new()
        .pure()
        .include("src/connect")
        .input("src/connect/wire.proto")
        .cargo_out_dir("connect")
        .run_from_script();
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let manifest = std::env::var("CARGO_MANIFEST_DIR").expect("manifest dir");
    let icon = std::path::Path::new(&manifest)
        .join("../../assets/nethify.ico")
        .canonicalize()
        .expect("assets/nethify.ico");
    println!("cargo:rerun-if-changed={}", icon.display());

    let mut res = winresource::WindowsResource::new();
    res.set_language(0x0409);
    res.set_icon(icon.to_str().expect("icon path"));
    res.set("ProductName", "Nethify");
    res.set("FileDescription", "Nethify");
    res.set("OriginalFilename", "Nethify.exe");
    res.set("InternalName", "Nethify");
    res.set("CompanyName", "Nethify");
    res.set("LegalCopyright", "Copyright (c) 2026 Nethify");
    res.set("Comments", "Nethify - independent Spotify client");
    // Windows allows layers inside of other windows, which the live wallpaper needs, only to programs that
    // say they know Windows 8 and later.
    res.set_manifest(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3"><security><requestedPrivileges>
    <requestedExecutionLevel level="asInvoker" uiAccess="false"/>
  </requestedPrivileges></security></trustInfo>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1"><application>
    <supportedOS Id="{4a2f28e3-53b9-4441-ba9c-d69d4a4a6e38}"/>
    <supportedOS Id="{1f676c76-80e1-4239-95bb-83d0f6d0da78}"/>
    <supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/>
  </application></compatibility>
</assembly>"#);
    res.compile().expect("compile Windows resources");
}
