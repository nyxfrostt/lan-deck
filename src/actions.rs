use std::process::Stdio;

use enigo::{Direction, Enigo, Key, Keyboard, Settings};
use thiserror::Error;
use tokio::process::Command;
use tracing::{debug, warn};

use crate::config::{Action, MediaCommand};

#[derive(Debug, Error)]
pub enum ActionError {
    #[error("Nieprawidłowa kombinacja klawiszy '{0}'")]
    InvalidHotkey(String),
    #[error("Nie udało się zainicjalizować sterowania klawiaturą (enigo): {0}")]
    EnigoInit(String),
    #[error("Błąd symulacji klawiatury: {0}")]
    InputFailed(String),
    #[error("Nie udało się uruchomić polecenia '{program}': {source}")]
    CommandSpawn {
        program: String,
        #[source]
        source: std::io::Error,
    },
    #[error("Nie udało się otworzyć URL '{url}': {message}")]
    OpenUrl { url: String, message: String },
    #[error("Błąd zadania w tle: {0}")]
    Join(#[from] tokio::task::JoinError),
}

/// Executes a configured tile action safely and asynchronously without blocking the HTTP/WS runtime.
pub async fn execute_action(action: &Action) -> Result<String, ActionError> {
    match action {
        Action::Hotkey { keys } => {
            let parsed = parse_hotkey(keys)?;
            let keys_label = keys.clone();
            tokio::task::spawn_blocking(move || send_key_combo(&parsed)).await??;
            Ok(format!("Wysłano skrót: {keys_label}"))
        }
        Action::Media { command } => {
            let cmd = *command;
            tokio::task::spawn_blocking(move || send_media_key(cmd)).await??;
            Ok(format!("Wykonano akcję media: {cmd:?}"))
        }
        Action::Command { program, args } => {
            spawn_detached_command(program, args)?;
            Ok(format!("Uruchomiono: {program}"))
        }
        Action::OpenUrl { url } => {
            let target = url.clone();
            tokio::task::spawn_blocking(move || {
                open::that_detached(&target).map_err(|err| ActionError::OpenUrl {
                    url: target,
                    message: err.to_string(),
                })
            })
            .await??;
            Ok(format!("Otwarto: {url}"))
        }
        Action::Text { content } => {
            let text = content.clone();
            tokio::task::spawn_blocking(move || type_text(&text)).await??;
            Ok("Wpisano tekst".to_string())
        }
        Action::Widget { .. } => Ok("Widżet aktualizowany na żywo".to_string()),
    }
}

fn spawn_detached_command(program: &str, args: &[String]) -> Result<(), ActionError> {
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|source| ActionError::CommandSpawn {
            program: program.to_string(),
            source,
        })?;

    let program_name = program.to_string();
    tokio::spawn(async move {
        match child.wait().await {
            Ok(status) => debug!(program = %program_name, %status, "Zakończono uruchomiony proces"),
            Err(err) => warn!(program = %program_name, error = %err, "Błąd oczekiwania na proces"),
        }
    });

    Ok(())
}

fn send_key_combo(keys: &[Key]) -> Result<(), ActionError> {
    let mut enigo =
        Enigo::new(&Settings::default()).map_err(|e| ActionError::EnigoInit(e.to_string()))?;

    let (modifiers, main_key) = match keys.split_last() {
        Some((last, rest)) => (rest, *last),
        None => return Err(ActionError::InvalidHotkey(String::new())),
    };

    let mut pressed = Vec::with_capacity(modifiers.len());
    for &modifier in modifiers {
        if let Err(err) = enigo.key(modifier, Direction::Press) {
            release_keys(&mut enigo, &pressed);
            return Err(ActionError::InputFailed(err.to_string()));
        }
        pressed.push(modifier);
    }

    let click_result = enigo.key(main_key, Direction::Click);
    release_keys(&mut enigo, &pressed);

    click_result.map_err(|e| ActionError::InputFailed(e.to_string()))
}

fn release_keys(enigo: &mut Enigo, keys: &[Key]) {
    for &key in keys.iter().rev() {
        if let Err(err) = enigo.key(key, Direction::Release) {
            warn!(?key, error = %err, "Nie udało się zwolnić klawisza modyfikującego");
        }
    }
}

fn send_media_key(command: MediaCommand) -> Result<(), ActionError> {
    let mut enigo =
        Enigo::new(&Settings::default()).map_err(|e| ActionError::EnigoInit(e.to_string()))?;

    let key = match command {
        MediaCommand::PlayPause => Key::MediaPlayPause,
        MediaCommand::Next => Key::MediaNextTrack,
        MediaCommand::Prev => Key::MediaPrevTrack,
        MediaCommand::VolUp => Key::VolumeUp,
        MediaCommand::VolDown => Key::VolumeDown,
        MediaCommand::Mute => Key::VolumeMute,
    };

    enigo
        .key(key, Direction::Click)
        .map_err(|e| ActionError::InputFailed(e.to_string()))
}

fn type_text(content: &str) -> Result<(), ActionError> {
    let mut enigo =
        Enigo::new(&Settings::default()).map_err(|e| ActionError::EnigoInit(e.to_string()))?;

    enigo
        .text(content)
        .map_err(|e| ActionError::InputFailed(e.to_string()))
}

/// Parses a human-readable hotkey specification such as `"Ctrl+Shift+M"` or `"Win+D"`.
pub fn parse_hotkey(spec: &str) -> Result<Vec<Key>, ActionError> {
    let parts: Vec<&str> = spec
        .split('+')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();

    if parts.is_empty() {
        return Err(ActionError::InvalidHotkey(spec.to_string()));
    }

    let mut keys = Vec::with_capacity(parts.len());
    for part in parts {
        let key = parse_single_key(part).ok_or_else(|| ActionError::InvalidHotkey(spec.to_string()))?;
        keys.push(key);
    }

    Ok(keys)
}

fn parse_single_key(token: &str) -> Option<Key> {
    match token.to_ascii_lowercase().as_str() {
        "ctrl" | "control" => Some(Key::Control),
        "shift" => Some(Key::Shift),
        "alt" | "option" => Some(Key::Alt),
        "win" | "super" | "meta" | "cmd" | "command" => Some(Key::Meta),
        "tab" => Some(Key::Tab),
        "enter" | "return" => Some(Key::Return),
        "esc" | "escape" => Some(Key::Escape),
        "space" => Some(Key::Space),
        "backspace" | "bksp" => Some(Key::Backspace),
        "del" | "delete" => Some(Key::Delete),
        "up" | "uparrow" => Some(Key::UpArrow),
        "down" | "downarrow" => Some(Key::DownArrow),
        "left" | "leftarrow" => Some(Key::LeftArrow),
        "right" | "rightarrow" => Some(Key::RightArrow),
        "home" => Some(Key::Home),
        "end" => Some(Key::End),
        "pageup" | "pgup" => Some(Key::PageUp),
        "pagedown" | "pgdn" => Some(Key::PageDown),
        "capslock" => Some(Key::CapsLock),
        "f1" => Some(Key::F1),
        "f2" => Some(Key::F2),
        "f3" => Some(Key::F3),
        "f4" => Some(Key::F4),
        "f5" => Some(Key::F5),
        "f6" => Some(Key::F6),
        "f7" => Some(Key::F7),
        "f8" => Some(Key::F8),
        "f9" => Some(Key::F9),
        "f10" => Some(Key::F10),
        "f11" => Some(Key::F11),
        "f12" => Some(Key::F12),
        _ => {
            let mut chars = token.chars();
            let first = chars.next()?;
            if chars.next().is_none() {
                Some(Key::Unicode(first.to_ascii_lowercase()))
            } else {
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_common_hotkeys() {
        let combo = parse_hotkey("Ctrl+Shift+M").expect("valid hotkey");
        assert_eq!(combo, vec![Key::Control, Key::Shift, Key::Unicode('m')]);

        let win_d = parse_hotkey("Win+D").expect("valid win+d");
        assert_eq!(win_d, vec![Key::Meta, Key::Unicode('d')]);

        let alt_tab = parse_hotkey("Alt+Tab").expect("valid alt+tab");
        assert_eq!(alt_tab, vec![Key::Alt, Key::Tab]);

        let f5 = parse_hotkey("F5").expect("valid f5");
        assert_eq!(f5, vec![Key::F5]);
    }

    #[test]
    fn rejects_invalid_hotkeys() {
        assert!(parse_hotkey("").is_err());
        assert!(parse_hotkey("Ctrl+UnknownKeyName").is_err());
    }
}
