use crossterm::event::{Event, KeyCode, KeyEvent};

#[derive(Debug, Clone)]
pub enum InputEvent {
    Char(char),
    Enter,
    Backspace,
    Esc,
    CtrlC,
}

impl TryFrom<Event> for InputEvent {
    type Error = ();

    fn try_from(event: Event) -> Result<Self, Self::Error> {
        match event {
            Event::Key(key) => key.try_into(),
            _ => Err(()),
        }
    }
}

impl TryFrom<KeyEvent> for InputEvent {
    type Error = ();

    fn try_from(key: KeyEvent) -> Result<Self, Self::Error> {
        match key.code {
            KeyCode::Char(c) => {
                if c == 'c' && key.modifiers.contains(crossterm::event::KeyModifiers::CONTROL) {
                    Ok(InputEvent::CtrlC)
                } else {
                    Ok(InputEvent::Char(c))
                }
            }
            KeyCode::Enter => Ok(InputEvent::Enter),
            KeyCode::Backspace => Ok(InputEvent::Backspace),
            KeyCode::Esc => Ok(InputEvent::Esc),
            _ => Err(()),
        }
    }
}