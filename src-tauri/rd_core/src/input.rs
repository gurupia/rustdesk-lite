use enigo::{Enigo, Mouse, Keyboard, Settings, Direction, Key, Coordinate, Button};
use anyhow::Result;

use serde::{Serialize, Deserialize};

#[derive(Serialize, Deserialize, Debug, Clone)]
pub enum RemoteInputEvent {
    MouseMove { x: i32, y: i32 },
    MouseDown { button: MouseButton },
    MouseUp { button: MouseButton },
    KeyDown { key: String },
    KeyUp { key: String },
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub enum MouseButton {
    Left,
    Right,
    Middle,
}

pub struct InputEngine {
    enigo: Enigo,
}

impl InputEngine {
    pub fn new() -> Result<Self> {
        let enigo = Enigo::new(&Settings::default())?;
        Ok(Self { enigo })
    }
    pub fn execute_event(&mut self, event: RemoteInputEvent) -> Result<()> {
        match event {
            RemoteInputEvent::MouseMove { x, y } => {
                self.enigo.move_mouse(x, y, Coordinate::Abs)?;
            }
            RemoteInputEvent::MouseDown { button } => {
                let btn = match button {
                    MouseButton::Left => Button::Left,
                    MouseButton::Right => Button::Right,
                    MouseButton::Middle => Button::Middle,
                };
                self.enigo.button(btn, Direction::Press)?;
            }
            RemoteInputEvent::MouseUp { button } => {
                let btn = match button {
                    MouseButton::Left => Button::Left,
                    MouseButton::Right => Button::Right,
                    MouseButton::Middle => Button::Middle,
                };
                self.enigo.button(btn, Direction::Release)?;
            }
            RemoteInputEvent::KeyDown { key } => {
                if let Some(k) = str_to_key(&key) {
                     self.enigo.key(k, Direction::Press)?;
                } else {
                    for c in key.chars() {
                        self.enigo.key(Key::Unicode(c), Direction::Press)?;
                    }
                }
            }
            RemoteInputEvent::KeyUp { key } => {
                if let Some(k) = str_to_key(&key) {
                     self.enigo.key(k, Direction::Release)?;
                } else {
                    for c in key.chars() {
                        self.enigo.key(Key::Unicode(c), Direction::Release)?;
                    }
                }
            }
        }
        Ok(())
    }
}

fn str_to_key(s: &str) -> Option<Key> {
    match s {
        "Enter" => Some(Key::Return),
        "Backspace" => Some(Key::Backspace),
        "Tab" => Some(Key::Tab),
        "Space" => Some(Key::Space),
        "Escape" => Some(Key::Escape),
        "ArrowUp" => Some(Key::UpArrow),
        "ArrowDown" => Some(Key::DownArrow),
        "ArrowLeft" => Some(Key::LeftArrow),
        "ArrowRight" => Some(Key::RightArrow),
        "Control" => Some(Key::Control),
        "Shift" => Some(Key::Shift),
        "Alt" => Some(Key::Alt),
        "Meta" => Some(Key::Meta),
        _ => None,
    }
}
