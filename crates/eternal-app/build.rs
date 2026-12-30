use std::{env, fs, path::PathBuf, process::Command};

fn main() {
    let ui = slint_build::CompilerConfiguration::new()
        .embed_resources(slint_build::EmbedResourcesKind::EmbedFiles);
    slint_build::compile_with_config("ui/app-window.slint", ui).expect("compile desktop UI");
    let git = |args: &[&str]| {
        Command::new("git")
            .args(args)
            .output()
            .ok()
            .filter(|output| output.status.success())
            .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_owned())
    };
    let commit = git(&["rev-parse", "--short=12", "HEAD"]).unwrap_or_else(|| "unknown".into());
    let commit_date =
        git(&["show", "-s", "--format=%cs", "HEAD"]).unwrap_or_else(|| "unknown".into());
    let dirty = git(&["status", "--porcelain", "--untracked-files=no"])
        .map(|status| !status.is_empty())
        .unwrap_or(false);
    println!("cargo:rustc-env=ETERNAL_GIT_COMMIT={commit}");
    println!("cargo:rustc-env=ETERNAL_GIT_DATE={commit_date}");
    println!(
        "cargo:rustc-env=ETERNAL_BUILD_PROFILE={}",
        env::var("PROFILE").unwrap_or_default()
    );
    println!(
        "cargo:rustc-env=ETERNAL_GIT_DIRTY={}",
        if dirty { "modified" } else { "" }
    );
    println!("cargo:rerun-if-changed=../../.git/HEAD");
    println!("cargo:rerun-if-changed=../../.git/index");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let root = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap());
    let icon = root.join("../../assets/branding/icons/eternal.ico");
    assert!(icon.is_file(), "Eternal executable icon is missing");
    println!("cargo:rerun-if-changed={}", icon.display());
    println!("cargo:rerun-if-env-changed=WINDRES");
    println!("cargo:rerun-if-env-changed=RC");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let script = out.join("eternal.rc");
    fs::write(
        &script,
        format!(
            "1 ICON \"{}\"\n",
            icon.display().to_string().replace('\\', "/")
        ),
    )
    .expect("write executable resource definition");
    let resource;
    let status;
    if env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("gnu") {
        resource = out.join("eternal-icon.o");
        let compiler = env::var_os("WINDRES").unwrap_or_else(|| {
            let msys = PathBuf::from("C:/msys64/ucrt64/bin/windres.exe");
            if msys.is_file() {
                msys.into_os_string()
            } else {
                "windres".into()
            }
        });
        let mut command = Command::new(&compiler);
        // windres starts its C preprocessor by name. Keep the compiler's sibling
        // tools discoverable without changing the user's system environment.
        if let Some(directory) = std::path::Path::new(&compiler)
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
        {
            let mut paths = vec![directory.to_path_buf()];
            paths.extend(env::split_paths(&env::var_os("PATH").unwrap_or_default()));
            command.env(
                "PATH",
                env::join_paths(paths).expect("resource tool search path"),
            );
        }
        status = command
            .args(["--input-format=rc", "--output-format=coff"])
            .arg("--input")
            .arg(&script)
            .arg("--output")
            .arg(&resource)
            .status();
    } else {
        resource = out.join("eternal-icon.res");
        let compiler = env::var_os("RC").unwrap_or_else(|| "rc.exe".into());
        status = Command::new(compiler)
            .arg("/nologo")
            .arg(format!("/fo{}", resource.display()))
            .arg(&script)
            .status();
    }
    match status {
        Ok(exit) if exit.success() => {
            println!(
                "cargo:rustc-link-arg-bin=eternal-app={}",
                resource.display()
            );
        }
        Ok(exit) => panic!("Windows icon resource compilation failed: {exit}"),
        Err(error) => {
            // Hosted Windows runners do not ship windres/rc. Keep clean-checkout
            // builds working without requiring an MSYS2 or Visual Studio install;
            // local packaging still embeds the icon when a compiler is present.
            println!(
                "cargo:warning=Windows resource compiler unavailable; skipping icon resource: {error}"
            );
        }
    }
}
