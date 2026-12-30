//! Sign, verify and inspect Eternal's detached release manifest signature.

use anyhow::{bail, Context, Result};
use eternal_update::{
    public_key_from_seed, sign_manifest, verify_signed_manifest, MANIFEST_SCHEMA,
};
use std::fs;
use std::path::PathBuf;

fn main() {
    if let Err(error) = run() {
        eprintln!("eternal-release-manifest: {error:#}");
        std::process::exit(1);
    }
}

fn run() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(command) = args.first().map(String::as_str) else {
        usage();
        bail!("missing command");
    };
    match command {
        "sign" => sign(&args[1..]),
        "verify" => verify(&args[1..]),
        "public-key" => public_key(&args[1..]),
        "schema-version" => {
            println!("{MANIFEST_SCHEMA}");
            Ok(())
        }
        _ => {
            usage();
            bail!("unknown command '{command}'");
        }
    }
}

fn usage() {
    eprintln!(
        "usage:\n  eternal-release-manifest sign --in FILE --out FILE (--seed-env VAR | --seed-hex HEX)\n  eternal-release-manifest verify --manifest FILE --sig FILE --public-key-env VAR\n  eternal-release-manifest public-key (--seed-env VAR | --seed-hex HEX)\n  eternal-release-manifest schema-version"
    );
}

fn option(args: &[String], name: &str) -> Result<Option<String>> {
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        if arg == name {
            let Some(value) = iter.next() else {
                bail!("{name} requires a value");
            };
            return Ok(Some(value.clone()));
        }
    }
    Ok(None)
}

fn required(args: &[String], name: &str) -> Result<String> {
    option(args, name)?.with_context(|| format!("missing required option {name}"))
}

fn seed(args: &[String]) -> Result<String> {
    if let Some(env_name) = option(args, "--seed-env")? {
        return std::env::var(&env_name)
            .with_context(|| format!("environment variable {env_name} is not set"));
    }
    required(args, "--seed-hex")
}

fn public_key_hex(args: &[String]) -> Result<String> {
    if let Some(env_name) = option(args, "--public-key-env")? {
        return std::env::var(&env_name)
            .with_context(|| format!("environment variable {env_name} is not set"));
    }
    required(args, "--public-key-hex")
}

fn sign(args: &[String]) -> Result<()> {
    let input = PathBuf::from(required(args, "--in")?);
    let output = PathBuf::from(required(args, "--out")?);
    let bytes = fs::read(&input).with_context(|| format!("reading {}", input.display()))?;
    let signature = sign_manifest(&bytes, &seed(args)?)?;
    fs::write(&output, format!("{signature}\n"))
        .with_context(|| format!("writing {}", output.display()))?;
    println!("signed {} ({} bytes)", input.display(), bytes.len());
    Ok(())
}

fn verify(args: &[String]) -> Result<()> {
    let manifest_path = PathBuf::from(required(args, "--manifest")?);
    let sig_path = PathBuf::from(required(args, "--sig")?);
    let bytes =
        fs::read(&manifest_path).with_context(|| format!("reading {}", manifest_path.display()))?;
    let sig =
        fs::read_to_string(&sig_path).with_context(|| format!("reading {}", sig_path.display()))?;
    let verified = verify_signed_manifest(&bytes, sig.trim(), &public_key_hex(args)?)?;
    println!(
        "verified {} channel={} release={} platforms={}",
        manifest_path.display(),
        verified.manifest.channel.as_str(),
        verified.manifest.release,
        verified.manifest.platforms.len()
    );
    Ok(())
}

fn public_key(args: &[String]) -> Result<()> {
    println!("{}", public_key_from_seed(&seed(args)?)?);
    Ok(())
}
