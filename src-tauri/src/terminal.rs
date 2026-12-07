//! «Abrir en Terminal»: abre la terminal del sistema en una carpeta.
//!
//! - Windows: Windows Terminal (`wt.exe`) si está, como el Explorador de
//!   Windows 11; si no, PowerShell 7 (`pwsh`), Windows PowerShell y, por
//!   último, `cmd.exe`, cada uno en su propia consola.
//! - Linux: la terminal de `$TERMINAL` si está definida, la propia del
//!   escritorio (GNOME, KDE, XFCE…), la predeterminada del sistema
//!   (`xdg-terminal-exec`, `x-terminal-emulator`) y una lista de terminales
//!   conocidas. A cada una se le pasa la carpeta con su opción propia y,
//!   además, se arranca dentro de ella, por si alguna ignora la opción.

use std::{
    path::Path,
    process::{Command, Stdio},
};

use crate::error::AppError;

#[derive(Debug, Clone, PartialEq, Eq)]
struct Candidate {
    program: String,
    args: Vec<String>,
}

impl Candidate {
    fn new(program: &str, args: Vec<String>) -> Self {
        Self { program: program.to_string(), args }
    }
}

pub fn open_terminal(dir: &Path) -> Result<(), AppError> {
    let meta = std::fs::metadata(dir).map_err(|e| AppError::from_io(e, dir))?;
    if !meta.is_dir() {
        return Err(AppError::NotADirectory(dir.display().to_string()));
    }
    open_impl(dir)
}

/// Arranca el programa dentro de `dir` sin esperar a que termine. `Ok(false)`
/// si el programa no existe (se prueba el siguiente).
fn spawn_in(candidate: &Candidate, dir: &Path, configure: impl FnOnce(&mut Command)) -> Result<bool, AppError> {
    let mut command = Command::new(&candidate.program);
    command
        .args(&candidate.args)
        .current_dir(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    configure(&mut command);
    match command.spawn() {
        Ok(mut child) => {
            // Se recoge al terminar para no dejar procesos zombi.
            std::thread::spawn(move || {
                let _ = child.wait();
            });
            Ok(true)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(AppError::Io(format!("No se pudo abrir la terminal «{}»: {e}", candidate.program))),
    }
}

// --- Windows ------------------------------------------------------------------------------

/// Windows Terminal separa sus subórdenes con «;»: dentro de una ruta hay que escaparlo.
#[cfg_attr(not(windows), allow(dead_code))]
fn wt_dir_arg(dir: &Path) -> String {
    dir.display().to_string().replace(';', "\\;")
}

#[cfg_attr(not(windows), allow(dead_code))]
fn windows_candidates(dir: &Path) -> Vec<Candidate> {
    vec![
        Candidate::new("wt.exe", vec!["-d".into(), wt_dir_arg(dir)]),
        Candidate::new("pwsh.exe", vec!["-NoLogo".into()]),
        Candidate::new("powershell.exe", vec!["-NoLogo".into()]),
        Candidate::new("cmd.exe", vec![]),
    ]
}

#[cfg(windows)]
fn open_impl(dir: &Path) -> Result<(), AppError> {
    use std::os::windows::process::CommandExt;
    // Las consolas necesitan una ventana propia: la app no tiene consola.
    const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;
    for candidate in windows_candidates(dir) {
        let console = candidate.program != "wt.exe";
        let launched = spawn_in(&candidate, dir, |c| {
            if console {
                c.creation_flags(CREATE_NEW_CONSOLE);
                // Con consola propia la entrada y la salida son las de esa consola.
                c.stdin(Stdio::inherit()).stdout(Stdio::inherit()).stderr(Stdio::inherit());
            }
        })?;
        if launched {
            return Ok(());
        }
    }
    Err(AppError::Io("No se encontró ninguna terminal (Windows Terminal, PowerShell ni cmd).".into()))
}

// --- Linux --------------------------------------------------------------------------------

/// Terminales conocidas con la opción que usa cada una para la carpeta inicial.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn known_terminal(name: &str, dir: &str) -> Option<Candidate> {
    let eq = |flag: &str| vec![format!("{flag}={dir}")];
    let sep = |flag: &str| vec![flag.to_string(), dir.to_string()];
    let args = match name {
        "ptyxis" => vec!["--new-window".to_string(), "--working-directory".to_string(), dir.to_string()],
        "gnome-terminal" | "kgx" | "xfce4-terminal" | "mate-terminal" | "lxterminal" | "tilix" | "terminator"
        | "foot" | "qterminal" | "deepin-terminal" => eq("--working-directory"),
        "konsole" => sep("--workdir"),
        "alacritty" => sep("--working-directory"),
        "kitty" => sep("--directory"),
        "wezterm" => vec!["start".to_string(), "--cwd".to_string(), dir.to_string()],
        "cosmic-term" | "xterm" | "urxvt" | "st" | "xdg-terminal-exec" | "x-terminal-emulator" => vec![],
        _ => return None,
    };
    Some(Candidate::new(name, args))
}

/// Orden de preferencia: `$TERMINAL`, la del escritorio, la predeterminada del
/// sistema y el resto de conocidas. Sin repetidos.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn linux_candidates(dir: &Path, desktops: &[String], env_terminal: Option<&str>) -> Vec<Candidate> {
    let dir = dir.display().to_string();
    let mut names: Vec<String> = Vec::new();
    if let Some(term) = env_terminal.map(str::trim).filter(|t| !t.is_empty()) {
        names.push(term.to_string());
    }
    let has = |d: &str| desktops.iter().any(|x| x == d);
    if has("kde") {
        names.push("konsole".into());
    }
    if has("xfce") {
        names.push("xfce4-terminal".into());
    }
    if has("mate") {
        names.push("mate-terminal".into());
    }
    if has("lxqt") {
        names.push("qterminal".into());
    }
    if has("lxde") {
        names.push("lxterminal".into());
    }
    if has("cosmic") {
        names.push("cosmic-term".into());
    }
    if has("deepin") {
        names.push("deepin-terminal".into());
    }
    if has("gnome") || has("ubuntu") || has("unity") || has("budgie") || has("pantheon") || has("x-cinnamon") || has("cinnamon") {
        // Ubuntu 25.04+ trae Ptyxis; las anteriores, GNOME Terminal; GNOME puro, Consola (kgx).
        names.extend(["ptyxis", "gnome-terminal", "kgx"].map(String::from));
    }
    names.extend(["xdg-terminal-exec", "x-terminal-emulator"].map(String::from));
    names.extend(
        [
            "ptyxis",
            "gnome-terminal",
            "kgx",
            "konsole",
            "xfce4-terminal",
            "mate-terminal",
            "tilix",
            "terminator",
            "lxterminal",
            "qterminal",
            "alacritty",
            "kitty",
            "wezterm",
            "foot",
            "cosmic-term",
            "deepin-terminal",
            "urxvt",
            "st",
            "xterm",
        ]
        .map(String::from),
    );

    let mut seen = std::collections::HashSet::new();
    names
        .into_iter()
        .filter(|n| seen.insert(n.clone()))
        // $TERMINAL puede ser una terminal desconocida: se abre sin opciones, dentro de la carpeta.
        .map(|n| known_terminal(&n, &dir).unwrap_or_else(|| Candidate::new(&n, vec![])))
        .collect()
}

#[cfg(target_os = "linux")]
fn open_impl(dir: &Path) -> Result<(), AppError> {
    let env_terminal = std::env::var("TERMINAL").ok();
    let candidates = linux_candidates(dir, &crate::xdg::current_desktops(), env_terminal.as_deref());
    for candidate in candidates {
        if crate::xdg::find_program(&candidate.program).is_none() {
            continue;
        }
        if spawn_in(&candidate, dir, |_| {})? {
            return Ok(());
        }
    }
    Err(AppError::Io(
        "No se encontró ninguna terminal instalada. Instala una (p. ej. gnome-terminal o konsole) o define la variable TERMINAL.".into(),
    ))
}

#[cfg(not(any(windows, target_os = "linux")))]
fn open_impl(_dir: &Path) -> Result<(), AppError> {
    Err(AppError::Io("Abrir una terminal no está disponible en este sistema.".into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn programs(list: &[Candidate]) -> Vec<&str> {
        list.iter().map(|c| c.program.as_str()).collect()
    }

    #[test]
    fn env_terminal_goes_first_even_if_unknown() {
        let list = linux_candidates(Path::new("/tmp"), &["gnome".into()], Some("mi-terminal"));
        assert_eq!(list[0], Candidate::new("mi-terminal", vec![]));
    }

    #[test]
    fn desktop_terminal_comes_before_system_default() {
        let kde = linux_candidates(Path::new("/tmp"), &["kde".into()], None);
        assert_eq!(kde[0].program, "konsole");
        let gnome = linux_candidates(Path::new("/tmp"), &["ubuntu".into(), "gnome".into()], None);
        assert_eq!(&programs(&gnome)[..3], ["ptyxis", "gnome-terminal", "kgx"]);
    }

    #[test]
    fn no_duplicates_and_xterm_is_last_resort() {
        let list = linux_candidates(Path::new("/tmp"), &["gnome".into()], Some("gnome-terminal"));
        let names = programs(&list);
        let unique: std::collections::HashSet<_> = names.iter().collect();
        assert_eq!(unique.len(), names.len());
        assert_eq!(names.last(), Some(&"xterm"));
    }

    #[test]
    fn folder_is_passed_with_each_terminal_flag() {
        let dir = "/home/ana/Mis documentos";
        assert_eq!(known_terminal("gnome-terminal", dir).unwrap().args, [format!("--working-directory={dir}")]);
        assert_eq!(known_terminal("konsole", dir).unwrap().args, ["--workdir", dir]);
        assert_eq!(known_terminal("kitty", dir).unwrap().args, ["--directory", dir]);
        assert!(known_terminal("desconocida", dir).is_none());
    }

    #[test]
    fn windows_terminal_escapes_semicolons() {
        let dir = PathBuf::from(r"C:\Proyectos\a;b");
        assert_eq!(wt_dir_arg(&dir), r"C:\Proyectos\a\;b");
        assert_eq!(windows_candidates(&dir)[0].args, ["-d", r"C:\Proyectos\a\;b"]);
        assert_eq!(programs(&windows_candidates(&dir)), ["wt.exe", "pwsh.exe", "powershell.exe", "cmd.exe"]);
    }

    #[test]
    fn files_are_rejected() {
        let file = std::env::temp_dir().join(format!("terminal-test-{}.txt", std::process::id()));
        std::fs::write(&file, b"x").unwrap();
        let err = open_terminal(&file).unwrap_err();
        std::fs::remove_file(&file).ok();
        assert!(matches!(err, AppError::NotADirectory(_)));
    }
}
