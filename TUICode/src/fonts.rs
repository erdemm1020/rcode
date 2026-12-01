//! `rcode --install-font`, using the system's `curl` and `tar`.
use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs};

const RELEASE: &str = "https://github.com/ryanoasis/nerd-fonts/releases/latest/download";

pub const SELECT_HELP: &str = "\
La police est affichée par le terminal : choisissez « JetBrainsMono Nerd Font Mono »
dans ses réglages, puis redémarrez-le.
  Terminal.app     Réglages > Profils > Texte > Police
  iTerm2           Settings > Profiles > Text > Font
  VS Code          \"terminal.integrated.fontFamily\": \"JetBrainsMono Nerd Font Mono\"
  Windows Terminal Paramètres > profil > Apparence > Police
  GNOME Terminal   Préférences > profil > Police personnalisée
  kitty            font_family JetBrainsMono Nerd Font Mono
  Alacritty        [font.normal] family = \"JetBrainsMono Nerd Font Mono\"
Sans cette police, désactivez les icônes : [ui] icons = false.";

#[derive(Clone, Copy, PartialEq)]
pub enum Os {
    Linux,
    MacOs,
    Windows,
}

impl Os {
    pub fn current() -> Self {
        if cfg!(windows) {
            Os::Windows
        } else if cfg!(target_os = "macos") {
            Os::MacOs
        } else {
            Os::Linux
        }
    }
}

pub fn url(os: Os) -> String {
    // Windows' tar cannot always read xz; the zip is much larger.
    let extension = if os == Os::Windows { "zip" } else { "tar.xz" };
    format!("{RELEASE}/JetBrainsMono.{extension}")
}

/// Regular and monospaced variants, with ligatures.
pub fn wanted(file: &str) -> bool {
    file.starts_with("JetBrainsMonoNerdFont") && file.ends_with(".ttf") && !file.contains("Propo")
}

/// Where the current user's fonts go.
pub fn folder(os: Os, var: impl Fn(&str) -> Option<PathBuf>) -> Option<PathBuf> {
    Some(match os {
        Os::MacOs => var("HOME")?.join("Library/Fonts"),
        Os::Windows => var("LOCALAPPDATA")?.join("Microsoft/Windows/Fonts"),
        Os::Linux => var("XDG_DATA_HOME")
            .or_else(|| Some(var("HOME")?.join(".local/share")))?
            .join("fonts/JetBrainsMonoNerdFont"),
    })
}

fn run(command: &mut Command) -> Result<(), String> {
    let name = command.get_program().to_string_lossy().into_owned();
    match command.status() {
        Ok(status) if status.success() => Ok(()),
        Ok(status) => Err(format!("{name} a échoué ({status})")),
        Err(e) => Err(format!("{name} introuvable : {e}")),
    }
}

/// Makes Windows aware of a font file installed for the current user.
fn register(file: &Path) -> Result<(), String> {
    let stem = file.file_stem().unwrap_or_default().to_string_lossy();
    run(Command::new("reg")
        .args(["add", r"HKCU\Software\Microsoft\Windows NT\CurrentVersion\Fonts", "/f", "/v"])
        .arg(format!("{stem} (TrueType)"))
        .arg("/d")
        .arg(file)
        .stdout(std::process::Stdio::null()))
}

fn download_into(os: Os, work: &Path, folder: &Path) -> Result<usize, String> {
    let url = url(os);
    let archive = work.join(url.rsplit('/').next().unwrap_or("font"));
    println!("Téléchargement : {url}");
    run(Command::new("curl")
        .args(["-fL", "--proto", "=https", "--progress-bar", "-o"])
        .arg(&archive)
        .arg(&url))?;
    let extracted = work.join("files");
    let io = |e: std::io::Error| e.to_string();
    fs::create_dir(&extracted).map_err(io)?;
    // On Windows, another `tar` in the PATH may not read zip files.
    let tar = match env::var_os("SystemRoot").filter(|_| os == Os::Windows) {
        Some(root) => PathBuf::from(root).join("System32/tar.exe"),
        None => PathBuf::from("tar"),
    };
    run(Command::new(tar).arg("-xf").arg(&archive).arg("-C").arg(&extracted))?;
    fs::create_dir_all(folder).map_err(io)?;
    let mut count = 0;
    for entry in fs::read_dir(&extracted).map_err(io)? {
        let entry = entry.map_err(io)?;
        let is_file = entry.file_type().map_err(io)?.is_file();
        if !is_file || !entry.file_name().to_str().is_some_and(wanted) {
            continue;
        }
        let installed = folder.join(entry.file_name());
        fs::copy(entry.path(), &installed).map_err(|e| format!("{} : {e}", installed.display()))?;
        if os == Os::Windows {
            register(&installed)?;
        }
        count += 1;
    }
    Ok(count)
}

/// Installs the font for the current user and returns a report.
pub fn install() -> Result<String, String> {
    let os = Os::current();
    let var = |name: &str| env::var_os(name).map(PathBuf::from).filter(|p| p.is_absolute());
    let folder = folder(os, var).ok_or("dossier des polices introuvable")?;
    let nanos = std::time::UNIX_EPOCH.elapsed().map_or(0, |d| d.as_nanos());
    let work = env::temp_dir().join(format!("rcode-font-{}-{nanos}", std::process::id()));
    // `create_dir` fails if someone else made it first.
    fs::create_dir(&work).map_err(|e| e.to_string())?;
    let result = download_into(os, &work, &folder);
    let _ = fs::remove_dir_all(&work);
    let count = result?;
    if count == 0 {
        return Err("aucune police trouvée dans l'archive".into());
    }
    if os == Os::Linux && run(Command::new("fc-cache").arg("-f").arg(&folder)).is_err() {
        println!("fc-cache indisponible : reconnectez-vous pour rafraîchir les polices.");
    }
    Ok(format!("{count} fichiers installés dans {}\n\n{SELECT_HELP}", folder.display()))
}
