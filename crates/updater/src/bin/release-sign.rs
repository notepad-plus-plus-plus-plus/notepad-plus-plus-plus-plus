//! The release pipeline's offline signing and verification tool.
//!
//! `release-sign keygen` generates a dedicated Ed25519 update-signing
//! keypair: the public half prints to stdout for embedding, the
//! private half goes wherever the caller directs — the release
//! pipeline reads it from the `NOTEPAD_UPDATE_SIGNING_KEY` secret,
//! and the operator keeps an offline copy. No repository ever holds
//! a private key.
//!
//! `release-sign sign` writes the manifest and its detached signature
//! for a built package, and signs the structured release notes.
//!
//! `release-sign verify` is the release pipeline's acceptance test:
//! it reads a published GitHub release exactly the way the
//! application does, verifies the manifest signature, downloads the
//! package, and checks its digest against the signed manifest.
//!
//! Examples:
//!
//! ```text
//! release-sign keygen
//! release-sign sign --package notepad-x86_64-pc-windows-msvc.zip \
//!     --version 0.2.0 --channel stable --date 2026-12-23 \
//!     --notes release-notes/v0.2.0.json --out dist/
//! release-sign verify --tag v0.2.0
//! ```

use std::path::PathBuf;
use std::time::Duration;

use ed25519_dalek::Signer;
use npp_updater::github::{
    GitHubSource, MANIFEST_ASSET, MANIFEST_SIGNATURE_ASSET, MANIFEST_V2_ASSET,
    MANIFEST_V2_SIGNATURE_ASSET, NOTES_ASSET, NOTES_SIGNATURE_ASSET, RELEASE_PAGE, REPOSITORY_SLUG,
    ReleaseSource,
};
use npp_updater::keys::{decode_signature, encode_signature};
use npp_updater::manifest::{ManifestChannel, TARGET_ARCHITECTURE, UpdateManifest};
use npp_updater::verify::{
    VerifiedManifest, VerifiedNotes, sha256_hex, verify_manifest, verify_notes,
};

/// How many times `verify` re-lists the releases before concluding the
/// tag was never published.
const VERIFY_LIST_ATTEMPTS: u32 = 4;

/// The base pause between `verify`'s listing attempts, in seconds; the
/// pause grows linearly with the attempt number.
const VERIFY_LIST_PAUSE_SECS: u64 = 10;

fn main() {
    let command = std::env::args().nth(1).unwrap_or_default();
    let rest: Vec<String> = std::env::args().skip(2).collect();
    let result = match command.as_str() {
        "keygen" => keygen(),
        "sign" => sign(&rest),
        "verify" => verify(&rest),
        "--version" | "-v" | "version" => {
            println!("release-sign {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        _ => Err(
            "usage: release-sign keygen | sign --package FILE --version V --channel stable|beta \
             --date YYYY-MM-DD --notes FILE --out DIR | verify --tag vX [--repo owner/repo] \
             [--arch TARGET]"
                .to_string(),
        ),
    };
    if let Err(problem) = result {
        eprintln!("release-sign: {problem}");
        std::process::exit(1);
    }
}

/// Generates a keypair. The public key prints; the private key goes
/// to the file named by `--private`, or is not written at all when
/// omitted (the caller can pipe it nowhere — this tool never prints
/// it).
fn keygen() -> Result<(), String> {
    let mut private_out: Option<PathBuf> = None;
    let mut rest = std::env::args().skip(2);
    while let Some(flag) = rest.next() {
        match flag.as_str() {
            "--private" => {
                private_out = Some(
                    rest.next()
                        .ok_or("--private needs a file path")?
                        .parse()
                        .map_err(|_| "--private needs a file path")?,
                )
            }
            other => return Err(format!("unknown argument {other}")),
        }
    }
    let mut secret = [0u8; 32];
    getrandom_bytes(&mut secret);
    let signing = ed25519_dalek::SigningKey::from_bytes(&secret);
    let public = ed25519_dalek::VerifyingKey::from(&signing);
    let mut public_hex = String::with_capacity(64);
    for byte in public.to_bytes() {
        public_hex.push(char::from_digit((byte >> 4) as u32, 16).expect("hex"));
        public_hex.push(char::from_digit((byte & 0xf) as u32, 16).expect("hex"));
    }
    if let Some(path) = private_out {
        let mut private_hex = String::with_capacity(65);
        for byte in secret {
            private_hex.push(char::from_digit((byte >> 4) as u32, 16).expect("hex"));
            private_hex.push(char::from_digit((byte & 0xf) as u32, 16).expect("hex"));
        }
        private_hex.push('\n');
        std::fs::write(&path, private_hex)
            .map_err(|error| format!("could not write {}: {error}", path.display()))?;
        eprintln!(
            "the private key was written to {}; keep it offline and secret",
            path.display()
        );
    }
    println!("public key: {public_hex}");
    println!(
        "embed this public key in the application's keyset (crates/updater/src/keys.rs) \
         and store the private key offline; the release pipeline reads it \
         from the NOTEPAD_UPDATE_SIGNING_KEY secret"
    );
    Ok(())
}

/// Fills `buffer` from the operating system's random source.
fn getrandom_bytes(buffer: &mut [u8]) {
    use rand_core::RngCore;
    rand_core::OsRng.fill_bytes(buffer);
}

/// The `sign` command's inputs.
struct SignInputs {
    package: PathBuf,
    installer: Option<PathBuf>,
    version: String,
    channel: ManifestChannel,
    date: String,
    notes: PathBuf,
    out: PathBuf,
}

fn parse_sign_arguments(rest: &[String]) -> Result<SignInputs, String> {
    let mut package = None;
    let mut installer = None;
    let mut version = None;
    let mut channel = None;
    let mut date = None;
    let mut notes = None;
    let mut out = None;
    let mut index = 0;
    while index < rest.len() {
        let value = |index: &mut usize, name: &str| -> Result<String, String> {
            *index += 1;
            rest.get(*index)
                .cloned()
                .ok_or_else(|| format!("{name} needs a value"))
        };
        match rest[index].as_str() {
            "--package" => package = Some(PathBuf::from(value(&mut index, "--package")?)),
            "--installer" => installer = Some(PathBuf::from(value(&mut index, "--installer")?)),
            "--version" => version = Some(value(&mut index, "--version")?),
            "--channel" => channel = Some(value(&mut index, "--channel")?),
            "--date" => date = Some(value(&mut index, "--date")?),
            "--notes" => notes = Some(PathBuf::from(value(&mut index, "--notes")?)),
            "--out" => out = Some(PathBuf::from(value(&mut index, "--out")?)),
            other => return Err(format!("unknown argument {other}")),
        }
        index += 1;
    }
    let channel = match channel.as_deref() {
        Some("stable") => ManifestChannel::Stable,
        Some("beta") => ManifestChannel::Beta,
        other => return Err(format!("--channel must be stable or beta, found {other:?}")),
    };
    Ok(SignInputs {
        package: package.ok_or("missing --package")?,
        installer,
        version: version.ok_or("missing --version")?,
        channel,
        date: date.ok_or("missing --date")?,
        notes: notes.ok_or("missing --notes")?,
        out: out.ok_or("missing --out")?,
    })
}

/// Signs a package's manifest and the structured release notes into
/// the output directory.
fn sign(rest: &[String]) -> Result<(), String> {
    let inputs = parse_sign_arguments(rest)?;
    let signing = load_signing_key()?;
    std::fs::create_dir_all(&inputs.out)
        .map_err(|error| format!("could not create {}: {error}", inputs.out.display()))?;

    let package_bytes = std::fs::read(&inputs.package)
        .map_err(|error| format!("could not read {}: {error}", inputs.package.display()))?;
    let package_name = inputs
        .package
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or("the package needs a file name")?
        .to_string();
    let tag = format!("v{}", inputs.version);

    // The Windows installer entry, when the pipeline built one. The
    // same release-asset URL rules apply to it.
    let installer = match &inputs.installer {
        Some(path) => {
            let bytes = std::fs::read(path)
                .map_err(|error| format!("could not read {}: {error}", path.display()))?;
            let name = path
                .file_name()
                .and_then(|name| name.to_str())
                .ok_or("the installer needs a file name")?
                .to_string();
            Some(npp_updater::manifest::PackageDescription {
                package_type: npp_updater::manifest::INSTALLER_PACKAGE_TYPE.to_string(),
                name: name.clone(),
                url: format!("https://github.com/{REPOSITORY_SLUG}/releases/download/{tag}/{name}"),
                size: bytes.len() as u64,
                sha256: sha256_hex(&bytes),
            })
        }
        None => None,
    };

    let manifest = UpdateManifest {
        schema: 1,
        product: "notepad".to_string(),
        channel: inputs.channel,
        version: inputs.version.clone(),
        date: inputs.date.clone(),
        architectures: vec![TARGET_ARCHITECTURE.to_string()],
        minimum_windows: "10".to_string(),
        package: npp_updater::manifest::PackageDescription {
            package_type: "zip".to_string(),
            name: package_name.clone(),
            url: format!(
                "https://github.com/{REPOSITORY_SLUG}/releases/download/{tag}/{package_name}"
            ),
            size: package_bytes.len() as u64,
            sha256: sha256_hex(&package_bytes),
        },
        installer: None,
        notes: npp_updater::manifest::NotesLocation {
            url: format!(
                "https://github.com/{REPOSITORY_SLUG}/releases/download/{tag}/release-notes.json"
            ),
        },
        minimum_updater: None,
        mandatory: None,
    };
    let manifest_bytes = serde_json::to_vec_pretty(&manifest)
        .map_err(|error| format!("could not serialize the manifest: {error}"))?;
    let manifest_signature = signing.sign(&manifest_bytes);
    std::fs::write(inputs.out.join(MANIFEST_ASSET), &manifest_bytes)
        .map_err(|error| format!("could not write the manifest: {error}"))?;
    std::fs::write(
        inputs.out.join(MANIFEST_SIGNATURE_ASSET),
        encode_signature(&manifest_signature.to_bytes()),
    )
    .map_err(|error| format!("could not write the manifest signature: {error}"))?;

    // The schema-2 manifest, when an installer was signed: the same
    // release with the installer entry, published under the v2 asset
    // names so schema-1 clients never see it.
    let mut v2: Option<(Vec<u8>, ed25519_dalek::Signature)> = None;
    if let Some(installer) = &installer {
        let mut manifest_v2 = manifest.clone();
        manifest_v2.schema = npp_updater::manifest::SUPPORTED_SCHEMA_V2;
        manifest_v2.installer = Some(installer.clone());
        let bytes = serde_json::to_vec_pretty(&manifest_v2)
            .map_err(|error| format!("could not serialize the v2 manifest: {error}"))?;
        let signature = signing.sign(&bytes);
        std::fs::write(inputs.out.join(MANIFEST_V2_ASSET), &bytes)
            .map_err(|error| format!("could not write the v2 manifest: {error}"))?;
        std::fs::write(
            inputs.out.join(MANIFEST_V2_SIGNATURE_ASSET),
            encode_signature(&signature.to_bytes()),
        )
        .map_err(|error| format!("could not write the v2 manifest signature: {error}"))?;
        v2 = Some((bytes, signature));
    }

    let notes_bytes = std::fs::read(&inputs.notes)
        .map_err(|error| format!("could not read {}: {error}", inputs.notes.display()))?;
    // The notes must parse before they are signed, so a malformed
    // notes file fails the release instead of shipping.
    let notes = npp_updater::notes::ReleaseNotes::parse(&notes_bytes)
        .map_err(|error| format!("the notes file is unusable: {error}"))?;
    if notes.version != inputs.version {
        return Err(format!(
            "the notes file describes version {}, but the release is {}",
            notes.version, inputs.version
        ));
    }
    let notes_signature = signing.sign(&notes_bytes);
    std::fs::write(inputs.out.join(NOTES_ASSET), &notes_bytes)
        .map_err(|error| format!("could not write the notes: {error}"))?;
    std::fs::write(
        inputs.out.join(NOTES_SIGNATURE_ASSET),
        encode_signature(&notes_signature.to_bytes()),
    )
    .map_err(|error| format!("could not write the notes signature: {error}"))?;

    // Sign nothing the application would refuse: re-verify through
    // the exact verification path before declaring success.
    let keyset = npp_updater::keys::VerificationKeyset::embedded();
    verify_manifest(
        &manifest_bytes,
        &manifest_signature.to_bytes(),
        &keyset,
        TARGET_ARCHITECTURE,
    )
    .map_err(|error| format!("the signed manifest failed verification: {error}"))?;
    if let Some((v2_bytes, v2_signature)) = &v2 {
        // Re-verify the exact v2 bytes through the real parser, which
        // also validates the installer entry's own constraints.
        verify_manifest(
            v2_bytes,
            &v2_signature.to_bytes(),
            &keyset,
            TARGET_ARCHITECTURE,
        )
        .map_err(|error| format!("the signed v2 manifest failed verification: {error}"))?;
    }
    verify_notes(&notes_bytes, &notes_signature.to_bytes(), &keyset)
        .map_err(|error| format!("the signed notes failed verification: {error}"))?;
    println!(
        "signed the update manifest{} and release notes for {tag} into {}",
        if installer.is_some() {
            " and its v2 installer manifest"
        } else {
            ""
        },
        inputs.out.display()
    );
    Ok(())
}

/// Reads the signing key from the `NOTEPAD_UPDATE_SIGNING_KEY`
/// environment variable (the release pipeline's secret) or, when
/// unset, from the file `--key` names (local signing).
fn load_signing_key() -> Result<ed25519_dalek::SigningKey, String> {
    let hex_text = match std::env::var("NOTEPAD_UPDATE_SIGNING_KEY") {
        Ok(text) => text.trim().to_string(),
        Err(_) => {
            let path = std::env::args()
                .position(|argument| argument == "--key")
                .and_then(|position| std::env::args().nth(position + 1))
                .ok_or("set NOTEPAD_UPDATE_SIGNING_KEY or pass --key FILE with the private key")?;
            std::fs::read_to_string(&path)
                .map_err(|error| format!("could not read {path}: {error}"))?
                .trim()
                .to_string()
        }
    };
    let mut secret = [0u8; 32];
    if hex_text.len() != 64 || !hex_text.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err("the private key must be 64 hex characters".to_string());
    }
    for (index, chunk) in hex_text.as_bytes().chunks(2).enumerate() {
        let digit = |byte: u8| (byte as char).to_digit(16).expect("checked hex digit") as u8;
        secret[index] = digit(chunk[0]) << 4 | digit(chunk[1]);
    }
    Ok(ed25519_dalek::SigningKey::from_bytes(&secret))
}

/// The `verify` command: the release pipeline's acceptance test.
///
/// Reads the published release named by `--tag` through GitHub's API
/// the way the application does — the same endpoints, the same manifest
/// and notes verification, the same package digest check — and
/// authenticates with `GH_TOKEN`/`GITHUB_TOKEN` when the environment
/// provides one, so a pipeline run right after publishing is not at
/// the mercy of the anonymous listing cache or a shared runner's rate
/// limit. An unauthenticated run keeps exactly the application's
/// network path, and the listing is retried with growing pauses either
/// way, because a release published seconds ago can be missing from
/// the listing until it settles.
fn verify(rest: &[String]) -> Result<(), String> {
    let mut tag = None;
    let mut repository = REPOSITORY_SLUG.to_string();
    let mut architecture = TARGET_ARCHITECTURE.to_string();
    let mut index = 0;
    while index < rest.len() {
        let value = |index: &mut usize, name: &str| -> Result<String, String> {
            *index += 1;
            rest.get(*index)
                .cloned()
                .ok_or_else(|| format!("{name} needs a value"))
        };
        match rest[index].as_str() {
            "--tag" => tag = Some(value(&mut index, "--tag")?),
            "--repo" => repository = value(&mut index, "--repo")?,
            "--arch" => architecture = value(&mut index, "--arch")?,
            other => return Err(format!("unknown argument {other}")),
        }
        index += 1;
    }
    let tag = tag.ok_or("missing --tag")?;
    let token = std::env::var("GH_TOKEN")
        .or_else(|_| std::env::var("GITHUB_TOKEN"))
        .ok();
    let mut source = GitHubSource::public().with_token(token);
    // The anonymous releases listing is served from a short-lived cache,
    // so a release published seconds ago can be missing from it — the
    // acceptance test runs immediately after publishing. The listing is
    // retried with growing pauses before the publish is declared failed,
    // the same transient tolerance the application's check schedule has.
    let release = {
        let mut found = None;
        for attempt in 1..=VERIFY_LIST_ATTEMPTS {
            let releases = source
                .list_releases()
                .map_err(|error| format!("could not list releases of {repository}: {error}"))?;
            if let Some(entry) = releases.iter().find(|entry| entry.tag_name == tag) {
                found = Some(entry.clone());
                break;
            }
            if attempt < VERIFY_LIST_ATTEMPTS {
                let pause = VERIFY_LIST_PAUSE_SECS * u64::from(attempt);
                println!(
                    "release {tag} is not in the listing yet (attempt \
                     {attempt}/{VERIFY_LIST_ATTEMPTS}); waiting {pause}s for it to settle"
                );
                std::thread::sleep(Duration::from_secs(pause));
            }
        }
        found.ok_or_else(|| {
            format!(
                "release {tag} was not found among the newest {RELEASE_PAGE} releases of \
                 {repository}"
            )
        })?
    };
    // The application prefers the schema-2 manifest and falls back to
    // schema 1; the acceptance check does the same, so a broken v2
    // pair is caught here instead of by the installed base.
    let (manifest_bytes, manifest_signature) = {
        let v2 = source.fetch_asset(&release, MANIFEST_V2_ASSET).ok().zip(
            source
                .fetch_asset(&release, MANIFEST_V2_SIGNATURE_ASSET)
                .ok(),
        );
        match v2 {
            Some((bytes, signature_text)) => (bytes, signature_text),
            None => (
                source
                    .fetch_asset(&release, MANIFEST_ASSET)
                    .map_err(|error| format!("could not fetch the manifest of {tag}: {error}"))?,
                source
                    .fetch_asset(&release, MANIFEST_SIGNATURE_ASSET)
                    .map_err(|error| {
                        format!("could not fetch the manifest signature of {tag}: {error}")
                    })?,
            ),
        }
    };
    let manifest_signature = decode_signature(String::from_utf8_lossy(&manifest_signature).trim())
        .map_err(|problem| format!("the manifest signature of {tag} is malformed: {problem:?}"))?;
    let keyset = npp_updater::keys::VerificationKeyset::embedded();
    let verified_manifest: VerifiedManifest =
        verify_manifest(&manifest_bytes, &manifest_signature, &keyset, &architecture)
            .map_err(|error| format!("the manifest of {tag} failed verification: {error}"))?;
    println!(
        "manifest of {tag} verifies: version {} ({:?} channel), {} bytes, digest {}…",
        verified_manifest.manifest.version,
        verified_manifest.manifest.channel,
        verified_manifest.manifest.package.size,
        &verified_manifest.manifest.package.sha256[..16]
    );
    if verified_manifest.manifest.version != tag.trim_start_matches('v') {
        return Err(format!(
            "the manifest of {tag} claims version {}, which does not match the release tag",
            verified_manifest.manifest.version
        ));
    }

    let notes_bytes = source
        .fetch_asset(&release, NOTES_ASSET)
        .map_err(|error| format!("could not fetch the notes of {tag}: {error}"))?;
    let notes_signature_text = source
        .fetch_asset(&release, NOTES_SIGNATURE_ASSET)
        .map_err(|error| format!("could not fetch the notes signature of {tag}: {error}"))?;
    let notes_signature =
        decode_signature(String::from_utf8_lossy(&notes_signature_text).trim())
            .map_err(|problem| format!("the notes signature of {tag} is malformed: {problem:?}"))?;
    let verified_notes: VerifiedNotes = verify_notes(&notes_bytes, &notes_signature, &keyset)
        .map_err(|error| format!("the notes of {tag} failed verification: {error}"))?;
    if verified_notes.notes.version != verified_manifest.manifest.version {
        return Err(format!(
            "the notes of {tag} describe version {}, but the manifest says {}",
            verified_notes.notes.version, verified_manifest.manifest.version
        ));
    }
    println!("release notes of {tag} verify");

    let package_bytes = npp_updater::download::fetch_small(
        &verified_manifest.manifest.package.url,
        512 * 1024 * 1024,
    )
    .map_err(|error| format!("could not download the package of {tag}: {error}"))?;
    npp_updater::verify::verify_package_hash(&package_bytes, &verified_manifest.manifest)
        .map_err(|error| format!("the package of {tag} failed verification: {error}"))?;
    println!(
        "package of {tag} verifies: {} bytes match the signed digest",
        package_bytes.len()
    );
    Ok(())
}
