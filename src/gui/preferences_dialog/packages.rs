use super::KamafeuStudioApp;
use eframe::egui::{self, RichText};
use sha2::{Digest, Sha256};
use std::io::Read;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

struct PackageOperationProgress {
    package: String,
    action: String,
    stage: Mutex<String>,
    downloaded: AtomicU64,
    total: AtomicU64,
    result: Mutex<Option<Result<String, String>>>,
}

impl PackageOperationProgress {
    fn new(package: &str, action: &str) -> Self {
        Self {
            package: package.to_string(),
            action: action.to_string(),
            stage: Mutex::new("Preparando operação".to_string()),
            downloaded: AtomicU64::new(0),
            total: AtomicU64::new(0),
            result: Mutex::new(None),
        }
    }

    fn set_stage(&self, stage: &str) {
        if let Ok(mut current) = self.stage.lock() {
            *current = stage.to_string();
        }
    }

    fn stage(&self) -> String {
        self.stage
            .lock()
            .map(|stage| stage.clone())
            .unwrap_or_else(|_| "Processando".to_string())
    }
}

static ACTIVE_PACKAGE_OPERATION: std::sync::LazyLock<Mutex<Option<Arc<PackageOperationProgress>>>> =
    std::sync::LazyLock::new(|| Mutex::new(None));

struct Package {
    name: &'static str,
    kind: &'static str,
    author: &'static str,
    license: &'static str,
    url: &'static str,
    downloads_verified: bool,
}

fn download_release_asset(
    url: &str,
    destination: &std::path::Path,
    digest: Option<&str>,
    expected_size: u64,
    progress: &PackageOperationProgress,
) -> Result<(), String> {
    let part = destination.with_extension("download-part");
    progress.set_stage("Baixando pacote");
    progress.downloaded.store(0, Ordering::Relaxed);
    progress.total.store(expected_size, Ordering::Relaxed);
    let mut child = std::process::Command::new("curl")
        .args(["-fL", "--retry", "3", "-o"])
        .arg(&part)
        .arg(url)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|error| error.to_string())?;
    let status = loop {
        if let Ok(metadata) = std::fs::metadata(&part) {
            progress.downloaded.store(metadata.len(), Ordering::Relaxed);
        }
        if let Some(status) = child.try_wait().map_err(|error| error.to_string())? {
            break status;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    };
    if !status.success() {
        let _ = std::fs::remove_file(&part);
        return Err("falha ao baixar o pacote".into());
    }
    let downloaded_size = std::fs::metadata(&part)
        .map_err(|error| error.to_string())?
        .len();
    progress
        .downloaded
        .store(downloaded_size, Ordering::Relaxed);
    if expected_size > 0 && downloaded_size != expected_size {
        let _ = std::fs::remove_file(&part);
        return Err(format!(
            "download incompleto: esperados {} bytes, recebidos {}",
            expected_size, downloaded_size
        ));
    }
    progress.set_stage("Verificando integridade");
    if let Some(expected) = digest.and_then(|value| value.strip_prefix("sha256:")) {
        let mut file = std::fs::File::open(&part).map_err(|error| error.to_string())?;
        let mut hasher = Sha256::new();
        let mut buffer = [0u8; 64 * 1024];
        loop {
            let read = file.read(&mut buffer).map_err(|error| error.to_string())?;
            if read == 0 {
                break;
            }
            hasher.update(&buffer[..read]);
        }
        let actual = format!("{:x}", hasher.finalize());
        if !actual.eq_ignore_ascii_case(expected) {
            let _ = std::fs::remove_file(&part);
            return Err(format!(
                "checksum SHA-256 divergente para {}",
                destination.display()
            ));
        }
    }
    std::fs::rename(&part, destination).map_err(|error| error.to_string())
}

fn install_straycat(
    target_os: usize,
    replace_managed: bool,
    progress: &PackageOperationProgress,
) -> Result<String, String> {
    let platform = match target_os {
        0 => "windows",
        1 => "macos x64",
        2 => "macos arm64",
        _ => "linux",
    };
    let api = "https://api.github.com/repos/UtaUtaUtau/straycat-rs/releases/tags/v1.1.0";
    progress.set_stage("Consultando a versão disponível");
    let response = std::process::Command::new("curl")
        .args(["-fsSL", "-H", "Accept: application/vnd.github+json", api])
        .output()
        .map_err(|e| format!("curl indisponível: {e}"))?;
    if !response.status.success() {
        return Err("não foi possível consultar a release do GitHub".into());
    }
    let json: serde_json::Value = serde_json::from_slice(&response.stdout)
        .map_err(|e| format!("resposta inválida do GitHub: {e}"))?;
    let assets = json["assets"].as_array().ok_or("release sem assets")?;
    let asset = assets
        .iter()
        .find(|asset| {
            let name = asset["name"].as_str().unwrap_or("").to_ascii_lowercase();
            package_asset_platform_score(&name, target_os, "straycat-rs").is_some()
        })
        .ok_or_else(|| format!("nenhum binário compatível com {platform}"))?;
    let url = asset["browser_download_url"]
        .as_str()
        .ok_or("asset sem URL")?;
    let digest = asset["digest"].as_str();
    let size = asset["size"].as_u64().unwrap_or(0);
    let root = crate::drivers::KnownResampler::StraycatRs.recommended_engine_dir();
    recover_managed_backup(&root)?;
    let parent = root.parent().ok_or("diretório de instalação inválido")?;
    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    if root.exists() && (!replace_managed || !root.join(".kamafeu-managed-package").is_file()) {
        return Err("a pasta já existe; o gerenciador não pode sobrescrevê-la".into());
    }
    let staging = prepare_staging(parent, "straycat-rs")?;
    let installed_name = if target_os == 0 {
        "straycat-rs.exe"
    } else {
        "straycat-rs"
    };
    let destination = staging.join(installed_name);
    download_release_asset(url, &destination, digest, size, progress)?;
    progress.set_stage("Preparando instalação");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut p = std::fs::metadata(&destination)
            .map_err(|e| e.to_string())?
            .permissions();
        p.set_mode(0o755);
        std::fs::set_permissions(&destination, p).map_err(|e| e.to_string())?;
    }
    std::fs::write(staging.join(".kamafeu-managed-package"), "straycat-rs\n")
        .map_err(|error| error.to_string())?;
    replace_managed_install(&staging, &root, replace_managed)?;
    Ok(root.join(installed_name).display().to_string())
}

/// Downloads a release asset into Kamafeu's private package directory.  The
/// package catalog contains release pages rather than guessed binary URLs, so
/// this resolves the asset through GitHub's API and selects the platform build
/// before downloading it.
fn install_github_package(
    package: &Package,
    target_os: usize,
    replace_managed: bool,
    progress: &PackageOperationProgress,
) -> Result<String, String> {
    let parts: Vec<&str> = package.url.trim_end_matches('/').split('/').collect();
    let github = parts
        .iter()
        .position(|part| *part == "github.com")
        .ok_or("URL do pacote não é um repositório GitHub")?;
    let owner = parts.get(github + 1).ok_or("proprietário ausente")?;
    let repo = parts.get(github + 2).ok_or("repositório ausente")?;
    let api = if let Some(tag_pos) = parts.iter().position(|part| *part == "tag") {
        let tag = parts.get(tag_pos + 1).ok_or("tag ausente")?;
        format!("https://api.github.com/repos/{owner}/{repo}/releases/tags/{tag}")
    } else {
        format!("https://api.github.com/repos/{owner}/{repo}/releases/latest")
    };
    progress.set_stage("Consultando a versão disponível");
    let response = std::process::Command::new("curl")
        .args(["-fsSL", "-H", "Accept: application/vnd.github+json", &api])
        .output()
        .map_err(|e| format!("curl indisponível: {e}"))?;
    if !response.status.success() {
        return Err("não foi possível consultar a release do pacote".into());
    }
    let json: serde_json::Value = serde_json::from_slice(&response.stdout)
        .map_err(|e| format!("resposta inválida da release: {e}"))?;
    let asset = json["assets"]
        .as_array()
        .and_then(|assets| {
            assets
                .iter()
                .filter_map(|asset| {
                    let name = asset["name"].as_str()?.to_ascii_lowercase();
                    let archive = name.ends_with(".zip")
                        || name.ends_with(".tar.gz")
                        || name.ends_with(".tgz");
                    let direct_binary = name.ends_with(".exe")
                        || (package.name == "macres" && !name.rsplit('/').next()?.contains('.'));
                    package_asset_platform_score(&name, target_os, package.name)
                        .filter(|_| archive || direct_binary)
                        .map(|score| (score, asset))
                })
                .max_by_key(|(score, _)| *score)
                .map(|(_, asset)| asset)
        })
        .ok_or_else(|| format!("nenhum arquivo compatível encontrado para {}", package.name))?;
    let asset_name = asset["name"].as_str().ok_or("asset sem nome")?;
    let asset_url = asset["browser_download_url"]
        .as_str()
        .ok_or("asset sem URL")?;
    let digest = asset["digest"].as_str();
    let size = asset["size"].as_u64().unwrap_or(0);
    let root = package_install_dir(package);
    recover_managed_backup(&root)?;
    let parent = root.parent().ok_or("diretório de instalação inválido")?;
    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    if root.exists() && (!replace_managed || !root.join(".kamafeu-managed-package").is_file()) {
        return Err("a pasta do componente já existe; não será sobrescrita".into());
    }
    let staging = prepare_staging(parent, package.name)?;
    let archive_path = staging.join(asset_name);
    download_release_asset(asset_url, &archive_path, digest, size, progress)?;
    progress.set_stage("Extraindo arquivos");
    let archive_asset = asset_name.ends_with(".zip")
        || asset_name.ends_with(".tar.gz")
        || asset_name.ends_with(".tgz");
    if asset_name.ends_with(".zip") {
        let file = std::fs::File::open(&archive_path).map_err(|e| e.to_string())?;
        let mut archive = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
        archive.extract(&staging).map_err(|e| e.to_string())?;
    } else if archive_asset {
        let status = std::process::Command::new("tar")
            .args(["-xzf"])
            .arg(&archive_path)
            .arg("-C")
            .arg(&staging)
            .status()
            .map_err(|e| e.to_string())?;
        if !status.success() {
            return Err("falha ao extrair o pacote".into());
        }
    } else {
        let executable = if package.name == "macres" {
            match target_os {
                0 => "macres.exe",
                _ => "macres",
            }
        } else {
            asset_name
        };
        let installed_executable = staging.join(executable);
        std::fs::rename(&archive_path, &installed_executable).map_err(|error| error.to_string())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut permissions = std::fs::metadata(&installed_executable)
                .map_err(|error| error.to_string())?
                .permissions();
            permissions.set_mode(0o755);
            std::fs::set_permissions(&installed_executable, permissions)
                .map_err(|error| error.to_string())?;
        }
    }
    std::fs::write(
        staging.join(".kamafeu-managed-package"),
        format!("{}\n", package.name),
    )
    .map_err(|error| error.to_string())?;
    let _ = std::fs::remove_file(&archive_path);
    progress.set_stage("Concluindo instalação");
    replace_managed_install(&staging, &root, replace_managed)?;
    Ok(root.display().to_string())
}

fn replace_managed_install(
    staging: &std::path::Path,
    root: &std::path::Path,
    replace_managed: bool,
) -> Result<(), String> {
    if !root.exists() {
        return std::fs::rename(staging, root).map_err(|error| error.to_string());
    }
    if !replace_managed || !root.join(".kamafeu-managed-package").is_file() {
        return Err("a instalação existente não pertence ao gerenciador".into());
    }
    let parent = root.parent().ok_or("diretório de instalação inválido")?;
    let backup = parent.join(format!(
        ".{}-backup-{}",
        root.file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("package"),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    std::fs::rename(root, &backup).map_err(|error| error.to_string())?;
    if let Err(error) = std::fs::rename(staging, root) {
        let _ = std::fs::rename(&backup, root);
        return Err(error.to_string());
    }
    std::fs::remove_dir_all(&backup).map_err(|error| error.to_string())
}

fn recover_managed_backup(root: &std::path::Path) -> Result<(), String> {
    if root.exists() {
        return Ok(());
    }
    let Some(parent) = root.parent() else {
        return Ok(());
    };
    if !parent.is_dir() {
        return Ok(());
    }
    let prefix = format!(
        ".{}-backup-",
        root.file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("package")
    );
    let backup = std::fs::read_dir(parent)
        .map_err(|error| error.to_string())?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .find(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with(&prefix))
                && path.join(".kamafeu-managed-package").is_file()
        });
    if let Some(backup) = backup {
        std::fs::rename(backup, root).map_err(|error| error.to_string())?;
    }
    Ok(())
}

fn copy_dir_recursive(src: &std::path::Path, dst: &std::path::Path) -> Result<(), String> {
    std::fs::create_dir_all(dst).map_err(|e| e.to_string())?;
    for entry in std::fs::read_dir(src).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let file_type = entry.file_type().map_err(|e| e.to_string())?;
        let dest_path = dst.join(entry.file_name());
        if file_type.is_dir() {
            copy_dir_recursive(&entry.path(), &dest_path)?;
        } else if file_type.is_file() {
            std::fs::copy(entry.path(), &dest_path).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

fn classify_extracted_dir(dir: &std::path::Path) -> &'static str {
    if dir.join("cantor.toml").is_file() || dir.join("kamafeu_voicebank.json").is_file() {
        return "voicebank_kfv2";
    }
    if dir.join("dsconfig.yaml").is_file() || dir.join("configs/dsconfig.yaml").is_file() {
        return "voicebank_diffsinger";
    }
    if dir.join("oto.ini").is_file() {
        return "voicebank_utau";
    }
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("wasm"))
                || p.file_name().is_some_and(|n| n == "extension.toml")
            {
                return "wasm_extension";
            }
            if p.is_dir() && p.join("oto.ini").is_file() {
                return "voicebank_utau";
            }
        }
    }
    "engine"
}

pub fn install_local_package_into(
    source_path: &std::path::Path,
    base_root: &std::path::Path,
    replace_managed: bool,
) -> Result<(String, std::path::PathBuf), String> {
    if !source_path.exists() {
        return Err(format!(
            "Caminho de pacote não encontrado: {}",
            source_path.display()
        ));
    }
    let stem = source_path
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("pacote")
        .to_string();

    if source_path.is_file() {
        let ext = source_path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if ext == "kfv" {
            let bank = crate::voicebank::native::NativeBank::load_path(source_path)?;
            let singers_dir = base_root.join("singers");
            std::fs::create_dir_all(&singers_dir).map_err(|e| e.to_string())?;
            let dest = singers_dir.join(
                source_path
                    .file_name()
                    .ok_or("nome de arquivo .kfv inválido")?,
            );
            std::fs::copy(source_path, &dest).map_err(|e| e.to_string())?;
            return Ok((
                format!("Voicebank KFV 2 ({})", bank.manifest.display_name),
                dest,
            ));
        }
        if ext == "wasm" {
            let ext_parent = base_root.join("extensions");
            std::fs::create_dir_all(&ext_parent).map_err(|e| e.to_string())?;
            let target_dir = ext_parent.join(&stem);
            recover_managed_backup(&target_dir)?;
            let staging = prepare_staging(&ext_parent, &stem)?;
            let file_name = source_path.file_name().ok_or("nome .wasm inválido")?;
            std::fs::copy(source_path, staging.join(file_name)).map_err(|e| e.to_string())?;
            std::fs::write(
                staging.join(".kamafeu-managed-package"),
                format!("{stem}\n"),
            )
            .map_err(|e| e.to_string())?;
            replace_managed_install(&staging, &target_dir, replace_managed)?;
            return Ok(("Extensão WASM".to_string(), target_dir));
        }
        if ext == "zip" {
            let temp_extract = prepare_staging(base_root, &format!("{stem}-inspect"))?;
            let file = std::fs::File::open(source_path).map_err(|e| e.to_string())?;
            let mut archive = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
            archive.extract(&temp_extract).map_err(|e| e.to_string())?;
            let category = classify_extracted_dir(&temp_extract);
            let subdir = match category {
                "voicebank_kfv2" | "voicebank_diffsinger" | "voicebank_utau" => "singers",
                "wasm_extension" => "extensions",
                _ => "engines",
            };
            let parent = base_root.join(subdir);
            std::fs::create_dir_all(&parent).map_err(|e| e.to_string())?;
            let target_dir = parent.join(&stem);
            recover_managed_backup(&target_dir)?;
            std::fs::write(
                temp_extract.join(".kamafeu-managed-package"),
                format!("{stem}\n"),
            )
            .map_err(|e| e.to_string())?;
            replace_managed_install(&temp_extract, &target_dir, replace_managed)?;
            return Ok((category.to_string(), target_dir));
        }
        let engines_parent = base_root.join("engines");
        std::fs::create_dir_all(&engines_parent).map_err(|e| e.to_string())?;
        let target_dir = engines_parent.join(&stem);
        recover_managed_backup(&target_dir)?;
        let staging = prepare_staging(&engines_parent, &stem)?;
        let file_name = source_path.file_name().ok_or("nome de binário inválido")?;
        let installed_bin = staging.join(file_name);
        std::fs::copy(source_path, &installed_bin).map_err(|e| e.to_string())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if let Ok(meta) = std::fs::metadata(&installed_bin) {
                let mut perms = meta.permissions();
                perms.set_mode(0o755);
                let _ = std::fs::set_permissions(&installed_bin, perms);
            }
        }
        std::fs::write(
            staging.join(".kamafeu-managed-package"),
            format!("{stem}\n"),
        )
        .map_err(|e| e.to_string())?;
        replace_managed_install(&staging, &target_dir, replace_managed)?;
        return Ok(("Engine / Resampler".to_string(), target_dir));
    }

    let category = classify_extracted_dir(source_path);
    let subdir = match category {
        "voicebank_kfv2" | "voicebank_diffsinger" | "voicebank_utau" => "singers",
        "wasm_extension" => "extensions",
        _ => "engines",
    };
    let parent = base_root.join(subdir);
    std::fs::create_dir_all(&parent).map_err(|e| e.to_string())?;
    let dir_name = source_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("pacote");
    let target_dir = parent.join(dir_name);
    recover_managed_backup(&target_dir)?;
    let staging = prepare_staging(&parent, dir_name)?;
    copy_dir_recursive(source_path, &staging)?;
    std::fs::write(
        staging.join(".kamafeu-managed-package"),
        format!("{dir_name}\n"),
    )
    .map_err(|e| e.to_string())?;
    replace_managed_install(&staging, &target_dir, replace_managed)?;
    Ok((category.to_string(), target_dir))
}

fn prepare_staging(
    parent: &std::path::Path,
    package_name: &str,
) -> Result<std::path::PathBuf, String> {
    let staging = parent.join(format!(".{package_name}-install-staging"));
    if staging.exists() {
        std::fs::remove_dir_all(&staging).map_err(|error| error.to_string())?;
    }
    std::fs::create_dir_all(&staging).map_err(|error| error.to_string())?;
    Ok(staging)
}

fn package_asset_platform_score(name: &str, target_os: usize, package_name: &str) -> Option<u8> {
    let contains_any = |terms: &[&str]| terms.iter().any(|term| name.contains(term));
    let os_matches = match target_os {
        0 => contains_any(&["windows", "win64", "win-"]),
        1 | 2 => contains_any(&["macos", "darwin", "osx", "mac-os", "mac64"]),
        _ => contains_any(&["linux", "ubuntu", "linux64"]),
    };
    if !os_matches {
        return None;
    }

    let is_arm = contains_any(&["arm64", "aarch64", "apple-silicon", "arm64e"]);
    let is_x64 = contains_any(&[
        "x64", "x86_64", "amd64", "intel", "win64", "mac64", "linux64",
    ]);
    let arch_matches = match target_os {
        2 => is_arm && !is_x64,
        0 | 1 | 3 => is_x64 && !is_arm,
        _ => false,
    };
    let arch_unspecified_is_supported = package_name == "Organum" && matches!(target_os, 0 | 2 | 3);
    (arch_matches || arch_unspecified_is_supported && !is_arm && !is_x64).then_some(1)
}

fn package_platform_supported(package: &Package, target_os: usize) -> bool {
    package.downloads_verified
        && !((package.name == "macres" && target_os == 2)
            || (package.name == "Organum" && target_os == 1))
}

fn package_install_dir(package: &Package) -> std::path::PathBuf {
    match package.kind {
        "Resampler" => crate::drivers::KnownResampler::recommended_install_dir()
            .join(package.name.to_ascii_lowercase()),
        _ => crate::drivers::KnownResampler::recommended_install_dir()
            .parent()
            .unwrap_or_else(|| std::path::Path::new("."))
            .join("packages")
            .join(package.name.to_ascii_lowercase()),
    }
}

fn remove_package(package: &Package) -> Result<(), String> {
    let root = package_install_dir(package);
    recover_managed_backup(&root)?;
    if !root.join(".kamafeu-managed-package").is_file() {
        return Err("o componente não foi instalado pelo gerenciador do Kamafeu".into());
    }
    if !root.exists() {
        return Ok(());
    }
    std::fs::remove_dir_all(&root)
        .map_err(|error| format!("não foi possível remover {}: {error}", root.display()))
}

fn start_package_operation(package: &'static Package, action: &'static str, target_os: usize) {
    let progress = Arc::new(PackageOperationProgress::new(package.name, action));
    if let Ok(mut active) = ACTIVE_PACKAGE_OPERATION.lock() {
        if active.as_ref().is_some_and(|task| {
            task.result
                .lock()
                .map(|result| result.is_none())
                .unwrap_or(true)
        }) {
            return;
        }
        *active = Some(progress.clone());
    } else {
        return;
    }

    std::thread::spawn(move || {
        let result = match action {
            "remove" => {
                progress.set_stage("Removendo componente");
                remove_package(package).map(|()| format!("Removido: {}", package.name))
            }
            "update" | "install" if package.name == "straycat-rs" => {
                install_straycat(target_os, action == "update", &progress)
            }
            "update" | "install" => {
                install_github_package(package, target_os, action == "update", &progress)
            }
            _ => Err("operação desconhecida".to_string()),
        }
        .map(|path| {
            if action == "remove" {
                path
            } else {
                format!(
                    "{}: {path}",
                    if action == "update" {
                        "Atualizado"
                    } else {
                        "Instalado"
                    }
                )
            }
        });
        if let Ok(mut stored) = progress.result.lock() {
            *stored = Some(result);
        }
    });
}

fn package_operation_busy() -> bool {
    ACTIVE_PACKAGE_OPERATION
        .lock()
        .ok()
        .and_then(|active| active.clone())
        .is_some_and(|task| {
            task.result
                .lock()
                .map(|result| result.is_none())
                .unwrap_or(true)
        })
}

fn show_package_operation_progress(ctx: &egui::Context) {
    let progress = ACTIVE_PACKAGE_OPERATION
        .lock()
        .ok()
        .and_then(|active| active.clone());
    let Some(progress) = progress else { return };
    let result = progress
        .result
        .lock()
        .ok()
        .and_then(|result| result.clone());
    let completed = result.is_some();
    egui::Window::new("Pacote do Kamafeu")
        .id(egui::Id::new("kamafeu_package_operation_progress"))
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
        .fixed_size(egui::vec2(390.0, 170.0))
        .show(ctx, |ui| {
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.set_width(350.0);
                ui.horizontal(|ui| {
                    if completed {
                        let ok = result.as_ref().is_some_and(Result::is_ok);
                        ui.label(
                            RichText::new(if ok { "✓" } else { "!" })
                                .size(24.0)
                                .strong()
                                .color(if ok {
                                    egui::Color32::from_rgb(100, 205, 145)
                                } else {
                                    ui.visuals().error_fg_color
                                }),
                        );
                    } else {
                        ui.spinner();
                    }
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new(format!("{} · {}", progress.action, progress.package))
                                .strong(),
                        );
                        ui.label(progress.stage());
                    });
                });
                ui.add_space(10.0);
                let total = progress.total.load(Ordering::Relaxed);
                let downloaded = progress.downloaded.load(Ordering::Relaxed);
                let ratio = if total == 0 {
                    if completed {
                        1.0
                    } else {
                        0.03
                    }
                } else {
                    (downloaded as f32 / total as f32).clamp(0.0, 1.0)
                };
                let progress_text = if total == 0 {
                    "Preparando…".to_string()
                } else {
                    format!("{} / {}", format_bytes(downloaded), format_bytes(total))
                };
                ui.add(egui::ProgressBar::new(ratio).text(progress_text));
                ui.add_space(8.0);
                if let Some(result) = result {
                    match result {
                        Ok(message) => {
                            ui.label(message);
                        }
                        Err(error) => {
                            ui.colored_label(ui.visuals().error_fg_color, error);
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Fechar").clicked() {
                            if let Ok(mut active) = ACTIVE_PACKAGE_OPERATION.lock() {
                                if active
                                    .as_ref()
                                    .is_some_and(|task| Arc::ptr_eq(task, &progress))
                                {
                                    *active = None;
                                }
                            }
                        }
                    });
                } else {
                    ctx.request_repaint_after(std::time::Duration::from_millis(100));
                }
            });
        });
}

fn format_bytes(bytes: u64) -> String {
    if bytes < 1024 * 1024 {
        format!("{:.0} KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}

const PACKAGES: &[Package] = &[
    Package {
        name: "catalina",
        kind: "Resampler",
        author: "Studio Pomar",
        license: "MIT",
        url: "https://github.com/studiopomar/kamafeu-catalina/releases",
        downloads_verified: true,
    },
    Package {
        name: "tainah-neural",
        kind: "Resampler",
        author: "Studio Pomar",
        license: "MIT",
        url: "https://github.com/studiopomar/tainah-neural/releases",
        downloads_verified: true,
    },
    Package {
        name: "kamafeu-tui",
        kind: "Tool",
        author: "Studio Pomar",
        license: "MIT",
        url: "https://github.com/studiopomar/kamafeu-tui/releases",
        downloads_verified: true,
    },
    Package {
        name: "straycat-rs",
        kind: "Resampler",
        author: "UtaUtaUtau",
        license: "Ver licença",
        url: "https://github.com/UtaUtaUtau/straycat-rs/releases/tag/v1.1.0",
        downloads_verified: true,
    },
    Package {
        name: "macres",
        kind: "Resampler",
        author: "titinko",
        license: "Consulte LICENSE",
        url: "https://github.com/titinko/macres/releases/tag/v0.2.1",
        downloads_verified: true,
    },
    Package {
        name: "Organum",
        kind: "Resampler",
        author: "KakouLabs",
        license: "Consulte LICENSE",
        url: "https://github.com/KakouLabs/Organum/releases/tag/v0.0.8",
        downloads_verified: true,
    },
];

impl KamafeuStudioApp {
    pub(crate) fn show_packages_window(&mut self, ctx: &egui::Context) {
        show_package_operation_progress(ctx);
        if !self.packages_window_open {
            return;
        }
        let mut open = true;
        ctx.show_viewport_immediate(
            egui::ViewportId::from_hash_of("kamafeu_packages_viewport"),
            egui::ViewportBuilder::default()
                .with_title("Packages - Kamafeu Studio")
                .with_inner_size([1080.0, 700.0])
                .with_min_inner_size([760.0, 480.0]),
            |ctx, _| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    self.render_packages_tab(ui);
                });
                if ctx.input(|i| i.viewport().close_requested()) {
                    open = false;
                }
            },
        );
        self.packages_window_open = open;
    }

    pub(super) fn render_packages_tab(&mut self, ui: &mut egui::Ui) {
        let lang = self.config.language;
        ui.heading(lang.tr("Pacotes adicionais", "Additional packages"));
        ui.label(lang.tr(
            "Instale ou remova ferramentas e resamplers opcionais. Os arquivos ficam em uma pasta de usuário que o Kamafeu reconhece.",
            "Install or remove optional tools and resamplers. Files stay in a user folder recognized by Kamafeu.",
        ));
        ui.horizontal(|ui| {
            ui.label(lang.tr("Sistema operacional:", "Operating system:"));
            let options = ["Windows", "macOS Intel", "macOS Apple Silicon", "Linux"];
            egui::ComboBox::from_id_salt("packages_target_os")
                .selected_text(options[self.packages_target_os.min(options.len() - 1)])
                .show_ui(ui, |ui| {
                    for (idx, label) in options.iter().enumerate() {
                        ui.selectable_value(&mut self.packages_target_os, idx, *label);
                    }
                });
        });
        ui.horizontal(|ui| {
            ui.label(lang.tr("Buscar:", "Search:"));
            ui.add_sized(
                [260.0, 22.0],
                egui::TextEdit::singleline(&mut self.packages_search),
            );
            if ui
                .button(lang.tr("Atualizar lista", "Refresh list"))
                .clicked()
            {
                self.packages_search.clear();
            }
            if ui
                .button(lang.tr(
                    "Instalar de arquivo (.kfv/.zip/.wasm)...",
                    "Install from file (.kfv/.zip/.wasm)...",
                ))
                .clicked()
            {
                if let Some(chosen) = crate::dialogs::FileDialog::new()
                    .set_title("Selecionar pacote (.kfv, .zip, .wasm ou binário)")
                    .pick_file()
                {
                    let base_root = crate::drivers::KnownResampler::recommended_install_dir()
                        .parent()
                        .map(std::path::Path::to_path_buf)
                        .unwrap_or_else(|| std::path::PathBuf::from("."));
                    match install_local_package_into(&chosen, &base_root, true) {
                        Ok((kind, dest)) => {
                            if kind.starts_with("voicebank") || kind.starts_with("Voicebank") {
                                if let Some(parent) =
                                    dest.parent().map(std::path::Path::to_path_buf)
                                {
                                    if !self.config.singers_paths.contains(&parent) {
                                        self.config.singers_paths.push(parent);
                                    }
                                    self.singers_list = crate::oto::SingerScanner::scan_directories(
                                        &self.config.singers_paths,
                                    );
                                }
                            }
                            self.transport_state.status_message =
                                format!("Pacote instalado ({kind}): {}", dest.display());
                        }
                        Err(err) => {
                            self.transport_state.status_message =
                                format!("Falha ao instalar pacote: {err}");
                        }
                    }
                }
            }
            if ui
                .button(lang.tr("Instalar de pasta...", "Install from folder..."))
                .clicked()
            {
                if let Some(chosen) = crate::dialogs::FileDialog::new()
                    .set_title("Selecionar pasta de pacote (Voicebank, Engine ou Extensão)")
                    .pick_folder()
                {
                    let base_root = crate::drivers::KnownResampler::recommended_install_dir()
                        .parent()
                        .map(std::path::Path::to_path_buf)
                        .unwrap_or_else(|| std::path::PathBuf::from("."));
                    match install_local_package_into(&chosen, &base_root, true) {
                        Ok((kind, dest)) => {
                            if kind.starts_with("voicebank") || kind.starts_with("Voicebank") {
                                if let Some(parent) =
                                    dest.parent().map(std::path::Path::to_path_buf)
                                {
                                    if !self.config.singers_paths.contains(&parent) {
                                        self.config.singers_paths.push(parent);
                                    }
                                    self.singers_list = crate::oto::SingerScanner::scan_directories(
                                        &self.config.singers_paths,
                                    );
                                }
                            }
                            self.transport_state.status_message =
                                format!("Pasta de pacote instalada ({kind}): {}", dest.display());
                        }
                        Err(err) => {
                            self.transport_state.status_message =
                                format!("Falha ao instalar pasta: {err}");
                        }
                    }
                }
            }
        });
        ui.separator();
        egui::ScrollArea::vertical()
            .max_height(560.0)
            .show(ui, |ui| {
                for (kind, title) in [
                    ("Tool", lang.tr("FERRAMENTAS", "TOOLS")),
                    ("Resampler", lang.tr("RESAMPLERS", "RESAMPLERS")),
                ] {
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new(title)
                            .strong()
                            .color(ui.visuals().hyperlink_color),
                    );
                    egui::Grid::new(("packages_table", kind))
                        .num_columns(6)
                        .striped(true)
                        .min_col_width(90.0)
                        .spacing([16.0, 8.0])
                        .show(ui, |ui| {
                            for (heading, width) in [
                                (lang.tr("ID", "ID"), 170.0),
                                (lang.tr("Tipo", "Type"), 90.0),
                                (lang.tr("Desenvolvedor", "Developer"), 130.0),
                                (lang.tr("Licença", "License"), 130.0),
                                (lang.tr("Compatibilidade", "Compatibility"), 180.0),
                                (lang.tr("Ação", "Action"), 90.0),
                            ] {
                                ui.add_sized(
                                    [width, 22.0],
                                    egui::Label::new(RichText::new(heading).strong()),
                                );
                            }
                            ui.end_row();

                            for package in
                                PACKAGES.iter().filter(|package| {
                                    package.kind == kind
                                        && (self.packages_search.trim().is_empty()
                                            || package.name.to_ascii_lowercase().contains(
                                                &self.packages_search.to_ascii_lowercase(),
                                            )
                                            || package.author.to_ascii_lowercase().contains(
                                                &self.packages_search.to_ascii_lowercase(),
                                            ))
                                })
                            {
                                ui.add_sized(
                                    [170.0, 24.0],
                                    egui::Label::new(RichText::new(package.name).strong()),
                                );
                                ui.add_sized([90.0, 24.0], egui::Label::new(package.kind));
                                ui.add_sized([130.0, 24.0], egui::Label::new(package.author));
                                ui.add_sized([130.0, 24.0], egui::Label::new(package.license));
                                let supported =
                                    package_platform_supported(package, self.packages_target_os);
                                let compatibility = if !supported {
                                    lang.tr(
                                        "Sem pacote para esta arquitetura",
                                        "No package for this architecture",
                                    )
                                } else {
                                    lang.tr("Download disponível", "Download available")
                                };
                                ui.add_sized(
                                    [180.0, 24.0],
                                    egui::Label::new(RichText::new(compatibility).italics()).wrap(),
                                );
                                let package_dir = package_install_dir(package);
                                let installed =
                                    package_dir.join(".kamafeu-managed-package").is_file();
                                let existing_external = package_dir.is_dir() && !installed;
                                let mut operation = None;
                                ui.horizontal(|ui| {
                                    if installed {
                                        if ui
                                            .add_enabled(
                                                supported && !package_operation_busy(),
                                                egui::Button::new(lang.tr("Atualizar", "Update")),
                                            )
                                            .clicked()
                                        {
                                            operation = Some("update");
                                        }
                                        if ui
                                            .add_enabled(
                                                !package_operation_busy(),
                                                egui::Button::new(lang.tr("Remover", "Remove")),
                                            )
                                            .clicked()
                                        {
                                            operation = Some("remove");
                                        }
                                    } else {
                                        let action = if existing_external {
                                            lang.tr("Já instalado", "Already installed")
                                        } else {
                                            lang.tr("Instalar", "Install")
                                        };
                                        if ui
                                            .add_enabled(
                                                supported
                                                    && !existing_external
                                                    && !package_operation_busy(),
                                                egui::Button::new(action),
                                            )
                                            .clicked()
                                        {
                                            operation = Some("install");
                                        }
                                    }
                                });
                                if let Some(operation) = operation {
                                    start_package_operation(
                                        package,
                                        operation,
                                        self.packages_target_os,
                                    );
                                }
                                ui.end_row();
                            }
                        });
                }
            });
        ui.separator();
        let install_root = crate::drivers::KnownResampler::recommended_install_dir()
            .parent()
            .map(std::path::Path::to_path_buf);
        ui.horizontal_wrapped(|ui| {
            ui.label(lang.tr("Pasta de instalação:", "Install location:"));
            ui.monospace(
                install_root
                    .as_deref()
                    .map(|p| p.display().to_string())
                    .unwrap_or_else(|| "indisponível".into()),
            );
            ui.label(RichText::new(lang.tr("Pronto", "Ready")).color(ui.visuals().hyperlink_color));
        });
    }
}

#[cfg(test)]
mod package_install_tests {
    use super::{
        package_asset_platform_score, prepare_staging, recover_managed_backup,
        replace_managed_install,
    };

    #[test]
    fn update_swaps_only_a_managed_install() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("resampler");
        let staging = temp.path().join(".resampler-install-staging");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join(".kamafeu-managed-package"), "resampler").unwrap();
        std::fs::write(root.join("version"), "old").unwrap();
        std::fs::create_dir_all(&staging).unwrap();
        std::fs::write(staging.join(".kamafeu-managed-package"), "resampler").unwrap();
        std::fs::write(staging.join("version"), "new").unwrap();

        replace_managed_install(&staging, &root, true).unwrap();

        assert_eq!(
            std::fs::read_to_string(root.join("version")).unwrap(),
            "new"
        );
        assert!(!staging.exists());
        assert_eq!(std::fs::read_dir(temp.path()).unwrap().count(), 1);
    }

    #[test]
    fn update_preserves_an_unmanaged_install() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("resampler");
        let staging = temp.path().join(".resampler-install-staging");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("user-file"), "keep").unwrap();
        std::fs::create_dir_all(&staging).unwrap();
        std::fs::write(staging.join("new-file"), "new").unwrap();

        assert!(replace_managed_install(&staging, &root, true).is_err());
        assert_eq!(
            std::fs::read_to_string(root.join("user-file")).unwrap(),
            "keep"
        );
    }

    #[test]
    fn interrupted_update_restores_the_managed_backup() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("resampler");
        let backup = temp.path().join(".resampler-backup-interrupted");
        std::fs::create_dir_all(&backup).unwrap();
        std::fs::write(backup.join(".kamafeu-managed-package"), "resampler").unwrap();
        std::fs::write(backup.join("version"), "old").unwrap();

        recover_managed_backup(&root).unwrap();

        assert_eq!(
            std::fs::read_to_string(root.join("version")).unwrap(),
            "old"
        );
        assert!(!backup.exists());
    }

    #[test]
    fn retry_discards_a_partial_download_from_an_interrupted_install() {
        let temp = tempfile::tempdir().unwrap();
        let staging = temp.path().join(".component-install-staging");
        std::fs::create_dir_all(&staging).unwrap();
        std::fs::write(staging.join("asset.download-part"), "partial").unwrap();

        let restarted = prepare_staging(temp.path(), "component").unwrap();

        assert_eq!(std::fs::read_dir(restarted).unwrap().count(), 0);
    }

    #[test]
    fn platform_asset_selection_separates_macos_architectures() {
        assert!(package_asset_platform_score("tool-macos-x64.tar.gz", 1, "tool").is_some());
        assert!(package_asset_platform_score("tool-macos-arm64.tar.gz", 2, "tool").is_some());
        assert!(package_asset_platform_score("tool-macos-arm64.tar.gz", 1, "tool").is_none());
        assert!(package_asset_platform_score("tool-macos-x64.tar.gz", 2, "tool").is_none());
        assert!(package_asset_platform_score("tool-windows-x64.zip", 0, "tool").is_some());
        assert!(package_asset_platform_score("tool-linux-x64.tar.gz", 3, "tool").is_some());
        assert!(package_asset_platform_score("straycat-rs-osx-arm64", 2, "straycat-rs").is_some());
        assert!(
            package_asset_platform_score("straycat-rs-win-x64.exe", 0, "straycat-rs").is_some()
        );
        assert!(package_asset_platform_score("macres_mac64", 1, "macres").is_some());
        assert!(package_asset_platform_score("organum-linux-cpu.tar.gz", 3, "Organum").is_some());
        assert!(package_asset_platform_score("organum-macos-cpu.tar.gz", 2, "Organum").is_some());
        assert!(package_asset_platform_score("organum-macos-cpu.tar.gz", 1, "Organum").is_none());
    }

    #[test]
    fn install_local_package_handles_wasm_and_voicebank_directory_atomically() {
        use super::install_local_package_into;
        let temp = tempfile::tempdir().unwrap();
        let base_root = temp.path().join("managed_root");
        let wasm_file = temp.path().join(" vibrato_helper.wasm");
        std::fs::write(&wasm_file, b"\0asm\x01\0\0\0").unwrap();

        let (kind, installed_wasm) =
            install_local_package_into(&wasm_file, &base_root, true).unwrap();
        assert_eq!(kind, "Extensão WASM");
        assert!(installed_wasm.join(".kamafeu-managed-package").is_file());

        let vb_src = temp.path().join("TestSinger");
        std::fs::create_dir_all(&vb_src).unwrap();
        std::fs::write(vb_src.join("oto.ini"), "a.wav=a,0,10,20,5,5\n").unwrap();
        let (vb_kind, installed_vb) =
            install_local_package_into(&vb_src, &base_root, true).unwrap();
        assert_eq!(vb_kind, "voicebank_utau");
        assert!(installed_vb.join("oto.ini").is_file());
        assert!(installed_vb.join(".kamafeu-managed-package").is_file());
    }
}
