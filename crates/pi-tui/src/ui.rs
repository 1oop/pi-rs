use ratatui::{
    layout::{Constraint, Direction, Layout},
    style::{Color, Style},
    widgets::{Block, Borders, Paragraph, Wrap},
    Frame,
};

use crate::App;

pub fn render(f: &mut Frame, app: &App) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Min(1),
            Constraint::Length(3),
            Constraint::Length(1),
        ])
        .split(f.size());

    let messages = app.get_display_messages();
    
    let messages_widget = Paragraph::new(messages)
        .block(Block::default().borders(Borders::ALL).title("Chat"))
        .style(Style::default().fg(Color::White))
        .wrap(Wrap { trim: false });

    f.render_widget(messages_widget, chunks[0]);

    let input_title = if app.is_streaming {
        "Waiting..."
    } else {
        "Input (Enter to send, Esc to quit)"
    };
    
    let input_widget = Paragraph::new(app.input.as_str())
        .block(Block::default().borders(Borders::ALL).title(input_title))
        .style(Style::default().fg(Color::Yellow));

    f.render_widget(input_widget, chunks[1]);

    if !app.status.is_empty() {
        let status_widget = Paragraph::new(app.status.as_str())
            .style(Style::default().fg(Color::Cyan));
        f.render_widget(status_widget, chunks[2]);
    }
}